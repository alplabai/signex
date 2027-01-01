//! #2424 — `add_board_graphic` and `set_board_graphic` from their operands:
//! one board undo step each, answered with the drawing as JSON, refused
//! with the reason for a layer, kind or field the board cannot take.

use std::path::{Path, PathBuf};

use signex_types::pcb::{PCB_DEFAULT_GRAPHIC_WIDTH_MM, PCB_DEFAULT_TEXT_SIZE_MM, PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, PcbViewMsg, Signex};
use crate::keymap::AppCommandId;

/// An empty board in a project that names it, open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::from_u128(1) })).unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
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

fn graphics(app: &Signex, path: &Path) -> usize {
    app.document_state
        .pcb_board(path)
        .expect("board")
        .graphics
        .len()
}

#[test]
fn an_agent_adds_each_kind_of_drawing_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let layer = "layer=TopSilkscreen";
    let line = answered(headless(
        &mut app,
        "add_board_graphic",
        &[&document, "kind=line", "start=1,1", "end=5,1", layer],
    ));
    assert_eq!(line["kind"], "line");
    assert_eq!(line["layer"], "TopSilkscreen");
    assert!(Uuid::parse_str(line["id"].as_str().unwrap()).is_ok());
    for operands in [
        vec!["kind=arc", "at=10,10", "start=15,10", "end=10,20"],
        vec!["kind=circle", "at=20,20", "end=23,20"],
        vec!["kind=rectangle", "start=30,30", "end=34,33"],
        vec![
            "kind=text_frame",
            "start=40,40",
            "end=50,45",
            "text=REV A\\nB",
        ],
    ] {
        let mut all = vec![document.as_str(), layer];
        all.extend(operands);
        let answer = answered(headless(&mut app, "add_board_graphic", &all));
        assert!(answer["graphic"].is_object(), "{answer}");
    }
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(board.graphics.len(), 5);
    assert_eq!(board.graphics[4].text, "REV A\nB", "\\n is a line break");
    // Y up from the board origin, as Properties shows it.
    let origin = board.options.origin;
    assert_eq!(
        board.graphics[0].start,
        Some(origin.from_user(Point::new(1.0, 1.0)))
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(graphics(&app, &path), 4, "one undo step per drawing");
}

#[test]
fn an_agent_is_told_why_a_drawing_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    // Copper was refused here; since Caner's 2026-11-24 decision (#2883) a
    // drawing goes on copper and only a keep-out refuses it.
    for (operands, why) in [
        (
            vec!["kind=line", "start=1,1", "end=5,1", "layer=TopKeepout"],
            "but a keep-out",
        ),
        (
            vec!["kind=spline", "start=1,1", "end=5,1"],
            "`kind` is one of",
        ),
        (vec!["kind=circle", "at=1,1", "layer=TopFab"], "`end`"),
        (
            vec!["kind=line", "start=1,1", "end=1,1", "layer=TopFab"],
            "make no line",
        ),
    ] {
        let mut all = vec![document.as_str()];
        all.extend(operands);
        let outcome = headless(&mut app, "add_board_graphic", &all);
        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains(why)),
            "{why}: {outcome:?}"
        );
    }
    assert_eq!(graphics(&app, &path), 0);
}

/// A board with two copper layers, to be opened in a tab.
fn two_layer_board(id: u128) -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(id),
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"},
        ],
    }))
    .expect("a board")
}

