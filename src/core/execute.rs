use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::{Plan, Progress};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MergeResult {
    pub moved: usize,
    pub errors: Vec<String>,
}

pub fn execute(plan: &Plan, mut on_progress: impl FnMut(Progress)) -> MergeResult {
    let total = plan.actions.len();
    let mut moved = 0usize;
    let mut errors = Vec::new();

    for (i, action) in plan.actions.iter().enumerate() {
        let outcome = (|| -> std::io::Result<()> {
            if let Some(parent) = action.dest.parent() {
                fs::create_dir_all(parent)?;
            }
            match fs::rename(&action.src, &action.dest) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == ErrorKind::CrossesDevices => {
                    fs::copy(&action.src, &action.dest)?;
                    fs::remove_file(&action.src)?;
                    Ok(())
                }
                Err(err) => Err(err),
            }
        })();

        match outcome {
            Ok(()) => moved += 1,
            Err(err) => errors.push(format!("{}: {}", action.src.display(), err)),
        }

        on_progress(Progress {
            current: action.src.clone(),
            done: i + 1,
            total,
        });
    }

    for dir in &plan.source_dirs {
        remove_empty_tree(dir);
    }

    MergeResult { moved, errors }
}

pub fn remove_empty_tree(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };

    let mut empty = true;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            empty = false;
            continue;
        };
        if file_type.is_dir() {
            if !remove_empty_tree(&entry.path()) {
                empty = false;
            }
        } else {
            empty = false;
        }
    }
    if !empty {
        return false;
    }

    fs::remove_dir(dir).is_ok()
}
