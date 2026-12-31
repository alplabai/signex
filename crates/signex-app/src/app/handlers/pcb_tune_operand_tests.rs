//! `tune_net_length` and `tune_diff_pair` given the tracks by `ids`
//! (#2326): the edit, the undo step and the refusals are those of the Tune
//! rows, which run the commands with the selected tracks.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use serde_json::json;
use uuid::Uuid;

use super::pcb_tune_selection_tests::*;
use crate::app::command::translator;
use crate::app::{EditMsg, Message, Signex};

fn ids(tracks: &[u128]) -> String {
    let ids: Vec<String> = (tracks.iter())
        .map(|&n| Uuid::from_u128(n).to_string())
        .collect();
    format!("ids={}", ids.join(","))
}

fn app() -> (Signex, PathBuf, tempfile::TempDir) {
    app_with(tune_board())
}

/// The refusal of `id` with `operands`, which leaves the board as it was.
fn refused(app: &mut Signex, path: &Path, id: &str, operands: &[String]) -> String {
    let before = (board_text(app, path), undo_step(app, path));
    let reason = refusal(run_command(app, id, path, operands));
    assert_eq!((board_text(app, path), undo_step(app, path)), before);
    reason
}

#[test]
fn the_row_and_the_ids_make_the_same_edit_and_undo_step() {
    for (id, tracks) in [
        (NET_LENGTH, [USB_P, USB_N, GND].as_slice()),
        (DIFF_PAIR, [USB_P].as_slice()),
        (DIFF_PAIR, [CLK_N, CLK_P].as_slice()),
    ] {
        let (mut by_row, row_path, _row_dir) = app();
        select(&mut by_row, tracks);
        run_row(&mut by_row, id);
        assert!(translator::ran(id), "{id}: the row runs the command");
        let (mut by_ids, path, _dir) = app();
        let before = board_text(&by_ids, &path);

        answer(run_command(&mut by_ids, id, &path, &[ids(tracks)]));

        assert_ne!(board_text(&by_ids, &path), before, "{id}");
        assert_eq!(copper(&by_ids, &path), copper(&by_row, &row_path), "{id}");
        let step = undo_step(&by_ids, &path);
        assert_eq!(step, undo_step(&by_row, &row_path), "{id}");
        assert_eq!(step.0, 1, "{id}");
        for (app, path) in [(&mut by_row, &row_path), (&mut by_ids, &path)] {
            let tuned = board_text(app, path);
            let _ = app.update(Message::Edit(EditMsg::Undo));
            assert_eq!(board_text(app, path), before, "{id}");
            let _ = app.update(Message::Edit(EditMsg::Redo));
            assert_eq!(board_text(app, path), tuned, "{id}");
        }
    }
}

#[test]
fn the_ids_are_refused_for_the_reason_the_row_says() {
    for (id, tracks, why, app) in REFUSED {
        let (mut app, path, _dir) = app();
        let by_ids = refused(&mut app, &path, id, &[ids(tracks)]);
        select(&mut app, tracks);
        let by_selection = refused(&mut app, &path, id, &[]);
        assert!(by_ids.contains(why), "{id}: {by_ids}");
        assert_eq!(by_ids, by_selection, "{id}");
    }
}

#[test]
fn a_track_that_cannot_be_tuned_refuses_the_whole_command() {
    let (mut app, path, _dir) = app();
    for id in [NET_LENGTH, DIFF_PAIR] {
        let unknown = refused(&mut app, &path, id, &[ids(&[USB_P, USB_N, 999])]);
        let named = Uuid::from_u128(999).to_string();
        assert!(unknown.starts_with(&named), "{id}: {unknown}");
        let no_net = refused(&mut app, &path, id, &[ids(&[USB_P, USB_N, NO_NET])]);
        assert_eq!(no_net, "the track is on no net", "{id}");
    }
}

#[test]
fn a_call_that_names_nets_two_ways_is_refused() {
    let (mut app, path, _dir) = app();
    for id in [NET_LENGTH, DIFF_PAIR] {
        let operands = ["net=USB_P".to_string(), ids(&[USB_N])];
        let reason = refused(&mut app, &path, id, &operands);
        assert_eq!(
            reason,
            "name the nets with `net` or their tracks with `ids`, not both"
        );
    }
}

/// The row tunes the first pair of a selection; a call that names tracks
/// has every one of them used or is refused.
#[test]
fn ids_of_two_pairs_are_refused() {
    let (mut app, path, _dir) = app();
    let reason = refused(&mut app, &path, DIFF_PAIR, &[ids(&[USB_P, CLK_P])]);
    assert_eq!(
        reason,
        "the tracks are not the tracks of one differential pair"
    );
}

/// The board in view, and what is selected on it, are not the call's.
#[test]
fn ids_tune_a_board_that_is_not_in_view() {
    let (mut app, path, dir) = app();
    let other = open_other(&mut app, dir.path());
    select(&mut app, &[GND, CLK_P]);
    let in_view = board_text(&app, &other);
    let selected = app.interaction_state.pcb_selection.selection().clone();

    answer(run_command(
        &mut app,
        NET_LENGTH,
        &path,
        &[ids(&[USB_P, USB_N])],
    ));

    assert!((length(&app, &path, 2) - 20.0).abs() < 1.0e-3);
    assert_eq!(board_text(&app, &other), in_view);
    assert_eq!(app.active_tab_path().as_ref(), Some(&other));
    let state = &app.interaction_state.pcb_selection;
    assert_eq!(state.document(), Some(other.as_path()));
    assert_eq!(state.selection(), &selected);
    for track in [GND, CLK_P] {
        assert!(selected.contains(ItemRef::Track(Uuid::from_u128(track))));
    }
}

/// A selection never adds to the tracks or the net a call names.
#[test]
fn a_call_that_names_its_nets_leaves_the_selection_out() {
    for operand in [ids(&[USB_N]), "net=USB_N".to_string()] {
        let (mut app, path, _dir) = app();
        select(&mut app, &[CLK_P, CLK_N]);
        let operands = [operand, "value=22".to_string()];

        let answer = answer(run_command(&mut app, NET_LENGTH, &path, &operands));

        assert_eq!(answer["nets"].as_array().map(Vec::len), Some(1), "{answer}");
        assert_eq!(answer["nets"][0]["net"], "USB_N");
        assert!((length(&app, &path, 4) - 10.0).abs() < 1.0e-9, "CLK_P");
    }
}

#[test]
fn the_answer_says_which_net_was_long_enough() {
    let (mut app, path, _dir) = app();
    let operands = [ids(&[USB_P, USB_N])];

    let answer = answer(run_command(&mut app, NET_LENGTH, &path, &operands));

    assert_eq!(answer["document"], path.display().to_string());
    assert_eq!(answer["target_mm"], 20.0);
    assert_eq!(answer["nets"][0]["net"], "USB_N");
    let left = json!([{
        "net": "USB_P",
        "reason": "the net is 20.000 mm long already",
        "long_enough": true
    }]);
    assert_eq!(answer["skipped"], left);
}
