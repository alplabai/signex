//! #3400: Save and Project Save As write the footprint editor's pads as the
//! view holds them, synced into the file at save time. Every GUI pad edit
//! syncs at once, so these tests move a pad in the view only, as a solve
//! leaves it (#3341), and read the move back from the written file. The
//! recovery copy's sync is pinned by the autosave regression tests. Driven
//! through the messages the GUI sends; only `footprint_fixture_tests` names
//! where the pads live.

use std::path::Path;

use signex_library::FootprintFile;

use super::footprint_fixture_tests::{
    courtyard_box, editor, empty_file, file_pad_positions, move_pad_in_view_only, on_disk,
    open_footprint, project_with_a_footprint, save, save_project_as, send,
};
use crate::app::Signex;
use crate::library::messages::FootprintEditorMsg;

/// Where the pad is placed, and where the view alone then moves it.
const PLACED: (f64, f64) = (2.5, 0.0);
const MOVED: (f64, f64) = (4.0, 0.0);

fn place_pad(app: &mut Signex, path: &Path, at: (f64, f64)) {
    send(
        app,
        path,
        FootprintEditorMsg::AddPad {
            x_mm: at.0,
            y_mm: at.1,
        },
    );
}

/// Place a pad at `PLACED`, then move it to `MOVED` in the view only.
fn place_and_move_in_view_only(app: &mut Signex, path: &Path) {
    place_pad(app, path, PLACED);
    let open = app
        .document_state
        .footprint_editors
        .get_mut(path)
        .expect("open");
    move_pad_in_view_only(open, 0, MOVED);
    assert_eq!(
        file_pad_positions(editor(app, path)),
        [PLACED],
        "the file's pad is behind the view"
    );
}

fn written_pads(file: &FootprintFile) -> Vec<(f64, f64)> {
    file.footprints[0]
        .pads
        .iter()
        .map(|pad| (pad.position[0], pad.position[1]))
        .collect()
}

#[test]
fn a_save_writes_the_pad_where_the_view_holds_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    place_and_move_in_view_only(&mut app, &path);

    save(&mut app);

    assert_eq!(written_pads(&on_disk(&path)), [MOVED]);
    assert!(!app.document_state.is_document_dirty(&path));
}

/// The auto-fit courtyard reaches the file: the sync writes it with the
/// pads, and the bake that follows never sets it.
#[test]
fn a_save_writes_the_auto_fit_courtyard() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    send(&mut app, &path, FootprintEditorMsg::ToggleAutoFit);
    place_pad(&mut app, &path, PLACED);
    let (min_x, min_y, max_x, max_y) =
        courtyard_box(editor(&app, &path)).expect("the courtyard fits the pad");

    save(&mut app);

    let written = on_disk(&path);
    assert_eq!(
        written.footprints[0].courtyard.points,
        [
            [min_x, min_y],
            [max_x, min_y],
            [max_x, max_y],
            [min_x, max_y],
        ],
        "the fitted courtyard was written"
    );
}

#[test]
fn project_save_as_copies_the_pad_where_the_view_holds_it() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_a_footprint(tmp.path());
    place_and_move_in_view_only(&mut app, &path);
    let out = tmp.path().join("out");
    std::fs::create_dir(&out).expect("out");

    save_project_as(&mut app, &out);

    let copy = on_disk(&out.join("ProjectA copy/libs/f.snxfpt"));
    assert_eq!(written_pads(&copy), [MOVED]);
}
