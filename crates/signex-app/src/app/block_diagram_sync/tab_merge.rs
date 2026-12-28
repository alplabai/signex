//! The tab's Re-sync lands: the regenerated diagram replaces the open one as
//! one undo step, so the person's unsaved edits stay in its history and Save
//! writes the result. Nothing is written by the run. When the diagram was
//! edited, closed or reopened while the run read the hierarchy, nothing is
//! applied and Messages says to run it again.
//!
//! The run leaves unlinking out (mockup row 210): the added and the renamed
//! or moved blocks apply at once, and a block whose sheet left the project
//! opens the review side sheet instead (`block_diagram::review`).

use std::path::PathBuf;

use signex_i18n::{Translatable, ids};
use signex_types::block_diagram::{BlockDiagram, DiagramChange, LinkState, Regenerated};

use crate::app::Signex;
use crate::app::block_diagram::{ResyncReview, UnlinkRow};
use crate::extension::EditKind;

/// What a Re-sync merges into its open diagram.
#[derive(Debug, Clone)]
pub struct TabMerge {
    /// The open diagram's path.
    pub(crate) path: PathBuf,
    /// The diagram as the tab held it when the run started.
    pub(crate) base: BlockDiagram,
    /// The regenerated diagram and its changes; `None` when the run was
    /// refused.
    pub(crate) merged: Option<Regenerated>,
}

impl Signex {
    /// Apply `merge` to its open diagram, or say why not; opens the review
    /// when a block would become unlinked.
    pub(super) fn merge_into_tab(&mut self, merge: TabMerge) -> Result<(), Translatable> {
        let TabMerge { path, base, merged } = merge;
        let about = |id| Translatable::new(id).arg("path", path.display().to_string());
        let Some(merged) = merged else {
            return Ok(());
        };
        let depth = self.document_state.settings.undo_depth;
        let Some(editor) = self.document_state.block_diagrams.editors.get(&path) else {
            return Err(about(ids::PROJECT_BLOCK_DIAGRAM_RESYNC_CLOSED));
        };
        // The parts reach the tab through the sync check that follows every
        // Re-sync (`land_block_diagram_sync`), not through the merge (#3384).
        if editor.diagram != base {
            return Err(about(ids::PROJECT_BLOCK_DIAGRAM_RESYNC_CHANGED));
        }
        // A diagram held since the run started keeps what it has (#3174).
        let changed = merged.diagram != editor.diagram;
        if changed && let Some((_, line)) = self.lease_refusal_line(&path, EditKind::Edit) {
            return Err(crate::app::state::untranslated(line));
        }
        let editors = &mut self.document_state.block_diagrams.editors;
        let Some(editor) = editors.get_mut(&path) else {
            return Err(about(ids::PROJECT_BLOCK_DIAGRAM_RESYNC_CLOSED));
        };
        let review = review_of(&merged);
        let tab = crate::app::block_diagram::view_of(&mut self.document_view.block_diagrams, &path);
        let had_review = tab.review.is_some();
        // The listed changes are applied: no amber mark outlives the merge
        // while the check that follows reads the hierarchy again (#3227).
        tab.sync.changes.clear();
        tab.sync.focused = None;
        if changed {
            tab.camera.hold_for_merge(&editor.diagram);
            let before = std::mem::replace(&mut editor.diagram, merged.diagram);
            editor.record(before, depth);
            tab.prune(&editor.diagram);
        }
        // The review opens only for an unlink; one already open shows
        // "Nothing to change" when the run found none.
        if !review.unlink.is_empty() || had_review {
            tab.review = Some(review);
        }
        self.document_state.sync_block_diagram_dirty(&path);
        Ok(())
    }
}

/// The review of a run: what it applied, and a checked row for each block
/// it left for unlinking.
fn review_of(run: &Regenerated) -> ResyncReview {
    let mut review = ResyncReview::default();
    for change in &run.changes {
        match change {
            DiagramChange::BlockAdded { block, .. } => review.added.push(*block),
            DiagramChange::SheetMoved {
                block, from, to, ..
            } if !review.moved.contains(block) => {
                review.moved.push(*block);
                // A changed file name is a rename; only the folder, a move.
                let file = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                if file(from) != file(to) {
                    review.renamed.push(*block);
                }
            }
            _ => {}
        }
    }
    for change in &run.skipped {
        if let DiagramChange::SheetRemoved { block, path, .. } = change {
            let name = run
                .diagram
                .block(*block)
                .map_or_else(String::new, |b| b.name.clone());
            review.unlink.push(UnlinkRow {
                block: *block,
                name,
                path: path.clone(),
                checked: true,
            });
        }
    }
    review.unchanged = run
        .diagram
        .blocks
        .iter()
        .filter(|b| {
            b.sheet
                .as_ref()
                .is_some_and(|l| l.state == LinkState::Linked)
                && !review.added.contains(&b.id)
                && !review.moved.contains(&b.id)
                && !review.unlink.iter().any(|row| row.block == b.id)
        })
        .count();
    review
}
