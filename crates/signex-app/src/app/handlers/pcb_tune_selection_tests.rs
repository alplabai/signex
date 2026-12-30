//! #2389 — length tuning of the selected tracks, from the Tune rows and from
//! a command that names the board alone: what each edits, says and refuses,
//! and its undo step. The commands' own operands: `pcb_tune_operand_tests`.

use std::path::{Path, PathBuf};

use pcb_geom::{ItemRef, net_routed_length_mm};
use serde_json::{Value, json};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::diagnostics::{entries_since, init_logging, newest_entry_id};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

pub(super) const NET_LENGTH: &str = "tune_net_length";
pub(super) const DIFF_PAIR: &str = "tune_diff_pair";
/// The tracks: USB_P 20 mm, USB_N 15 mm, GND 30 mm, CLK_P 10 mm, CLK_N 8 mm,
/// and one on no net.
pub(super) const USB_P: u128 = 111;
pub(super) const USB_N: u128 = 112;
pub(super) const GND: u128 = 113;
pub(super) const CLK_P: u128 = 114;
pub(super) const CLK_N: u128 = 115;
pub(super) const NO_NET: u128 = 116;

pub(super) fn tune_board() -> PcbBoard {
    let track = |n: u128, y: f64, length: f64, net: u32| {
        json!({
            "uuid": Uuid::from_u128(n), "start": {"x": 0.0, "y": y},
            "end": {"x": length, "y": y}, "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    let tracks = [
        track(USB_P, 0.0, 20.0, 1),
        track(USB_N, 10.0, 15.0, 2),
        track(GND, 30.0, 30.0, 3),
        track(CLK_P, 50.0, 10.0, 4),
        track(CLK_N, 60.0, 8.0, 5),
        track(NO_NET, 80.0, 5.0, 0),
    ];
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(100),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [
            {"number": 1, "name": "USB_P"},
            {"number": 2, "name": "USB_N"},
            {"number": 3, "name": "GND"},
            {"number": 4, "name": "CLK_P"},
            {"number": 5, "name": "CLK_N"}
        ],
        "segments": tracks
    }))
    .expect("a board")
}

/// `board` open in its tab, in front.
pub(super) fn app_with(board: PcbBoard) -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path, dir)
}

/// A second board with the same copper, opened in front: its path.
pub(super) fn open_other(app: &mut Signex, dir: &Path) -> PathBuf {
    let path = dir.join("other.snxpcb");
    let mut board = tune_board();
    board.uuid = Uuid::from_u128(200);
    app.open_pcb_tab(path.clone(), "other".into(), board);
    path
}

pub(super) fn select(app: &mut Signex, tracks: &[u128]) {
    let items: Vec<ItemRef> = (tracks.iter())
        .map(|&n| ItemRef::Track(Uuid::from_u128(n)))
        .collect();
    app.with_pcb_selection(|state, board| state.select_items(board, &items))
        .expect("a board in view");
}

pub(super) fn run_row(app: &mut Signex, id: &str) {
    let _ = app.update(Message::Menu(MenuMessage::command(id)));
}

/// `id` with `document` and `more`, as a script runs it.
pub(super) fn run_command(
    app: &mut Signex,
    id: &str,
    document: &Path,
    more: &[String],
) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let mut operands = vec![format!("document={}", document.display())];
    operands.extend_from_slice(more);
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

pub(super) fn answer(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

pub(super) fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => unmarked(&reason.render_en_us()),
        other => panic!("not refused: {other:?}"),
    }
}

pub(super) fn board_text(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("the board")).expect("json")
}

/// The board with every track's id left out: a new track's id is new on
/// each run.
pub(super) fn copper(app: &Signex, path: &Path) -> String {
    let mut board = (app.document_state.pcb_board(path))
        .expect("the board")
        .clone();
    for segment in &mut board.segments {
        segment.uuid = Uuid::nil();
    }
    serde_json::to_string(&board).expect("json")
}

pub(super) fn length(app: &Signex, path: &Path, net: u32) -> f64 {
    let board = app.document_state.pcb_board(path).expect("the board");
    net_routed_length_mm(board, net).expect("a length")
}

/// How many undo steps the board holds, and the name of the last.
pub(super) fn undo_step(app: &Signex, path: &Path) -> (usize, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("the board");
    (engine.undo_len(), engine.undo_label().map(str::to_string))
}

