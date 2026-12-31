use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    Folder,
    File,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathInfo {
    pub path: PathBuf,
    pub kind: PathKind,
}

fn is_root(s: &str) -> bool {
    s == "/" || (s.len() == 3 && s.as_bytes()[1] == b':' && s.as_bytes()[2] == b'/')
}

/// Normalized comparison key for a path: absolute, forward slashes, no trailing
/// separator (except roots), lowercase on Windows.
pub fn path_key(path: &Path) -> String {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut s = abs.to_string_lossy().replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') && !is_root(&s) {
        s.pop();
    }
    if cfg!(windows) {
        s = s.to_lowercase();
    }
    s
}

pub fn is_same_or_inside(child: &Path, parent: &Path) -> bool {
    let c = path_key(child);
    let p = path_key(parent);
    if c == p {
        return true;
    }
    if p.ends_with('/') {
        return c.starts_with(&p);
    }
    c.strip_prefix(&p).is_some_and(|rest| rest.starts_with('/'))
}

pub fn inspect_paths(paths: &[PathBuf]) -> Vec<PathInfo> {
    paths
        .iter()
        .map(|p| {
            let kind = match fs::metadata(p) {
                Ok(meta) if meta.is_dir() => PathKind::Folder,
                Ok(_) => PathKind::File,
                Err(_) => PathKind::Missing,
            };
            PathInfo { path: p.clone(), kind }
        })
        .collect()
}
