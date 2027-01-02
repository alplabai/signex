//! #2368 — a designator moved on its own: by a drag on the board and by
//! `set_footprint_text`, each one board undo step that leaves the footprint
//! where it is, answered with the text as JSON.

use std::path::{Path, PathBuf};

use pcb_geom::BoardTextField;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

const R1: Uuid = Uuid::from_u128(7);

/// R1 at (10, 10) with its designator at the default spot, 2 mm above, and
/// U2 locked at (30, 10), in a project that names the board, open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let part = |id: Uuid, name: &str, x: f64, locked: bool| {
        serde_json::json!({
            "uuid": id, "reference": name, "position": {"x": x, "y": 10.0},
            "layer": "TopCopper", "locked": locked,
            "properties": [{ "key": "Reference", "value": name, "layer": "TopSilkscreen" }]
        })
    };
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [part(R1, "R1", 10.0, false), part(Uuid::from_u128(8), "U2", 30.0, true)]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn designator_at(app: &Signex, path: &Path, name: &str) -> Point {
    let board = app.document_state.pcb_board(path).expect("board");
    let fp = board
        .footprints
        .iter()
        .find(|f| f.reference == name)
        .unwrap();
    pcb_geom::footprint_text(fp, BoardTextField::Designator)
        .unwrap()
        .unwrap()
        .placement
        .anchor
        .to_mm()
}

fn footprint_at(app: &Signex, path: &Path) -> Point {
    let board = app.document_state.pcb_board(path).expect("board");
    board.footprints[0].position
}

/// Within a few nm: a board point goes through the integer-nm frame twice.
fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5
}

#[test]
fn a_drag_on_the_designator_moves_it_alone_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = designator_at(&app, &path, "R1");
    assert!(close(before, Point::new(10.0, 8.0)));
    let to = Point::new(before.x + 3.0, before.y - 1.0);
    app.pcb_footprints_dragged(before, to, 0.1, false);
    app.pcb_footprints_dropped(before, to);
    assert!(close(designator_at(&app, &path, "R1"), to));
    assert_eq!(footprint_at(&app, &path), Point::new(10.0, 10.0));
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(close(designator_at(&app, &path, "R1"), before), "one step");
}

#[test]
fn a_locked_footprints_designator_stays() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = designator_at(&app, &path, "U2");
    let to = Point::new(before.x + 3.0, before.y);
    app.pcb_footprints_dragged(before, to, 0.1, false);
    app.pcb_footprints_dropped(before, to);
    assert!(close(designator_at(&app, &path, "U2"), before));
}

#[test]
fn an_agent_places_the_designator_as_a_drag_does() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let user = origin.to_user(Point::new(13.0, 7.0));
    let set = |app: &mut Signex, field: &str, value: String| {
        let field = format!("field={field}");
        let value = format!("value={value}");
        headless(
            app,
            "set_footprint_text",
            &[
                &document,
                "designator=R1",
                "text=designator",
                &field,
                &value,
            ],
        )
    };
    let CommandOutcome::Answered(answer) = set(&mut app, "x", user.x.to_string()) else {
        panic!("not answered");
    };
    assert_eq!(answer["changed"], true);
    assert_eq!(answer["text"], "designator");
    let CommandOutcome::Answered(answer) = set(&mut app, "y", user.y.to_string()) else {
        panic!("not answered");
    };
    assert_eq!(answer["layer"], "TopSilkscreen");
    assert!(close(
        designator_at(&app, &path, "R1"),
        Point::new(13.0, 7.0)
    ));
    assert_eq!(footprint_at(&app, &path), Point::new(10.0, 10.0));
    let CommandOutcome::Answered(answer) = set(&mut app, "justify", "left".into()) else {
        panic!("not answered");
    };
    assert_eq!(answer["justify"], "left");
    // The same value again changes nothing.
    let CommandOutcome::Answered(answer) = set(&mut app, "justify", "left".into()) else {
        panic!("not answered");
    };
    assert_eq!(answer["changed"], false);
    // One step each: undoing the justification and Y leaves the X move.
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(close(
        designator_at(&app, &path, "R1"),
        Point::new(13.0, 8.0)
    ));
}

#[test]
fn a_bad_field_or_text_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    for (operands, says) in [
        (
            ["text=designator", "field=colour", "value=1"],
            "not a text field",
        ),
        (
            ["text=label", "field=x", "value=1"],
            "`designator`, `comment` or `text<N>`",
        ),
        (["text=designator", "field=justify", "value=up"], "`left`"),
        (["text=designator", "field=height", "value=0"], "height"),
    ] {
        let mut all = vec![document.as_str(), "designator=R1"];
        all.extend(operands);
        match headless(&mut app, "set_footprint_text", &all) {
            CommandOutcome::Disabled { reason } => {
                let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
                assert!(reason.contains(says), "{reason} lacks {says}");
            }
            other => panic!("not refused: {other:?}"),
        }
    }
    let locked = headless(
        &mut app,
        "set_footprint_text",
        &[
            &document,
            "designator=U2",
            "text=designator",
            "field=x",
            "value=1",
        ],
    );
    assert!(matches!(locked, CommandOutcome::Disabled { .. }));
}

