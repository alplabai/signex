//! #3284: Grid Manager messages as document edits. Dragging a row reorders
//! the priority as one undo step (a release elsewhere moves nothing), the
//! row menu's Color, Origin and Properties change or show the row, the base
//! grid stays put, and the list is stored in the file: nothing for the
//! defaults, `snxfpt/1.10` for a changed list, back through an undo.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, FpGrid};
use signex_types::pcb_options::MARK_COLORS;

use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::panels::FpGridMsg;

fn app_on_a_footprint(path: &Path) -> Signex {
    let path: PathBuf = path.to_path_buf();
    let file = FootprintFile::from_footprint(Footprint::empty("grids"));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "grids".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app
}

fn send(app: &mut Signex, msg: FpGridMsg) {
    let _ = app.handle_fp_editor_grid_msg(&msg);
}

fn editor<'a>(app: &'a Signex, path: &Path) -> &'a FootprintDocument {
    &app.document_state.footprint_editors[path]
}

fn names(app: &Signex, path: &Path) -> Vec<String> {
    editor(app, path)
        .gui
        .state
        .grids
        .iter()
        .map(|g| g.name.clone())
        .collect()
}

/// An app whose footprint has three added grids: "Grid 4", "Grid 3",
/// "Grid 2", then the base grid.
fn app_with_four_grids(path: &Path) -> Signex {
    let mut app = app_on_a_footprint(path);
    for _ in 0..3 {
        send(&mut app, FpGridMsg::Added);
    }
    app
}

/// An app on a footprint whose file is saved in `dir`, and that file.
fn app_on_a_saved_footprint(dir: &Path) -> (Signex, PathBuf) {
    let path = dir.join("saved.snxfpt");
    let app = app_on_a_footprint(&path);
    write(&path, &editor(&app, &path).draft.file);
    (app, path)
}

fn write(path: &Path, file: &FootprintFile) {
    std::fs::write(path, file.to_toml_string().expect("serialise")).expect("written");
}

fn on_disk(path: &Path) -> FootprintFile {
    FootprintFile::from_bytes(&std::fs::read(path).expect("the file")).expect("it reads")
}

/// The file at `path` as another window saves it with a grid of its own.
fn saved_by_another_window(path: &Path) -> FootprintFile {
    let mut theirs = on_disk(path);
    let mut grid = FpGrid::base();
    grid.name = "Theirs".into();
    theirs.grids = vec![grid, FpGrid::base()];
    write(path, &theirs);
    theirs
}

/// #4576: nothing but the grids changed, and the save writes them.
#[test]
fn a_grid_change_alone_is_saved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_on_a_saved_footprint(dir.path());
    send(&mut app, FpGridMsg::Added);
    let ours = editor(&app, &path).draft.file.grids.clone();
    assert_eq!(ours.len(), 2);
    assert!(app.document_state.is_document_dirty(&path));

    app.save_primitive_tab_blocking(&path).expect("saved");

    assert_eq!(on_disk(&path).grids, ours);
    assert!(!app.document_state.is_document_dirty(&path));
}

/// This editor left the grids alone: another window's stay.
#[test]
fn a_save_keeps_the_grids_another_window_saved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_on_a_saved_footprint(dir.path());
    let theirs = saved_by_another_window(&path);
    let open = app.document_state.footprint_editors.get_mut(&path);
    let open = open.expect("the editor");
    open.draft.file.footprints[0].description = "edited here".into();
    open.mark_dirty();

    app.save_primitive_tab_blocking(&path).expect("saved");

    let saved = on_disk(&path);
    assert_eq!(saved.grids, theirs.grids);
    assert_eq!(saved.footprints[0].description, "edited here");
}

/// Both changed the grids: the save stops and says so, as for a footprint.
#[test]
fn grids_changed_in_two_windows_are_a_conflict() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_on_a_saved_footprint(dir.path());
    let theirs = saved_by_another_window(&path);
    send(&mut app, FpGridMsg::Added);

    let refused = app.save_primitive_tab_blocking(&path).unwrap_err();

    let said = format!("{refused:#}");
    let why = "Snap grids in saved.snxfpt changed on disk";
    assert!(said.contains(why), "{said}");
    assert_eq!(on_disk(&path).grids, theirs.grids);
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn the_defaults_write_no_grid_key_and_the_old_token() {
    let path = PathBuf::from("defaults.snxfpt");
    let app = app_on_a_footprint(&path);
    let editor = editor(&app, &path);
    assert!(editor.draft.file.grids.is_empty());
    assert_eq!(editor.draft.file.format_token(), "snxfpt/1.1");
    let text = editor.draft.file.to_toml_string().expect("serialise");
    // The fixture's footprint is named "grids": look for the table only.
    assert!(!text.contains("[[grids]]"), "{text}");
}

