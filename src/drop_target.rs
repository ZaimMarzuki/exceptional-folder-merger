#![allow(non_snake_case)]
#![allow(non_upper_case_globals)]

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::ptr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::Sender;

    use eframe::egui;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{
        DV_E_FORMATETC, E_NOINTERFACE, HWND, POINT, POINTL, S_OK,
    };
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::System::Com::{
        DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL,
    };
    use windows_sys::Win32::System::Ole::{
        CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_NONE, OleInitialize, RegisterDragDrop,
        RevokeDragDrop,
    };
    use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
    use windows_sys::core::{GUID, HRESULT};

    use crate::app::DropMsg;

    #[repr(C)]
    pub(super) struct IUnknown {
        pub lpVtbl: *const IUnknownVtbl,
    }

    #[repr(C)]
    pub(super) struct IDataObject {
        pub lpVtbl: *const IDataObjectVtbl,
    }

    #[repr(C)]
    pub(super) struct IUnknownVtbl {
        pub QueryInterface: unsafe extern "system" fn(
            This: *mut IUnknown,
            riid: *const GUID,
            ppvObject: *mut *mut c_void,
        ) -> HRESULT,
        pub AddRef: unsafe extern "system" fn(This: *mut IUnknown) -> u32,
        pub Release: unsafe extern "system" fn(This: *mut IUnknown) -> u32,
    }

    #[repr(C)]
    pub(super) struct IDataObjectVtbl {
        pub parent: IUnknownVtbl,
        pub GetData: unsafe extern "system" fn(
            This: *mut IDataObject,
            pformatetcIn: *const FORMATETC,
            pmedium: *mut STGMEDIUM,
        ) -> HRESULT,
    }

    #[repr(C)]
    pub(super) struct IDropTargetVtbl {
        pub parent: IUnknownVtbl,
        pub DragEnter: unsafe extern "system" fn(
            This: *mut IDropTarget,
            pDataObj: *const IDataObject,
            grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT,
        pub DragOver: unsafe extern "system" fn(
            This: *mut IDropTarget,
            grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT,
        pub DragLeave: unsafe extern "system" fn(This: *mut IDropTarget) -> HRESULT,
        pub Drop: unsafe extern "system" fn(
            This: *mut IDropTarget,
            pDataObj: *const IDataObject,
            grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT,
    }

    #[repr(C)]
    pub(super) struct IDropTarget {
        pub lpVtbl: *const IDropTargetVtbl,
    }

    #[repr(C)]
    struct DropTargetData {
        interface: IDropTarget,
        refcount: AtomicUsize,
        hwnd: HWND,
        tx: Sender<DropMsg>,
        ctx: egui::Context,
        hovered_valid: Cell<bool>,
    }

    static DROP_TARGET_VTBL: IDropTargetVtbl = IDropTargetVtbl {
        parent: IUnknownVtbl {
            QueryInterface: DropTargetData::QueryInterface,
            AddRef: DropTargetData::AddRef,
            Release: DropTargetData::Release,
        },
        DragEnter: DropTargetData::DragEnter,
        DragOver: DropTargetData::DragOver,
        DragLeave: DropTargetData::DragLeave,
        Drop: DropTargetData::Drop,
    };

    impl DropTargetData {
        unsafe fn from_interface<'a>(this: *mut IUnknown) -> &'a mut DropTargetData {
            unsafe { &mut *(this as *mut DropTargetData) }
        }

        fn send(&self, msg: DropMsg) {
            let _ = self.tx.send(msg);
            self.ctx.request_repaint();
        }

        unsafe extern "system" fn QueryInterface(
            _this: *mut IUnknown,
            _riid: *const GUID,
            _ppvObject: *mut *mut c_void,
        ) -> HRESULT {
            E_NOINTERFACE
        }

        unsafe extern "system" fn AddRef(this: *mut IUnknown) -> u32 {
            let data = unsafe { Self::from_interface(this) };
            (data.refcount.fetch_add(1, Ordering::Release) + 1) as u32
        }

        unsafe extern "system" fn Release(this: *mut IUnknown) -> u32 {
            let data = unsafe { Self::from_interface(this) };
            let count = data.refcount.fetch_sub(1, Ordering::Release) - 1;
            if count == 0 {
                drop(unsafe { Box::from_raw(data as *mut DropTargetData) });
            }
            count as u32
        }

        unsafe extern "system" fn DragEnter(
            this: *mut IDropTarget,
            pDataObj: *const IDataObject,
            _grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT {
            let data = unsafe { Self::from_interface(this as *mut IUnknown) };
            let valid = !pDataObj.is_null()
                && unsafe { Self::iterate_filenames(pDataObj, |_| {}) }.is_some();
            data.hovered_valid.set(valid);
            if valid {
                data.send(DropMsg::Hover { pos: unsafe { client_pos(data.hwnd, pt) } });
            }
            if !pdwEffect.is_null() {
                unsafe {
                    *pdwEffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                }
            }
            S_OK
        }

        unsafe extern "system" fn DragOver(
            this: *mut IDropTarget,
            _grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT {
            let data = unsafe { Self::from_interface(this as *mut IUnknown) };
            let valid = data.hovered_valid.get();
            if valid {
                data.send(DropMsg::Hover { pos: unsafe { client_pos(data.hwnd, pt) } });
            }
            if !pdwEffect.is_null() {
                unsafe {
                    *pdwEffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                }
            }
            S_OK
        }

        unsafe extern "system" fn DragLeave(this: *mut IDropTarget) -> HRESULT {
            let data = unsafe { Self::from_interface(this as *mut IUnknown) };
            data.hovered_valid.set(false);
            data.send(DropMsg::Leave);
            S_OK
        }

        unsafe extern "system" fn Drop(
            this: *mut IDropTarget,
            pDataObj: *const IDataObject,
            _grfKeyState: u32,
            pt: POINTL,
            pdwEffect: *mut u32,
        ) -> HRESULT {
            let data = unsafe { Self::from_interface(this as *mut IUnknown) };
            let mut paths: Vec<PathBuf> = Vec::new();
            let hdrop = if pDataObj.is_null() {
                None
            } else {
                unsafe { Self::iterate_filenames(pDataObj, |p| paths.push(p)) }
            };
            if let Some(hdrop) = hdrop {
                unsafe { DragFinish(hdrop) };
            }
            data.hovered_valid.set(false);
            let valid = hdrop.is_some();
            data.send(DropMsg::Drop {
                pos: unsafe { client_pos(data.hwnd, pt) },
                paths,
            });
            if !pdwEffect.is_null() {
                unsafe {
                    *pdwEffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                }
            }
            S_OK
        }

        unsafe fn iterate_filenames<F: FnMut(PathBuf)>(
            data_obj: *const IDataObject,
            mut callback: F,
        ) -> Option<HDROP> {
            let drop_format = FORMATETC {
                cfFormat: CF_HDROP,
                ptd: ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT,
                lindex: -1,
                tymed: TYMED_HGLOBAL as u32,
            };
            let mut medium: STGMEDIUM = unsafe { std::mem::zeroed() };
            let get_data_fn = unsafe { (*(*data_obj).lpVtbl).GetData };
            let get_data_result =
                unsafe { get_data_fn(data_obj as *mut _, &drop_format, &mut medium) };
            if get_data_result >= 0 {
                let hdrop = unsafe { medium.u.hGlobal } as HDROP;
                let item_count = unsafe { DragQueryFileW(hdrop, 0xffffffff, ptr::null_mut(), 0) };
                for i in 0..item_count {
                    let character_count =
                        unsafe { DragQueryFileW(hdrop, i, ptr::null_mut(), 0) } as usize;
                    let str_len = character_count + 1;
                    let mut path_buf = vec![0u16; str_len];
                    unsafe {
                        DragQueryFileW(hdrop, i, path_buf.as_mut_ptr(), str_len as u32);
                    }
                    callback(OsString::from_wide(&path_buf[..character_count]).into());
                }
                Some(hdrop)
            } else if get_data_result == DV_E_FORMATETC {
                None
            } else {
                None
            }
        }
    }

    unsafe fn client_pos(hwnd: HWND, pt: POINTL) -> (f32, f32) {
        let mut point = POINT { x: pt.x, y: pt.y };
        unsafe {
            ScreenToClient(hwnd, &mut point);
        }
        (point.x as f32, point.y as f32)
    }

    pub struct DropHandle {
        hwnd: HWND,
        data: *mut DropTargetData,
    }

    impl Drop for DropHandle {
        fn drop(&mut self) {
            unsafe {
                RevokeDragDrop(self.hwnd);
                DropTargetData::Release(self.data as *mut IUnknown);
            }
        }
    }

    pub fn install(
        cc: &eframe::CreationContext<'_>,
        tx: Sender<DropMsg>,
        ctx: egui::Context,
    ) -> Option<DropHandle> {
        let handle = cc.window_handle().ok()?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return None;
        };
        let hwnd = win32.hwnd.get() as HWND;

        unsafe {
            let init = OleInitialize(ptr::null_mut());
            if init < 0 {
                return None;
            }
            let data = Box::into_raw(Box::new(DropTargetData {
                interface: IDropTarget { lpVtbl: &DROP_TARGET_VTBL as *const IDropTargetVtbl },
                refcount: AtomicUsize::new(1),
                hwnd,
                tx,
                ctx,
                hovered_valid: Cell::new(false),
            }));
            if RegisterDragDrop(hwnd, data as *mut IDropTarget as *mut c_void) != S_OK {
                drop(Box::from_raw(data));
                return None;
            }
            Some(DropHandle { hwnd, data })
        }
    }
}

#[cfg(windows)]
pub use imp::{DropHandle, install};

#[cfg(not(windows))]
pub struct DropHandle;

#[cfg(not(windows))]
pub fn install(
    _cc: &eframe::CreationContext<'_>,
    _tx: std::sync::mpsc::Sender<crate::app::DropMsg>,
    _ctx: eframe::egui::Context,
) -> Option<DropHandle> {
    None
}
