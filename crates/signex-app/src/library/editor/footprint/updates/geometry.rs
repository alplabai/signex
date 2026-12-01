//! Footprint editor — geometry update logic.
//!
//! Split out of `apply_footprint_primitive_edit` per ADR-0001 D1/D2.
//! `apply` is a thin router; each `FootprintEditorMsg` variant delegates
//! to one named per-action fn below (object→action, ADR-0001 D2).

use super::draw_layer;
use crate::library::editor::footprint::pad_to_sketch;
use crate::library::editor::footprint::state::FootprintContent;
use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::AddNewSibling => add_new_sibling(editor),
        FootprintEditorMsg::AddPad { x_mm, y_mm } => add_pad(editor, x_mm, y_mm),
        FootprintEditorMsg::AddVia { x_mm, y_mm } => add_via(editor, x_mm, y_mm),
        FootprintEditorMsg::TrackClick { x_mm, y_mm } => track_click(editor, x_mm, y_mm),
        FootprintEditorMsg::TrackCancel => track_cancel(editor),
        FootprintEditorMsg::ArcClick { x_mm, y_mm } => arc_click(editor, x_mm, y_mm),
        FootprintEditorMsg::ArcCancel => arc_cancel(editor),
        FootprintEditorMsg::PolygonClick { x_mm, y_mm } => polygon_click(editor, x_mm, y_mm),
        FootprintEditorMsg::PolygonCommit => polygon_commit(editor),
        FootprintEditorMsg::PolygonCancel => polygon_cancel(editor),
        FootprintEditorMsg::AddText { x_mm, y_mm } => add_text(editor, x_mm, y_mm),
        FootprintEditorMsg::AddTextFrame {
            x_mm,
            y_mm,
            w_mm,
            h_mm,
        } => add_text_frame(editor, x_mm, y_mm, w_mm, h_mm),
        FootprintEditorMsg::AddHole { x_mm, y_mm } => add_hole(editor, x_mm, y_mm),
        FootprintEditorMsg::MintBody3d => mint_body3d(editor),
        FootprintEditorMsg::MintExtrudedBody3d => mint_extruded_body3d(editor),
        _ => unreachable!("non-geometry variant routed to geometry::apply"),
    }
}