/// A line with no `layer` goes on the active layer of the board named, not
/// of the one in view; on top copper while nobody picked a layer, as in a
/// run with no window.
#[test]
fn a_drawing_without_a_layer_goes_on_the_named_boards_active_layer() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), two_layer_board(1));
    let other = dir.path().join("other.snxpcb");
    app.open_pcb_tab(other, "other".into(), two_layer_board(2));
    let document = format!("document={}", path.display());
    let line = [document.as_str(), "kind=line", "start=1,1", "end=5,1"];

    let answer = answered(headless(&mut app, "add_board_graphic", &line));
    assert_eq!(answer["layer"], "TopCopper");

    for (layer, token) in [
        (PcbLayer::Copper(CopperLayer::Bottom), "BottomCopper"),
        (
            PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
            "TopSilkscreen",
        ),
    ] {
        assert!(app.apply_pcb_view_event_at(&path, PcbViewMsg::ActiveLayerPicked(layer)));
        let answer = answered(headless(&mut app, "add_board_graphic", &line));
        assert_eq!(answer["layer"], token);
    }
    assert_eq!(graphics(&app, &path), 3, "all on the board named");
}

#[test]
fn a_drawing_without_a_layer_is_refused_while_a_keep_out_is_active() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), two_layer_board(1));
    let keepout = PcbLayer::Technical(TechnicalLayer::KeepoutTop);
    assert!(app.apply_pcb_view_event_at(&path, PcbViewMsg::ActiveLayerPicked(keepout)));
    let document = format!("document={}", path.display());
    let line = [document.as_str(), "kind=line", "start=1,1", "end=5,1"];

    let outcome = headless(&mut app, "add_board_graphic", &line);

    let why = "a drawing goes on any layer but a keep-out; name one with `layer`";
    assert_eq!(outcome, CommandOutcome::disabled(why));
    assert_eq!(graphics(&app, &path), 0);
}

/// Without `text` a frame holds the tool's word; an empty `text` stays empty.
#[test]
fn a_text_frame_without_a_text_holds_the_tools_word() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let frame = [
        document.as_str(),
        "kind=text_frame",
        "start=1,1",
        "end=9,5",
        "layer=TopSilkscreen",
    ];
    answered(headless(&mut app, "add_board_graphic", &frame));
    let empty: Vec<&str> = frame.into_iter().chain(["text="]).collect();
    answered(headless(&mut app, "add_board_graphic", &empty));

    let board = app.document_state.pcb_board(&path).unwrap();
    let texts: Vec<&str> = board.graphics.iter().map(|g| g.text.as_str()).collect();
    assert_eq!(texts, ["Text", ""]);
}

/// Each refusal comes before the ones after it.
#[test]
fn a_drawing_is_refused_in_its_order() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let newer_path = dir.path().join("newer.snxpcb");
    let mut newer = two_layer_board(9);
    newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    app.open_pcb_tab(newer_path.clone(), "newer".into(), newer);
    let closed = dir.path().join("closed.snxpcb");
    let kinds = "`kind` is one of line, arc, circle, rectangle, text_frame";
    let keep_out = "a drawing goes on any layer but a keep-out; name one with `layer`";
    for (document, operands, why) in [
        (
            &closed,
            vec!["kind=spline"],
            format!("not an open or referenced document: {}", closed.display()),
        ),
        (
            &newer_path,
            vec!["kind=spline", "layer=Nowhere"],
            row_name(&app, signex_i18n::ids::PCB_PRIM_READ_ONLY),
        ),
        (
            &path,
            vec!["kind=spline", "layer=Nowhere"],
            kinds.to_string(),
        ),
        (
            &path,
            vec!["kind=line", "layer=Nowhere"],
            "`Nowhere` is not a board layer name".to_string(),
        ),
        (
            &path,
            vec!["kind=line", "layer=TopKeepout"],
            keep_out.to_string(),
        ),
        (
            &path,
            vec!["kind=line", "layer=TopFab"],
            "a line needs the operand `start`".to_string(),
        ),
    ] {
        let document = format!("document={}", document.display());
        let mut all = vec![document.as_str()];
        all.extend(operands);
        let CommandOutcome::Disabled { reason } = headless(&mut app, "add_board_graphic", &all)
        else {
            panic!("not refused: {all:?}");
        };
        assert_eq!(signex_i18n::RenderTranslatable::render_en_us(&reason), why);
    }
    assert_eq!(graphics(&app, &path), 0);
}

