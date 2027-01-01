//! #4138, #4139: the answers of edits whose checks start from kept ones, run
//! on several workers and land in any order. After each edit the kept report
//! is compared whole with a new check of the same board.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_drc::{CheckScope, FullCheck, ViolationKind};
use signex_drc_dsl::hermetic::check_report_in_memory;
use signex_engine::pcb::{BoardCommand, BoardItem};
use signex_types::check::CheckReport;
use signex_types::pcb::Point;
use uuid::Uuid;

use super::drc_answer_tests::{answered, board, landed, open, pad, route_dispatched, track};
use crate::app::command::copper_findings::panicking_check;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The part whose pad P1.1 holds net A's track.
const P1: Uuid = Uuid::from_u128(0x101);
/// The part whose pad P3.1 is net B's, with no track on it.
const P3: Uuid = Uuid::from_u128(0x103);
const POUR: Uuid = Uuid::from_u128(4001);

/// Net A's pads P1 at (0, 0) and P2 at (10, 0) joined by a track, net B's
/// track from (5, 1) to (5, 5), clear of it, net B's pad P3 at (5, 6), and a
/// net C pour over them all. P1 moved up drags net A's track across net B's.
fn poured_board() -> Value {
    let joined = track(10, (0.0, 0.0), (10.0, 0.0), 1);
    let mut poured = board(vec![joined, track(11, (5.0, 1.0), (5.0, 5.0), 2)]);
    let parts = poured["footprints"].as_array_mut().expect("parts");
    parts.push(pad(3, 5.0, 6.0, (2, "B")));
    let outline = [(-3.0, -3.0), (14.0, -3.0), (14.0, 12.0), (-3.0, 12.0)];
    poured["zones"] = json!([{
        "uuid": POUR, "net": 3, "layer": "TopCopper", "fill_type": "pour", "clearance": 0.3,
        "outline": outline.map(|(x, y)| json!({"x": x, "y": y})),
    }]);
    poured
}

fn move_operands(app: &Signex, path: &Path, part: Uuid, x: f64, y: f64) -> Vec<String> {
    let origin = app.document_state.pcb_board(path).unwrap().options.origin;
    let at = origin.to_user(Point::new(x, y));
    vec![
        format!("document={}", path.display()),
        format!("id={part}"),
        format!("at={},{}", at.x, at.y),
    ]
}

/// `part` moved to (`x`, `y`), through to its answer.
fn move_part(app: &mut Signex, path: &Path, part: Uuid, x: f64, y: f64) -> Value {
    let operands = move_operands(app, path, part, x, y);
    answered(app, "set_footprint_position", &operands)
}

fn move_p1(app: &mut Signex, path: &Path, x: f64, y: f64) -> Value {
    move_part(app, path, P1, x, y)
}

/// P1's move to (`x`, `y`), stopped before its check runs.
fn move_dispatched(app: &mut Signex, path: &Path, x: f64, y: f64) -> (u64, Task<Message>) {
    let operands = move_operands(app, path, P1, x, y);
    dispatched(app, "set_footprint_position", &operands)
}

/// `id` run with `operands` as an agent's request, stopped before its check
/// runs.
fn dispatched(app: &mut Signex, id: &str, operands: &[String]) -> (u64, Task<Message>) {
    let command = AppCommandId::new(id).unwrap();
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let agent = crate::app::agent::Origin::agent(Some(4242));
    match app.with_origin(agent, |app| app.run_operands(&command, &args)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (other, _) => panic!("{id} waits for its check: {other:?}"),
    }
}

/// How many times a check asks whether to stop when nothing stops it: P1's
/// move to (`x`, `y`) on a board just opened, landed.
fn plain_asks(x: f64, y: f64) -> usize {
    let (_dir, mut app, path) = opened();
    let (ticket, task) = move_dispatched(&mut app, &path, x, y);
    let stop = app.copper_check_stop(ticket).expect("its check is owed");
    landed(&mut app, ticket, task);
    assert!(!stop.was_stopped());
    stop.asked()
}