// v0.18.7 — append a fresh empty footprint to the envelope
// and switch onto it. Names the new sibling `Footprint N`
// where N counts existing siblings + 1; the user can rename
// via the Properties panel.
fn add_new_sibling(editor: &mut crate::app::FootprintDocument) {
    editor.settle_pending_solve();
    let next_n = editor.draft.file.footprints.len() + 1;
    let new_fp = signex_library::Footprint::empty(format!("Footprint {next_n}"));
    editor.draft.file.footprints.push(new_fp);
    editor.draft.active_idx = editor.draft.file.footprints.len() - 1;
    editor.clear_edit_coalescing();
    editor.switch_to_active();
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

fn add_pad(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    // v0.15 — bidirectional Pads → Sketch mirror. The new
    // pad gets a backing sketch Point + PadAttr (when the
    // sketch already has any other backed entity, i.e. the
    // user has been in Sketch mode at least once).
    // v0.18.6 — split-borrow at the top of the arm so
    // `state.pads.get_mut(...)` and `primitive` coexist; both
    // halves originate from disjoint editor fields.
    editor.with_parts(|state, content, primitive| {
        let idx = state.add_pad_at(content, x_mm, y_mm);
        if let Some(pad) = content.pads.get_mut(idx)
            && footprint_sketch_is_active(primitive)
        {
            pad_to_sketch::mirror_add_pad_to_sketch(pad, primitive);
        }
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

fn add_via(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    // v0.27 — vias are a small Round plated-through pad. The
    // canonical via geometry is fixed (0.6 mm copper / 0.3 mm
    // drill / Multi-Layer F.Cu+B.Cu+masks) so the user gets a
    // proper via regardless of what `next_pad_defaults` looks
    // like. Bypasses `add_pad_at` (which inherits Pads-mode
    // defaults) and constructs the EditorPad directly.
    use crate::library::editor::footprint::state::EditorPad;
    use signex_library::{LayerId, PadKind, PadShape};
    const VIA_DIAMETER_MM: f64 = 0.6;
    const VIA_DRILL_MM: f64 = 0.3;
    editor.with_parts(|state, content, primitive| {
        let number = content.next_pad_number();
        let mut pad = EditorPad::new_default(number, (x_mm, y_mm));
        pad.size_mm = (VIA_DIAMETER_MM, VIA_DIAMETER_MM);
        pad.shape = PadShape::Round;
        pad.kind = PadKind::Tht;
        pad.drill_diameter_mm = Some(VIA_DRILL_MM);
        pad.layers = vec![
            LayerId::new("F.Cu"),
            LayerId::new("F.Mask"),
            LayerId::new("B.Cu"),
            LayerId::new("B.Mask"),
        ];
        content.pads.push(pad);
        let idx = content.pads.len() - 1;
        state.selected_pad = Some(idx);
        if let Some(p) = content.pads.get_mut(idx)
            && footprint_sketch_is_active(primitive)
        {
            pad_to_sketch::mirror_add_pad_to_sketch(p, primitive);
        }
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

// The Pads-mode drawing tools below (track, arc, polygon, string) draw on
// the editor's draw layer (`state.draw_layer`, #3205): the silkscreen and
// assembly lists, or `layer_graphics` for any other layer. Copper is
// refused (`draw_layer::place`).
//
// v0.18.15.1 — Place Track 2-click gesture. First click
// stashes the start in `state.track_first`; second click
// commits the line to the draw layer and chains by re-stashing the
// second click as the next gesture's start.
fn track_click(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    match editor.gui.state.track_first {
        None => {
            if draw_layer::refuses_copper(editor) {
                return;
            }
            editor.gui.state.track_first = Some((x_mm, y_mm));
        }
        Some((sx, sy)) => {
            let line = signex_library::primitive::footprint::FpGraphic {
                kind: signex_library::primitive::footprint::FpGraphicKind::Line {
                    from: [sx, sy],
                    to: [x_mm, y_mm],
                },
                stroke_width: 0.15,
                filled: false,
                sketch_entity: None,
            };
            if draw_layer::place(editor, line) {
                // Chain — the second click becomes the next
                // segment's start, matching Altium's stroke-a-
                // polyline workflow.
                editor.gui.state.track_first = Some((x_mm, y_mm));
                editor.mark_dirty();
            }
        }
    }
    editor.gui.canvas_cache.clear();
}

fn track_cancel(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.track_first = None;
    editor.gui.canvas_cache.clear();
}

// v0.18.15.3 — Place Arc 3-click gesture (centre / radius
// start / sweep end). Idle → Center → Start → commit. After
// commit the gesture resets to Idle (no chain — arcs
// typically aren't strung together).
fn arc_click(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    use crate::library::editor::footprint::state::PlaceArcPending;
    let next = match editor.gui.state.place_arc_pending {
        PlaceArcPending::Idle if draw_layer::refuses_copper(editor) => PlaceArcPending::Idle,
        PlaceArcPending::Idle => PlaceArcPending::Center {
            center: (x_mm, y_mm),
        },
        PlaceArcPending::Center { center } => PlaceArcPending::Start {
            center,
            start: (x_mm, y_mm),
        },
        PlaceArcPending::Start { center, start } => {
            let (cx, cy) = center;
            let (sx, sy) = start;
            let radius = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt();
            if radius > 1e-6 {
                let start_deg = (sy - cy).atan2(sx - cx).to_degrees();
                let end_deg = (y_mm - cy).atan2(x_mm - cx).to_degrees();
                let arc = signex_library::primitive::footprint::FpGraphic {
                    kind: signex_library::primitive::footprint::FpGraphicKind::Arc {
                        center: [cx, cy],
                        radius,
                        start_deg,
                        end_deg,
                    },
                    stroke_width: 0.15,
                    filled: false,
                    sketch_entity: None,
                };
                if draw_layer::place(editor, arc) {
                    editor.mark_dirty();
                }
            }
            PlaceArcPending::Idle
        }
    };
    editor.gui.state.place_arc_pending = next;
    editor.gui.canvas_cache.clear();
}

fn arc_cancel(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.place_arc_pending =
        crate::library::editor::footprint::state::PlaceArcPending::Idle;
    editor.gui.canvas_cache.clear();
}

// v0.18.15.4 — Place Polygon multi-click gesture. Each
// click appends a vertex; commit happens on tool switch /
// Esc via `FootprintPolygonCommit`.
fn polygon_click(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    if editor.gui.state.place_polygon_vertices.is_empty() && draw_layer::refuses_copper(editor) {
        return;
    }
    editor.gui.state.place_polygon_vertices.push((x_mm, y_mm));
    editor.gui.canvas_cache.clear();
}

fn polygon_commit(editor: &mut crate::app::FootprintDocument) {
    let verts = std::mem::take(&mut editor.gui.state.place_polygon_vertices);
    // v0.18.17 — emit one `Polygon` FpGraphic (instead of
    // N Lines). `filled` follows the active tool —
    // `PlacePolygon` = stroked outline, `PlaceRegion` =
    // solid fill.
    let filled = matches!(
        editor.gui.state.pads_tool,
        crate::library::editor::footprint::state::PadsTool::PlaceRegion
    );
    if verts.len() >= 3 {
        let vertices: Vec<[f64; 2]> = verts.iter().map(|(x, y)| [*x, *y]).collect();
        let polygon = signex_library::primitive::footprint::FpGraphic {
            kind: signex_library::primitive::footprint::FpGraphicKind::Polygon { vertices },
            stroke_width: if filled { 0.0 } else { 0.15 },
            filled,
            sketch_entity: None,
        };
        if draw_layer::place(editor, polygon) {
            editor.mark_dirty();
        }
    }
    editor.gui.canvas_cache.clear();
}

fn polygon_cancel(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.place_polygon_vertices.clear();
    editor.gui.canvas_cache.clear();
}

// v0.18.15 — Place String tool. Appends a text
// label `FpGraphic { kind: Text { position, content: "TEXT",
// size: 1.0 }, stroke_width: 0.0 }` to the draw layer. The user
// edits the content via the Properties panel later (Properties
// wiring is queued).
fn add_text(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    let text = signex_library::primitive::footprint::FpGraphic {
        kind: signex_library::primitive::footprint::FpGraphicKind::Text {
            position: [x_mm, y_mm],
            content: "TEXT".to_string(),
            size: 1.0,
            frame: None,
        },
        stroke_width: 0.0,
        filled: false,
        sketch_entity: None,
    };
    if draw_layer::place(editor, text) {
        editor.gui.canvas_cache.clear();
        editor.mark_dirty();
    }
}

// v0.14 — Place Text Frame press-drag-release commit (item
// ③). Fires once, on release, with the anchor (min corner)
// and drag size already resolved by the canvas. Pushes its
// own history snapshot — see `mutates_footprint_state`,
// classified alongside the 3D Body mint variants — because
// the intermediate press/drag ticks never reach the
// dispatcher (unlike Track's 2-click gesture), so there's
// no risk of double-stacking.
fn add_text_frame(
    editor: &mut crate::app::FootprintDocument,
    x_mm: f64,
    y_mm: f64,
    w_mm: f64,
    h_mm: f64,
) {
    // Refused before the snapshot, so a copper draw layer records no step.
    if draw_layer::refuses_copper(editor) {
        return;
    }
    editor.push_history();
    let layer = editor.gui.state.draw_layer;
    editor.with_parts(|_state, _, primitive| {
        crate::library::editor::footprint::text_frame::add_text_frame(
            primitive, layer, x_mm, y_mm, w_mm, h_mm,
        );
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

// v0.18.12 — Place Hole tool. Drops a non-plated through
// hole at the cursor (no copper, drill from `next_pad_defaults`).
fn add_hole(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    editor.with_parts(|state, content, primitive| {
        let idx = state.add_hole_at(content, x_mm, y_mm);
        if let Some(pad) = content.pads.get_mut(idx)
            && footprint_sketch_is_active(primitive)
        {
            pad_to_sketch::mirror_add_pad_to_sketch(pad, primitive);
        }
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

fn mint_body3d(editor: &mut crate::app::FootprintDocument) {
    editor.push_history();
    editor.with_parts(|_state, _, primitive| {
        crate::library::editor::footprint::body3d_mint::mint_box_from_courtyard(primitive);
        signex_bake::bake_generated(primitive);
    });
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

fn mint_extruded_body3d(editor: &mut crate::app::FootprintDocument) {
    editor.push_history();
    editor.with_parts(|_state, _, primitive| {
        crate::library::editor::footprint::body3d_mint::mint_extruded_from_fab(primitive);
        signex_bake::bake_generated(primitive);
    });
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

/// v0.15 — gate the Pads → Sketch mirror on whether the footprint already
/// has a sketch (i.e. the user has visited Sketch mode at least once OR
/// auto-mint has already fired). Mirroring into a non-existent sketch would
/// create one silently, which is undesirable for users who only ever work
/// in Pads mode.
fn footprint_sketch_is_active(fp: &signex_library::primitive::footprint::Footprint) -> bool {
    match fp.sketch.as_ref() {
        Some(s) => !s.entities.is_empty(),
        None => false,
    }
}

#[cfg(test)]
mod body_mint_tests {
    use std::path::PathBuf;

    use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind};
    use signex_library::{Footprint, FootprintFile, Polygon};

    use crate::app::FootprintDocument;
    use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;
    use crate::library::messages::FootprintEditorMsg;

    /// A 4 x 2 fab body inside a 6 x 4 courtyard, assembly outline on.
    fn editor(with_body_on_courtyard: bool) -> FootprintDocument {
        let mut fp = Footprint::empty("t");
        fp.fab_f.push(FpGraphic::drawn(
            FpGraphicKind::Rectangle {
                from: [-2.0, -1.0],
                to: [2.0, 1.0],
            },
            0.1,
            false,
        ));
        fp.courtyard = Polygon::new(vec![[-3.0, -2.0], [3.0, -2.0], [3.0, 2.0], [-3.0, 2.0]]);
        if with_body_on_courtyard {
            fp.body_3d.outline = Some(fp.courtyard.clone());
        }
        fp.generated.assembly_outline = true;
        signex_bake::bake_generated(&mut fp);
        FootprintDocument::new(PathBuf::from("t.snxfpt"), FootprintFile::from_footprint(fp))
    }

    fn assembly_max_x(editor: &FootprintDocument) -> f64 {
        editor
            .primitive()
            .generated
            .assembly
            .iter()
            .filter_map(|g| match g.kind {
                FpGraphicKind::Line { from, to } => Some(from[0].max(to[0])),
                _ => None,
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    #[test]
    fn a_box_body_rebuilds_the_generated_outline_in_its_undo_step() {
        let mut editor = editor(false);
        assert_eq!(assembly_max_x(&editor), 2.0);

        apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::MintBody3d);

        assert_eq!(assembly_max_x(&editor), 3.0, "follows the courtyard body");
        assert!(editor.undo());
        assert_eq!(assembly_max_x(&editor), 2.0, "one undo step");
    }

    #[test]
    fn an_extruded_body_rebuilds_the_generated_outline() {
        let mut editor = editor(true);
        assert_eq!(assembly_max_x(&editor), 3.0);

        apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::MintExtrudedBody3d);

        assert_eq!(assembly_max_x(&editor), 2.0, "back on the fab outline");
    }
}
