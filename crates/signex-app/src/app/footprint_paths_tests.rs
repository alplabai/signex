//! #3314: the paths that read, write or rebuild the footprint editor's pad
//! list and solve state, pinned before they move into the draft: Undo across
//! a footprint switch, the Footprint Library delete, Project Save As, Save
//! All on quit, the courtyard and solve warnings, sketch mode's Discard, and
//! the agent's pad commands. Driven through the messages the GUI sends;
//! only `footprint_test_support`'s read helpers name where the pads and the
//! solve live.

use std::path::Path;

use signex_library::primitive::footprint::PadShape;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::footprint_pad::EditorPad;
use super::footprint_test_support::{
    courtyard_box, drag, editor, file_pad_positions, has_last_good_solve, has_solve, on_disk,
    open_footprint, open_in, pad_centre, pad_corner_pct, pad_count, pad_position, pad_shape_param,
    point_at, redo, save, send, send_before_the_solve_lands, sketch_pad_footprint, solve_owed,
    undo, warning_count,
};
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};
use crate::library::editor::footprint::EditorMode;
use crate::library::messages::FootprintEditorMsg;

fn empty_file() -> FootprintFile {
    FootprintFile::from_footprint(Footprint::empty("F"))
}

fn place_pad(app: &mut Signex, path: &Path, x_mm: f64) {
    send(app, path, FootprintEditorMsg::AddPad { x_mm, y_mm: 0.0 });
}

fn active_idx(app: &Signex, path: &Path) -> usize {
    editor(app, path).draft.active_idx
}

/// Undo of the sibling a pad was followed by goes back to the pad's
/// footprint, with the pad in the view and in the file.
#[test]
fn undo_across_a_footprint_switch_gives_back_the_footprint_and_its_pad() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    place_pad(&mut app, &path, 1.0);
    send(&mut app, &path, FootprintEditorMsg::AddNewSibling);
    assert_eq!(active_idx(&app, &path), 1);
    assert_eq!(pad_count(editor(&app, &path)), 0);

    undo(&mut app);

    let back = editor(&app, &path);
    assert_eq!(active_idx(&app, &path), 0);
    assert_eq!(back.draft.file.footprints.len(), 1, "the sibling is gone");
    assert_eq!(pad_count(back), 1, "the pad is back in the view");
    assert_eq!(pad_position(back, 0), (1.0, 0.0));
    assert_eq!(file_pad_positions(back), [(1.0, 0.0)], "and in the file");
}

/// The Footprint Library panel's Delete of a footprint below the active one
/// (library.rs, the third caller of `switched_to`) rebuilds the view for the
/// shifted footprint and drops its solve. It calls no settle itself, but the
/// undo step it records first (`push_history`) settles the solve a drag
/// still owes, so pad 1 is baked where the drag put it. Pinned as it is.
#[test]
fn a_library_delete_below_the_active_footprint_settles_through_its_undo_step_and_rebuilds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (sketched, centre) = sketch_pad_footprint("Sketched");
    let mut file = FootprintFile::from_footprint(Footprint::empty("First"));
    file.footprints.push(sketched);
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &file);
    send(&mut app, &path, FootprintEditorMsg::SelectActiveIdx(1));
    send(&mut app, &path, drag(centre, 2.0));
    assert!(has_solve(editor(&app, &path)), "the drag's solve landed");
    assert_eq!(file_pad_positions(editor(&app, &path)), [(2.0, 0.0)]);
    send_before_the_solve_lands(&mut app, &path, drag(centre, 3.0));
    assert!(solve_owed(editor(&app, &path)));

    settle(
        &mut app,
        Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::FpLibraryDeleteInternal(0),
        )),
    );

    let after = editor(&app, &path);
    assert_eq!(
        active_idx(&app, &path),
        0,
        "the active footprint shifted down"
    );
    assert_eq!(after.draft.file.footprints.len(), 1);
    assert_eq!(
        point_at(after, centre),
        (5.0, 0.0),
        "the second tick's Point"
    );
    assert_eq!(
        (pad_position(after, 0), file_pad_positions(after)),
        ((5.0, 0.0), vec![(5.0, 0.0)]),
        "the delete's undo step settled the drag's solve, which re-baked pad 1"
    );
    // The old pin (no solve after the rebuild) was the issue's "may be
    // wrong" behaviour; the switch owes the display solve again (#3343).
    assert!(has_solve(after), "the rebuilt view's display solve landed");
    assert!(!solve_owed(after), "and none is owed any more");
}

