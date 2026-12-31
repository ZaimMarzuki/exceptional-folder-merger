use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{PlanError, path_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedFile {
    pub src: PathBuf,
    pub rel: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExpandedSources {
    pub files: Vec<ExpandedFile>,
    pub dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

fn collect_dir(
    dir: &Path,
    root: &Path,
    seen_files: &mut HashSet<String>,
    files: &mut Vec<ExpandedFile>,
) -> Result<(), PlanError> {
    let entries = fs::read_dir(dir).map_err(|e| PlanError::Source(format!("{}: {}", dir.display(), e)))?;
    for entry in entries {
        let entry = entry.map_err(|e| PlanError::Source(format!("{}: {}", dir.display(), e)))?;
        let full = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| PlanError::Source(format!("{}: {}", full.display(), e)))?;
        if file_type.is_dir() {
            collect_dir(&full, root, seen_files, files)?;
        } else {
            let key = path_key(&full);
            if seen_files.insert(key) {
                let rel = full.strip_prefix(root).unwrap_or(&full).to_path_buf();
                files.push(ExpandedFile { src: full, rel });
            }
        }
    }
    Ok(())
}

pub fn expand_sources(sources: &[PathBuf]) -> Result<ExpandedSources, PlanError> {
    let mut seen_files = HashSet::new();
    let mut seen_dirs = HashSet::new();
    let mut files = Vec::new();
    let mut dirs = Vec::new();

    for source in sources {
        let abs = std::path::absolute(source).unwrap_or_else(|_| source.clone());
        let meta = fs::metadata(&abs).map_err(|e| PlanError::Source(format!("{}: {}", abs.display(), e)))?;
        if meta.is_dir() {
            if seen_dirs.insert(path_key(&abs)) {
                dirs.push(abs.clone());
                collect_dir(&abs, &abs, &mut seen_files, &mut files)?;
            }
        } else if seen_files.insert(path_key(&abs)) {
            let name = abs.file_name().map(PathBuf::from).unwrap_or_default();
            files.push(ExpandedFile { src: abs, rel: name });
        }
    }

    Ok(ExpandedSources { files, dirs })
}

pub fn scan_stats(sources: &[PathBuf]) -> Stats {
    let mut stats = Stats::default();

    fn recurse(dir: &Path, stats: &mut Stats) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let full = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stats.folders += 1;
                recurse(&full, stats);
            } else {
                stats.files += 1;
                if let Ok(meta) = fs::metadata(&full) {
                    stats.bytes += meta.len();
                }
            }
        }
    }

    for source in sources {
        let abs = std::path::absolute(source).unwrap_or_else(|_| source.clone());
        let Ok(meta) = fs::metadata(&abs) else {
            continue;
        };
        if meta.is_dir() {
            recurse(&abs, &mut stats);
        } else {
            stats.files += 1;
            stats.bytes += meta.len();
        }
    }

    stats
}
