//! #2585 — Track Properties for a differential pair, through
//! `Signex::update` and the headless path: a pair track shows the pair, the
//! paired net and the gap; Width reaches both tracks of the pair as one
//! undo step; `set_diff_pair_width` does the same for an agent.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use serde_json::json;
use signex_engine::pcb::BoardEngine;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::pcb_primitive_properties::{PcbPrimitiveFacts, PrimitiveField, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

/// USB_P and USB_N side by side on Top (0.25 mm tracks, centres 0.4 mm
/// apart: a 0.15 mm gap), a second USB_N track elsewhere, and GND.
fn app() -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let track = |n: u128, a: (f64, f64), b: (f64, f64), net: u32| {
        json!({
            "uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1},
            "end": {"x": b.0, "y": b.1}, "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.1},
        "nets": [
            {"number": 1, "name": "USB_P"},
            {"number": 2, "name": "USB_N"},
            {"number": 3, "name": "GND"}
        ],
        "segments": [
            track(11, (0.0, 0.0), (10.0, 0.0), 1),
            track(12, (0.0, 0.4), (10.0, 0.4), 2),
            track(13, (20.0, 5.0), (30.0, 5.0), 2),
            track(14, (0.0, 9.0), (10.0, 9.0), 3)
        ]
    }))
    .unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path, dir)
}

fn board(app: &Signex, path: &Path) -> PcbBoard {
    app.document_state.pcb_board(path).expect("board").clone()
}

fn width_of(app: &Signex, path: &Path, n: u128) -> f64 {
    board(app, path)
        .segments
        .iter()
        .find(|s| s.uuid == Uuid::from_u128(n))
        .expect("track")
        .width
}

fn target(path: &Path, tracks: &[u128]) -> PrimitiveTarget {
    PrimitiveTarget {
        board: path.to_path_buf(),
        items: tracks
            .iter()
            .map(|&n| ItemRef::Track(Uuid::from_u128(n)))
            .collect(),
    }
}

fn type_width(app: &mut Signex, target: &PrimitiveTarget, text: &str) {
    let field = PrimitiveField::Width;
    let panel = |msg| Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(msg)));
    let _ = app.update(panel(PcbPrimitiveMsg::FieldTyped {
        target: target.clone(),
        field,
        text: text.into(),
    }));
    let _ = app.update(panel(PcbPrimitiveMsg::FieldSubmitted {
        target: target.clone(),
        field,
    }));
}

fn track_facts(app: &Signex, path: &Path) -> crate::panels::pcb_primitive_properties::TrackFacts {
    let shown = board(app, path);
    match app.pcb_primitive_facts(path, &shown) {
        Some(PcbPrimitiveFacts::Track(facts)) => facts,
        other => panic!("not a track panel: {other:?}"),
    }
}

#[test]
fn a_pair_track_shows_the_pair_the_paired_net_and_the_gap() {
    let (mut app, path, _dir) = app();
    app.select_pcb_items(&target(&path, &[11]).items);
    let pair = track_facts(&app, &path).pair.expect("a pair track");
    assert_eq!(pair.name, "USB");
    assert_eq!(pair.paired_net.as_deref(), Some("USB_N"));
    assert!((pair.gap_mm.expect("a gap") - 0.15).abs() < 1.0e-9);
    assert_eq!(
        pair.tracks,
        [Uuid::from_u128(11), Uuid::from_u128(12)],
        "Width reaches the coupled track"
    );

    app.select_pcb_items(&target(&path, &[11, 12]).items);
    let both = track_facts(&app, &path).pair.expect("a pair track");
    assert_eq!(
        both.paired_net, None,
        "both nets selected: the row names both"
    );

    app.select_pcb_items(&target(&path, &[14]).items);
    assert_eq!(track_facts(&app, &path).pair, None, "GND is in no pair");
}

#[test]
fn width_on_one_pair_track_reaches_both_in_one_undo_step() {
    let (mut app, path, _dir) = app();
    let before = serde_json::to_string(&board(&app, &path)).unwrap();
    let one = target(&path, &[11]);
    app.select_pcb_items(&one.items);
    type_width(&mut app, &one, "0.2");
    assert_eq!(width_of(&app, &path, 11), 0.2);
    assert_eq!(width_of(&app, &path, 12), 0.2, "the partner too");
    assert_eq!(width_of(&app, &path, 13), 0.25, "an uncoupled track stays");
    assert_eq!(width_of(&app, &path, 14), 0.25, "GND stays");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(serde_json::to_string(&board(&app, &path)).unwrap(), before);
}

