//! The pending ghost of an edit preview (`preview_edits`): the items the edits
//! would add or change, drawn over the sheet in a pending style (the items
//! themselves, a soft tint and a dashed outline) and never hit-tested or
//! snapped to. See `docs/AGENT_EDITS.md`, "Previews".

use std::collections::HashSet;
use std::sync::Arc;

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::*;
use crate::canvas_marks::{MarkInput, MarkKind, MarkLayer};
use crate::extension::points::{MarkAnchor, MarkTone};

/// The items a preview adds or changes, as the copy of the sheet holds them,
/// and what it says about the sheet's own items.
#[derive(Debug, Clone)]
pub(crate) struct GhostDiff {
    /// The added and changed items alone, sharing the sheet's library symbols.
    pub sheet: SchematicSheet,
    pub added: Vec<Uuid>,
    pub changed: Vec<Uuid>,
    pub removed: Vec<Uuid>,
}

/// The ghost a canvas draws: the diff's sheet and the ids of its items.
#[derive(Debug, Clone)]
pub(crate) struct PendingGhost {
    pub sheet: Arc<SchematicSheet>,
    pub ids: Arc<[Uuid]>,
}

impl PartialEq for PendingGhost {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.sheet, &other.sheet) && Arc::ptr_eq(&self.ids, &other.ids)
    }
}

/// Every id of an item `sheet` holds.
pub(crate) fn item_ids(sheet: &SchematicSheet) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = Vec::new();
    ids.extend(sheet.symbols.iter().map(|i| i.uuid));
    ids.extend(sheet.wires.iter().map(|i| i.uuid));
    ids.extend(sheet.junctions.iter().map(|i| i.uuid));
    ids.extend(sheet.labels.iter().map(|i| i.uuid));
    ids.extend(sheet.child_sheets.iter().map(|i| i.uuid));
    ids.extend(sheet.no_connects.iter().map(|i| i.uuid));
    ids.extend(sheet.text_notes.iter().map(|i| i.uuid));
    ids.extend(sheet.buses.iter().map(|i| i.uuid));
    ids.extend(sheet.bus_entries.iter().map(|i| i.uuid));
    ids.extend(
        sheet
            .drawings
            .iter()
            .map(signex_types::schematic::SchDrawing::uuid),
    );
    ids.extend(
        sheet
            .directives
            .iter()
            .map(signex_types::schematic::SchDirective::uuid),
    );
    ids.extend(sheet.no_erc_directives.iter().map(|i| i.uuid));
    ids.extend(sheet.harness.connectors.iter().map(|i| i.uuid));
    ids.extend(sheet.harness.wires.iter().map(|i| i.uuid));
    ids
}

/// What `fork` (the sheet with the edits run on it) adds, changes and removes
/// against `base`. The same split a move-drag makes for its ghost, with
/// nothing selected.
pub(crate) fn ghost_diff(base: &SchematicSheet, fork: &SchematicSheet) -> GhostDiff {
    let frame = super::drag_layers::split_ghost(base, fork, &HashSet::new());
    let shown: HashSet<Uuid> = item_ids(&frame.moving).into_iter().collect();
    let (mut added, mut changed) = (Vec::new(), Vec::new());
    for id in item_ids(&frame.moving) {
        if frame.skip.contains(&id) {
            changed.push(id);
        } else {
            added.push(id);
        }
    }
    let removed = (frame.skip.iter())
        .filter(|id| !shown.contains(id))
        .copied()
        .collect();
    GhostDiff {
        sheet: (*frame.moving).clone(),
        added,
        changed,
        removed,
    }
}

impl PendingGhost {
    /// The ghost `diff` makes: its items and the ids it outlines.
    pub(crate) fn of(diff: GhostDiff) -> Self {
        let ids: Vec<Uuid> = item_ids(&diff.sheet);
        Self {
            sheet: Arc::new(diff.sheet),
            ids: ids.into(),
        }
    }

    /// The pending style: each item soft-tinted and outlined dashed.
    fn marks(&self) -> Vec<MarkInput> {
        (self.ids.iter())
            .flat_map(|id| {
                [MarkKind::Tint, MarkKind::DashedOutline].map(|kind| MarkInput {
                    anchor: MarkAnchor::Object(*id),
                    kind,
                    tone: MarkTone::Info,
                })
            })
            .collect()
    }
}

impl SchematicCanvas<'_> {
    /// The ghost's layer: the previewed items drawn as the sheet draws them,
    /// then the pending marks over them. `None` for no ghost.
    pub(in crate::canvas) fn draw_pending_ghost(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        layer: &MarkLayer,
    ) -> Option<canvas::Geometry> {
        let ghost = layer.pending.as_ref()?;
        let transform = self.screen_transform();
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        self.with_overbar_layouts(|overbars| {
            crate::schematic_runtime::render_schematic_with(
                &mut frame,
                &ghost.sheet,
                &transform,
                &self.prefs.canvas_colors,
                crate::schematic_runtime::frame_local_bounds(bounds),
                None,
                self.scene_overrides(),
                overbars,
            );
        });
        let pending = MarkLayer {
            inputs: ghost.marks(),
            ink: layer.ink,
            pending: None,
        };
        let placed = self.place_marks(&pending, Some(ghost.sheet.as_ref()));
        crate::canvas_marks::draw(&mut frame, &placed);
        Some(frame.into_geometry())
    }
}

#[cfg(test)]
#[path = "preview_layer_tests.rs"]
mod tests;
