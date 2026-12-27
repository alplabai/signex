//! The core half of a command client's step (#2704, inventory row 8): what a
//! step that cannot land leaves behind, and what one that lands returns. The
//! projected behaviour is pinned by `command/agent_edits/single_tests.rs`,
//! `group_run_tests.rs` and `command/agent_edit_cross_sheet_tests.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_engine::{Command, EngineError};
use signex_types::schematic::{NoConnect, Point};

use super::step::StepLanding;
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::core::event::CoreEvent;
use crate::app::core::origin::Origin;
use crate::app::edit_tail_seam_tests::messages::{crossing_sheet, kept_move};
use crate::app::handlers::editing_commands::net_color_driver as fixture;

const FILES: [&str; 3] = ["a.snxsch", "b.snxsch", "c.snxsch"];

fn place() -> Command {
    Command::PlaceNoConnect {
        no_connect: NoConnect {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(40.0, 40.0),
        },
    }
}

/// `a` active with one unsaved edit of the person's, `b` and `c` open and
/// clean.
fn three_sheets() -> Signex {
    let mut app = app_with(&[("c.snxsch", 102), ("b.snxsch", 101), ("a.snxsch", 100)]);
    assert!(app.apply_engine_command(place(), true, true));
    app
}

fn execute_on(app: &mut Signex, file: &str, command: Command) {
    let engine = (app.document_state.engines.get_mut(&path(file))).expect("an open sheet");
    assert!(engine.execute(command).expect("the edit runs").changed);
}

/// What a step that did not land must leave as it was: the document, whether
/// there is a step to undo or redo, no open transaction, and the dirty mark.
fn held(app: &Signex, file: &str) -> (serde_json::Value, bool, bool, bool, bool) {
    let engine = &app.document_state.engines[&path(file)];
    (
        serde_json::to_value(engine.document()).expect("a sheet serialises"),
        engine.can_undo(),
        engine.can_redo(),
        engine.in_transaction(),
        app.document_state.is_document_dirty(&path(file)),
    )
}

fn changed_paths(events: &[CoreEvent]) -> Vec<PathBuf> {
    (events.iter())
        .filter_map(|event| match event {
            CoreEvent::DocumentChanged(changed) => Some(changed.path.clone()),
            CoreEvent::Notice(_) => None,
        })
        .collect()
}

/// One sheet of several fails to commit after another landed: the landed ones
/// are taken back and the rest rolled back, so each sheet holds what it held,
/// the person's own unsaved edit included. Reached by calling the commit
/// itself: `land_step` asks every engine first.
#[test]
fn a_commit_that_fails_on_a_later_sheet_takes_the_landed_ones_back() {
    let sheets = FILES.map(path);
    for (failing, landed) in [(1, &sheets[..1]), (2, &sheets[..2])] {
        let mut app = three_sheets();
        let before = FILES.map(|file| held(&app, file));
        assert!(before[0].1 && before[0].4, "a has an unsaved edit");
        app.document_state.begin_sheets(&sheets).expect("all begin");
        for file in FILES {
            execute_on(&mut app, file, place());
        }
        (app.document_state.engines.get_mut(&sheets[failing]))
            .expect("open")
            .fail_transaction();

        let group = app.mint_undo_group();
        let refused = (app.document_state.commit_sheets(&sheets, group)).expect_err("it fails");

        assert_eq!(refused.reason, EngineError::TransactionFailed.to_string());
        assert!(refused.after_ready);
        assert_eq!(FILES.map(|file| held(&app, file)), before);
        assert!(app.document_state.agent_edits.target.is_none());
        // Their revision moved: the screen follows.
        assert_eq!(changed_paths(&refused.events), landed);
        assert_eq!(refused.events.len(), landed.len(), "and no notice");
        // The person's edit is the one step left on a's undo stack.
        let a = (app.document_state.engines.get_mut(&sheets[0])).expect("open");
        assert!(a.undo().expect("it undoes").is_some());
        assert!(a.document().no_connects.is_empty());
        assert!(!a.can_undo());
    }
}

/// A sheet that cannot begin takes back the ones begun before it, and the
/// reason names it.
#[test]
fn a_sheet_that_cannot_begin_leaves_no_transaction_open() {
    let mut app = three_sheets();
    let sheets = [path("a.snxsch"), path("gone.snxsch")];
    let refused = (app.document_state.begin_sheets(&sheets)).expect_err("gone is not open");
    let gone = path("gone.snxsch");
    assert_eq!(
        refused,
        format!("gone.snxsch: {} is not loaded", gone.display())
    );
    assert!(!app.document_state.engines[&sheets[0]].in_transaction());
}

/// What the engine held back is said with a step that asks for it, before the
/// change; else it stays with the engine, as whole sheets landed by a revert
/// or a restore leave it.
#[test]
fn a_landed_step_says_the_held_notices_only_when_asked() {
    for says_notices in [true, false] {
        let (doc, part) = crossing_sheet("TP1");
        let mut app = app_with(&[]);
        let sheet = path("a.snxsch");
        fixture::add_sheet_with(&mut app, &sheet, doc);
        let sheets = [sheet.clone()];
        app.document_state.begin_sheets(&sheets).expect("it begins");
        execute_on(&mut app, "a.snxsch", kept_move(part));

        let landed = (app.document_state)
            .land_step(StepLanding {
                sheets: &sheets,
                owed: HashMap::new(),
                label: "Command client: x".to_string(),
                origin: &Origin::Person,
                says_notices,
            })
            .expect("it lands");

        assert_eq!(landed.changed, sheets);
        assert_eq!(changed_paths(&landed.events), sheets);
        assert!(matches!(
            landed.events.last(),
            Some(CoreEvent::DocumentChanged(_))
        ));
        assert_eq!(landed.events.len() > 1, says_notices, "{:?}", landed.events);
        let engine = (app.document_state.engines.get_mut(&sheet)).expect("open");
        assert_eq!(engine.take_notices().is_empty(), says_notices);
        let label = app.document_state.agent_edits.labels.get(&landed.group);
        assert_eq!(label.map(String::as_str), Some("Command client: x"));
    }
}
