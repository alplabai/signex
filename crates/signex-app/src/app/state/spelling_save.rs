//! A save of a file open under several spellings (#1447): written, held until
//! the folder says whether they are one file, or refused. Which spelling of a
//! file is held already, and where a save that waited for the folder goes
//! once it answered.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::DocumentState;
use super::scope::{CaseFold, path_key_with};
use crate::app::core::dir_case::IdentityRule;

/// What the open spellings of a file mean for a save of one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpellingGuard {
    Clear,
    /// Several are open and whether the folder tells them apart is not known
    /// yet: the save waits for its answer.
    AskTheFolder,
}

/// Where a save that waited for its folder goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaitedSave<W> {
    InFront,
    /// In the window of its own that shows the sheet.
    InWindow(W),
    /// The sheet is in front nowhere any more: nothing is written.
    Skipped,
}

/// Where the waited save of the sheet at `path` goes on: only while the sheet
/// is still in front of the person. `in_view` is the sheet of the main
/// window, `window` the undocked window that shows `path`.
pub(crate) fn waited_save<W>(
    path: &Path,
    in_view: Option<&Path>,
    window: Option<W>,
) -> WaitedSave<W> {
    if in_view == Some(path) {
        return WaitedSave::InFront;
    }
    window.map_or(WaitedSave::Skipped, WaitedSave::InWindow)
}

/// Whether a Save As of the document at `from` onto `to` is a save onto its
/// own file (#2676 / #2677): every spelling of `from` counts, `.` / `..`
/// segments, NFC / NFD and letter case alike, on any volume, decided or not
/// (Caner, 2026-11-29).
pub(crate) fn names_own_file(from: &Path, to: &Path) -> bool {
    let every_spelling = CaseFold {
        fold_case: true,
        normalize_unicode: true,
        ..CaseFold::host_default()
    };
    from == to || path_key_with(from, every_spelling) == path_key_with(to, every_spelling)
}

impl DocumentState {
    /// The spelling of the file `path` names that is held already: by a tab
    /// first, then an open still running, a restore still running (a
    /// cancelled one too, so a reopen under another spelling meets the same
    /// save refusal), an unsaved sheet, and a board parked when its unsaved
    /// tab closed.
    pub(crate) fn held_spelling(&self, path: &Path) -> Option<PathBuf> {
        let fold = self.identity_decision(path).fold;
        let key = path_key_with(path, fold);
        let unsaved_sheets = (self.engines.keys()).filter(|held| self.is_document_dirty(held));
        (self.tabs.iter().map(|tab| &tab.path))
            .chain(self.pending_opens.paths())
            .chain(self.pending_restores.paths())
            .chain(unsaved_sheets)
            .chain(self.parked_pcb_boards.keys())
            .find(|held| path_key_with(held, fold) == key)
            .cloned()
    }

    /// What a save of `path` does about other spellings of its file. One held:
    /// nothing to guard. Several, and the folder's rule unknown: the folder is
    /// asked first, so no save is refused for a volume that keeps them apart.
    /// Several under a folding rule: an error unless they all encode alike.
    pub(crate) fn spelling_guard(&self, path: &Path) -> Result<SpellingGuard> {
        let held = self.held_spellings(path, self.identity_decision(path).fold);
        if held.len() < 2 {
            return Ok(SpellingGuard::Clear);
        }
        if matches!(self.identity_rule(path), IdentityRule::Unknown) {
            return Ok(SpellingGuard::AskTheFolder);
        }
        self.ensure_variants_agree(&held)?;
        Ok(SpellingGuard::Clear)
    }

    /// What a save of `path` that waited for its folder asks again: a branch
    /// switch or a restore may have started, and the spellings may be one file.
    pub(crate) fn waited_save_guard(&self, path: &Path) -> Result<SpellingGuard> {
        self.refuse_save_while_restoring(path)?;
        self.spelling_guard(path)
    }
}

#[cfg(test)]
#[path = "spelling_save_tests.rs"]
mod tests;
