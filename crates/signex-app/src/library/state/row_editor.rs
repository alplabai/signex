//! One open Component row as a borrowed pair of its halves (ADR-0006 H7,
//! epic #2326 slice 4a): the draft (`RowDraft`, core-bound) and its view
//! (`RowEditorView`, GUI). The update and view functions of the Component
//! Preview take the pair, so they no longer need the two halves stored
//! together in one `ComponentPreviewState`.

use std::collections::HashMap;
use std::path::Path;

use super::{ComponentPreviewState, EditorAddress, RowDraft, RowEditorView};

/// Both halves of an open row, for reading.
#[derive(Debug, Clone, Copy)]
pub struct RowEditor<'a> {
    pub draft: &'a RowDraft,
    pub gui: &'a RowEditorView,
}

/// Both halves of an open row, for editing.
#[derive(Debug)]
pub struct RowEditorMut<'a> {
    pub draft: &'a mut RowDraft,
    pub gui: &'a mut RowEditorView,
}

impl ComponentPreviewState {
    /// This row's halves, for reading.
    pub fn editor(&self) -> RowEditor<'_> {
        RowEditor {
            draft: &self.draft,
            gui: &self.gui,
        }
    }

    /// This row's halves, for editing.
    pub fn editor_mut(&mut self) -> RowEditorMut<'_> {
        RowEditorMut {
            draft: &mut self.draft,
            gui: &mut self.gui,
        }
    }
}

impl<'a> RowEditor<'a> {
    /// The prefix the unit menu beside a measurement's number shows: the one
    /// picked, else the one the stored value displays with, else none.
    pub fn measurement_prefix(&self, name: &str) -> signex_types::quantity::SiPrefix {
        self.gui
            .params_prefix
            .get(name)
            .copied()
            .or_else(|| {
                self.draft
                    .row
                    .parameters
                    .get(name)
                    .and_then(|v| v.measurement_parts())
                    .map(|p| p.prefix)
            })
            .unwrap_or(signex_types::quantity::SiPrefix::One)
    }

    /// The first parameter (by name) whose pending edit does not parse, with
    /// why. Save stays disabled while there is one.
    pub fn first_unparsed_field(self) -> Option<(&'a str, &'a str)> {
        self.gui
            .params_error
            .iter()
            .min_by(|a, b| a.0.cmp(b.0))
            .map(|(name, why)| (name.as_str(), why.as_str()))
    }

    /// Unsaved work: the dirty flag, or a half-typed numeric value still in
    /// an edit buffer (those do not set `dirty` until they parse).
    pub fn has_unsaved_edits(&self) -> bool {
        has_unsaved_work(self.draft, Some(self.gui))
    }
}

/// The one answer to "does this row hold unsaved work": the draft's dirty
/// flag, or text typed into its view that has not parsed yet (#2132). A row
/// with no view is judged on its draft alone, never read as clean.
fn has_unsaved_work(draft: &RowDraft, view: Option<&RowEditorView>) -> bool {
    draft.dirty || view.is_some_and(|view| !view.params_edit_buf.is_empty())
}

impl RowEditorMut<'_> {
    /// Both halves, for reading.
    pub fn as_editor(&self) -> RowEditor<'_> {
        RowEditor {
            draft: self.draft,
            gui: self.gui,
        }
    }
}

// ── The two maps (#2326 slice 4a R2b, R2c) ─────────────────────────────
//
// `DocumentState::row_drafts` (the core map) decides which rows are open;
// `LibraryState::editors` holds one view per draft under the same key.
// Opening, closing, re-keying and relocating a row move both in the same
// statement. `reconcile_views` runs after every update and repairs a view a
// missed move left behind, at the cost of that view's state, never the draft.

/// The drafts of the open rows, by address: the core map.
pub type RowDrafts = HashMap<EditorAddress, RowDraft>;
/// The views of the open rows, by address.
pub(crate) type RowViews = HashMap<EditorAddress, RowEditorView>;

/// The open row at `address`, if its draft and view are both there.
pub(crate) fn row_editor<'a>(
    drafts: &'a RowDrafts,
    views: &'a RowViews,
    address: &EditorAddress,
) -> Option<RowEditor<'a>> {
    Some(RowEditor {
        draft: drafts.get(address)?,
        gui: views.get(address)?,
    })
}

