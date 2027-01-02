//! `footprint_sketch_move` from operands: the editor's own tick and undo
//! step, and a refusal in words that changes nothing. How its owed solve is
//! answered is in `agent::tests::owed_sketch`. And #3806: a canvas drag tick
//! on a footprint sketch whose operands do not parse is reported in Messages
//! in the UI language.

use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_i18n::{I18n, LanguagePref, RenderTranslatable as _};
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::footprint_fixture_tests::{
    editor, empty_file, one_point_footprint, open_footprint, point_at, send_before_the_solve_lands,
    solve_owed,
};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::keymap::AppCommandId;
use crate::library::messages::FootprintEditorMsg;
use crate::test_scope::OwnLines;

/// A sketch of two Points joined by a Line, and a Circle round the first.
struct Sketched {
    footprint: Footprint,
    start: SketchEntityId,
    end: SketchEntityId,
    line: SketchEntityId,
    circle: SketchEntityId,
}

fn sketched() -> Sketched {
    let (mut footprint, start) = one_point_footprint("F");
    let [end, line, circle] = [(); 3].map(|()| SketchEntityId::new());
    let sketch = footprint.sketch.as_mut().expect("a sketch");
    let plane = sketch.planes[0].id;
    let round_start = EntityKind::Circle {
        center: start,
        radius: 1.0,
    };
    for (id, kind) in [
        (end, EntityKind::Point { x: 4.0, y: 0.0 }),
        (line, EntityKind::Line { start, end }),
        (circle, round_start),
    ] {
        sketch.entities.push(Entity::new(id, plane, kind));
    }
    Sketched {
        footprint,
        start,
        end,
        line,
        circle,
    }
}

fn open(dir: &Path, footprint: &Footprint) -> (Signex, PathBuf) {
    let file = FootprintFile::from_footprint(footprint.clone());
    open_footprint(dir, "f.snxfpt", &file)
}

/// Run the move by (1, 2) mm from operands as the window does; its solve is
/// left out.
fn run_move(app: &mut Signex, path: &Path, entity: &str) -> CommandOutcome {
    let command = AppCommandId::new("footprint_sketch_move").expect("a catalog id");
    let document = format!("document={}", path.display());
    let entity = format!("entity={entity}");
    let operands = [document.as_str(), entity.as_str(), "by=1,2"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_operands(&command, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The sketch, the undo steps, whether the file is unsaved and whether a
/// solve is owed.
fn state_of(app: &Signex, path: &Path) -> (Option<SketchData>, usize, bool, bool) {
    let editor = editor(app, path);
    (
        editor.primitive().sketch.clone(),
        editor.draft.history.undo_len(),
        editor.is_dirty(),
        solve_owed(editor),
    )
}

#[test]
fn a_named_point_and_a_named_line_move_as_the_editors_own_tick_moves_them() {
    let made = sketched();
    let (dx, dy) = (1.0, 2.0);
    let (start, line) = (made.start, made.line);
    for (id, tick, end) in [
        (
            start,
            FootprintEditorMsg::SketchMovePoint { id: start, dx, dy },
            (4.0, 0.0),
        ),
        (
            line,
            FootprintEditorMsg::SketchMoveLine { id: line, dx, dy },
            (4.0 + dx, dy),
        ),
    ] {
        let dirs = [(); 2].map(|()| tempfile::tempdir().expect("tempdir"));
        let (mut by_tick, tick_path) = open(dirs[0].path(), &made.footprint);
        send_before_the_solve_lands(&mut by_tick, &tick_path, tick);
        let (mut by_command, path) = open(dirs[1].path(), &made.footprint);

        let outcome = run_move(&mut by_command, &path, &id.to_string());

        assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
        assert_eq!(state_of(&by_command, &path), state_of(&by_tick, &tick_path));
        let moved = editor(&by_command, &path);
        assert_eq!(point_at(moved, start), (dx, dy));
        assert_eq!(point_at(moved, made.end), end);
        assert!(solve_owed(moved), "its solve is owed");
    }
}

#[test]
fn an_entity_that_cannot_be_dragged_is_refused_and_nothing_changes() {
    let made = sketched();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), &made.footprint);
    let before = state_of(&app, &path);
    let (circle, unknown) = (made.circle, uuid::Uuid::from_u128(0xBAD));
    for (entity, reason) in [
        (
            "P1".to_string(),
            "`entity` is the id of a sketch Point or Line".to_string(),
        ),
        (
            unknown.to_string(),
            format!("the footprint's sketch has no entity {unknown}"),
        ),
        (
            circle.to_string(),
            format!("entity {circle} is not a Point or a Line; only those are dragged"),
        ),
    ] {
        assert_eq!(refusal(run_move(&mut app, &path, &entity)), reason);
    }
    assert_eq!(state_of(&app, &path), before);
}

#[test]
fn a_footprint_without_a_sketch_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open_footprint(dir.path(), "f.snxfpt", &empty_file());

    let reason = refusal(run_move(&mut app, &path, &uuid::Uuid::nil().to_string()));

    assert_eq!(reason, "the footprint has no sketch");
}