#[test]
fn width_on_a_track_of_no_pair_stays_a_plain_track_edit() {
    let (mut app, path, _dir) = app();
    let gnd = target(&path, &[14]);
    app.select_pcb_items(&gnd.items);
    type_width(&mut app, &gnd, "0.3");
    assert_eq!(width_of(&app, &path, 14), 0.3);
    assert_eq!(width_of(&app, &path, 11), 0.25);
}

fn headless(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("set_diff_pair_width").unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

#[test]
fn an_agent_sets_the_width_of_every_track_of_a_pair() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let outcome = headless(&mut app, &[&document, "net=USB_N", "width=0.18"]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["pair"], "USB");
    assert_eq!(answer["positive"], "USB_P");
    assert_eq!(answer["negative"], "USB_N");
    assert_eq!(
        answer["tracks"].as_array().map(Vec::len),
        Some(3),
        "{answer}"
    );
    for n in [11, 12, 13] {
        assert_eq!(width_of(&app, &path, n), 0.18, "track {n}");
    }
    assert_eq!(width_of(&app, &path, 14), 0.25);

    let refused = headless(&mut app, &[&document, "net=GND", "width=0.2"]);
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("no differential pair")),
        "{refused:?}"
    );
    let refused = headless(&mut app, &[&document, "net=USB_P", "width=-1"]);
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );
}

fn refusal(app: &mut Signex, operands: &[&str]) -> String {
    match headless(app, operands) {
        CommandOutcome::Disabled { reason } => {
            signex_i18n::RenderTranslatable::render_en_us(&reason)
        }
        other => panic!("not refused: {other:?}"),
    }
}

/// Without `net` the command takes the tracks selected on the board it
/// names and the ones coupled to them, as one step labelled Width.
#[test]
fn without_a_net_the_selected_tracks_and_their_partners_take_the_width() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    app.select_pcb_items(&target(&path, &[11]).items);

    let outcome = headless(&mut app, &[&document, "width=0.18mm"]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    let coupled = [11, 12].map(|n| Uuid::from_u128(n).to_string());
    assert_eq!(answer["tracks"], json!(coupled));
    assert_eq!(width_of(&app, &path, 11), 0.18);
    assert_eq!(width_of(&app, &path, 12), 0.18);
    assert_eq!(width_of(&app, &path, 13), 0.25, "an uncoupled track stays");
    let engine = app.document_state.board_engine(&path).expect("board");
    assert_eq!((engine.undo_len(), engine.undo_label()), (1, Some("Width")));
}

#[test]
fn a_width_without_a_net_is_refused_without_tracks_of_one_pair() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let why = refusal(&mut app, &[&document, "width=0.18"]);
    assert!(
        why.contains("name a net of the pair with `net`, or select its tracks"),
        "{why}"
    );
    // The width is read before the tracks.
    let why = refusal(&mut app, &[&document, "width=0"]);
    assert!(
        why.contains("`width` is a length in mm above zero"),
        "{why}"
    );
    app.select_pcb_items(&target(&path, &[11, 14]).items);
    let why = refusal(&mut app, &[&document, "width=0.18"]);
    assert!(
        why.contains("the tracks are not the tracks of one differential pair"),
        "{why}"
    );
    assert_eq!(width_of(&app, &path, 11), 0.25);
}

fn ids(tracks: &[u128]) -> String {
    let ids: Vec<String> = (tracks.iter())
        .map(|&n| Uuid::from_u128(n).to_string())
        .collect();
    format!("ids={}", ids.join(","))
}

/// The board as text, and its undo steps with the name of the last.
fn state_of(app: &Signex, path: &Path) -> (String, usize, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("board");
    (
        serde_json::to_string(engine.board()).expect("json"),
        engine.undo_len(),
        engine.undo_label().map(str::to_string),
    )
}

/// The Width row, the selection and the tracks named by `ids` are one edit
/// and one undo step.
#[test]
fn the_panel_the_selection_and_the_ids_make_the_same_edit_and_undo_step() {
    let edited = |run: &dyn Fn(&mut Signex, &Path, &str)| {
        let (mut app, path, _dir) = app();
        let before = state_of(&app, &path);
        run(&mut app, &path, &format!("document={}", path.display()));
        let after = state_of(&app, &path);
        assert_eq!((after.1, after.2.as_deref()), (1, Some("Width")));
        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(state_of(&app, &path).0, before.0);
        let _ = app.update(Message::Edit(EditMsg::Redo));
        assert_eq!(state_of(&app, &path), after);
        after
    };
    let answered = |outcome: CommandOutcome| {
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
    };

    let by_ids = edited(&|app, _, document| {
        answered(headless(app, &[document, &ids(&[11]), "width=0.18"]));
    });
    let by_selection = edited(&|app, path, document| {
        app.select_pcb_items(&target(path, &[11]).items);
        answered(headless(app, &[document, "width=0.18"]));
    });
    let by_panel = edited(&|app, path, _| {
        let one = target(path, &[11]);
        app.select_pcb_items(&one.items);
        type_width(app, &one, "0.18");
    });

    assert_eq!(by_ids, by_selection);
    assert_eq!(by_ids, by_panel);
}

