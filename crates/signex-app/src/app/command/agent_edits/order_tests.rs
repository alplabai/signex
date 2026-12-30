//! Rows 3 and 7 of the ADR-0006 command inventory (#2704): which reason an
//! edit list is refused with first when several hold, that nothing of the
//! person's lands before it, and what a `revert` says of a typed value it
//! drops.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::{Command, Engine, EngineNotice, UndoGroupId};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{FillType, Point, SchDrawing, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::super::{CommandArgs, CommandOutcome};
use super::revert::take_back_on_sheet;
use crate::app::Signex;
use crate::app::command::agent_edit_cross_sheet_tests::{kid, run, top, two_sheets};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::diagnostics::recent_entries;
use crate::keymap::AppCommandId;

const READ_ONLY: &str = "is read-only";
const STALE: &str = "the document changed since revision";

/// What stands in the way of a list on one sheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bars {
    read_only: bool,
    leased: bool,
    stale: bool,
}

const ALL: Bars = Bars {
    read_only: true,
    leased: true,
    stale: true,
};
const LEASED: Bars = Bars {
    read_only: false,
    ..ALL
};
const STALE_ONLY: Bars = Bars {
    leased: false,
    ..LEASED
};
const NONE: Bars = Bars {
    stale: false,
    ..STALE_ONLY
};

/// The project's two sheets behind `bars` (its top sheet's, its child's).
fn barred(dir: &tempfile::TempDir, bars: [Bars; 2]) -> Signex {
    let (host, book) = holder_host();
    let mut app = two_sheets(dir).with_extensions(host);
    for (sheet, bars) in [top(dir), kid(dir)].iter().zip(bars) {
        if bars.read_only {
            let mut document = app.document_state.engines[sheet].document().clone();
            document.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = Engine::new(document).expect("engine");
            app.document_state.engines.insert(sheet.clone(), engine);
        }
        if bars.leased {
            hold(&book, sheet);
        }
    }
    app
}

fn junction(sheet: &Path) -> Value {
    json!({"id": "place_junction", "args": {"at": [20, 20], "document": sheet.display().to_string()}})
}

/// `apply_edits` on the top sheet; a stale sheet's expected revision is one
/// it is not at.
fn apply(
    app: &mut Signex,
    dir: &tempfile::TempDir,
    bars: [Bars; 2],
    edits: &[Value],
) -> CommandOutcome {
    let revision = |sheet: &PathBuf, bars: Bars| {
        app.document_state.engines[sheet].revision() + u64::from(bars.stale)
    };
    let (top, kid) = (top(dir), kid(dir));
    let mut operands = vec![
        format!("document={}", top.display()),
        format!("expect_revision={}", revision(&top, bars[0])),
        format!("edits={}", Value::from(edits)),
    ];
    if !edits.is_empty() {
        let others = json!({ kid.display().to_string(): revision(&kid, bars[1]) });
        operands.push(format!("expect_revisions={others}"));
    }
    run(app, "apply_edits", &operands)
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The Messages lines since the entry `last`. Every line counts, so it needs
/// the process of its own that nextest gives a test.
fn lines_since(last: Option<u64>) -> Vec<String> {
    (recent_entries().into_iter())
        .filter(|entry| last.is_none_or(|last| entry.id > last))
        .map(|entry| entry.message)
        .collect()
}

fn newest_line() -> Option<u64> {
    recent_entries().last().map(|entry| entry.id)
}

/// Sheet by sheet, the call's own first whatever the edits' order: read-only,
/// the lease, then the revision. A refused list opens no transaction, changes
/// no sheet and lands nothing the person was typing.
#[test]
fn a_list_names_read_only_the_lease_then_the_revision_of_its_own_sheet_first() {
    let cases = [
        ([ALL, ALL], READ_ONLY, "top.snxsch", 1),
        ([LEASED, ALL], HELD_REASON, "", 1),
        ([STALE_ONLY, ALL], STALE, "", 0),
        ([NONE, ALL], READ_ONLY, "child.snxsch", 1),
        ([NONE, LEASED], HELD_REASON, "", 1),
        ([NONE, STALE_ONLY], STALE, "child.snxsch: ", 0),
    ];
    for (bars, expected, names, said) in cases {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = barred(&dir, bars);
        let (top, kid) = (top(&dir), kid(&dir));
        let at = |app: &Signex| [&top, &kid].map(|s| app.document_state.engines[s].revision());
        let before = at(&app);
        let last = newest_line();

        let outcome = apply(&mut app, &dir, bars, &[junction(&kid), junction(&top)]);

        let reason = refusal(outcome);
        assert!(reason.contains(expected), "{bars:?}: {reason}");
        assert!(reason.contains(names), "{bars:?}: {reason}");
        let lines = lines_since(last);
        assert_eq!(lines.len(), said, "{bars:?}: {lines:?}");
        assert_eq!(at(&app), before, "{bars:?}");
        for sheet in [&top, &kid] {
            assert!(!app.document_state.engines[sheet].in_transaction());
        }
        assert!(app.agent.drafts_landed.is_none(), "{bars:?}");
    }
}

/// The call's own sheet is checked when no edit touches it, and when the list
/// is empty; an empty list is answered only after, and lands no draft.
#[test]
fn the_calls_own_sheet_is_checked_for_a_list_that_does_not_touch_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let edits = [junction(&kid(&dir))];
    for (bars, expected) in [(ALL, READ_ONLY), (LEASED, HELD_REASON), (STALE_ONLY, STALE)] {
        for edits in [&edits[..], &[]] {
            let bars = [bars, NONE];
            let mut app = barred(&dir, bars);
            let reason = refusal(apply(&mut app, &dir, bars, edits));
            assert!(reason.contains(expected), "{bars:?}: {reason}");
        }
    }

    let mut app = barred(&dir, [NONE, NONE]);
    let revision = app.document_state.engines[&top(&dir)].revision();
    let CommandOutcome::Answered(answer) = apply(&mut app, &dir, [NONE, NONE], &[]) else {
        panic!("an empty list is answered");
    };
    // An empty list answers `edit_steps: []` (#4208).
    assert_eq!(
        answer,
        json!({"changed": false, "revision": revision, "group": null, "edits": 0, "results": [], "edit_steps": []})
    );
    assert!(app.agent.drafts_landed.is_none());

    let landed = apply(&mut app, &dir, [NONE, NONE], &edits);
    assert!(matches!(landed, CommandOutcome::Answered(_)), "{landed:?}");
    assert!(app.agent.drafts_landed.is_some(), "a list that runs does");
}