/// The undo step has the name of the tool that draws the kind.
#[test]
fn a_drawings_undo_step_is_named_after_its_tool() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    for (kind, name) in [
        ("kind=line", "Line"),
        ("kind=arc", "Arc"),
        ("kind=circle", "Full Circle"),
        ("kind=rectangle", "Rectangle"),
        ("kind=text_frame", "Text Frame"),
    ] {
        let points = ["at=0,0", "start=5,0", "end=9,5", "layer=TopFab"];
        added(&mut app, &document, &[[kind].as_slice(), &points].concat());
        assert_eq!(undo_label(&app, &path).as_deref(), Some(name));
        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(graphics(&app, &path), 0, "{kind} is one step");
    }
}

#[test]
fn an_agent_sets_one_field_of_a_drawing_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let circle = answered(headless(
        &mut app,
        "add_board_graphic",
        &[
            &document,
            "kind=circle",
            "at=5,5",
            "end=8,5",
            "layer=TopFab",
        ],
    ));
    let id = format!("id={}", circle["id"].as_str().unwrap());
    let set = |app: &mut Signex, field: &str, value: &str| {
        let field = format!("field={field}");
        let value = format!("value={value}");
        headless(app, "set_board_graphic", &[&document, &id, &field, &value])
    };
    let answer = answered(set(&mut app, "radius", "4"));
    assert_eq!(answer["changed"], true);
    assert_eq!(answer["graphic"]["radius"], 4.0);
    let unchanged = answered(set(&mut app, "radius", "4mm"));
    assert_eq!(unchanged["changed"], false, "nothing to change");
    answered(set(&mut app, "layer", "BottomFab"));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(board.graphics[0].layer, "BottomFab");

    for (field, value, why) in [
        // Was TopCopper; copper takes a drawing since #2883.
        ("layer", "TopKeepout", "but a keep-out"),
        ("radius", "0", "above zero"),
        ("colour", "red", "not a drawing field"),
    ] {
        let outcome = set(&mut app, field, value);
        assert!(
            matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains(why)),
            "{field}: {outcome:?}"
        );
    }
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(board.graphics[0].layer, "TopFab", "the layer was one step");
}

/// The project's PCB defaults, with `drawing` as their board drawing part.
fn set_project_drawing_defaults(app: &mut Signex, drawing: serde_json::Value) {
    let pcb = serde_json::from_value(serde_json::json!({
        "copper_layers": 2,
        "thickness_mm": 1.6,
        "clearance_mm": 0.15,
        "track_width_mm": 0.2,
        "via_diameter_mm": 0.5,
        "via_drill_mm": 0.25,
        "drawing": drawing,
    }))
    .expect("PCB defaults");
    app.document_state.projects[0].data.project_defaults.pcb = Some(pcb);
}

/// #2876: an agent's drawing takes the project's board drawing defaults for
/// what its operands leave out, whatever the person's Graphics tool form
/// holds; a project without them takes the built-in ones.
#[test]
fn an_agent_drawing_takes_the_project_defaults_over_the_persons_form() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let form = &mut app.interaction_state.pcb_tool_defaults;
    form.graphic_width_mm = Some(0.4);
    form.frame_text_height_mm = Some(2.0);
    let document = format!("document={}", path.display());
    let line = [
        document.as_str(),
        "kind=line",
        "start=1,1",
        "end=5,1",
        "layer=TopSilkscreen",
    ];
    let frame = [
        document.as_str(),
        "kind=text_frame",
        "start=10,10",
        "end=20,15",
        "layer=TopSilkscreen",
    ];

    answered(headless(&mut app, "add_board_graphic", &line));
    answered(headless(&mut app, "add_board_graphic", &frame));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(board.graphics[0].width, PCB_DEFAULT_GRAPHIC_WIDTH_MM);
    assert_eq!(
        (board.graphics[1].width, board.graphics[1].font_size),
        (PCB_DEFAULT_GRAPHIC_WIDTH_MM, PCB_DEFAULT_TEXT_SIZE_MM),
        "no project drawing defaults: the built-in ones"
    );

    set_project_drawing_defaults(
        &mut app,
        serde_json::json!({ "width_mm": 0.25, "text_height_mm": 1.5 }),
    );
    answered(headless(&mut app, "add_board_graphic", &line));
    answered(headless(&mut app, "add_board_graphic", &frame));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(board.graphics[2].width, 0.25);
    assert_eq!(
        (board.graphics[3].width, board.graphics[3].font_size),
        (0.25, 1.5)
    );
    let form = &app.interaction_state.pcb_tool_defaults;
    assert_eq!(
        (form.graphic_width_mm, form.frame_text_height_mm),
        (Some(0.4), Some(2.0)),
        "the person's form is untouched"
    );
}

