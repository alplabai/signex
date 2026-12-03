//! Shared setup for the footprint editor's tests (#3314): sketch footprints
//! and an app that opens a footprint and drives it through the messages the
//! GUI sends (open, an editor event, Undo, Redo, Save), each settled with
//! every task it starts.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::attr::PadAttr;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use crate::app::path_ops::settle;
use crate::app::{EditMsg, FileMsg, FootprintDocument, Message, Signex};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

fn point(id: SketchEntityId, plane: PlaneId, x: f64, y: f64) -> Entity {
    Entity::new(id, plane, EntityKind::Point { x, y })
}

fn board_top() -> (PlaneId, Plane) {
    let plane = PlaneId::new();
    let entry = Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    };
    (plane, entry)
}

/// A footprint whose sketch holds one free Point at the origin.
pub(crate) fn one_point_footprint(name: &str) -> (Footprint, SketchEntityId) {
    let ((plane, entry), id) = (board_top(), SketchEntityId::new());
    let mut fp = Footprint::empty(name);
    fp.sketch = Some(SketchData {
        planes: vec![entry],
        entities: vec![point(id, plane, 0.0, 0.0)],
        ..SketchData::default()
    });
    (fp, id)
}

/// A footprint whose sketch holds one pad centre: a Point at the origin
/// carrying pad 1. A drag tick moves the Point but not the pad; the solve
/// that settles it bakes the pad to where the Point went. The solve never
/// writes sketch coordinates back, so the baked pad is the witness that a
/// solve ran. Returns the Point.
pub(crate) fn sketch_pad_footprint(name: &str) -> (Footprint, SketchEntityId) {
    let ((plane, entry), id) = (board_top(), SketchEntityId::new());
    let mut centre = point(id, plane, 0.0, 0.0);
    centre.pad = Some(PadAttr {
        number: "1".into(),
        size_x_expr: "0.5mm".into(),
        size_y_expr: "0.5mm".into(),
        ..PadAttr::default()
    });
    let mut fp = Footprint::empty(name);
    fp.sketch = Some(SketchData {
        planes: vec![entry],
        entities: vec![centre],
        ..SketchData::default()
    });
    (fp, id)
}

/// The drag tick that moves Point `id` by (`dx`, 0).
pub(crate) fn drag(id: SketchEntityId, dx: f64) -> FootprintEditorMsg {
    FootprintEditorMsg::SketchMovePoint { id, dx, dy: 0.0 }
}

/// Where Point `id` sits in the footprint the editor edits.
pub(crate) fn point_at(editor: &FootprintDocument, id: SketchEntityId) -> (f64, f64) {
    let sketch = editor.primitive().sketch.as_ref().expect("a sketch");
    sketch
        .entities
        .iter()
        .find_map(|e| match e.kind {
            EntityKind::Point { x, y } if e.id == id => Some((x, y)),
            _ => None,
        })
        .expect("the point exists")
}

/// An app with `file` written to `dir/name` and opened through File ▸ Open,
/// its tab active.
pub(crate) fn open_footprint(dir: &Path, name: &str, file: &FootprintFile) -> (Signex, PathBuf) {
    let (mut app, _boot) = Signex::new();
    let path = dir.join(name);
    std::fs::write(&path, file.to_toml_string().expect("encode")).expect("write");
    open_in(&mut app, &path);
    (app, path)
}

/// Open the footprint at `path` in `app` through File ▸ Open.
pub(crate) fn open_in(app: &mut Signex, path: &Path) {
    settle(
        app,
        Message::File(FileMsg::Opened(Some(path.to_path_buf()))),
    );
    assert!(
        app.document_state.footprint_editors.contains_key(path),
        "the footprint opened"
    );
}

/// A footprint file holding one empty footprint, `F`.
pub(crate) fn empty_file() -> FootprintFile {
    FootprintFile::from_footprint(Footprint::empty("F"))
}

/// An [`empty_file`] with pinned uuids and timestamps, so two calls encode
/// the same text.
pub(crate) fn pinned_empty_file() -> FootprintFile {
    let at = chrono::DateTime::from_timestamp(1_767_225_600, 0).expect("2026-01-01");
    let footprint = Footprint::with_identity("F", uuid::Uuid::from_u128(0xF1), at);
    FootprintFile::with_identity(footprint, uuid::Uuid::from_u128(0xF0), at)
}

/// A project at `tmp/ProjectA` with a project library holding
/// `libs/f.snxfpt` (a [`pinned_empty_file`]), the footprint open. Returns
/// the app and the footprint.
pub(crate) fn project_with_a_footprint(tmp: &Path) -> (Signex, PathBuf) {
    let dir = tmp.join("ProjectA");
    std::fs::create_dir_all(dir.join("libs")).expect("libs");
    std::fs::write(dir.join("libs/L.snxlib"), b"library manifest").expect("manifest");
    let path = dir.join("libs/f.snxfpt");
    let text = pinned_empty_file().to_toml_string().expect("encode");
    std::fs::write(&path, text).expect("write");
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0]
        .data
        .libraries
        .push(signex_types::project::LibraryEntry {
            path: "libs/L.snxlib".into(),
            kind: signex_types::project::LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        });
    open_in(&mut app, &path);
    (app, path)
}

