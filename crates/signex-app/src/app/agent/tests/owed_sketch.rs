//! The rollback of applied owed work through `footprint_sketch_move`
//! (SS-0b part 4, #3720; ADR-0008 D9): the agent's move applies at once and
//! owes its solve. Owed work denied before the solve landed is taken back to
//! the last finished state, the holder gets a Messages line with the rule id,
//! and a save after the denial never writes the move. Driven as a headless
//! run, an agent's: the socket's document gate refuses a footprint, which no
//! open project lists (`document_gate`), before the move runs.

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
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// An app with a footprint open whose sketch holds one free Point at the
/// origin.
fn app_with_sketch(dir: &Path) -> (Signex, PathBuf, SketchEntityId) {
    let _ = crate::diagnostics::init_logging();
    let (footprint, point) = one_point_footprint("F");
    let file = FootprintFile::from_footprint(footprint);
    let (app, path) = open_footprint(dir, "f.snxfpt", &file);
    (app, path, point)
}

/// A headless run, as process `pid`, moves `point` of the footprint at
/// `path` by (1, 0) mm: it waits for the move's solve on a ticket.
fn start_move(
    app: &mut Signex,
    path: &Path,
    (point, pid): (SketchEntityId, u32),
) -> (u64, iced::Task<Message>) {
    let id = AppCommandId::new("footprint_sketch_move").expect("a catalog id");
    let document = format!("document={}", path.display());
    let entity = format!("entity={}", point.0);
    let operands = [document.as_str(), entity.as_str(), "by=1,0"];
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands");
    let origin = Origin::agent(Some(pid));
    match app.with_origin(origin, |app| app.run_operands(&id, &args)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("the move waits for its solve: {outcome:?}"),
    }
}

/// A ceiling again, so the save after a denial is the person's own, never
/// refused for want of one.
fn restore_ceiling(app: &mut Signex) {
    use signex_commands::admission::{Ceiling, Membership};
    use signex_commands::capability::Capability;
    use signex_commands::permission::AgentPermissionMode;
    let ceiling = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into_iter().collect(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let person = signex_io::ActorId::opaque("member-a").expect("an opaque id");
    app.configured_person = person.clone();
    let membership = Membership::new([(person, ceiling)]).expect("one member");
    app.document_state.admission = crate::app::core::ports::admission::Admission::new(membership).0;
}

/// Whether Messages got a line since `mark` holding every one of `parts`.
fn messages_hold(mark: Option<u64>, parts: &[&str]) -> bool {
    let said = crate::diagnostics::entries_since(mark).entries;
    said.iter()
        .any(|entry| parts.iter().all(|part| entry.message.contains(part)))
}

/// Where Point `id` is in the footprint file at `path`.
fn point_on_disk(path: &Path, id: SketchEntityId) -> (f64, f64) {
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
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, path, point) = app_with_sketch(dir.path());
    let (ticket, task) = start_move(&mut app, &path, (point, 4272));
    let mark = crate::diagnostics::newest_entry_id();

    let (outcome, _) = app.settle_deferred(ticket, task);

    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(point_at(editor(&app, &path), point), (1.0, 0.0));
    assert!(!messages_hold(mark, &["footprint_sketch_move", "refused"]));
    save(&mut app);
    assert_eq!(point_on_disk(&path, point), (1.0, 0.0), "saved");
}
