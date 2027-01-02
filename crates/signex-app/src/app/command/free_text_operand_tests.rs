//! #4582: `set_footprint_text text=text<N>` sets a face field or the own
//! mirror of a footprint's free text with the words of `set_board_string`,
//! one board undo step each, answered with the text's face and mirror.

use std::path::{Path, PathBuf};

use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::FreeTextStyle;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

const J5: Uuid = Uuid::from_u128(7);

/// J5 at (10, 10) with a line (text 1) and the free text "J5" (text 2),
/// and U2 locked with the same drawings, open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let part = |id: Uuid, name: &str, x: f64, locked: bool| {
        serde_json::json!({
            "uuid": id, "reference": name, "position": {"x": x, "y": 10.0},
            "layer": "TopCopper", "locked": locked,
            "graphics": [
                { "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.12,
                  "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0} },
                { "graphic_type": "text", "layer": "TopSilkscreen", "text": "J5",
                  "font_size": 1.0, "position": {"x": 0.0, "y": 2.0} }
            ]
        })
    };
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [part(J5, "J5", 10.0, false), part(Uuid::from_u128(8), "U2", 30.0, true)]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn set(app: &mut Signex, path: &Path, operands: [&str; 4]) -> CommandOutcome {
    let [designator, which, field, value] = operands;
    let operands = [
        format!("document={}", path.display()),
        format!("designator={designator}"),
        format!("text={which}"),
        format!("field={field}"),
        format!("value={value}"),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let command = AppCommandId::new("set_footprint_text").unwrap();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn style(app: &Signex, path: &Path) -> FreeTextStyle {
    let board = app.document_state.pcb_board(path).expect("board");
    let fp = board.footprints.iter().find(|f| f.uuid == J5).unwrap();
    fp.graphics[1].text_style.clone()
}

/// Each face field and the own mirror are set, one undo step each, and
/// `side` follows the footprint's side again.
#[test]
fn an_agent_sets_each_face_field_and_the_mirror_of_a_free_text() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    for (field, value) in [
        ("font", " Roboto "),
        ("bold", "true"),
        ("italic", "on"),
        ("inverted", "true"),
        ("inverted_margin", "0.3"),
        ("mirrored", "false"),
    ] {
        let CommandOutcome::Answered(answer) = set(&mut app, &path, ["J5", "text2", field, value])
        else {
            panic!("{field} not answered");
        };
        assert_eq!(answer["changed"], true, "{field}");
        assert_eq!(answer["text"], "text2", "{answer}");
    }
    let now = style(&app, &path);
    assert_eq!(now.face.font.as_deref(), Some("Roboto"));
    assert!(now.face.bold && now.face.italic && now.face.inverted);
    assert_eq!(now.face.inverted_margin, Some(0.3));
    assert_eq!(now.mirrored, Some(false));

    let CommandOutcome::Answered(answer) =
        set(&mut app, &path, ["J5", "text2", "mirrored", "side"])
    else {
        panic!("side not answered");
    };
    assert_eq!(answer["mirrored"], serde_json::Value::Null, "{answer}");
    assert_eq!(style(&app, &path).mirrored, None);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(style(&app, &path).mirrored, Some(false), "one undo step");
}

/// A drawing that is no text, a number past the drawings, a locked
/// footprint and a placement field are refused, and the board is left.
#[test]
fn a_free_text_edit_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    for operands in [
        ["J5", "text1", "inverted", "true"],
        ["J5", "text9", "inverted", "true"],
        ["U2", "text2", "inverted", "true"],
        ["J5", "text2", "x", "1"],
        ["J5", "text2", "mirrored", "maybe"],
    ] {
        let refused = set(&mut app, &path, operands);
        assert!(
            !matches!(refused, CommandOutcome::Answered(_)),
            "{operands:?}: {refused:?}"
        );
    }
    assert!(style(&app, &path).is_default());
    let shown = format!("{:?}", set(&mut app, &path, ["J5", "label", "font", "x"]));
    assert!(shown.contains("text<N>"), "{shown}");
}

/// r8: the id a finding or a query gives a free text ends in the `text=`
/// operand that names the same drawing, so a script can pass it on.
#[test]
fn a_free_texts_item_id_names_the_text_set_footprint_text_sets() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let item = pcb_geom::ItemRef::FreeText {
        footprint: J5,
        index: 1,
    };
    let id = signex_drc::findings::item_id(&item);
    let (owner, which) = id.split_once('/').expect("footprint/text");
    assert_eq!(owner, J5.to_string());
    assert_eq!(which, "text2", "{id}");
    let answered = set(&mut app, &path, ["J5", which, "inverted", "true"]);
    let done = matches!(answered, CommandOutcome::Answered(_));
    assert!(done, "{answered:?}");
    assert!(style(&app, &path).face.inverted, "the drawing the id names");
}
