//! The blue banner of mockup row 193d: the board was saved after the package
//! was written, so most differences are edits made since. Times are Unix
//! seconds, read in the compare task from the files' modification times.

use std::path::Path;
use std::time::UNIX_EPOCH;

/// A board saved after its package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale {
    pub saved: i64,
    pub written: i64,
}

/// The banner's rule: both times known and the board strictly later.
pub fn stale(board_saved: Option<i64>, package_written: Option<i64>) -> Option<Stale> {
    match (board_saved, package_written) {
        (Some(saved), Some(written)) if saved > written => Some(Stale { saved, written }),
        _ => None,
    }
}

/// A time as the banner and the bar show it: local month-day and hour:minute.
pub fn stamp(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format("%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// When `path` was last written, in Unix seconds. Blocking.
pub fn modified(path: &Path) -> Option<i64> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

/// When the package was written: the newest modification among the files it
/// was opened from, the files directly in a folder included. Blocking.
pub fn package_written(paths: &[std::path::PathBuf]) -> Option<i64> {
    paths
        .iter()
        .flat_map(|path| {
            if path.is_dir() {
                std::fs::read_dir(path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|file| file.is_file())
                    .filter_map(|file| modified(&file))
                    .collect::<Vec<_>>()
            } else {
                modified(path).into_iter().collect()
            }
        })
        .max()
}