/// Project Save As copies a project library's footprint with the pad placed
/// in it; the original file and its unsaved state stay as they were.
#[test]
fn project_save_as_copies_a_placed_pad_and_leaves_the_original_unsaved() {
    use crate::app::new_project::TargetStatus;
    use crate::app::project_save_as::SaveProjectAsMsg;

    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("ProjectA");
    std::fs::create_dir_all(dir.join("libs")).expect("libs");
    std::fs::write(dir.join("libs/L.snxlib"), b"library manifest").expect("manifest");
    let path = dir.join("libs/f.snxfpt");
    let original = empty_file().to_toml_string().expect("encode");
    std::fs::write(&path, &original).expect("write");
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
    place_pad(&mut app, &path, 2.5);
    let out = tmp.path().join("out");
    std::fs::create_dir(&out).expect("out");
    let id = app.document_state.projects[0].id;

    settle(
        &mut app,
        Message::from(SaveProjectAsMsg::Requested { project: Some(id) }),
    );
    settle(
        &mut app,
        Message::from(SaveProjectAsMsg::LocationEdited(out.display().to_string())),
    );
    let generation = app
        .ui_state
        .save_project_as
        .as_deref()
        .expect("dialog")
        .generation;
    settle(
        &mut app,
        Message::from(SaveProjectAsMsg::TargetChecked {
            generation,
            status: TargetStatus::Clear,
        }),
    );
    settle(&mut app, Message::from(SaveProjectAsMsg::SubmitRequested));

    let copy = on_disk(&out.join("ProjectA copy/libs/f.snxfpt"));
    assert_eq!(copy.footprints[0].pads.len(), 1, "the copy has the pad");
    assert_eq!(copy.footprints[0].pads[0].position[0], 2.5);
    assert_eq!(
        std::fs::read_to_string(&path).expect("original"),
        original,
        "the original file is unchanged"
    );
    assert!(app.document_state.is_document_dirty(&path), "and unsaved");
}

/// Save All on quit writes a placed pad and settles a drag's solve first:
/// the sketch pad on disk is where the drag's bake put it.
#[test]
fn save_all_on_quit_writes_the_pad_and_the_settled_solve() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (fp, centre) = sketch_pad_footprint("Fp");
    let (mut app, path) =
        open_footprint(dir.path(), "Lib.snxfpt", &FootprintFile::from_footprint(fp));
    place_pad(&mut app, &path, 10.0);
    send_before_the_solve_lands(&mut app, &path, drag(centre, 2.0));
    assert!(solve_owed(editor(&app, &path)));

    let _prompt = app.update(Message::Window(crate::app::WindowMsg::CloseMainWindow));
    settle(
        &mut app,
        Message::Project(crate::app::ProjectMsg::AppQuitConfirm(
            crate::app::ProjectCloseChoice::SaveAll,
        )),
    );

    let written: Vec<(f64, f64)> = on_disk(&path).footprints[0]
        .pads
        .iter()
        .map(|pad| (pad.position[0], pad.position[1]))
        .collect();
    assert!(
        written.contains(&(10.0, 0.0)),
        "the placed pad was written: {written:?}"
    );
    assert!(
        written.contains(&(2.0, 0.0)),
        "pad 1 was baked where the drag put it before the write: {written:?}"
    );
    assert!(!app.document_state.is_document_dirty(&path));
}

fn courtyard(app: &Signex, path: &Path) -> Option<(f64, f64, f64, f64)> {
    courtyard_box(editor(app, path))
}