#[test]
fn dragging_a_row_reorders_the_priority_as_one_undo_step() {
    let path = PathBuf::from("drag.snxfpt");
    let mut app = app_with_four_grids(&path);
    let before = names(&app, &path);
    assert_eq!(before, ["Grid 4", "Grid 3", "Grid 2", "Global Snap Grid"]);
    let steps = editor(&app, &path).draft.history.undo_len();

    // A release off the rows ends the drag and moves nothing.
    send(&mut app, FpGridMsg::DragStarted(2));
    assert_eq!(editor(&app, &path).gui.state.grid_view.drag, Some(2));
    send(&mut app, FpGridMsg::DragEnded);
    assert_eq!(editor(&app, &path).gui.state.grid_view.drag, None);
    assert_eq!(names(&app, &path), before);
    assert_eq!(editor(&app, &path).draft.history.undo_len(), steps);

    // A drop on the base grid moves nothing either.
    send(&mut app, FpGridMsg::DragStarted(0));
    send(&mut app, FpGridMsg::Dropped { from: 0, to: 3 });
    assert_eq!(names(&app, &path), before);
    assert_eq!(editor(&app, &path).draft.history.undo_len(), steps);

    send(&mut app, FpGridMsg::DragStarted(2));
    send(&mut app, FpGridMsg::Dropped { from: 2, to: 0 });
    assert_eq!(
        names(&app, &path),
        ["Grid 2", "Grid 4", "Grid 3", "Global Snap Grid"]
    );
    let after = editor(&app, &path);
    assert_eq!(after.gui.state.grid_view.drag, None);
    assert_eq!(after.draft.history.undo_len(), steps + 1, "one undo step");
    assert!(after.is_dirty());

    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("the editor");
    assert!(editor.undo());
    assert_eq!(names(&app, &path), before, "one undo puts the order back");
}

#[test]
fn a_changed_list_is_stored_as_snxfpt_1_10_and_undo_takes_it_back() {
    let path = PathBuf::from("stored.snxfpt");
    let mut app = app_on_a_footprint(&path);
    send(&mut app, FpGridMsg::Added);

    let file = &editor(&app, &path).draft.file;
    assert_eq!(file.grids.len(), 2);
    assert_eq!(file.format_token(), "snxfpt/1.10");
    let text = file.to_toml_string().expect("serialise");
    let back = FootprintFile::from_toml_str(&text).expect("1.10 reads");
    let reopened = FootprintDocument::new(path.clone(), back);
    let list: Vec<_> = reopened
        .gui
        .state
        .grids
        .iter()
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(list, ["Grid 2", "Global Snap Grid"], "the order is kept");

    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("the editor");
    assert!(editor.undo());
    assert!(editor.draft.file.grids.is_empty(), "back to the defaults");
    assert_eq!(editor.gui.state.grids.len(), 1);
    assert_eq!(editor.draft.file.format_token(), "snxfpt/1.1");
}

#[test]
fn color_origin_and_properties_edit_or_show_the_row() {
    let path = PathBuf::from("menu.snxfpt");
    let mut app = app_with_four_grids(&path);
    let steps = editor(&app, &path).draft.history.undo_len();

    send(&mut app, FpGridMsg::MenuToggled(0));
    assert_eq!(editor(&app, &path).gui.state.grid_view.menu, Some(0));
    send(&mut app, FpGridMsg::ColorStepped(0));
    let e = editor(&app, &path);
    assert_eq!(e.gui.state.grids[0].color, MARK_COLORS[1]);
    assert_eq!(e.gui.state.grid_view.menu, None, "the menu closes");
    assert_eq!(e.draft.history.undo_len(), steps + 1);

    send(&mut app, FpGridMsg::OriginToggled(0));
    assert_eq!(
        editor(&app, &path).gui.state.grid_view.origin_editing,
        Some(0)
    );
    send(&mut app, FpGridMsg::OriginXTyped(0, "1.5".into()));
    send(&mut app, FpGridMsg::OriginXTyped(0, "1.25".into()));
    send(&mut app, FpGridMsg::OriginYTyped(0, "-2".into()));
    let e = editor(&app, &path);
    assert_eq!(e.gui.state.grids[0].origin, [1.25, -2.0]);
    assert_eq!(e.draft.history.undo_len(), steps + 3, "one step per field");

    send(&mut app, FpGridMsg::OriginXTyped(0, "abc".into()));
    let e = editor(&app, &path);
    assert_eq!(
        e.gui.state.grids[0].origin,
        [1.25, -2.0],
        "text that is no number"
    );
    assert_eq!(e.draft.history.undo_len(), steps + 3, "is no step");
    assert_eq!(
        e.gui
            .state
            .numeric_buffers
            .get("grid.origin_x.0")
            .map(String::as_str),
        Some("abc"),
        "the field keeps the text"
    );

    send(&mut app, FpGridMsg::PropertiesToggled(1));
    assert_eq!(
        editor(&app, &path).gui.state.grid_view.properties_editing,
        Some(1)
    );
    send(&mut app, FpGridMsg::NameTyped(1, "Pads".into()));
    assert_eq!(names(&app, &path)[1], "Pads");
}

#[test]
fn the_base_grid_refuses_move_and_delete_messages() {
    let path = PathBuf::from("base.snxfpt");
    let mut app = app_with_four_grids(&path);
    let before = names(&app, &path);
    let steps = editor(&app, &path).draft.history.undo_len();
    send(&mut app, FpGridMsg::Deleted(3));
    send(&mut app, FpGridMsg::Moved { idx: 3, up: true });
    send(&mut app, FpGridMsg::Moved { idx: 2, up: false });
    assert_eq!(names(&app, &path), before);
    assert_eq!(editor(&app, &path).draft.history.undo_len(), steps);

    send(&mut app, FpGridMsg::Moved { idx: 1, up: true });
    assert_eq!(
        names(&app, &path),
        ["Grid 3", "Grid 4", "Grid 2", "Global Snap Grid"]
    );
    send(&mut app, FpGridMsg::Deleted(0));
    assert_eq!(names(&app, &path), ["Grid 4", "Grid 2", "Global Snap Grid"]);
}