/// The open row at `address`, for editing. A draft without a view (only
/// after a missed move) gets a fresh one here rather than reading as closed.
/// Takes the two maps, for a caller that also borrows another field.
pub(crate) fn row_editor_mut<'a>(
    drafts: &'a mut RowDrafts,
    views: &'a mut RowViews,
    address: &EditorAddress,
) -> Option<RowEditorMut<'a>> {
    let draft = drafts.get_mut(address)?;
    let gui = views
        .entry(address.clone())
        .or_insert_with(RowEditorView::new);
    Some(RowEditorMut { draft, gui })
}

/// Unsaved work in the row open at `address`, for every gate that prompts,
/// parks or refuses: the draft's dirty flag, or text typed into its view
/// (#2132). Fail-closed: it starts from the draft, so a missing view never
/// reads as "no unsaved work".
pub(crate) fn row_has_unsaved_edits(
    drafts: &RowDrafts,
    views: &RowViews,
    address: &EditorAddress,
) -> bool {
    drafts
        .get(address)
        .is_some_and(|draft| has_unsaved_work(draft, views.get(address)))
}

/// Make the views follow the drafts: drop a view whose draft is gone and
/// give a draft without one a fresh view.
pub(crate) fn reconcile_views(drafts: &RowDrafts, views: &mut RowViews) {
    views.retain(|address, _| drafts.contains_key(address));
    for address in drafts.keys() {
        if !views.contains_key(address) {
            views.insert(address.clone(), RowEditorView::new());
        }
    }
}

/// Open `editor` at `address`, draft and view; a row already open there is
/// replaced.
pub(crate) fn open_row_editor(
    drafts: &mut RowDrafts,
    views: &mut RowViews,
    address: EditorAddress,
    editor: ComponentPreviewState,
) {
    views.insert(address.clone(), editor.gui);
    drafts.insert(address, editor.draft);
}

/// Close the row at `address`, draft and view.
pub(crate) fn close_row_editor(
    drafts: &mut RowDrafts,
    views: &mut RowViews,
    address: &EditorAddress,
) {
    views.remove(address);
    drafts.remove(address);
}

/// Unsaved work in every open row `include` accepts, sorted by address: the
/// rows a prompt or a refusal has to account for. Asks
/// [`row_has_unsaved_edits`] for each.
pub(crate) fn dirty_rows(
    drafts: &RowDrafts,
    views: &RowViews,
    include: impl Fn(&EditorAddress) -> bool,
) -> Vec<EditorAddress> {
    let mut keys: Vec<EditorAddress> = drafts
        .keys()
        .filter(|key| row_has_unsaved_edits(drafts, views, key) && include(key))
        .cloned()
        .collect();
    keys.sort_by(|a, b| {
        a.library_path
            .cmp(&b.library_path)
            .then_with(|| a.table.cmp(&b.table))
            .then_with(|| a.row_id.cmp(&b.row_id))
    });
    keys
}

/// Drop the rows of the library at `root`, draft and view.
pub(crate) fn close_rows_of_library(drafts: &mut RowDrafts, views: &mut RowViews, root: &Path) {
    drafts.retain(|key, _| key.library_path != root);
    views.retain(|key, _| key.library_path != root);
}

#[cfg(test)]
mod tests {
    use signex_library::RowId;

    use super::*;

    fn address(row: &str) -> EditorAddress {
        EditorAddress::new("lib.snxlib".into(), row.into(), RowId::new())
    }

    #[test]
    fn reconcile_drops_a_view_without_a_draft_and_gives_a_draft_a_view() {
        let (kept, orphan, bare) = (address("kept"), address("orphan"), address("bare"));
        let mut drafts = RowDrafts::new();
        let mut views = RowViews::new();
        let mut kept_view = RowEditorView::new();
        kept_view.params_edit_buf.insert("v".into(), "1.".into());
        for at in [&kept, &bare] {
            let row = crate::library::component_preview::test_row();
            drafts.insert(at.clone(), RowDraft::from_row(row));
        }
        views.insert(kept.clone(), kept_view);
        views.insert(orphan.clone(), RowEditorView::new());

        reconcile_views(&drafts, &mut views);

        assert!(!views.contains_key(&orphan), "a view without a draft goes");
        assert!(views.contains_key(&bare), "a draft without a view gets one");
        assert_eq!(
            views[&kept].params_edit_buf.get("v").map(String::as_str),
            Some("1."),
            "a view with its draft keeps its state"
        );
        assert_eq!(views.len(), 2);
    }
}