/// #1416: under EN IEC 81346-2 full class codes `designator=-R1`, the
/// designator as it is shown, names the stored `R1`; under no standard it
/// names no footprint.
#[test]
fn a_shown_designator_names_the_stored_one_under_the_full_codes() {
    use signex_types::designator::DesignatorStandard;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let operands = [
        document.as_str(),
        "designator=-R1",
        "text=designator",
        "field=justify",
        "value=left",
    ];
    let outcome = headless(&mut app, "set_footprint_text", &operands);
    assert!(
        !matches!(outcome, CommandOutcome::Answered(_)),
        "no footprint is -R1 without the standard"
    );
    app.document_state.projects[0]
        .data
        .set_designator_standard(Some(DesignatorStandard::Iec81346_2Full));
    let CommandOutcome::Answered(answer) = headless(&mut app, "set_footprint_text", &operands)
    else {
        panic!("not answered");
    };
    assert_eq!(answer["designator"], "R1");
    assert_eq!(answer["justify"], "left");
}

/// #1416: a board designator typed in Properties as it is shown under the
/// full class codes, `-QAC3`, is stored as `QAC3`.
#[test]
fn a_typed_board_designator_is_stored_without_the_sign() {
    use crate::panels::PcbFootprintTextMsg;
    use pcb_geom::ItemRef;
    use signex_engine::pcb::designators::FootprintTextField;
    use signex_types::designator::DesignatorStandard;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.document_state.projects[0]
        .data
        .set_designator_standard(Some(DesignatorStandard::Iec81346_2Full));
    // Properties edits the one footprint selected, as in the UI: the panel
    // refresh after `Typed` drops a draft for a footprint it does not show.
    let selected = app
        .with_pcb_selection(|sel, board| sel.select_items(board, &[ItemRef::Footprint(R1)]))
        .expect("the board is in view");
    assert!(selected.changed, "R1 is selected");
    app.sync_pcb_board_summary();
    let field = FootprintTextField::Designator;
    app.handle_pcb_footprint_text(&PcbFootprintTextMsg::Typed {
        board: path.clone(),
        footprint: R1,
        field,
        text: "-QAC3".into(),
    });
    assert!(
        app.interaction_state.pcb_footprint_draft.is_some(),
        "the typed text is kept as a draft"
    );
    app.handle_pcb_footprint_text(&PcbFootprintTextMsg::Submitted {
        board: path.clone(),
        footprint: R1,
        field,
    });
    let board = app.document_state.pcb_board(&path).expect("board");
    let fp = board.footprints.iter().find(|f| f.uuid == R1).unwrap();
    assert_eq!(fp.reference, "QAC3");
}

/// #4383: an agent sets each face field of a designator, as of a board
/// string, one undo step each; `stroke` clears the family and a bad value is
/// refused with the fields named.
#[test]
fn an_agent_sets_each_face_field_of_a_designator() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let set = |app: &mut Signex, field: &str, value: &str| {
        let field = format!("field={field}");
        let value = format!("value={value}");
        let operands = [
            document.as_str(),
            "designator=R1",
            "text=designator",
            field.as_str(),
            value.as_str(),
        ];
        headless(app, "set_footprint_text", &operands)
    };
    for (field, value) in [
        ("font", " Roboto "),
        ("bold", "true"),
        ("italic", "on"),
        ("inverted", "true"),
        ("inverted_margin", "0.3"),
    ] {
        let CommandOutcome::Answered(answer) = set(&mut app, field, value) else {
            panic!("{field} not answered");
        };
        assert_eq!(answer["changed"], true, "{field}");
    }
    let face = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        let fp = board.footprints.iter().find(|f| f.uuid == R1).unwrap();
        fp.properties[0].face.clone()
    };
    let now = face(&app);
    assert_eq!(now.font.as_deref(), Some("Roboto"));
    assert!(now.bold && now.italic && now.inverted);
    assert_eq!(now.inverted_margin, Some(0.3));

    let CommandOutcome::Answered(answer) = set(&mut app, "font", "stroke") else {
        panic!("stroke not answered");
    };
    assert_eq!(answer["face"].get("font"), None, "{answer}");
    assert_eq!(face(&app).font, None);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(face(&app).font.as_deref(), Some("Roboto"), "one undo step");

    let refused = set(&mut app, "inverted_margin", "-1");
    assert!(
        !matches!(refused, CommandOutcome::Answered(_)),
        "{refused:?}"
    );
    let refused = set(&mut app, "colour", "red");
    let shown = format!("{refused:?}");
    assert!(
        shown.contains("inverted_margin") && shown.contains("justify"),
        "{shown}"
    );
}