#[test]
fn the_ids_are_refused_for_the_reason_the_selection_is() {
    for tracks in [[11, 14].as_slice(), &[14]] {
        let (mut app, path, _dir) = app();
        let document = format!("document={}", path.display());
        let before = state_of(&app, &path);
        let by_ids = refusal(&mut app, &[&document, &ids(tracks), "width=0.18"]);
        app.select_pcb_items(&target(&path, tracks).items);
        let by_selection = refusal(&mut app, &[&document, "width=0.18"]);
        assert_eq!(by_ids, by_selection, "{tracks:?}");
        assert_eq!(state_of(&app, &path), before);
    }
}

#[test]
fn an_unknown_track_and_a_pair_named_two_ways_are_refused() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let before = state_of(&app, &path);

    let why = refusal(&mut app, &[&document, &ids(&[11, 999]), "width=0.18"]);
    let unknown = Uuid::from_u128(999).to_string();
    assert!(
        why.contains(&unknown) && why.contains("names nothing on the board"),
        "{why}"
    );
    let tracks = ids(&[11]);
    let why = refusal(&mut app, &[&document, "net=USB_P", &tracks, "width=0.18"]);
    assert_eq!(
        why,
        "name the nets with `net` or their tracks with `ids`, not both"
    );
    assert_eq!(state_of(&app, &path), before);
}

/// Change the open board as `edit` does, past its history.
fn replace_board(app: &mut Signex, path: &Path, edit: impl FnOnce(&mut PcbBoard)) {
    let mut changed = board(app, path);
    edit(&mut changed);
    let engine = app.document_state.board_engine_mut(path).expect("board");
    *engine = BoardEngine::new(changed, 1);
}

/// The width would reach the partner too, so its lock refuses the whole
/// edit.
#[test]
fn a_locked_partner_of_a_named_track_refuses_the_width() {
    let (mut app, path, _dir) = app();
    replace_board(&mut app, &path, |board| {
        let partner = (board.segments.iter_mut()).find(|s| s.uuid == Uuid::from_u128(12));
        partner.expect("the partner").locked = true;
    });
    let document = format!("document={}", path.display());
    let before = state_of(&app, &path);

    let why = refusal(&mut app, &[&document, &ids(&[11]), "width=0.18"]);

    assert_eq!(why, "a selected item is locked");
    assert_eq!(state_of(&app, &path), before);
}

/// A selection whose tracks are all gone from the board names no track.
#[test]
fn a_selection_of_gone_tracks_is_refused_as_no_selection() {
    let (mut app, path, _dir) = app();
    app.select_pcb_items(&target(&path, &[11, 12]).items);
    replace_board(&mut app, &path, |board| {
        (board.segments).retain(|s| ![11, 12].map(Uuid::from_u128).contains(&s.uuid));
    });
    let selected = app.interaction_state.pcb_selection.selection();
    assert!(selected.contains(ItemRef::Track(Uuid::from_u128(11))));
    let document = format!("document={}", path.display());
    let before = state_of(&app, &path);

    let why = refusal(&mut app, &[&document, "width=0.18"]);

    assert_eq!(
        why,
        "name a net of the pair with `net`, or select its tracks"
    );
    assert_eq!(state_of(&app, &path), before);
}

/// The board in view, and what is selected on it, are not the call's.
#[test]
fn ids_widen_a_board_that_is_not_in_view() {
    let (mut app, path, dir) = app();
    let mut second = board(&app, &path);
    second.uuid = Uuid::from_u128(2);
    let other = dir.path().join("other.snxpcb");
    app.open_pcb_tab(other.clone(), "other".into(), second);
    app.select_pcb_items(&target(&other, &[13]).items);
    let in_view = state_of(&app, &other);
    let document = format!("document={}", path.display());

    let why = refusal(&mut app, &[&document, "width=0.18"]);
    assert!(why.contains("name a net of the pair"), "{why}");
    let outcome = headless(&mut app, &[&document, &ids(&[11]), "width=0.18"]);

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(width_of(&app, &path, 11), 0.18);
    assert_eq!(width_of(&app, &path, 13), 0.25);
    assert_eq!(state_of(&app, &other), in_view);
}
