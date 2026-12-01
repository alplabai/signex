//! Mockup row 219 (Caner 2026-11-28): opening a footprint never rebakes it.
//! A stored pad that came from a rectangle profile as a custom pad, or from
//! a profile that is open now, stays exactly as stored, clean, until the
//! user rebakes and saves; the rebake names a pad it drops.

use std::path::PathBuf;

use signex_library::primitive::footprint::Polygon;
use signex_library::{Footprint, FootprintFile, LayerId, Pad, PadShape as LibPadShape};
use signex_sketch::attr::{CustomPadShape, PadAttr, PadShape};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_dispatch::solve_and_bake;
use crate::library::editor::footprint::sketch_solve_task::{
    run_solve_inline, snapshot_display_request,
};
use crate::library::editor::footprint::sketch_warning::{BakeWarning, SketchWarning};
use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;

/// The text of a footprint whose sketch holds the profile `(0,0) (2,0) (2,1)
/// (0,1)` (without its last edge when `is_open`) and the pad 1 GND drawn
/// from it, stored as the custom pad an earlier build baked.
fn stored_file(is_open: bool) -> String {
    let plane = PlaneId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    let mut add = |kind| {
        let id = SketchEntityId::new();
        sketch.entities.push(Entity::new(id, plane, kind));
        id
    };
    let corners = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (0.0, 1.0)];
    let points: Vec<_> = corners
        .iter()
        .map(|&(x, y)| add(EntityKind::Point { x, y }))
        .collect();
    let sides = if is_open { 3 } else { 4 };
    let edges: Vec<_> = (0..sides)
        .map(|i| {
            add(EntityKind::Line {
                start: points[i],
                end: points[(i + 1) % 4],
            })
        })
        .collect();
    let centre = add(EntityKind::Point { x: 1.0, y: 0.5 });
    sketch
        .entities
        .iter_mut()
        .find(|e| e.id == centre)
        .expect("the centre was just added")
        .pad = Some(PadAttr {
        number: "1".into(),
        name: "GND".into(),
        shape: PadShape::Custom(CustomPadShape::SketchProfile {
            source: vec![edges[0]],
        }),
        size_x_expr: "2mm".into(),
        size_y_expr: "1mm".into(),
        ..PadAttr::default()
    });
    let mut fp = Footprint::empty("stored");
    fp.sketch = Some(sketch);
    fp.pads.push(Pad {
        number: "1".into(),
        shape: LibPadShape::Custom(Polygon::new(vec![
            [-1.0, -0.5],
            [1.0, -0.5],
            [1.0, 0.5],
            [-1.0, 0.5],
        ])),
        size: [2.0, 1.0],
        position: [1.0, 0.5],
        layers: vec![LayerId::new("Top Layer")],
        ..Pad::default()
    });
    FootprintFile::from_footprint(fp)
        .to_toml_string()
        .expect("serialises")
}

/// The editor on the stored text, with the display solve a footprint opens
/// with landed.
fn opened(text: &str) -> FootprintDocument {
    let file = FootprintFile::from_toml_str(text).expect("reads");
    let mut editor = FootprintDocument::new(PathBuf::from("s.snxfpt"), file);
    let request = snapshot_display_request(&editor).expect("it has a sketch");
    apply_footprint_primitive_edit(&mut editor, run_solve_inline(request));
    editor
}

#[test]
fn opening_a_rectangle_profile_stored_as_custom_changes_nothing() {
    let text = stored_file(false);

    let editor = opened(&text);

    assert!(
        editor.draft.content.last_solve.is_some(),
        "the display solve landed"
    );
    assert!(!editor.is_dirty());
    assert_eq!(editor.draft.history.undo_len(), 0);
    assert!(matches!(
        editor.primitive().pads[0].shape,
        LibPadShape::Custom(_)
    ));
    assert_eq!(
        editor.draft.file.to_toml_string().expect("serialises"),
        text,
        "the bytes are the ones read"
    );
}

#[test]
fn an_open_profile_keeps_its_stored_pad_until_a_rebake_and_the_rebake_names_it() {
    let text = stored_file(true);
    let mut editor = opened(&text);

    assert!(!editor.is_dirty());
    assert_eq!(editor.primitive().pads.len(), 1, "the stored pad stays");
    assert_eq!(
        editor.draft.file.to_toml_string().expect("serialises"),
        text,
        "opening writes nothing"
    );

    editor.with_parts(|state, content, fp| solve_and_bake(state, content, fp).expect("it solves"));

    assert!(editor.primitive().pads.is_empty(), "the rebake drops it");
    assert!(
        editor
            .gui
            .state
            .solve_warnings
            .contains(&SketchWarning::Bake(BakeWarning::CustomProfileOpen {
                pad: "1 GND".into()
            })),
        "{:?}",
        editor.gui.state.solve_warnings
    );
}
