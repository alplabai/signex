//! Whether a Save As may start (ADR-0006), as core operations of
//! [`DocumentState`]: which target is refused, and which Save As a notice
//! card opens. The tab and the sheet in view come in as arguments. What moves
//! once the copy is written is `save_as_landing.rs`; the app side is
//! `handlers/document_files/save.rs`.

use std::path::Path;

use anyhow::{Result, bail};
use signex_types::format::FormatError;

use super::document_kinds::{claimed_save_as, has_sheet_extension, refuse_other_kinds_name};
use super::sheet_refs::file_label;
use super::{DocumentState, DraftFile, names_own_file};
use crate::app::document::DocumentKey;
use crate::app::file_extension::has_extension;

/// The tab in front, and the sheet a person looks at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TabInView<'a> {
    pub(crate) tab: usize,
    pub(crate) sheet: Option<&'a Path>,
}

/// A Save As of a sheet or a board, its target named in full.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CopyAsked<'a> {
    pub(crate) from: &'a Path,
    pub(crate) to: &'a Path,
    /// The document at `from`.
    pub(crate) key: &'a DocumentKey,
    /// What a refusal calls the document.
    pub(crate) noun: &'static str,
    pub(crate) extension: &'static str,
    /// Does the sheet in view name the document while its tab is in front?
    pub(crate) is_sheet_in_view: bool,
}

/// Whose Save As a notice card opens.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CardSaveAs {
    /// The one of the kind that claims the path. A card offers what File >
    /// Save As may not: a board has none there.
    OfPath,
    OfTab,
}

/// The file a Save As goes to, by the name the person picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyName {
    /// As picked: the dialog asked about a file that is there.
    AsPicked,
    /// With the kind's extension, which the name lacked.
    Completed,
    /// The name with its extension is a file nobody was asked about: nothing
    /// is written.
    Taken,
}

/// What the Save As of a symbol or a footprint does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PrimitiveSaveAs {
    pub(crate) name: CopyName,
    /// Onto its own file, in any spelling: the person's Ctrl+S of it, and
    /// nothing moves.
    pub(crate) is_own_file: bool,
}

/// How a Save As goes to `to`, which is what the person `picked` with its
/// kind's extension. `on_disk` is asked only about a completed name.
pub(crate) fn copy_name(picked: &Path, to: &Path, on_disk: impl FnOnce() -> DraftFile) -> CopyName {
    if picked == to {
        return CopyName::AsPicked;
    }
    match on_disk() {
        DraftFile::OnDisk => CopyName::Taken,
        DraftFile::Missing => CopyName::Completed,
    }
}

/// Refuse a Save As of a document of extension `ext` onto a project file
/// (`.snxprj`, whether or not that project is loaded) or onto anything
/// without `ext`. A project file is recognised by its extension alone, so
/// no path comparison (and no second case-fold rule) is involved.
/// Nothing has been written when this errs, and the document stays dirty.
fn refuse_save_as_target(target: &Path, ext: &str) -> Result<()> {
    if has_extension(target, "snxprj") {
        bail!(
            "that file is a project file; nothing was written: {}",
            file_label(target)
        );
    }
    // A sheet's refusal names the kind that has the extension.
    if has_sheet_extension(&Path::new("sheet").with_extension(ext)) {
        refuse_other_kinds_name(target)
            .map_err(|why| anyhow::anyhow!("{why}; nothing was written"))?;
    }
    if !has_extension(target, ext) {
        // A dotted name ("v1.2") has an extension the app does not know.
        bail!(
            "a Save As target must be a .{ext} file (add .{ext} to the name); nothing \
             was written: {}",
            file_label(target)
        );
    }
    Ok(())
}