/// The client's step unlocked a rectangle and the person types into it. Taking
/// the step back locks the rectangle again, so the typed value is refused after
/// the step went: the sheet still counts as taken back, and its dirty mark
/// follows. No engine step fails before it moved the sheet, so this is the
/// failing entry a test can make.
#[test]
fn a_take_back_that_fails_after_the_sheet_moved_reports_the_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = two_sheets(&dir);
    let top = top(&dir);
    let id = Uuid::from_u128(0x2704_0007);
    let rect = |width: f64, locked: bool| SchDrawing::Rect {
        uuid: id,
        start: Point::new(10.0, 10.0),
        end: Point::new(10.0 + width, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked,
    };
    let mut document = app.document_state.engines[&top].document().clone();
    document.drawings = vec![rect(20.0, true)];
    let mut engine = Engine::new(document).expect("engine");
    // A new engine has no save point, and without one the sheet is never clean.
    engine.mark_saved();
    let group = app.document_state.mint_undo_group();
    engine.begin_transaction().expect("it begins");
    let item = SelectedItem::new(id, SelectedKind::Drawing);
    let unlock = Command::SetItemLocked {
        item,
        locked: false,
    };
    assert!(engine.execute(unlock).expect("it unlocks").changed);
    engine.commit_transaction(Some(group)).expect("it lands");
    let typed = engine.preview_drawing(rect(35.0, false)).expect("shown");
    assert!(typed.changed);
    app.document_state.engines.insert(top.clone(), engine);
    app.document_state.sync_history_dirty(&top);
    assert!(app.document_state.is_document_dirty(&top));

    let (taken, failure) = take_back_on_sheet(&mut app, &top, group);

    let failure = failure.expect("the typed value is refused");
    assert!(failure.contains("is locked"), "{failure}");
    let (sheet, revision, patch) = taken.expect("the sheet went back");
    let engine = &app.document_state.engines[&top];
    assert_eq!((&sheet, revision), (&top, engine.revision()));
    assert_eq!(engine.document().drawings, [rect(20.0, true)]);
    app.after_sheet_change(&sheet, patch.expect("a sheet has a patch"));
    assert!(!app.document_state.is_document_dirty(&top));
}

/// `revert` of the step that drew the rectangle the person is typing into:
/// the typed value goes with it. Messages says so, then names the step.
#[test]
fn a_revert_says_the_typed_value_it_drops_then_the_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = two_sheets(&dir);
    let top = top(&dir);
    let place = AppCommandId::new("draw_rectangle").expect("a valid id");
    let operands = [
        format!("document={}", top.display()),
        "start=50.8,50.8".to_string(),
        "end=60.96,60.96".to_string(),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&place, &refs).expect("operands parse");
    app.agent.serving = true;
    let drawn = app.run_operands(&place, &args).0;
    app.agent.serving = false;
    assert!(matches!(
        drawn,
        CommandOutcome::Ran | CommandOutcome::Answered(_)
    ));
    let sheet = app.document_state.engines.get_mut(&top).expect("open");
    let group: UndoGroupId = sheet.next_undo_group().expect("the client's step");
    let mut typed = sheet.document().drawings.last().expect("drawn").clone();
    let SchDrawing::Rect { end, .. } = &mut typed else {
        panic!("not a rectangle: {typed:?}");
    };
    end.x += 10.16;
    assert!(sheet.preview_drawing(typed).expect("shown").changed);
    let last = newest_line();

    let operands = [
        format!("document={}", top.display()),
        format!("group={}", group.get()),
    ];
    let outcome = run(&mut app, "revert", &operands);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not taken back: {outcome:?}");
    };
    let engine = &app.document_state.engines[&top];
    assert_eq!(
        answer,
        json!({"reverted": true, "group": group.get(), "revision": engine.revision()})
    );
    assert!(engine.document().drawings.is_empty());
    assert!(!app.document_state.undo_groups.contains_key(&group));
    assert!(app.document_state.agent_edits.labels.is_empty());
    let dropped = crate::app::engine_notices::notice_line(
        &app.ui_state.i18n,
        &EngineNotice::TypedDrawingEditDropped,
    );
    let named = format!(
        "Reverted Command client: draw_rectangle on top.snxsch (undo group {})",
        group.get()
    );
    assert_eq!(lines_since(last), [dropped, named]);
}
