//! Where a symbol's or footprint's draft is during a Save As (ADR-0006), as
//! core operations of [`DocumentState`]: it moves to the new path before the
//! write, and goes back when the write fails. The app side is
//! `handlers/document_files/save.rs` and
//! `dispatch/library/editor/primitive_save.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::DocumentState;
use crate::app::TabKind;
use crate::persist::SaveAsOrigin;

/// How a symbol's or footprint's failed Save As ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CopyRolledBack {
    /// Where the unsaved draft is now.
    pub(crate) draft: Option<PathBuf>,
    pub(crate) reason: String,
    /// It is at its old path again, so the views go back too.
    pub(crate) is_back: bool,
}

impl DocumentState {
    /// Move the symbol or footprint at `from`, its tabs and its dirty mark to
    /// `to`. `title` is the tabs' title; `None` takes it from `to`. Returns
    /// the title the first tab had. Refuses, moving nothing, when another
    /// editor or tab holds `to`: replacing it would drop that editor's edits
    /// and leave two tabs on one file.
    pub(crate) fn retarget_primitive(
        &mut self,
        from: &Path,
        to: &Path,
        title: Option<String>,
    ) -> Result<Option<String>> {
        if from != to
            && (self.is_held_by_another(to, Some(from))
                || self.symbol_editors.contains_key(to)
                || self.footprint_editors.contains_key(to)
                || self.tab_holding(to).is_some())
        {
            bail!("{} is already open in another tab", to.display());
        }
        if !self.rekey_symbol_editor(from, to) && !self.rekey_footprint_editor(from, to) {
            bail!("no editor at {} — was the tab closed?", from.display());
        }
        let title = title.unwrap_or_else(|| {
            to.file_stem().map_or_else(
                || to.display().to_string(),
                |stem| stem.to_string_lossy().into_owned(),
            )
        });
        let mut previous_title = None;
        for tab in self.tabs.iter_mut().filter(|tab| tab.path == from) {
            previous_title.get_or_insert_with(|| tab.title.clone());
            tab.path = to.to_path_buf();
            tab.title = title.clone();
            tab.kind = match tab.kind {
                TabKind::SymbolEditor(_) => TabKind::SymbolEditor(to.to_path_buf()),
                TabKind::FootprintEditor(_) => TabKind::FootprintEditor(to.to_path_buf()),
                _ => tab.kind.clone(),
            };
        }
        self.rekey_document_dirty(from, to);
        Ok(previous_title)
    }

    /// The write of a Save As to `to` failed for `reason`: the symbol or
    /// footprint goes back to where it came from. A draft that `is_ours` no
    /// longer was closed meanwhile. When its old path was opened again while
    /// the write ran it stays at `to`: moving it back would replace that
    /// editor.
    pub(crate) fn roll_back_primitive_copy(
        &mut self,
        to: &Path,
        origin: SaveAsOrigin,
        is_ours: bool,
        reason: &str,
    ) -> CopyRolledBack {
        let SaveAsOrigin { from, title } = origin;
        if !is_ours {
            return CopyRolledBack {
                draft: None,
                reason: format!(
                    "save as {}: write failed, and the draft was closed meanwhile: {reason}",
                    to.display()
                ),
                is_back: false,
            };
        }
        match self.retarget_primitive(to, &from, title) {
            Ok(_) => CopyRolledBack {
                reason: format!(
                    "save as {}: write failed, document left at {}: {reason}",
                    to.display(),
                    from.display()
                ),
                draft: Some(from),
                is_back: true,
            },
            Err(error) => CopyRolledBack {
                draft: Some(to.to_path_buf()),
                reason: format!(
                    "save as {}: write failed: {reason}. The draft stays unsaved in its tab \
                     at {} because {error:#}",
                    to.display(),
                    to.display()
                ),
                is_back: false,
            },
        }
    }
}

#[cfg(test)]
#[path = "primitive_move_tests.rs"]
mod tests;