/// Add a drawing through the command; its id operand.
fn added(app: &mut Signex, document: &str, operands: &[&str]) -> String {
    let mut all = vec![document];
    all.extend_from_slice(operands);
    let answer = answered(headless(app, "add_board_graphic", &all));
    format!("id={}", answer["id"].as_str().expect("an id"))
}

/// `field=value` of the drawing `id` through `set_board_graphic`.
fn set_field(
    app: &mut Signex,
    document: &str,
    id: &str,
    field: &str,
    value: &str,
) -> CommandOutcome {
    let field = format!("field={field}");
    let value = format!("value={value}");
    headless(app, "set_board_graphic", &[document, id, &field, &value])
}

fn refused_with(outcome: &CommandOutcome, why: &str) -> bool {
    matches!(outcome, CommandOutcome::Disabled { reason }
        if signex_i18n::RenderTranslatable::render_en_us(reason).contains(why))
}

/// #4342: `filled` and `end_cap` set what the Properties Filled and Ends
/// rows set, each one undo step, and are refused where Properties shows no
/// such row, naming the drawing.
#[test]
fn an_agent_sets_filled_on_a_closed_drawing_and_the_end_cap_on_a_line() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let rect = added(
        &mut app,
        &document,
        &["kind=rectangle", "start=1,1", "end=5,4", "layer=TopFab"],
    );
    let line = added(
        &mut app,
        &document,
        &["kind=line", "start=1,8", "end=5,8", "layer=TopFab"],
    );

    let filled = answered(set_field(&mut app, &document, &rect, "filled", "true"));
    assert_eq!(filled["changed"], true);
    assert_eq!(
        undo_label(&app, &path),
        Some(row_name(&app, signex_i18n::ids::PCB_PRIM_GRAPHIC_FILLED))
    );
    let capped = answered(set_field(&mut app, &document, &line, "end_cap", "square"));
    assert_eq!(capped["changed"], true);
    assert_eq!(
        undo_label(&app, &path),
        Some(row_name(&app, signex_i18n::ids::PCB_PRIM_ENDS))
    );
    let board = app.document_state.pcb_board(&path).unwrap();
    assert!(board.graphics[0].filled, "the rectangle is filled");
    assert_eq!(board.graphics[1].end_cap.token(), "square");

    let _ = app.update(Message::Edit(EditMsg::Undo));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(
        board.graphics[1].end_cap.token(),
        "round",
        "the cap was one step"
    );
    assert!(board.graphics[0].filled);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert!(!board.graphics[0].filled, "filled was one step");
}

/// The label of the board's next undo step.
fn undo_label(app: &Signex, path: &Path) -> Option<String> {
    let engine = app.document_state.board_engine(path).expect("the board");
    engine.undo_label().map(str::to_string)
}

/// A Properties row's name, as an undo step is labelled with it.
fn row_name(app: &Signex, id: signex_i18n::MessageId) -> String {
    signex_i18n::t!(app.ui_state.i18n, id).into_string()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("the board")
        .revision()
}

