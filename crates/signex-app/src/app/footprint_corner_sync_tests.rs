//! #3341: after a solve the view's pad corner percentage can differ from
//! `draft.file` until the next `sync_pads_to_primitive`; at that sync the
//! solved value wins and is written. Driven through the messages the GUI
//! sends; the read helpers are in `footprint_test_support`.

use signex_library::primitive::footprint::PadShape;
use signex_library::{Footprint, FootprintFile};

use super::footprint_pad::EditorPad;
use super::footprint_test_support::{
    editor, on_disk, open_footprint, pad_corner_pct, pad_shape_param, save, send,
};
use crate::library::editor::footprint::EditorMode;
use crate::library::messages::FootprintEditorMsg;

/// A footprint with one 1.0 x 0.5 mm round-rect pad and no sketch.
fn round_rect_file() -> FootprintFile {
    let mut pad = EditorPad::new_default("1".into(), (0.0, 0.0));
    pad.shape = PadShape::RoundRect { radius_ratio: 0.25 };
    pad.size_mm = (1.0, 0.5);
    let mut footprint = Footprint::empty("F");
    footprint.pads = vec![pad.to_pad()];
    FootprintFile::from_footprint(footprint)
}

fn near(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|v| (v - expected).abs() < 1e-9)
}

/// Editing `corner_r` in the parameter table: the solve writes the solved
/// percentage into the view's pad only. The file's pad keeps what the bake
/// copied from the pad attributes until a sync, which writes the solved
/// value, so a save holds it. Kept as it is (#3341): the mirror is not
/// folded into the bake, which would duplicate the sync.
#[test]
fn the_solved_corner_percentage_reaches_the_file_at_the_next_sync() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &round_rect_file());
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SetMode(EditorMode::Sketch),
    );
    let name = pad_shape_param(editor(&app, &path), 0, "corner_r")
        .expect("sketch mode bound the corner radius to a parameter");

    send(
        &mut app,
        &path,
        FootprintEditorMsg::SketchEditParameter {
            name,
            expr: "0.05mm".into(),
        },
    );

    // 0.05 mm on the pad's 0.5 mm short side is 10 %.
    let solved = editor(&app, &path);
    assert!(
        near(pad_corner_pct(solved, 0), 10.0),
        "the view holds the solved value: {:?}",
        pad_corner_pct(solved, 0)
    );
    assert!(
        !near(solved.primitive().pads[0].corner_radius_pct, 10.0),
        "the file's pad is not synced yet: {:?}",
        solved.primitive().pads[0].corner_radius_pct
    );

    save(&mut app);

    let synced = editor(&app, &path);
    assert!(
        near(pad_corner_pct(synced, 0), 10.0),
        "the solved value is still the view's"
    );
    assert!(
        near(synced.primitive().pads[0].corner_radius_pct, 10.0),
        "the sync wrote the solved value into the file: {:?}",
        synced.primitive().pads[0].corner_radius_pct
    );
    assert!(
        near(on_disk(&path).footprints[0].pads[0].corner_radius_pct, 10.0),
        "and the save wrote it to disk"
    );
}
