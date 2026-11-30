//! #3133: the graphics on other board layers in the footprint editor: a
//! click or a box selects them, Delete removes them with the rest of the
//! selection as one undo step, and the Layers panel rows hide them per
//! layer.

use std::path::PathBuf;

use signex_library::FootprintFile;
use signex_library::primitive::footprint::{
    Footprint, FpGraphic, FpGraphicKind, FpLayerGraphic, LayerId, Pad,
};

use super::apply_footprint_primitive_edit;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::layers::{FpSide, other_layer_rows};
use crate::library::messages::FootprintEditorMsg as M;

fn on(layer: &str, x: f64) -> FpLayerGraphic {
    FpLayerGraphic {
        layer: LayerId::new(layer),
        graphic: FpGraphic::drawn(
            FpGraphicKind::Line {
                from: [x, 0.0],
                to: [x, 1.0],
            },
            0.1,
            false,
        ),
    }
}

/// Two pads; graphics on Mechanical1 (twice), BottomAssembly and
/// TopAssembly.
fn editor() -> FootprintDocument {
    let mut fp = Footprint::empty("OTHER");
    fp.pads = ["1", "2"]
        .map(|n| Pad {
            number: n.into(),
            size: [1.0, 1.0],
            layers: vec![LayerId::new("F.Cu")],
            ..Pad::default()
        })
        .to_vec();
    fp.layer_graphics = vec![
        on("Mechanical1", 0.0),
        on("BottomAssembly", 1.0),
        on("Mechanical1", 2.0),
        on("TopAssembly", 3.0),
    ];
    let mut editor = FootprintDocument::new(
        PathBuf::from("other.snxfpt"),
        FootprintFile::from_footprint(fp),
    );
    editor.set_dirty(false);
    editor
}

fn xs(editor: &FootprintDocument) -> Vec<f64> {
    (editor.primitive().layer_graphics.iter())
        .map(|g| match g.graphic.kind {
            FpGraphicKind::Line { from, .. } => from[0],
            _ => f64::NAN,
        })
        .collect()
}

#[test]
fn a_click_selects_a_graphic_alone_and_a_pad_click_ends_it() {
    let mut editor = editor();
    apply_footprint_primitive_edit(&mut editor, M::SelectPad(Some(0)));
    apply_footprint_primitive_edit(&mut editor, M::SelectLayerGraphics(vec![2]));
    assert_eq!(editor.gui.state.selected_layer_graphics, [2]);
    assert_eq!(
        editor.gui.state.selected_pad, None,
        "the pad is no longer selected"
    );
    apply_footprint_primitive_edit(&mut editor, M::SelectPad(Some(1)));
    assert!(editor.gui.state.selected_layer_graphics.is_empty());
    assert_eq!(
        editor.draft.history.undo_len(),
        0,
        "selection is not an edit"
    );
}

#[test]
fn a_box_selects_pads_and_graphics_and_delete_is_one_undo_step() {
    let mut editor = editor();
    apply_footprint_primitive_edit(
        &mut editor,
        M::SelectBoxed {
            pads: vec![1],
            layer_graphics: vec![3, 0, 9],
        },
    );
    assert_eq!(editor.gui.state.selected_pad, Some(1));
    assert_eq!(
        editor.gui.state.selected_layer_graphics,
        [0, 3],
        "9 is out of range"
    );

    apply_footprint_primitive_edit(&mut editor, M::DeleteSelected);
    assert_eq!(editor.primitive().pads.len(), 1);
    assert_eq!(xs(&editor), [1.0, 2.0]);
    assert!(editor.gui.state.selected_layer_graphics.is_empty());
    assert!(editor.is_dirty());
    assert_eq!(
        editor.draft.history.undo_len(),
        1,
        "one step for the whole Delete"
    );

    assert!(editor.undo());
    assert_eq!(editor.primitive().pads.len(), 2);
    assert_eq!(xs(&editor), [0.0, 1.0, 2.0, 3.0]);
}

#[test]
fn a_layer_row_hides_its_graphics_and_the_presets_follow_the_sides() {
    let mut editor = editor();
    apply_footprint_primitive_edit(&mut editor, M::SelectLayerGraphics(vec![0, 3]));
    apply_footprint_primitive_edit(&mut editor, M::ToggleLayer("Mechanical1".into()));
    assert_eq!(editor.gui.state.hidden_layer_ids, ["Mechanical1"]);
    assert_eq!(
        editor.gui.state.selected_layer_graphics,
        [3],
        "a hidden graphic does not stay selected"
    );
    // A layer no graphic uses has no row, so its id changes nothing.
    apply_footprint_primitive_edit(&mut editor, M::ToggleLayer("Mechanical9".into()));
    assert_eq!(editor.gui.state.hidden_layer_ids, ["Mechanical1"]);

    apply_footprint_primitive_edit(&mut editor, M::LayersShowAllClicked);
    assert!(editor.gui.state.hidden_layer_ids.is_empty());
    apply_footprint_primitive_edit(&mut editor, M::LayersTopSideOnlyClicked);
    assert_eq!(editor.gui.state.hidden_layer_ids, ["BottomAssembly"]);
    assert_eq!(
        editor.draft.history.undo_len(),
        0,
        "visibility is not an edit"
    );
}

/// One row per layer used, in board layer order, grouped by side.
#[test]
fn the_panel_lists_each_used_layer_once_on_its_side() {
    let editor = editor();
    let rows = other_layer_rows(editor.primitive(), &["TopAssembly".to_string()]);
    let seen: Vec<(&str, FpSide, bool)> = rows
        .iter()
        .map(|r| (r.id.as_str(), r.side, r.visible))
        .collect();
    assert_eq!(
        seen,
        [
            ("TopAssembly", FpSide::Top, false),
            ("BottomAssembly", FpSide::Bottom, true),
            ("Mechanical1", FpSide::Board, true),
        ]
    );
    assert!(other_layer_rows(&Footprint::empty("none"), &[]).is_empty());
}