/// Setting the value a drawing already has changes nothing and adds no
/// undo step.
#[test]
fn setting_what_a_drawing_already_has_answers_unchanged_with_no_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let rect = added(
        &mut app,
        &document,
        &["kind=rectangle", "start=1,1", "end=5,4", "layer=TopFab"],
    );
    answered(set_field(&mut app, &document, &rect, "filled", "true"));
    let line = added(
        &mut app,
        &document,
        &["kind=line", "start=1,8", "end=5,8", "layer=TopFab"],
    );
    let (before, label) = (revision(&app, &path), undo_label(&app, &path));

    let again = answered(set_field(&mut app, &document, &rect, "filled", "true"));
    let round = answered(set_field(&mut app, &document, &line, "end_cap", "round"));

    assert_eq!(again["changed"], false);
    assert_eq!(round["changed"], false);
    assert_eq!(revision(&app, &path), before, "no step");
    assert_eq!(
        undo_label(&app, &path),
        label,
        "the add is still the last step"
    );
}

/// A board a newer Signex wrote is refused before the drawing is looked up.
#[test]
fn a_read_only_board_refuses_a_drawings_field_first() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(dir.path());
    let path = dir.path().join("newer.snxpcb");
    let mut newer: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::from_u128(9) })).unwrap();
    newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    app.open_pcb_tab(path.clone(), "newer".into(), newer);
    let document = format!("document={}", path.display());

    let refused = set_field(&mut app, &document, "id=none", "width", "0.3");
    assert!(
        refused_with(&refused, "This board opened read-only"),
        "{refused:?}"
    );
}

/// The board outline is drawn as an outline only: a rectangle there takes
/// no Filled, as on copper.
#[test]
fn filled_is_refused_on_a_board_outline_rectangle() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let outline = added(
        &mut app,
        &document,
        &["kind=rectangle", "start=0,0", "end=20,10", "layer=EdgeCuts"],
    );
    let refused = set_field(&mut app, &document, &outline, "filled", "true");
    assert!(
        refused_with(&refused, "outline only, never filled"),
        "{refused:?}"
    );
    let board = app.document_state.pcb_board(&path).unwrap();
    assert!(!board.graphics[0].filled);
}

#[test]
fn filled_is_refused_on_an_open_line_and_on_copper_and_the_cap_off_a_line() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let line = added(
        &mut app,
        &document,
        &["kind=line", "start=1,8", "end=5,8", "layer=TopFab"],
    );
    let on_copper = added(
        &mut app,
        &document,
        &["kind=rectangle", "start=1,1", "end=5,4", "layer=TopCopper"],
    );
    let line_id = line.trim_start_matches("id=");
    let copper_id = on_copper.trim_start_matches("id=");

    let open = set_field(&mut app, &document, &line, "filled", "true");
    assert!(refused_with(&open, "not a closed shape"), "{open:?}");
    assert!(refused_with(&open, line_id), "names the drawing: {open:?}");
    let copper = set_field(&mut app, &document, &on_copper, "filled", "true");
    assert!(refused_with(&copper, "never filled"), "{copper:?}");
    assert!(
        refused_with(&copper, copper_id),
        "names the drawing: {copper:?}"
    );
    let cap = set_field(&mut app, &document, &on_copper, "end_cap", "flat");
    assert!(refused_with(&cap, "only a line has an end cap"), "{cap:?}");
    let bad_value = set_field(&mut app, &document, &line, "end_cap", "pointed");
    assert!(
        refused_with(&bad_value, "round, square, flat"),
        "{bad_value:?}"
    );
    let bad_flag = set_field(&mut app, &document, &on_copper, "filled", "maybe");
    assert!(refused_with(&bad_flag, "`true` or `false`"), "{bad_flag:?}");

    let board = app.document_state.pcb_board(&path).unwrap();
    assert!(board.graphics.iter().all(|g| !g.filled));
    assert!(board.graphics.iter().all(|g| g.end_cap.token() == "round"));
}
