//! The rollback of applied owed work through `footprint_sketch_move`
//! (SS-0b part 4, #3720; ADR-0008 D9): the agent's move applies at once and
//! owes its solve. Owed work denied before the solve landed is taken back to
//! the last finished state, the holder gets a Messages line with the rule id,
//! and a save after the denial never writes the move. Driven as a headless
//! run, an agent's, on a footprint in no project; the same over the socket,
//! on a footprint of an open project, is in `footprint_gate` (#3803).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_library::FootprintFile;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::footprint_fixture_tests::{
    editor, on_disk, one_point_footprint, open_footprint, point_at, save,
};
use crate::app::{InputMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::TestScope;

/// An app with a footprint open whose sketch holds one free Point at the
/// origin.
fn app_with_sketch(dir: &Path) -> (Signex, PathBuf, SketchEntityId) {
    let _ = crate::diagnostics::init_logging();
    let (footprint, point) = one_point_footprint("F");
    let file = FootprintFile::from_footprint(footprint);
    let (app, path) = open_footprint(dir, "f.snxfpt", &file);
    (app, path, point)
}

/// A headless run, as process `pid`, runs `footprint_sketch_move` on
/// `point` of the footprint at `path` by (1, 0) mm.
fn run_move(
    app: &mut Signex,
    path: &Path,
    (point, pid): (SketchEntityId, u32),
) -> (CommandOutcome, iced::Task<Message>) {
    let id = AppCommandId::new("footprint_sketch_move").expect("a catalog id");
    let document = format!("document={}", path.display());
    let entity = format!("entity={}", point.0);
    let operands = [document.as_str(), entity.as_str(), "by=1,0"];
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands");
    let origin = Origin::agent(Some(pid));
    app.with_origin(origin, |app| app.run_operands(&id, &args))
}

/// [`run_move`], which waits for the move's solve on a ticket.
fn start_move(
    app: &mut Signex,
    path: &Path,
    (point, pid): (SketchEntityId, u32),
) -> (u64, iced::Task<Message>) {
    match run_move(app, path, (point, pid)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("the move waits for its solve: {outcome:?}"),
    }
}

/// A ceiling again, so the save after a denial is the person's own, never
/// refused for want of one.
pub(super) fn restore_ceiling(app: &mut Signex) {
    ceiling_trusts_at_most(
        app,
        signex_commands::permission::AgentPermissionMode::FullAuto,
    );
}

/// One member, `member-a`, made the configured person, whose ceiling holds
/// every group and trusts an agent's mode no further than `mode` (ADR-0008
/// D8). Set before a request and again mid-request with a stricter `mode`,
/// it is a policy change the request's stamped subject meets. (The default
/// id is `unrestricted()`'s alone, never a member of a membership built here.)
pub(super) fn ceiling_trusts_at_most(
    app: &mut Signex,
    mode: signex_commands::permission::AgentPermissionMode,
) {
    use signex_commands::admission::{Ceiling, Membership};
    use signex_commands::capability::Capability;
    let ceiling = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into_iter().collect(),
        most_trusting_mode: mode,
        session_wide: true,
    };
    let person = signex_io::ActorId::opaque("member-a").expect("an opaque id");
    app.configured_person = person.clone();
    let membership = Membership::new([(person, ceiling)]).expect("one member");
    let admission = crate::app::core::ports::admission::Admission::desktop(membership).0;
    let old = std::mem::replace(&mut app.document_state.admission, admission);
    // A policy change keeps the binds the store holds (IO grant series S4:
    // a journal line is stamped over its project's recorded bind).
    app.document_state.admission.keep_binds_of(old);
}

/// Whether Messages got a line since `mark` holding every one of `parts`.
pub(super) fn messages_hold(mark: Option<u64>, parts: &[&str]) -> bool {
    let said = crate::diagnostics::entries_since(mark).entries;
    said.iter()
        .any(|entry| parts.iter().all(|part| entry.message.contains(part)))
}

/// Where Point `id` is in the footprint file at `path`.
pub(super) fn point_on_disk(path: &Path, id: SketchEntityId) -> (f64, f64) {
    let file = on_disk(path);
    let sketch = file.footprints[0].sketch.as_ref().expect("a sketch");
    (sketch.entities.iter())
        .find_map(|e| match e.kind {
            EntityKind::Point { x, y } if e.id == id => Some((x, y)),
            _ => None,
        })
        .expect("the point is in the file")
}

#[test]
fn an_agent_sketch_move_denied_before_its_solve_landed_is_taken_back_and_never_saved() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (ticket, task) = start_move(&mut app, &path, (point, 4271));
    assert_eq!(point_at(editor(&app, &path), point), (1.0, 0.0), "applied");
    app.document_state.admission.forget_membership();
    let mark = crate::diagnostics::newest_entry_id();

    let (outcome, _) = app.settle_deferred(ticket, task);

    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("refused: {outcome:?}");
    };
    assert!(reason.render_en_us().contains("no-ceiling"), "{outcome:?}");
    assert_eq!(
        point_at(editor(&app, &path), point),
        (0.0, 0.0),
        "taken back"
    );
    assert!(
        messages_hold(mark, &["footprint_sketch_move", "no-ceiling"]),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
    restore_ceiling(&mut app);
    save(&mut app);
    assert_eq!(point_on_disk(&path, point), (0.0, 0.0), "never saved");
}