impl DocumentState {
    /// Whether the Save As of a sheet or a board may start, asked in this
    /// order: a restore of the target, its name, the tab in front, a document
    /// open there, a write to it, and the bodies a copy has to embed.
    pub(crate) fn check_save_as(
        &self,
        asked: &CopyAsked<'_>,
        in_view: TabInView<'_>,
    ) -> Result<()> {
        let CopyAsked { from, to, .. } = *asked;
        // The target may be a document whose restore is still running (even
        // one cancelled): the restore would overwrite what this writes.
        self.refuse_save_while_restoring(to)?;
        refuse_save_as_target(to, asked.extension)?;
        let shown = self.tabs.get(in_view.tab).and_then(DocumentKey::of);
        if shown.as_ref() != Some(asked.key) {
            bail!(
                "save as {}: the active tab is no longer the {} {} (it was \
                 switched or closed while the dialog was open) — nothing was written",
                to.display(),
                asked.noun,
                from.display()
            );
        }
        let is_onto_itself = names_own_file(from, to);
        // The document's own tab holds its path, which the sheet in view may
        // not name.
        let is_own_tab = !asked.is_sheet_in_view && is_onto_itself;
        if !is_own_tab && self.is_copy_target_open(to, in_view.sheet) {
            // Reason first and the bare file name: the Messages panel keeps
            // ~157 bytes, which a full path alone can use up.
            bail!(
                "that file is open, still opening, or holds unsaved edits; nothing was \
                 written: {}",
                file_label(to)
            );
        }
        if self.document_saves.is_saving(to) {
            bail!(
                "a write to that file (or a case variant of its name) is still running; try \
                 again once it finishes: {}",
                file_label(to)
            );
        }
        // A copy embeds its bodies (DECISIONS 2026-11-27, #2212); a sheet
        // still waiting for its project's has none to embed (#3301). A save
        // onto its own file is no copy. The bare file name keeps the reason
        // inside the Messages line.
        let waits_for_bodies =
            (self.engines.get(from)).is_some_and(|engine| engine.document().unknown.bodies_pending);
        if !is_onto_itself && waits_for_bodies {
            return Err(anyhow::Error::new(FormatError::BodiesNotLoaded).context(file_label(from)));
        }
        Ok(())
    }

    /// What the Save As of the symbol or footprint at `from` to `to` does;
    /// `to` is what the person `picked` with its extension, and `on_disk` as
    /// for [`copy_name`]. An error refuses it.
    pub(crate) fn plan_primitive_save_as(
        &self,
        from: &Path,
        picked: &Path,
        to: &Path,
        extension: &str,
        on_disk: impl FnOnce() -> DraftFile,
    ) -> Result<PrimitiveSaveAs> {
        self.refuse_while_path_op(from, "saved")?;
        self.refuse_while_path_op(picked, "saved")?;
        // Re-keying onto a file whose restore is still running (even a
        // cancelled one) would let the restore overwrite this save; say so
        // before the generic "already open" refusal can.
        self.refuse_save_while_restoring(to)?;
        refuse_save_as_target(to, extension)?;
        Ok(PrimitiveSaveAs {
            name: copy_name(picked, to, on_disk),
            is_own_file: names_own_file(from, to),
        })
    }

    /// Whether the file `path` names is held under another path than `own`.
    /// Another spelling of it counts (`lib.snxsch` vs the open `Lib.snxsch`
    /// on a case-insensitive volume): moving onto it would leave two
    /// documents on one file.
    pub(super) fn is_held_by_another(&self, path: &Path, own: Option<&Path>) -> bool {
        (self.held_spelling(path)).is_some_and(|held| Some(held.as_path()) != own)
    }

    /// Whether a document other than the sheet in view is open at `path`, is
    /// being opened there, or holds unsaved edits of it: moving onto it would
    /// replace that document, or let the late open replace the moved one
    /// (#1089).
    pub(crate) fn is_copy_target_open(&self, path: &Path, sheet_in_view: Option<&Path>) -> bool {
        self.is_held_by_another(path, sheet_in_view)
            || (sheet_in_view != Some(path)
                && (self.engines.contains_key(path)
                    || self.tab_holding(path).is_some()
                    || self.pending_opens.contains(path)))
    }

    /// The Save As a notice card about the document at `path` opens. `None`
    /// when no tab holds it: Save As writes the tab in front.
    pub(crate) fn plan_card_save_as(&self, path: &Path) -> Option<CardSaveAs> {
        self.tab_holding(path)?;
        Some(if claimed_save_as(path).is_some() {
            CardSaveAs::OfPath
        } else {
            CardSaveAs::OfTab
        })
    }
}

#[cfg(test)]
#[path = "save_as_tests.rs"]
mod tests;
