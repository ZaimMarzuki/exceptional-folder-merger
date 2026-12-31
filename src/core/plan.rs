use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Action, Plan, PlanError, expand_sources, is_same_or_inside, path_key};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    #[default]
    Counter,
    Date,
    Random,
}

impl Strategy {
    pub const ALL: [Strategy; 3] = [Strategy::Counter, Strategy::Date, Strategy::Random];

    pub const fn label(self) -> &'static str {
        match self {
            Strategy::Counter => "Incrementing counter",
            Strategy::Date => "Date suffix (YYYY-MM-DD)",
            Strategy::Random => "Random 4-char suffix",
        }
    }
}

fn suffixed(dest: &Path, suffix: &str) -> PathBuf {
    let parent = dest.parent().unwrap_or_else(|| Path::new(""));
    let stem = dest.file_stem().unwrap_or_default();
    let mut name = OsString::from(stem);
    name.push("_");
    name.push(suffix);
    if let Some(ext) = dest.extension() {
        name.push(".");
        name.push(ext);
    }
    parent.join(name)
}

fn resolve_destination(
    dest: &Path,
    strategy: Strategy,
    is_taken: &mut dyn FnMut(&Path) -> bool,
    date: &str,
    random_suffix: &mut dyn FnMut() -> String,
) -> PathBuf {
    match strategy {
        Strategy::Date => {
            let candidate = suffixed(dest, date);
            if !is_taken(&candidate) {
                return candidate;
            }
        }
        Strategy::Random => {
            let suffix = random_suffix();
            let candidate = suffixed(dest, &suffix);
            if !is_taken(&candidate) {
                return candidate;
            }
        }
        Strategy::Counter => {}
    }

    let mut n: u64 = 1;
    loop {
        let candidate = suffixed(dest, &n.to_string());
        if !is_taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to (year, month, day).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}

pub fn utc_date_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn build_plan(sources: &[PathBuf], target: &Path, strategy: Strategy) -> Result<Plan, PlanError> {
    let target_abs = std::path::absolute(target).unwrap_or_else(|_| target.to_path_buf());

    let target_stat = fs::metadata(&target_abs).map_err(|_| PlanError::TargetNotFound)?;
    if !target_stat.is_dir() {
        return Err(PlanError::TargetNotFolder);
    }

    let expanded = expand_sources(sources)?;

    for dir in &expanded.dirs {
        if is_same_or_inside(&target_abs, dir) {
            return Err(PlanError::TargetInsideSource);
        }
    }

    let today = utc_date_string();
    let mut claimed: HashSet<String> = HashSet::new();
    let mut actions = Vec::new();

    for file in expanded.files {
        let mut dest = target_abs.join(&file.rel);
        if path_key(&dest) == path_key(&file.src) {
            continue;
        }

        let mut renamed = false;
        if claimed.contains(&path_key(&dest)) || dest.exists() {
            let mut is_taken = |p: &Path| claimed.contains(&path_key(p)) || p.exists();
            let mut random = || format!("{:04x}", rand::random::<u16>());
            dest = resolve_destination(&dest, strategy, &mut is_taken, &today, &mut random);
            renamed = true;
        }
        claimed.insert(path_key(&dest));
        actions.push(Action { src: file.src, dest, renamed });
    }

    Ok(Plan { actions, source_dirs: expanded.dirs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    fn taken(names: &[&'static str]) -> impl FnMut(&Path) -> bool + 'static {
        let set: HashSet<String> = names.iter().map(|s| s.to_string()).collect();
        move |p: &Path| set.contains(&p.file_name().unwrap().to_string_lossy().to_string())
    }

    fn resolve(
        name: &str,
        strategy: Strategy,
        is_taken: &mut dyn FnMut(&Path) -> bool,
        random: &mut dyn FnMut() -> String,
    ) -> String {
        let dest = PathBuf::from("t").join(name);
        resolve_destination(&dest, strategy, is_taken, "2026-12-30", random)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11016), (2000, 2, 29));
        assert_eq!(civil_from_days(20817), (2026, 12, 30));
    }

    #[test]
    fn counter_strategy_increments_until_free() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("note.txt", Strategy::Counter, &mut taken(&["note.txt"]), &mut fixed),
            "note_1.txt"
        );
        assert_eq!(
            resolve("note.txt", Strategy::Counter, &mut taken(&["note.txt", "note_1.txt"]), &mut fixed),
            "note_2.txt"
        );
    }

    #[test]
    fn date_strategy_uses_date_then_counter() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("note.txt", Strategy::Date, &mut taken(&["note.txt"]), &mut fixed),
            "note_2026-12-30.txt"
        );
        assert_eq!(
            resolve(
                "note.txt",
                Strategy::Date,
                &mut taken(&["note.txt", "note_2026-12-30.txt"]),
                &mut fixed
            ),
            "note_1.txt"
        );
    }

    #[test]
    fn random_strategy_uses_suffix_then_counter() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("note.txt", Strategy::Random, &mut taken(&["note.txt"]), &mut fixed),
            "note_abcd.txt"
        );
        assert_eq!(
            resolve("note.txt", Strategy::Random, &mut taken(&["note.txt", "note_abcd.txt"]), &mut fixed),
            "note_1.txt"
        );
    }

    #[test]
    fn suffixes_handle_multiple_dots_no_extension_and_unicode() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("archive.tar.gz", Strategy::Counter, &mut taken(&["archive.tar.gz"]), &mut fixed),
            "archive.tar_1.gz"
        );
        assert_eq!(
            resolve("README", Strategy::Counter, &mut taken(&["README"]), &mut fixed),
            "README_1"
        );
        assert_eq!(
            resolve(
                "résumé final.txt",
                Strategy::Counter,
                &mut taken(&["résumé final.txt"]),
                &mut fixed
            ),
            "résumé final_1.txt"
        );
    }
}