/// The auto-fit courtyard follows a placed pad, and Undo refits it to the
/// pads it gives back. The old pin was the issue's "may be wrong" behaviour
/// (Undo kept the placed pad's box); fixed in #3343.
#[test]
fn undo_refits_the_courtyard_to_the_pads_it_gives_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    send(&mut app, &path, FootprintEditorMsg::ToggleAutoFit);
    assert_eq!(courtyard(&app, &path), None, "no pads, no courtyard");
    place_pad(&mut app, &path, 1.0);
    let fitted = courtyard(&app, &path);
    assert!(fitted.is_some(), "the courtyard fits the pad");

    undo(&mut app);

    assert_eq!(pad_count(editor(&app, &path)), 0);
    assert_eq!(courtyard(&app, &path), None, "undo refits it: no pads left");

    redo(&mut app);

    assert_eq!(courtyard(&app, &path), fitted, "and redo refits it back");
}

/// P1 and P2 fixed 8 mm apart, P3 5 mm from each: dragging P2 far
/// over-constrains the sketch. Returns P2.
fn triangle_footprint() -> (Footprint, SketchEntityId) {
    let plane = PlaneId::new();
    let (p1, p2, p3) = (
        SketchEntityId::new(),
        SketchEntityId::new(),
        SketchEntityId::new(),
    );
    let constraint = |kind| Constraint {
        id: ConstraintId::new(),
        kind,
        suppressed: false,
    };
    let distance = |a, b| {
        constraint(ConstraintKind::DistancePtPt {
            p1: a,
            p2: b,
            target: DimTarget::Literal(5.0),
        })
    };
    let mut fp = Footprint::empty("Triangle");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 8.0, y: 0.0 }),
            Entity::new(p3, plane, EntityKind::Point { x: 4.0, y: 3.0 }),
        ],
        constraints: vec![
            constraint(ConstraintKind::Fixed { point: p1 }),
            constraint(ConstraintKind::Fixed { point: p2 }),
            distance(p1, p3),
            distance(p2, p3),
        ],
        ..SketchData::default()
    });
    (fp, p2)
}

/// A rejected drag leaves its warning and the last good solve; a footprint
/// switch drops both with the rest of the view.
#[test]
fn a_switch_drops_the_solve_warnings_and_the_last_good_solve() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (fp, p2) = triangle_footprint();
    let (mut app, path) =
        open_footprint(dir.path(), "Lib.snxfpt", &FootprintFile::from_footprint(fp));
    assert_eq!(warning_count(editor(&app, &path)), 0, "the sketch solves");
    assert!(!has_last_good_solve(editor(&app, &path)));

    send(
        &mut app,
        &path,
        FootprintEditorMsg::SketchMovePoint {
            id: p2,
            dx: 12.0,
            dy: 0.0,
        },
    );
    let rejected = editor(&app, &path);
    assert!(warning_count(rejected) > 0, "the rejection says why");
    assert_eq!(
        (has_solve(rejected), has_last_good_solve(rejected)),
        AFTER_REJECTION,
        "the solve state a rejection leaves"
    );

    send(&mut app, &path, FootprintEditorMsg::AddNewSibling);
    let switched = editor(&app, &path);
    assert_eq!(
        warning_count(switched),
        0,
        "the switch dropped the warnings"
    );
    assert!(!has_last_good_solve(switched));
    assert!(!has_solve(switched));
}

/// `(last_solve, last_good_solve)` present after the rejected drag above.
const AFTER_REJECTION: (bool, bool) = (true, false);

/// Sketch mode's Discard changes gives back the pads sketch mode found,
/// in the view and in the file, after a drag moved a pad's centre. The view
/// comes back through the rebuild that leaving sketch mode runs, so the
/// `state.pads = pads` in `restore_entry` is not what this sees. Refs #3342.
#[test]
fn discarding_sketch_changes_gives_back_the_pads_sketch_mode_found() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    place_pad(&mut app, &path, 1.0);
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SetMode(EditorMode::Sketch),
    );
    let centre = pad_centre(editor(&app, &path), 0).expect("sketch mode minted the centre");
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SketchMovePoint {
            id: centre,
            dx: 2.0,
            dy: 0.0,
        },
    );
    send(&mut app, &path, FootprintEditorMsg::SketchDiscardRequested);
    let moved = editor(&app, &path);
    assert_eq!(pad_position(moved, 0), (3.0, 0.0), "the bake moved the pad");
    assert_eq!(file_pad_positions(moved), [(3.0, 0.0)]);

    send(&mut app, &path, FootprintEditorMsg::SketchDiscardConfirmed);

    let back = editor(&app, &path);
    assert_eq!(pad_position(back, 0), (1.0, 0.0), "the view's pad is back");
    assert_eq!(file_pad_positions(back), [(1.0, 0.0)], "and the file's");
}

