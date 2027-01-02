//! #2326: `filter_drc_results` answers in a run that has no window, as a
//! script asks it. #4119: it is a query with its own filter; the person's
//! DRC panel filter, view and selection stay as they were.

use std::collections::BTreeSet;

use pcb_geom::ItemRef;
use serde_json::Value;
use signex_types::pcb::Point;
use uuid::Uuid;

use super::pcb_drc_results_tests::{answer, board_app, document, run, run_drc};
use crate::app::Signex;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{DrcFilterChoice, DrcPanelMsg, PanelMsg};

#[test]
fn the_filter_answers_the_rows_without_a_window() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let command = AppCommandId::new("filter_drc_results").expect("a catalog id");
    let board = document(&path);
    let args = CommandArgs::parse_operands(&command, &[board.as_str(), "rule=builtin::short"])
        .expect("operands parse");

    let (outcome, _task) = app.run_headless_command_in_test(&command, args);

    let got = answer(outcome);
    assert_eq!(got["ran"], true, "{got}");
    assert_eq!(got["violations"], 2, "{got}");
    assert_eq!(got["rows"].as_array().map(Vec::len), Some(1), "{got}");
    assert_eq!(got["rows"][0]["rule"], "builtin::short");
}

/// The DRC panel's rule filter, picked by the person.
fn pick_rule(app: &mut Signex, rule: &str) {
    let msg = DrcPanelMsg::FilterPicked(DrcFilterChoice::Rule(Some(rule.into())));
    let _ = app.update(crate::app::Message::Dock(DockMessage::Panel(
        PanelMsg::Drc(msg),
    )));
}

fn selected(app: &Signex) -> BTreeSet<ItemRef> {
    app.interaction_state
        .pcb_selection
        .selection()
        .items()
        .collect()
}

/// `filter_drc_results` of `board` with `rule`, run headless.
fn headless_filter(app: &mut Signex, board: &str, rule: &str) -> Value {
    let command = AppCommandId::new("filter_drc_results").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &[board, rule]).expect("operands parse");
    answer(app.run_headless_command_in_test(&command, args).0)
}

/// #4119: filtering the board in view answers with the call's filter and
/// leaves the person's panel filter, and the rows the panel shows, alone.
#[test]
fn the_filter_of_a_call_leaves_the_panel_filter_as_it_was() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    pick_rule(&mut app, "builtin::short");
    let before = app.interaction_state.pcb_drc_filter.clone();

    let got = answer(run(
        &mut app,
        "filter_drc_results",
        &[&document(&path), "rule=all"],
    ));

    assert_eq!(got["rows"].as_array().map(Vec::len), Some(2), "{got}");
    assert_eq!(got["violations"], 2, "the total beside the rows: {got}");
    assert_eq!(app.interaction_state.pcb_drc_filter, before);
    let panel = app.pcb_drc_panel().expect("a board in view");
    assert_eq!(panel.filter.rule.as_deref(), Some("builtin::short"));
    let shown = app.drc_results_json();
    assert_eq!(shown["rows"].as_array().map(Vec::len), Some(1), "{shown}");
}

/// #4119: board A in view with a filter and a selection; board B open
/// behind it with other findings and another origin. Filtering B answers
/// B's rows and places as a headless call on B does, and A's filter, tab
/// and selection are unchanged.
#[test]
fn filtering_another_board_leaves_the_board_in_views_filter_tab_and_selection() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a) = board_app(&dir);
    let b = dir.path().join("b.snxpcb");
    let mut other = super::pcb_drc_results_tests::board();
    // GND and VCC only: one clearance, no short.
    other.segments.truncate(2);
    other.options.origin.at = Point::new(0.0, 60.0);
    app.open_pcb_tab_behind(b.clone(), "b".into(), other);
    let command = AppCommandId::new("run_drc").expect("a catalog id");
    let named = document(&b);
    let args = CommandArgs::parse_operands(&command, &[named.as_str()]).expect("operands parse");
    let (outcome, task) = app.run_operands(&command, &args);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    crate::app::handlers::menu::export::settle(&mut app, task);
    assert!(app.drc_run_for(&b).is_some(), "B's run is kept");
    assert_eq!(app.active_tab_path().as_deref(), Some(a.as_path()));
    pick_rule(&mut app, "builtin::short");
    app.select_pcb_items(&[ItemRef::Track(Uuid::from_u128(0x2001))]);
    let filter = app.interaction_state.pcb_drc_filter.clone();
    let selection = selected(&app);
    assert!(!selection.is_empty(), "A has a selection to keep");

    let got = answer(run(
        &mut app,
        "filter_drc_results",
        &[&named, "rule=builtin::clearance"],
    ));

    assert_eq!(got["ran"], true, "{got}");
    assert_eq!(got["violations"], 1, "{got}");
    assert_eq!(got["rows"].as_array().map(Vec::len), Some(1), "{got}");
    assert_eq!(got["rows"][0]["rule"], "builtin::clearance");
    // B's origin, not A's: stored y 0.175 is 59.825 mm above (0, 60).
    assert_eq!(got["rows"][0]["at_mm"][1], "59.825", "{got}");
    let headless = headless_filter(&mut app, &named, "rule=builtin::clearance");
    assert_eq!(got, headless, "the window and a headless call agree");
    assert_eq!(app.interaction_state.pcb_drc_filter, filter);
    assert_eq!(app.active_tab_path().as_deref(), Some(a.as_path()));
    assert_eq!(selected(&app), selection);
}
