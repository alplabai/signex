//! How the files of one Design Notebook save end (ADR-0006): which of them
//! is begun after the ones before it, and the one answer its asker gets.
//! What is written is planned in `page_save.rs`; the app side, which runs the
//! writes, is `document_files/page_save.rs`.

use std::path::{Path, PathBuf};

use super::DocumentState;
use crate::persist::{ContentHash, DiskDrift, QueuedAfter, SaveOutcome, SeenVersion};

/// Why a page was not written.
#[derive(Debug, Clone)]
pub struct PageRefused {
    /// The file is not what the write expected.
    pub drift: Option<DiskDrift>,
    pub why: String,
    /// The store lost the write: whether it landed is not known.
    pub is_lost: bool,
    /// The files of the same save written before it: they stay.
    pub written: Vec<PathBuf>,
}

/// How the write of one file ended.
#[derive(Debug, Clone)]
pub(crate) struct PageEnd {
    pub(crate) path: PathBuf,
    /// `None`: not begun, since a file before it was not written.
    pub(crate) result: Option<Result<SaveOutcome, String>>,
    pub(crate) lost: Option<ContentHash>,
    pub(crate) seen: Option<SeenVersion>,
}

/// What a page save whose files all ended leaves.
pub(crate) struct PagesEnded {
    /// The answer of the whole save.
    pub(crate) result: Result<(), PageRefused>,
    /// What waited behind each file.
    pub(crate) queued: Vec<(PathBuf, QueuedAfter)>,
}

impl PageEnd {
    pub(crate) fn not_begun(path: PathBuf) -> Self {
        Self {
            path,
            result: None,
            lost: None,
            seen: None,
        }
    }

    fn is_written(&self) -> bool {
        matches!(self.result, Some(Ok(SaveOutcome::Written)))
    }
}

/// Whether the next file of a save is begun after those of `ended`: the
/// first one not written stops the rest.
pub(crate) fn is_next_page_begun(ended: &[PageEnd]) -> bool {
    ended.last().is_none_or(PageEnd::is_written)
}

impl DocumentState {
    /// Every file of a page save ended, in the order they were written. The
    /// first one refused is the save's answer, with the files written before
    /// it.
    pub(crate) fn page_writes_ended(&mut self, files: Vec<PageEnd>) -> PagesEnded {
        let mut refused = None;
        let mut written = Vec::new();
        let mut queued = Vec::with_capacity(files.len());
        for file in files {
            let is_written = file.is_written();
            let PageEnd {
                path,
                result,
                lost,
                seen,
            } = file;
            let after = self.end_page_write(&path, is_written, lost, seen);
            let refusal =
                result.and_then(|result| refusal_of(&path, result, lost.is_some(), &written));
            refused = refused.or(refusal);
            if is_written {
                written.push(path.clone());
            }
            queued.push((path, after));
        }
        PagesEnded {
            result: refused.map_or(Ok(()), Err),
            queued,
        }
    }
}

/// Why the write of `path` that ended with `result` did not land, after
/// those of `written`.
fn refusal_of(
    path: &Path,
    result: Result<SaveOutcome, String>,
    is_lost: bool,
    written: &[PathBuf],
) -> Option<PageRefused> {
    let (drift, why) = match result {
        Ok(SaveOutcome::Written) => return None,
        Ok(SaveOutcome::Superseded) => (
            None,
            format!("{}: a newer save of it landed first", path.display()),
        ),
        Ok(SaveOutcome::DiskChanged(drift)) => (
            Some(drift),
            format!("{} {}", path.display(), drift.describe()),
        ),
        Err(why) => (None, why),
    };
    Some(PageRefused {
        drift,
        why,
        is_lost,
        written: written.to_vec(),
    })
}

#[cfg(test)]
#[path = "page_writes_tests.rs"]
mod tests;