/// `text` without the isolation marks Fluent puts around a value.
fn unmarked(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// What Messages says while `run` runs.
fn said(app: &mut Signex, run: impl FnOnce(&mut Signex)) -> Vec<String> {
    let _ = init_logging();
    let mark = newest_entry_id();
    run(app);
    let entries = entries_since(mark).entries;
    entries.iter().map(|e| unmarked(&e.message)).collect()
}

fn lock(app: &mut Signex, path: &Path, track: u128) {
    let items = vec![(BoardItemId::Segment(Uuid::from_u128(track)), true)];
    app.execute_board_commands(path, vec![BoardCommand::SetItemsLocked { items }], None)
        .expect("the track is locked");
}

/// A tuning that is refused: the command, the tracks it is for, and part of
/// the reason.
pub(super) type RefusedCase = (
    &'static str,
    &'static [u128],
    &'static str,
    fn() -> (Signex, PathBuf, tempfile::TempDir),
);

pub(super) const REFUSED: &[RefusedCase] = &[
    (NET_LENGTH, &[USB_P, USB_N], "read-only", read_only_app),
    (DIFF_PAIR, &[USB_P], "read-only", read_only_app),
    (NET_LENGTH, &[USB_P, USB_N], HELD_REASON, held_app),
    (DIFF_PAIR, &[USB_P], HELD_REASON, held_app),
    (NET_LENGTH, &[USB_N, GND], "is locked", locked_app),
    (DIFF_PAIR, &[USB_P], "is locked", locked_app),
    (NET_LENGTH, &[USB_P, USB_N], BAD_RULES, bad_rules_app),
    // GND is in no pair: the rules are said first.
    (DIFF_PAIR, &[GND], BAD_RULES, bad_rules_app),
    (NET_LENGTH, &[GND], "mm long already", plain_app),
    (
        DIFF_PAIR,
        &[GND],
        "GND is in no differential pair",
        plain_app,
    ),
];

const BAD_RULES: &str = "the board's clearance rules are not usable: ";

fn plain_app() -> (Signex, PathBuf, tempfile::TempDir) {
    app_with(tune_board())
}

/// The board asks for a clearance of 2 km, which no rule can use.
fn bad_rules_board() -> PcbBoard {
    let mut board = tune_board();
    board.setup.as_mut().expect("a setup").clearance = 2.0e6;
    board
}

fn bad_rules_app() -> (Signex, PathBuf, tempfile::TempDir) {
    app_with(bad_rules_board())
}

/// Its rules are not usable either: read-only is said first.
fn read_only_app() -> (Signex, PathBuf, tempfile::TempDir) {
    let mut board = bad_rules_board();
    board.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    app_with(board)
}

/// Another editor holds the board.
fn held_app() -> (Signex, PathBuf, tempfile::TempDir) {
    let (mut app, path, dir) = plain_app();
    let (host, book) = holder_host();
    app.install_extensions(host);
    hold(&book, &path);
    (app, path, dir)
}

/// USB_N's track is locked.
fn locked_app() -> (Signex, PathBuf, tempfile::TempDir) {
    let (mut app, path, dir) = plain_app();
    lock(&mut app, &path, USB_N);
    (app, path, dir)
}

#[test]
fn a_tune_row_makes_one_named_undo_step_and_says_the_length() {
    for (id, name, tracks) in [
        (NET_LENGTH, "Length Tuning", [USB_P, USB_N].as_slice()),
        (
            DIFF_PAIR,
            "Differential Pair Length Tuning",
            [USB_P].as_slice(),
        ),
    ] {
        let (mut app, path, _dir) = plain_app();
        let before = board_text(&app, &path);
        select(&mut app, tracks);

        let lines = said(&mut app, |app| run_row(app, id));

        let line = format!("{name}: 1 net(s) brought to 20.000 mm");
        assert!(lines.contains(&line), "{lines:?}");
        // USB_P is at the target already, which is no news.
        let left = lines
            .iter()
            .any(|line| line.contains("USB_P left as it is"));
        assert!(!left, "{lines:?}");
        assert_eq!(undo_step(&app, &path), (1, Some(name.to_string())), "{id}");
        assert!((length(&app, &path, 2) - 20.0).abs() < 1.0e-3, "{id}");
        let tuned = board_text(&app, &path);
        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(board_text(&app, &path), before, "{id}");
        let _ = app.update(Message::Edit(EditMsg::Redo));
        assert_eq!(board_text(&app, &path), tuned, "{id}");
    }
}

#[test]
fn a_tune_row_names_the_locked_net_it_left() {
    let (mut app, path, _dir) = plain_app();
    lock(&mut app, &path, USB_N);
    select(&mut app, &[USB_P, USB_N, GND]);

    let lines = said(&mut app, |app| run_row(app, NET_LENGTH));

    let left = |line: &String| line.starts_with("Length Tuning: USB_N left as it is: ");
    let line = lines.iter().find(|line| left(line));
    assert!(line.is_some_and(|l| l.ends_with("is locked")), "{lines:?}");
    assert!((length(&app, &path, 1) - 30.0).abs() < 1.0e-3);
    assert!((length(&app, &path, 2) - 15.0).abs() < 1.0e-9);
}

#[test]
fn a_tune_row_with_no_track_on_a_net_asks_for_one() {
    let (mut app, path, _dir) = plain_app();
    let before = board_text(&app, &path);
    for tracks in [vec![], vec![NO_NET]] {
        select(&mut app, &tracks);
        for (id, name) in [
            (NET_LENGTH, "Length Tuning"),
            (DIFF_PAIR, "Differential Pair Length Tuning"),
        ] {
            let lines = said(&mut app, |app| run_row(app, id));
            let line = format!("{name}: select a track of each net to tune");
            assert!(lines.contains(&line), "{lines:?}");
        }
    }
    assert_eq!(board_text(&app, &path), before);
}

#[test]
fn a_track_on_no_net_among_the_selected_is_passed_over() {
    let (mut app, path, _dir) = plain_app();
    select(&mut app, &[NO_NET, USB_P, USB_N]);
    run_row(&mut app, NET_LENGTH);
    assert!((length(&app, &path, 2) - 20.0).abs() < 1.0e-3);
}

/// The first is the one whose track comes first on the board.
#[test]
fn a_pair_row_on_tracks_of_two_pairs_tunes_the_first_pair() {
    let (mut app, path, _dir) = plain_app();
    select(&mut app, &[CLK_N, CLK_P, USB_N, USB_P]);
    run_row(&mut app, DIFF_PAIR);
    assert!((length(&app, &path, 2) - 20.0).abs() < 1.0e-3, "USB_N");
    assert!((length(&app, &path, 5) - 8.0).abs() < 1.0e-9, "CLK_N");
}

#[test]
fn a_command_that_names_the_board_alone_does_what_the_row_does() {
    for (id, tracks) in [
        (NET_LENGTH, [USB_P, USB_N, GND].as_slice()),
        (DIFF_PAIR, [CLK_N, CLK_P, USB_N].as_slice()),
    ] {
        let (mut by_row, row_path, _row_dir) = plain_app();
        select(&mut by_row, tracks);
        run_row(&mut by_row, id);
        let (mut by_command, path, _dir) = plain_app();
        select(&mut by_command, tracks);

        answer(run_command(&mut by_command, id, &path, &[]));

        assert_eq!(copper(&by_command, &path), copper(&by_row, &row_path));
        let step = undo_step(&by_command, &path);
        assert_eq!(step, undo_step(&by_row, &row_path));
        assert_eq!(step.0, 1, "{id}");
    }
}

#[test]
fn the_row_and_the_command_that_names_the_board_refuse_for_the_same_reason() {
    for (id, tracks, why, app) in REFUSED {
        let (mut app, path, _dir) = app();
        select(&mut app, tracks);
        let before = (board_text(&app, &path), undo_step(&app, &path));

        let lines = said(&mut app, |app| run_row(app, id));
        let reason = refusal(run_command(&mut app, id, &path, &[]));

        assert!(reason.contains(why), "{id}: {reason}");
        let said = lines.iter().any(|l| l.ends_with(&format!(": {reason}")));
        assert!(said, "{id}: {reason}: {lines:?}");
        let after = (board_text(&app, &path), undo_step(&app, &path));
        assert_eq!(after, before, "{id}: {why}");
    }
}

#[test]
fn a_command_that_names_a_board_not_in_view_does_not_use_the_selection() {
    let (mut app, path, dir) = plain_app();
    let other = open_other(&mut app, dir.path());
    select(&mut app, &[USB_P, USB_N]);
    let before = (board_text(&app, &path), board_text(&app, &other));

    let net = refusal(run_command(&mut app, NET_LENGTH, &path, &[]));
    let pair = refusal(run_command(&mut app, DIFF_PAIR, &path, &[]));

    assert_eq!(net, "name a net with `net`, or select a track of each net");
    assert_eq!(
        pair,
        "name a net of the pair with `net`, or select one of its tracks"
    );
    let after = (board_text(&app, &path), board_text(&app, &other));
    assert_eq!(after, before);
}

#[test]
fn a_headless_run_that_names_no_board_is_refused_even_with_tracks_selected() {
    let (mut app, path, _dir) = plain_app();
    select(&mut app, &[USB_P, USB_N]);
    let before = board_text(&app, &path);
    for id in [NET_LENGTH, DIFF_PAIR] {
        let command = AppCommandId::new(id).expect("a catalog id");
        let outcome = app.run_headless_command_in_test(&command, CommandArgs::none());
        let reason = refusal(outcome.0);
        assert!(reason.contains("`document`"), "{id}: {reason}");
    }
    assert_eq!(board_text(&app, &path), before);
}

/// The order the operands are read in: the board, `value`, `net`, then
/// whether anything is named, and only then whether the board takes an edit.
#[test]
fn a_wrong_operand_is_refused_before_a_read_only_board() {
    let (mut app, path, _dir) = read_only_app();
    let mut why = |id: &str, operands: &[&str]| {
        let operands: Vec<String> = operands.iter().map(ToString::to_string).collect();
        refusal(run_command(&mut app, id, &path, &operands))
    };
    let value = why(NET_LENGTH, &["value=-1", "net=NOPE"]);
    assert_eq!(value, "`value` is a length in mm above zero, not `-1`");
    for id in [NET_LENGTH, DIFF_PAIR] {
        let unknown = why(id, &["net=NOPE"]);
        assert_eq!(unknown, "the board has no net called `NOPE`");
        assert!(why(id, &[]).starts_with("name a net "), "{id}");
        assert!(why(id, &["net=USB_P"]).contains("read-only"), "{id}");
    }
}