/// Control: with the ceiling held the move's solve counts, the run is
/// answered once it landed, and a save writes the move.
#[test]
fn an_agent_sketch_move_whose_ceiling_holds_runs_once_its_solve_landed() {
    // Only this thread's lines: another test's denial is not this one's.
    let scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (ticket, task) = start_move(&mut app, &path, (point, 4272));
    let mark = crate::diagnostics::newest_entry_id();

    let (outcome, _) = app.settle_deferred(ticket, task);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(point_at(editor(&app, &path), point), (1.0, 0.0));
    let refused = ["footprint_sketch_move", "refused"];
    assert!(!scope.said_since(mark, &refused));
    save(&mut app);
    assert_eq!(point_on_disk(&path, point), (1.0, 0.0), "saved");
}

/// Proof for the control above: the denial line it checks for is logged on
/// the test's own thread (`readmit_owed_solves` in `update`), so the
/// scope's capture does see it when the move is denied.
#[test]
fn a_denied_sketch_move_is_seen_by_the_scope_plant() {
    let scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (ticket, task) = start_move(&mut app, &path, (point, 4273));
    app.document_state.admission.forget_membership();
    let mark = crate::diagnostics::newest_entry_id();

    let (outcome, _) = app.settle_deferred(ticket, task);

    let CommandOutcome::Disabled { .. } = &outcome else {
        panic!("refused: {outcome:?}");
    };
    assert!(
        scope.said_since(mark, &["footprint_sketch_move", "refused"]),
        "{:?}",
        scope.lines()
    );
}

/// #3076 (review of #3805): a move on a footprint an extension holds moves
/// nothing, and the run is told it was refused, not that it ran.
#[test]
fn an_agent_sketch_move_on_a_held_footprint_is_refused() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let dir = tempfile::tempdir().expect("temp dir");
    let (app, path, point) = app_with_sketch(dir.path());
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);

    let (outcome, _) = run_move(&mut app, &path, (point, 4281));

    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("refused: {outcome:?}");
    };
    assert!(reason.render_en_us().contains(HELD_REASON), "{outcome:?}");
    assert_eq!(point_at(editor(&app, &path), point), (0.0, 0.0));
}

/// Review of #3805: the ticks of one canvas drag owe one re-admission, not
/// one each. The window waits for no answer, and admission decides the
/// same for each of its ticks (ADR-0008 D9).
#[test]
fn a_canvas_drag_faster_than_its_solve_owes_one_entry_for_all_its_ticks() {
    use crate::library::messages::{FootprintEditorMsg, LibraryMessage};
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());

    for _ in 0..5 {
        let tick = FootprintEditorMsg::SketchMovePoint {
            id: point,
            dx: 0.5,
            dy: 0.0,
        };
        let path = path.clone();
        let _solve_never_lands = app.update(Message::Library(LibraryMessage::SketchDragTicked {
            path,
            tick,
        }));
    }

    assert_eq!(point_at(editor(&app, &path), point), (2.5, 0.0), "moved");
    assert_eq!(app.agent.owed_solves.len(), 1);
}

/// ADR-0008 D9, pinned (review of #3805): a denial takes the footprint's
/// whole owed batch back to its last finished state. A person's edit in the
/// same batch, which no re-admission covers, goes with the agent's move.
#[test]
fn a_denied_move_takes_back_the_whole_owed_batch_another_origins_edit_included() {
    use crate::app::footprint_fixture_tests::send_before_the_solve_lands;
    use crate::library::messages::FootprintEditorMsg;
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (ticket, task) = start_move(&mut app, &path, (point, 4282));
    let persons = FootprintEditorMsg::SketchMovePoint {
        id: point,
        dx: 0.0,
        dy: 2.0,
    };
    send_before_the_solve_lands(&mut app, &path, persons);
    assert_eq!(point_at(editor(&app, &path), point), (1.0, 2.0), "both");
    app.document_state.admission.forget_membership();

    let (outcome, _) = app.settle_deferred(ticket, task);

    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        point_at(editor(&app, &path), point),
        (0.0, 0.0),
        "the person's edit is taken back with the agent's move"
    );
}

/// The selected sketch Point's position in the panel context, as Properties
/// shows it.
fn shown_position(app: &Signex) -> Option<[f64; 2]> {
    let fp = app.document_view.panel_ctx.footprint_editor.as_ref()?;
    fp.selected_sketch_entity.as_ref()?.position_mm
}

/// #3808: the readmission that denies an owed move rebuilds the panel
/// context, so Properties shows the rolled-back point, not the moved one.
/// Readmission is called alone, so no later message's refresh can cover it.
#[test]
fn a_denied_owed_move_shows_the_rolled_back_point_in_the_panels() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (_ticket, _solve_not_run) = start_move(&mut app, &path, (point, 4283));
    // The panels show a sketch selection only in Sketch mode. The mode value
    // is the one the Sketch mode row sends; setting it directly keeps the
    // owed move untouched (dispatching the row would settle other work).
    let command = AppCommandId::new("footprint_mode_sketch").expect("a catalog id");
    let to_sketch = crate::app::command::bridge::core_to_message(&command, &CommandArgs::none());
    let Some(Message::Input(InputMsg::FootprintModeShortcut(sketch))) = to_sketch else {
        panic!("the Sketch mode row sends a mode shortcut, got {to_sketch:?}");
    };
    let open = app.document_state.footprint_editors.get_mut(&path);
    let state = &mut open.expect("open").gui.state;
    state.mode = sketch;
    state.selected_sketch = Some(point);
    app.refresh_panel_ctx();
    assert_eq!(shown_position(&app), Some([1.0, 0.0]), "the move is shown");
    app.document_state.admission.forget_membership();

    app.readmit_owed_solves();

    assert_eq!(
        point_at(editor(&app, &path), point),
        (0.0, 0.0),
        "taken back"
    );
    assert_eq!(shown_position(&app), Some([0.0, 0.0]), "the panels follow");
}
