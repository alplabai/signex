//! #4331 — `set_mechanical_pair` through the headless path: a pair set and
//! cleared as one board undo step each, refusals that change nothing, and a
//! footprint moved to the bottom with `set_footprint_side` carrying its
//! assembly drawing to the partner layer.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

/// U1 on the top with an outline on Mechanical13 and its silkscreen.
fn app() -> (Signex, PathBuf, tempfile::TempDir) {
    app_with_part("U1")
}

/// The board of `app()` with the part named `reference`.
fn app_with_part(reference: &str) -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let line = |layer: &str| {
        json!({"graphic_type": "line", "layer": layer, "width": 0.1,
               "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0}})
    };
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [{
            "uuid": Uuid::from_u128(0x10), "reference": reference,
            "position": {"x": 5.0, "y": 5.0}, "layer": "TopCopper",
            "pads": [{"uuid": Uuid::from_u128(0x11), "number": "1", "pad_type": "smd",
                      "shape": "rect", "position": {"x": 0.0, "y": 0.0},
                      "size": {"x": 1.0, "y": 1.0}, "drill": null,
                      "layers": ["TopCopper"]}],
            "graphics": [line("Mechanical13"), line("TopSilkscreen")]
        }]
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

fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => {
            signex_i18n::RenderTranslatable::render_en_us(&reason).to_string()
        }
        other => panic!("not refused: {other:?}"),
    }
}

fn graphic_layers(app: &Signex, path: &Path) -> Vec<String> {
    board(app, path).footprints[0]
        .graphics
        .iter()
        .map(|g| g.layer.clone())
        .collect()
}

#[test]
fn a_pair_set_by_command_carries_a_bottom_part_s_drawing_to_the_partner() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let set = answered(headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=13", "partner=Mechanical15"],
    ));
    assert_eq!(set["pairs"], json!([{"first": 13, "second": 15}]), "{set}");

    let id = format!("id={}", Uuid::from_u128(0x10));
    let flipped = headless(
        &mut app,
        "set_footprint_side",
        &[&document, &id, "side=bottom"],
    );
    assert!(
        !matches!(flipped, CommandOutcome::Disabled { .. }),
        "{flipped:?}"
    );
    assert_eq!(
        graphic_layers(&app, &path),
        ["Mechanical15", "BottomSilkscreen"]
    );
    let _ = headless(
        &mut app,
        "set_footprint_side",
        &[&document, &id, "side=top"],
    );
    assert_eq!(
        graphic_layers(&app, &path),
        ["Mechanical13", "TopSilkscreen"]
    );
}

/// A pair set while U1 is on the bottom leaves its drawing where it is
/// (maintainer, 2026-12-28), and one undo puts the pairs back.
#[test]
fn a_pair_set_while_a_part_is_on_the_bottom_leaves_its_drawing_and_undo_restores_the_pair() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let id = format!("id={}", Uuid::from_u128(0x10));
    let _ = headless(
        &mut app,
        "set_footprint_side",
        &[&document, &id, "side=bottom"],
    );
    assert_eq!(
        graphic_layers(&app, &path),
        ["Mechanical13", "BottomSilkscreen"]
    );
    let _ = headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=13", "partner=15"],
    );
    assert_eq!(
        graphic_layers(&app, &path),
        ["Mechanical13", "BottomSilkscreen"]
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(board(&app, &path).options.mechanical_pairs.is_empty());
    assert_eq!(
        graphic_layers(&app, &path),
        ["Mechanical13", "BottomSilkscreen"]
    );
}

#[test]
fn setting_and_clearing_a_pair_are_one_undo_step_each() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let _ = headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=1", "partner=2"],
    );
    // A pair the board has already is answered and makes no step.
    let again = answered(headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=2", "partner=1"],
    ));
    let held = json!([{"first": 1, "second": 2}]);
    assert_eq!(again["pairs"], held, "{again}");
    let cleared = answered(headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=2"],
    ));
    assert_eq!(cleared["pairs"], json!([]), "{cleared}");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let pairs = board(&app, &path).options.mechanical_pairs;
    assert_eq!(pairs.partner(mech(1)), Some(mech(2)), "the clear undone");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(board(&app, &path).options.mechanical_pairs.is_empty());
}

#[test]
fn a_layer_already_paired_or_a_pair_of_one_layer_is_refused_with_nothing_changed() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let _ = headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=1", "partner=2"],
    );
    let before = board(&app, &path);
    for (operands, says) in [
        (["layer=2", "partner=3"], "already paired with Mechanical1"),
        (["layer=4", "partner=4"], "two layers"),
        (["layer=33", "partner=4"], "mechanical layer"),
        (["layer=TopCopper", "partner=4"], "mechanical layer"),
    ] {
        let mut all = vec![document.as_str()];
        all.extend(operands);
        let why = refusal(headless(&mut app, "set_mechanical_pair", &all));
        assert!(why.contains(says), "{operands:?}: {why}");
        assert_eq!(board(&app, &path), before, "{operands:?}");
    }
}

/// The answer names a bottom part left with a drawing on the new pair, so
/// its drawing can be moved to the other layer of the pair; a pair on
/// layers it has no drawing on names nothing.
#[test]
fn the_answer_names_a_bottom_part_left_on_the_new_pair() {
    let (mut app, path, _dir) = app();
    let document = format!("document={}", path.display());
    let id = Uuid::from_u128(0x10);
    let side = format!("id={id}");
    let _ = headless(
        &mut app,
        "set_footprint_side",
        &[&document, &side, "side=bottom"],
    );
    let set = answered(headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=13", "partner=15"],
    ));
    let left = json!([{"id": id.to_string(), "reference": "U1"}]);
    assert_eq!(set["bottom_parts_left"], left, "{set}");
    let other = answered(headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=1", "partner=2"],
    ));
    assert_eq!(other["bottom_parts_left"], json!([]), "{other}");
}

/// Review of #4369: the bottom parts left alone are named in one Messages
/// line too, with the repair, not only in the command's answer. The ring is
/// shared by tests running at the same time, so only lines naming this test's
/// part count.
#[test]
fn rev4369_the_bottom_parts_left_are_named_in_one_messages_line() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, path, _dir) = app_with_part("U4369");
    let document = format!("document={}", path.display());
    let side = format!("id={}", Uuid::from_u128(0x10));
    let _ = headless(
        &mut app,
        "set_footprint_side",
        &[&document, &side, "side=bottom"],
    );
    let since = crate::diagnostics::newest_entry_id();
    let _ = headless(
        &mut app,
        "set_mechanical_pair",
        &[&document, "layer=13", "partner=14"],
    );
    let lines: Vec<String> = (crate::diagnostics::entries_since(since).entries.iter())
        .map(|entry| entry.message.clone())
        .filter(|line| line.contains("Mechanical layer pairs changed"))
        .filter(|line| line.contains("U4369"))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("other layer of the pair it had"),
        "{lines:?}"
    );
}

fn mech(n: u8) -> signex_types::pcb_layer::MechanicalLayer {
    signex_types::pcb_layer::MechanicalLayer::new(n).unwrap()
}