/// The report of a new check of the board at `path`, with nothing kept.
fn in_full(app: &Signex, path: &Path) -> CheckReport {
    let board = app.document_state.pcb_board(path).unwrap();
    let (rules, _) = app.board_design_rules(path, board).expect("rules");
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    check_report_in_memory(board, &rules, &name, &*en_us, &signex_drc::OneWorker).expect("a report")
}

/// Asserts that the newest kept check is of the board at `path` as it is
/// now, with the report of a check in full; how much of it ran.
fn newest_is_in_full(app: &Signex, path: &Path) -> CheckScope {
    let kept = app.document_state.edit_checks.of(path);
    assert!(*kept[0].report() == in_full(app, path));
    kept[0].scope()
}

fn has_short(report: &CheckReport) -> bool {
    (report.findings.iter()).any(|finding| finding.rule == ViolationKind::Short.rule_id())
}

fn opened() -> (tempfile::TempDir, Signex, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (app, path) = open(dir.path(), poured_board());
    (dir, app, path)
}

/// Two moves wait for their checks and the second's lands first: it is
/// answered, the first's answer is stale and leaves the kept checks alone.
#[test]
fn two_checks_that_land_in_reverse_order_answer_each_for_its_own_board() {
    let (_dir, mut app, path) = opened();
    // Along the track, so the second move still drags all of it.
    let (first, first_task) = move_dispatched(&mut app, &path, -1.0, 0.0);
    let (second, second_task) = move_dispatched(&mut app, &path, 0.0, 6.0);

    let answer = landed(&mut app, second, second_task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
    newest_is_in_full(&app, &path);
    let kept = app.document_state.edit_checks.of(&path);
    assert!(has_short(kept[0].report()), "net A's track crosses net B's");

    let stale = landed(&mut app, first, first_task);
    let why = "the board changed before the check finished";
    assert_eq!(stale["drc_reason"], why, "{stale}");
    let now = app.document_state.edit_checks.of(&path);
    assert_eq!(now.len(), kept.len());
    for (now, kept) in now.iter().zip(&kept) {
        assert!(Arc::ptr_eq(now, kept), "an old check replaced a newer one");
    }
}

/// #4300: a newer edit of the board stops the check of the older one, whose
/// answer is stale. The older check stops before its first step, lands as
/// stale as it did when it ran to its end, and keeps nothing; the newer
/// check runs whole and its answer and report are the ones kept.
#[test]
fn a_check_made_stale_by_a_newer_edit_stops_and_the_newer_one_is_kept() {
    let (_dir, mut app, path) = opened();
    let (first, first_task) = move_dispatched(&mut app, &path, -1.0, 0.0);
    let first_stop = app.copper_check_stop(first).expect("its check is owed");
    let (second, second_task) = move_dispatched(&mut app, &path, 0.0, 6.0);
    let second_stop = app.copper_check_stop(second).expect("its check is owed");

    let stale = landed(&mut app, first, first_task);
    let why = "the board changed before the check finished";
    assert_eq!(stale["drc_reason"], why, "{stale}");
    assert_eq!(stale["drc_coverage"]["reasons"][0]["code"], "board_changed");
    assert!(app.document_state.edit_checks.of(&path).is_empty(), "kept");
    assert_eq!(first_stop.asked(), 1, "it stopped before its first step");

    let answer = landed(&mut app, second, second_task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
    newest_is_in_full(&app, &path);
    let kept = app.document_state.edit_checks.of(&path);
    assert!(has_short(kept[0].report()), "net A's track crosses net B's");
    assert!(!second_stop.was_stopped());
    assert_eq!(second_stop.asked(), plain_asks(0.0, 6.0), "every step");
}

/// #4300 r1: a stale check that runs to its end keeps nothing. An undo
/// before it lands makes it stale and starts no check, so nothing stops
/// it; the kept checks stay as they were. (Before the stop rule
/// `two_checks_that_land_in_reverse_order_answer_each_for_its_own_board`
/// pinned this; there the older check is now stopped at its first step.)
#[test]
fn a_stale_check_that_ran_to_its_end_keeps_nothing() {
    let (_dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, 6.0);
    let kept = app.document_state.edit_checks.of(&path);
    let (ticket, task) = move_dispatched(&mut app, &path, 0.0, 1.0);
    let stop = app.copper_check_stop(ticket).expect("its check is owed");
    assert!(app.document_state.undo_board(&path).expect("undoes"));

    let stale = landed(&mut app, ticket, task);
    let why = "the board changed before the check finished";
    assert_eq!(stale["drc_reason"], why, "{stale}");
    assert!(!stop.was_stopped(), "an undo stops nothing");
    assert!(stop.asked() > 1, "it ran its steps");
    let now = app.document_state.edit_checks.of(&path);
    assert_eq!(now.len(), kept.len());
    for (now, kept) in now.iter().zip(&kept) {
        assert!(Arc::ptr_eq(now, kept), "a stale check replaced a kept one");
    }
}

/// #4300 r1: a dry run moves no revision, so the check it starts does not
/// stop the one owed a real edit of the same board: that one lands whole.
#[test]
fn a_dry_run_does_not_stop_the_check_of_the_edit_before_it() {
    let (_dir, mut app, path) = opened();
    let (first, first_task) = move_dispatched(&mut app, &path, 0.0, 6.0);
    let first_stop = app.copper_check_stop(first).expect("its check is owed");
    let revision = app.document_state.pcb_revisions.get(&path).copied();
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(0.0, 9.0));
    let dry = [
        format!("document={}", path.display()),
        format!("at={},{}", at.x, at.y),
        "net=B".to_string(),
        "dry_run=true".to_string(),
    ];
    let (preview, preview_task) = dispatched(&mut app, "place_board_via", &dry);
    assert_eq!(
        app.document_state.pcb_revisions.get(&path).copied(),
        revision
    );

    let answer = landed(&mut app, first, first_task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
    newest_is_in_full(&app, &path);
    assert!(!first_stop.was_stopped(), "a dry run stops nothing");
    let previewed = landed(&mut app, preview, preview_task);
    assert_eq!(previewed["dry_run"], true, "{previewed}");
}

/// #4300 r1: a check on one board does not stop the check of another open
/// board, also when their revisions differ.
#[test]
fn a_check_on_another_board_does_not_stop_this_one() {
    let (dir, mut app, path) = opened();
    let other = dir.path().join("other.snxpcb");
    let board = serde_json::from_value(poured_board()).unwrap();
    app.open_pcb_tab(other.clone(), "other".into(), board);
    let alone = move_part(&mut app, &other, P3, 5.0, 7.0);
    assert!(
        alone.get("dragged").is_none(),
        "an edit with no check: {alone}"
    );

    let (first, first_task) = move_dispatched(&mut app, &path, 0.0, 6.0);
    let first_stop = app.copper_check_stop(first).expect("its check is owed");
    let (second, second_task) = move_dispatched(&mut app, &other, 0.0, 6.0);
    let revisions = &app.document_state.pcb_revisions;
    assert_ne!(
        revisions.get(&path),
        revisions.get(&other),
        "unlike revisions"
    );

    let answer = landed(&mut app, first, first_task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
    newest_is_in_full(&app, &path);
    assert!(!first_stop.was_stopped(), "another board stops nothing");
    assert_eq!(first_stop.asked(), plain_asks(0.0, 6.0), "it ran whole");
    let answer = landed(&mut app, second, second_task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
}

/// #4300: with no newer edit nothing stops a check: it runs whole.
#[test]
fn a_check_with_no_newer_edit_runs_whole() {
    let (_dir, mut app, path) = opened();
    let (ticket, task) = move_dispatched(&mut app, &path, 0.0, 6.0);
    let stop = app.copper_check_stop(ticket).expect("its check is owed");
    let answer = landed(&mut app, ticket, task);
    assert!(answer.get("drc_reason").is_none(), "{answer}");
    assert!(answer.get("drc_coverage").is_none(), "complete: {answer}");
    newest_is_in_full(&app, &path);
    assert!(stop.asked() > 2, "asked at each of its steps");
}

/// The first edit after opening, and one after a move that dragged no copper
/// and so had no check: the board before is checked with the fills a headless
/// view made of it, not filled again.
#[test]
fn a_board_before_with_no_kept_check_takes_the_fills_its_view_made() {
    let (_dir, mut app, path) = opened();
    app.interaction_state.pcb_ratsnest.run_inline();
    app.sync_pcb_canvas_from_visible_board();
    let newest_from_the_view = |app: &Signex| {
        newest_is_in_full(app, &path);
        let kept = app.document_state.edit_checks.of(&path);
        assert!(kept[0].from_view, "the board after");
        assert!(kept[1].from_view, "the board before");
        kept
    };
    move_p1(&mut app, &path, 0.0, -1.0);
    let first = newest_from_the_view(&app);

    let alone = move_part(&mut app, &path, P3, 5.0, 7.0);
    assert!(alone.get("dragged").is_none(), "{alone}");
    move_p1(&mut app, &path, 0.0, 6.0);
    let second = newest_from_the_view(&app);
    assert!(!Arc::ptr_eq(&second[1], &first[0]), "P3 moved since");

    let held = |app: &Signex| app.interaction_state.pcb_ratsnest.drawn_before().is_some();
    assert!(held(&app), "for the next edit");
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);
    assert!(!held(&app), "the tab is closed");
}

/// After an undo and a redo the board is the moved one again, whose check is
/// kept.
#[test]
fn a_move_after_an_undo_and_a_redo_starts_from_the_redone_boards_check() {
    let (_dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, 6.0);
    let first = app.document_state.edit_checks.of(&path);
    assert!(has_short(first[0].report()), "crosses net B's track");
    assert!(app.document_state.undo_board(&path).expect("undoes"));
    assert!(app.document_state.redo_board(&path).expect("redoes"));

    move_p1(&mut app, &path, 0.0, 1.0);
    assert_eq!(newest_is_in_full(&app, &path), CheckScope::Local);
    let second = app.document_state.edit_checks.of(&path);
    assert!(Arc::ptr_eq(&second[1], &first[0]), "no second check of it");
    assert!(!has_short(second[0].report()), "the short is gone");
}

#[test]
fn a_board_closed_and_opened_again_is_checked_in_full() {
    let (_dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, 6.0);
    let moved = app.document_state.pcb_board(&path).unwrap().clone();
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);
    app.open_pcb_tab(path.clone(), "board".into(), moved);

    move_p1(&mut app, &path, 0.0, 1.0);
    newest_is_in_full(&app, &path);
    let kept = app.document_state.edit_checks.of(&path);
    let full = CheckScope::Full(FullCheck::NoEarlier);
    assert_eq!(kept[1].scope(), full, "the board before");
}

/// A Save As or a rename: a report names its board's path, so the board at
/// its new path is checked in full and its report names that one.
#[test]
fn a_renamed_board_is_checked_in_full_under_its_new_path() {
    let (dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, 6.0);
    let renamed = dir.path().join("renamed.snxpcb");
    app.rekey_document(&path, &renamed);
    assert!(app.document_state.edit_checks.of(&path).is_empty());

    move_p1(&mut app, &renamed, 0.0, 1.0);
    newest_is_in_full(&app, &renamed);
    let kept = app.document_state.edit_checks.of(&renamed);
    let full = CheckScope::Full(FullCheck::NoEarlier);
    assert_eq!(kept[1].scope(), full, "the board before");
}

/// The board's clearance goes from 0.2 mm to 2 mm between two moves: no
/// finding of the old rule is carried over.
#[test]
fn a_changed_rule_checks_the_next_move_against_itself() {
    let (_dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, -1.0);
    let few = (app.document_state.edit_checks.of(&path))[0]
        .report()
        .findings
        .len();
    let mut setup = (app.document_state.pcb_board(&path).unwrap().setup.clone()).expect("a setup");
    setup.clearance = 2.0;
    let wider = BoardCommand::SetBoardSetup {
        setup: Some(Box::new(setup)),
    };
    (app.document_state.execute_board(&path, vec![wider], None)).expect("the rule changes");

    move_p1(&mut app, &path, 0.0, 0.0);
    newest_is_in_full(&app, &path);
    let kept = app.document_state.edit_checks.of(&path);
    assert_eq!(kept[1].scope(), CheckScope::Full(FullCheck::Rules));
    assert!(kept[0].report().findings.len() > few, "the wider rule");
}

/// Net C's pour hatched finer than a fill draws, or whole again, and
/// shelved or not.
fn set_pour(app: &mut Signex, path: &Path, too_fine: bool, shelved: bool) {
    let mut pour = app.document_state.pcb_board(path).unwrap().zones[0].clone();
    let mut fields = serde_json::to_value(&pour).expect("a zone");
    fields["shelved"] = json!(shelved);
    fields["fill_mode"] = json!(if too_fine { "hatched" } else { "solid" });
    fields["hatch_width"] = json!(0.000_001);
    fields["hatch_gap"] = json!(0.000_001);
    pour = serde_json::from_value(fields).expect("a zone");
    let items = vec![BoardItem::Zone(pour)];
    let edit = BoardCommand::ReplaceItems { items };
    (app.document_state.execute_board(path, vec![edit], None)).expect("the pour changes");
}

/// A net-B via at (`x`, 9), through to its answer.
fn place_via(app: &mut Signex, path: &Path, x: f64) -> Value {
    let origin = app.document_state.pcb_board(path).unwrap().options.origin;
    let at = origin.to_user(Point::new(x, 9.0));
    let operands = [
        format!("document={}", path.display()),
        format!("at={},{}", at.x, at.y),
        "net=B".to_string(),
    ];
    answered(app, "place_board_via", &operands)
}

/// With a complete check kept, a pour that now fails to fill still makes the
/// answer incomplete, and that check is not kept; shelved, or whole again,
/// the answer is complete and the report the one of a check in full.
#[test]
fn a_kept_check_never_hides_a_pour_that_now_fails() {
    let (_dir, mut app, path) = opened();
    let clean = place_via(&mut app, &path, 0.0);
    assert_eq!(clean["drc"], json!([]), "{clean}");
    let whole = app.document_state.edit_checks.of(&path);

    set_pour(&mut app, &path, true, false);
    for x in [1.5, 3.0] {
        let failed = place_via(&mut app, &path, x);
        assert_eq!(failed.get("drc"), Some(&Value::Null), "{failed}");
        assert_eq!(failed["drc_coverage"]["status"], "incomplete", "{failed}");
        let kept = app.document_state.edit_checks.of(&path);
        assert!(Arc::ptr_eq(&kept[0], &whole[0]), "only the complete one");
    }

    for (shelved, x) in [(true, 6.0), (false, 7.5)] {
        set_pour(&mut app, &path, shelved, shelved);
        let answer = place_via(&mut app, &path, x);
        assert_eq!(answer["drc"], json!([]), "shelved {shelved}: {answer}");
        newest_is_in_full(&app, &path);
    }
}

/// A route whose check starts from a kept one lists the short its copper
/// makes, as one with nothing kept does.
#[test]
fn a_route_with_a_kept_check_lists_what_one_without_lists() {
    let shorts = |keep: bool| {
        let dir = tempfile::tempdir().unwrap();
        let across = track(11, (5.0, -3.0), (5.0, 3.0), 2);
        let (mut app, path) = open(dir.path(), board(vec![across]));
        place_via(&mut app, &path, 0.0);
        if !keep {
            app.document_state.forget_edit_checks(&path);
        }
        let (ticket, task) = route_dispatched(&mut app, &path);
        let answer = landed(&mut app, ticket, task);
        let scope = newest_is_in_full(&app, &path);
        assert_eq!(scope == CheckScope::Local, keep, "{scope:?}");
        let found = answer["drc"].as_array().expect("a list").clone();
        (found.iter())
            .filter(|f| f["rule"] == ViolationKind::Short.rule_id())
            .count()
    };
    assert!(shorts(true) > 0);
    assert_eq!(shorts(true), shorts(false));
}

/// A job that panics on a worker fails the check, not the edit: the answer
/// comes, says so, and nothing is kept of it.
#[test]
fn a_panic_on_a_worker_is_answered_as_a_failed_check() {
    let (_dir, mut app, path) = opened();
    let (ticket, _not_run) = move_dispatched(&mut app, &path, 0.0, 1.0);
    let answer = landed(&mut app, ticket, panicking_check(ticket, "bad ring"));

    assert_eq!(answer["changed"], true, "the edit landed: {answer}");
    let coverage = &answer["drc_coverage"];
    assert_eq!(coverage["status"], "failed", "{answer}");
    assert_eq!(coverage["reasons"][0]["code"], "check_failed", "{answer}");
    let why = coverage["reasons"][0]["message"].as_str().expect("why");
    assert!(why.contains("the check did not finish"), "{why}");
    assert!(app.document_state.edit_checks.of(&path).is_empty());
    let next = move_p1(&mut app, &path, 0.0, 6.0);
    assert!(next.get("drc_coverage").is_none(), "{next}");
    newest_is_in_full(&app, &path);
}

/// Whether `report` lists a short naming the item `id`.
fn short_names(report: &CheckReport, id: u128) -> bool {
    let id = Uuid::from_u128(id).to_string();
    (report.findings.iter()).any(|finding| {
        finding.rule == ViolationKind::Short.rule_id() && finding.items.contains(&id)
    })
}

/// The board at `path` replaced on disk by `board` and reloaded from there,
/// as the drifted-file card's Reload does.
fn reload_from_disk(app: &mut Signex, path: &Path, board: Value) {
    use crate::app::handlers::document_files::restore_commit_tests::collect_messages;
    use crate::app::{FileMsg, Message};

    let board: signex_types::pcb::PcbBoard = serde_json::from_value(board).unwrap();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encodes");
    std::fs::write(path, text).expect("written");
    app.record_disk_baseline(path, crate::persist::ContentHash::of(b"as opened"));
    let read = collect_messages(app.start_disk_reload(path.to_path_buf()));
    let finished =
        |message: &Message| matches!(message, Message::File(FileMsg::DiskReloadFinished { .. }));
    assert_eq!(read.iter().filter(|m| finished(m)).count(), 1, "one read");
    for message in read.into_iter().filter(finished) {
        let _ = app.update(message);
    }
}

/// #4300: the board is reloaded from disk, changed there, while a check of
/// it is kept. The next edit is checked against the reloaded board: its
/// findings are those of a check in full of that board, a short on the
/// track only the file has and none on the track only the kept board had.
#[test]
fn an_edit_after_a_reload_from_disk_is_checked_against_the_reloaded_board() {
    // Net B's track at x = 2 under another id: only the file holds it.
    const ON_DISK: u128 = 12;
    const KEPT_ONLY: u128 = 11;
    let (_dir, mut app, path) = opened();
    move_p1(&mut app, &path, 0.0, 6.0);
    let kept = app.document_state.edit_checks.of(&path);
    assert!(short_names(kept[0].report(), KEPT_ONLY), "the kept check");

    let mut changed = poured_board();
    changed["segments"][1] = track(ON_DISK, (2.0, 1.0), (2.0, 5.0), 2);
    reload_from_disk(&mut app, &path, changed);
    let reloaded = app.document_state.pcb_board(&path).expect("open");
    let ids: Vec<Uuid> = reloaded.segments.iter().map(|s| s.uuid).collect();
    assert!(ids.contains(&Uuid::from_u128(ON_DISK)), "reloaded: {ids:?}");
    assert!(
        !ids.contains(&Uuid::from_u128(KEPT_ONLY)),
        "reloaded: {ids:?}"
    );
    let reloaded_in_full = in_full(&app, &path);

    // From the file's P1 at (0, 0): net A's track now crosses x = 2.
    move_p1(&mut app, &path, 0.0, 6.0);
    newest_is_in_full(&app, &path);
    let kept = app.document_state.edit_checks.of(&path);
    assert!(*kept[1].report() == reloaded_in_full, "the board before");
    assert!(short_names(kept[0].report(), ON_DISK), "the file's track");
    assert!(!short_names(kept[0].report(), KEPT_ONLY), "the old track");
}