/// Project Save As of the first project into `out`, through the dialog's
/// messages: open, location typed, target checked clear, submit.
pub(crate) fn save_project_as(app: &mut Signex, out: &Path) {
    use crate::app::new_project::TargetStatus;
    use crate::app::project_save_as::SaveProjectAsMsg;

    let id = app.document_state.projects[0].id;
    settle(
        app,
        Message::from(SaveProjectAsMsg::Requested { project: Some(id) }),
    );
    settle(
        app,
        Message::from(SaveProjectAsMsg::LocationEdited(out.display().to_string())),
    );
    let generation = app
        .ui_state
        .save_project_as
        .as_deref()
        .expect("dialog")
        .generation;
    settle(
        app,
        Message::from(SaveProjectAsMsg::TargetChecked {
            generation,
            status: TargetStatus::Clear,
        }),
    );
    settle(app, Message::from(SaveProjectAsMsg::SubmitRequested));
}

pub(crate) fn editor<'a>(app: &'a Signex, path: &Path) -> &'a FootprintDocument {
    &app.document_state.footprint_editors[path]
}

/// What the canvas or a panel sends to the footprint at `path`.
pub(crate) fn send(app: &mut Signex, path: &Path, msg: FootprintEditorMsg) {
    settle(
        app,
        Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: PrimitiveEdit::Footprint(msg),
        }),
    );
}

/// [`send`] whose tasks never run: a drag tick's off-thread solve is still
/// out when the next message arrives.
pub(crate) fn send_before_the_solve_lands(app: &mut Signex, path: &Path, msg: FootprintEditorMsg) {
    let _not_run = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Footprint(msg),
    }));
}

/// Edit ▸ Undo on the active tab.
pub(crate) fn undo(app: &mut Signex) {
    settle(app, Message::Edit(EditMsg::Undo));
}

/// Edit ▸ Redo on the active tab.
pub(crate) fn redo(app: &mut Signex) {
    settle(app, Message::Edit(EditMsg::Redo));
}

/// File ▸ Save on the active tab, settled until the write lands.
pub(crate) fn save(app: &mut Signex) {
    settle(app, Message::File(FileMsg::Save));
}

// ─── Read helpers: the only test code that names where the editor keeps its
// pads and its solve, so moving them changes these and no assertion ───

pub(crate) fn pad_count(editor: &FootprintDocument) -> usize {
    editor.draft.content.pads.len()
}

pub(crate) fn pad_position(editor: &FootprintDocument, idx: usize) -> (f64, f64) {
    editor.draft.content.pads[idx].position_mm
}

/// The sketch Point that carries pad `idx`, once sketch mode minted it.
pub(crate) fn pad_centre(editor: &FootprintDocument, idx: usize) -> Option<SketchEntityId> {
    editor.draft.content.pads[idx].sketch_entity_id
}

/// The corner-radius percentage the view holds for pad `idx`.
pub(crate) fn pad_corner_pct(editor: &FootprintDocument, idx: usize) -> Option<f64> {
    editor.draft.content.pads[idx].stack.corner_radius_pct
}

/// The sketch parameter the view's pad `idx` binds to shape feature `key`.
pub(crate) fn pad_shape_param(editor: &FootprintDocument, idx: usize, key: &str) -> Option<String> {
    editor.draft.content.pads[idx]
        .shape_params
        .get(key)
        .cloned()
}

pub(crate) fn has_solve(editor: &FootprintDocument) -> bool {
    editor.draft.content.last_solve.is_some()
}

pub(crate) fn has_last_good_solve(editor: &FootprintDocument) -> bool {
    editor.gui.state.last_good_solve.is_some()
}

pub(crate) fn warning_count(editor: &FootprintDocument) -> usize {
    editor.gui.state.solve_warnings.len()
}

/// The auto-fit courtyard as `(min_x, min_y, max_x, max_y)` mm.
pub(crate) fn courtyard_box(editor: &FootprintDocument) -> Option<(f64, f64, f64, f64)> {
    editor
        .draft
        .content
        .courtyard_mm
        .map(|c| (c.min_x, c.min_y, c.max_x, c.max_y))
}

pub(crate) fn solve_owed(editor: &FootprintDocument) -> bool {
    editor.draft.content.sketch_solve.is_solve_owed()
}

/// The pads the file holds, where a save writes from.
pub(crate) fn file_pad_positions(editor: &FootprintDocument) -> Vec<(f64, f64)> {
    editor
        .primitive()
        .pads
        .iter()
        .map(|pad| (pad.position[0], pad.position[1]))
        .collect()
}

/// The footprint file on disk at `path`.
pub(crate) fn on_disk(path: &Path) -> FootprintFile {
    let text = std::fs::read_to_string(path).expect("read");
    FootprintFile::from_toml_str(&text).expect("parse")
}

// ─── A runtime step taken by hand. It changes the editor, so it is no read
// helper, but it too names where the editor keeps its solve state ───

/// Takes the open display solve the editor owes, as the runtime does.
pub(crate) fn takes_open_solve(editor: &mut FootprintDocument) -> bool {
    editor.draft.content.sketch_solve.take_open_solve()
}

/// Moves pad `idx` in the view only, its pad in the file left where it was:
/// the state a solve leaves until the next sync (#3341), so only the sync a
/// save makes can write the move (#3400).
pub(crate) fn move_pad_in_view_only(editor: &mut FootprintDocument, idx: usize, at: (f64, f64)) {
    editor.draft.content.pads[idx].position_mm = at;
}