/// Who holds the footprint is said before what is wrong with the call, and
/// a call with nothing wrong moves nothing either.
#[test]
fn a_held_footprint_says_so_first_and_moves_nothing() {
    let made = sketched();
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, path) = open(dir.path(), &made.footprint);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    let before = state_of(&app, &path);

    for entity in ["P1".to_string(), made.start.to_string()] {
        let reason = refusal(run_move(&mut app, &path, &entity));
        assert!(reason.contains(HELD_REASON), "{entity}: {reason}");
    }

    assert_eq!(state_of(&app, &path), before);
}

/// A sheet named as the `document` is refused, and the typing run on it ends:
/// what is typed next is an undo step of its own.
#[test]
fn a_sheet_named_as_the_document_is_refused_and_its_typing_run_ends() {
    let made = sketched();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), &made.footprint);
    let sheet = dir.path().join("s.snxsch");
    add_sheet_with(&mut app, &sheet, sheet_with_net("R1", "N", &[]));
    let typed = |app: &mut Signex, value: &str| {
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("its engine");
        let command = Command::SetSymbolField {
            symbol_id: engine.document().symbols[0].uuid,
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).expect("it is typed").changed);
        engine.undo_position()
    };
    let begun = typed(&mut app, "R");
    assert_eq!(typed(&mut app, "RC"), begun, "one typing run");
    let before = state_of(&app, &path);

    let reason = refusal(run_move(&mut app, &sheet, &made.start.to_string()));

    assert!(
        reason.starts_with("the command acts on a footprint, and ")
            && reason.ends_with(" is a schematic"),
        "{reason}"
    );
    assert_eq!(state_of(&app, &path), before);
    assert_eq!(typed(&mut app, "RC0"), begun + 1, "a step of its own");
}

/// A non-finite offset does not parse as `by`; the line naming the
/// footprint follows the pseudolocale, so no English text is left in it.
#[test]
fn a_drag_that_did_not_run_is_said_in_the_ui_language() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let xa = LanguagePref::Locale("en-XA".into());
    app.ui_state.i18n = std::sync::Arc::new(I18n::new(&xa));
    let path = std::path::PathBuf::from("drag-not-run-3806.snxfpt");
    let tick = FootprintEditorMsg::SketchMovePoint {
        id: SketchEntityId(uuid::Uuid::now_v7()),
        dx: f64::NAN,
        dy: 0.0,
    };
    let caught = OwnLines::begin();

    let _ = app.handle_sketch_drag_ticked(path, tick);

    let said = caught.lines();
    let lines: Vec<&str> = (said.iter().map(|entry| entry.message.as_str()))
        .filter(|message| message.contains("drag-not-run-3806"))
        .collect();
    assert!(!lines.is_empty(), "Messages names the footprint: {said:?}");
    assert!(
        lines.iter().all(|line| !line.contains("the drag on")),
        "the line follows the UI language: {lines:?}"
    );
}