/// Discard from a footprint with no pads and no sketch entities: the pad
/// baked in sketch mode is gone from the view and the file. Leaving sketch
/// mode rebuilds the view's pads only when the sketch has entities or baked
/// kinds, so here `restore_entry`'s own `content.pads = pads` is the only
/// restore. Refs #3342.
#[test]
fn discarding_a_pad_baked_in_an_empty_footprint_leaves_no_pad_in_view_or_file() {
    use crate::library::messages::RoleTag;

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SetMode(EditorMode::Sketch),
    );
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SketchPlacePoint {
            x_mm: 1.0,
            y_mm: 1.0,
        },
    );
    let point = editor(&app, &path)
        .primitive()
        .sketch
        .as_ref()
        .and_then(|sketch| sketch.entities.last())
        .map(|entity| entity.id)
        .expect("the placed point");
    send(
        &mut app,
        &path,
        FootprintEditorMsg::SketchSetRole {
            id: point,
            role: RoleTag::Pad,
        },
    );
    send(&mut app, &path, FootprintEditorMsg::SketchDiscardRequested);
    let baked = editor(&app, &path);
    assert_eq!(pad_count(baked), 1, "the view holds the baked pad");
    assert_eq!(
        file_pad_positions(baked),
        [(1.0, 1.0)],
        "and so does the file"
    );

    send(&mut app, &path, FootprintEditorMsg::SketchDiscardConfirmed);

    let back = editor(&app, &path);
    assert_eq!(pad_count(back), 0, "the view's pad is gone");
    assert!(file_pad_positions(back).is_empty(), "and the file's");
}

/// The agent's pad commands run through the editor's own path: the moved
/// and aligned pads reach the file, with no sync by the caller.
#[test]
fn the_agent_pad_commands_write_the_moved_pads_into_the_file() {
    use crate::app::command::CommandArgs;
    use crate::keymap::AppCommandId;

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "Lib.snxfpt", &empty_file());
    place_pad(&mut app, &path, 0.0);
    place_pad(&mut app, &path, 4.0);
    let document = format!("document={}", path.display());
    let run = |app: &mut Signex, id: &str, operands: &[&str]| {
        let command = AppCommandId::new(id).expect("a catalog id");
        let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
        let _ran = app.run_operands_settled(&command, &args);
    };

    run(
        &mut app,
        "footprint_move_pads",
        &[&document, "pad_numbers=2", "by=0,3"],
    );
    let moved = editor(&app, &path);
    assert_eq!(pad_position(moved, 1), (4.0, 3.0));
    assert_eq!(
        file_pad_positions(moved),
        [(0.0, 0.0), (4.0, 3.0)],
        "the move reached the file"
    );
    run(
        &mut app,
        "footprint_align_pads",
        &[&document, "pad_numbers=1,2", "vertical=top"],
    );

    let after = editor(&app, &path);
    let view: Vec<_> = (0..pad_count(after))
        .map(|i| pad_position(after, i))
        .collect();
    assert_eq!(view, [(0.0, 0.0), (4.0, 0.0)]);
    assert_eq!(
        file_pad_positions(after),
        view,
        "the file has the same pads"
    );
}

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

/// #3341: editing `corner_r` in the parameter table, the solve writes the
/// solved percentage into the view's pad only. The file's pad keeps what the
/// bake copied from the pad attributes until a sync, which writes the solved
/// value, so a save holds it. Kept as it is: the mirror is not folded into the
/// bake, which would duplicate the sync.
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
