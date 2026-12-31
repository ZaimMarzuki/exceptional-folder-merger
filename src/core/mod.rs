use std::fmt;
use std::path::PathBuf;

pub mod execute;
pub mod paths;
pub mod plan;
pub mod sources;

pub use execute::{MergeResult, execute, remove_empty_tree};
pub use paths::{inspect_paths, is_same_or_inside, path_key, PathInfo, PathKind};
pub use plan::{build_plan, utc_date_string, Strategy};
pub use sources::{expand_sources, scan_stats, ExpandedFile, ExpandedSources, Stats};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub current: PathBuf,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub renamed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub actions: Vec<Action>,
    pub source_dirs: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    TargetNotFound,
    TargetNotFolder,
    TargetInsideSource,
    Source(String),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::TargetNotFound => write!(f, "Target folder not found."),
            PlanError::TargetNotFolder => write!(f, "Target is not a folder."),
            PlanError::TargetInsideSource => {
                write!(f, "Target folder is inside a source folder. Merge cancelled.")
            }
            PlanError::Source(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for PlanError {}
