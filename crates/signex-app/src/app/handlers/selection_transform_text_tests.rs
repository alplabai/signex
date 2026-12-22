//! The rotate keys and the Active Bar turn a part's text selected on its own
//! (#4070): a parameter text, a designator or a value turns in place, one
//! undo step, the part not at all.

use std::path::PathBuf;

use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{PanelMsg, PlacedEditMsg};

const SHEET: &str = "/w/turn.snxsch";
const PART: u128 = 1;
const TEXT: u128 = 2;

fn app() -> Signex {
    app_with_part(|_| {})
}

/// The sheet of [`app`], its part first changed by `edit`.
fn app_with_part(edit: impl FnOnce(&mut Symbol)) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(PART),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let text = symbol.new_field_text("Tolerance", Uuid::from_u128(TEXT));
    symbol.field_texts.push(text);
    edit(&mut symbol);
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![symbol],
        ..Default::default()
    };
    let path = PathBuf::from(SHEET);
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "turn".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn part(app: &Signex) -> &Symbol {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols[0]
}

#[test]
fn the_rotate_key_turns_a_lone_parameter_text_in_place() {
    let mut app = app();
    let item = SelectedItem::new(Uuid::from_u128(TEXT), SelectedKind::SymbolParamField);
    app.interaction_state.active_canvas_mut().selected = vec![item];
    let at = part(&app).field_texts[0].text.position;
    let _ = app.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise));
    let text = &part(&app).field_texts[0].text;
    assert_eq!(text.rotation, 90.0);
    assert_eq!(text.position, at, "turned in place");
    assert_eq!(part(&app).rotation, 0.0, "the part does not turn");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(part(&app).field_texts[0].text.rotation, 0.0);
}

/// One way to turn or mirror the part, named for a failure.
type Route = (String, Box<dyn FnOnce(&mut Signex)>);

fn sent(message: Message) -> Route {
    let said = format!("{message:?}");
    let send = move |app: &mut Signex| {
        let _ = app.update(message);
    };
    (said, Box::new(send))
}

/// The Rotation row of Properties set to `degrees` (stored).
fn row(degrees: f64) -> Route {
    let item = SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol);
    let msg = PlacedEditMsg::RotationPicked { item, degrees };
    sent(Message::Dock(DockMessage::Panel(PanelMsg::PlacedEdit(msg))))
}

/// `set_object_rotation` of the part to `degrees` (stored).
fn command(degrees: &'static str) -> Route {
    let run = move |app: &mut Signex| {
        let command = AppCommandId::new("set_object_rotation").expect("a catalog id");
        let id = format!("id={}", Uuid::from_u128(PART));
        let rotation = format!("rotation={degrees}");
        let args = CommandArgs::parse_operands(&command, &[id.as_str(), rotation.as_str()])
            .expect("operands");
        match app.run_operands_settled(&command, &args).0 {
            CommandOutcome::Answered(_) => {}
            other => panic!("set_object_rotation {degrees}: {other:?}"),
        }
    };
    (format!("set_object_rotation {degrees}"), Box::new(run))
}

/// #4148 review: the texts a person placed go round with their part when it
/// is the only thing selected too, by the keys, by the mirror toggles of
/// Properties, and by an angle set in its Rotation row or by
/// `set_object_rotation` (every route, UX edge ruling 2026-12-22); each is
/// one undo step.
#[test]
fn placed_texts_go_round_with_a_part_turned_or_mirrored_alone() {
    let uuid = Uuid::from_u128(PART);
    let panel = |msg| Message::Dock(DockMessage::Panel(msg));
    // The text stands at (4, 1) from the part.
    let cases: Vec<(Route, (f64, f64))> = vec![
        (
            sent(Message::Edit(EditMsg::RotateSelectedClockwise)),
            (-1.0, 4.0),
        ),
        (
            sent(Message::Edit(EditMsg::RotateSelectedCounterclockwise)),
            (1.0, -4.0),
        ),
        (sent(Message::Edit(EditMsg::MirrorSelectedX)), (4.0, -1.0)),
        (sent(Message::Edit(EditMsg::MirrorSelectedY)), (-4.0, 1.0)),
        (
            sent(panel(PanelMsg::ToggleSymbolMirrorX(uuid))),
            (4.0, -1.0),
        ),
        (
            sent(panel(PanelMsg::ToggleSymbolMirrorY(uuid))),
            (-4.0, 1.0),
        ),
        // Stored angles are counter-clockwise: 90 is the counter-clockwise
        // key, 270 the clockwise one, 180 two quarter turns in one step.
        (row(90.0), (1.0, -4.0)),
        (row(180.0), (-4.0, -1.0)),
        (command("270"), (-1.0, 4.0)),
        (command("180"), (-4.0, -1.0)),
    ];
    for ((said, act), (dx, dy)) in cases {
        let mut app = app();
        let engine = app.document_state.active_engine_mut().expect("engine");
        let text = SelectedItem::new(Uuid::from_u128(TEXT), SelectedKind::SymbolParamField);
        let at = part_text(engine.document());
        let drag = signex_engine::Command::MoveSelection {
            items: vec![text],
            dx: 14.0 - at.x,
            dy: 11.0 - at.y,
            keep_wires: false,
            wiring: Default::default(),
        };
        engine.execute(drag).expect("the text is dragged");
        assert!(part(&app).fields_user_placed);
        let before = part(&app).clone();
        app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(uuid, SelectedKind::Symbol)];

        act(&mut app);

        let text = part(&app).field_texts[0].text.position;
        assert!(
            (text.x - 10.0 - dx).abs() < 1e-9 && (text.y - 10.0 - dy).abs() < 1e-9,
            "{said}: {text:?}"
        );
        assert_eq!(part(&app).position, before.position, "{said}: in place");
        assert_ne!(
            (
                part(&app).rotation,
                part(&app).mirror_x,
                part(&app).mirror_y
            ),
            (before.rotation, before.mirror_x, before.mirror_y),
            "{said}: the part turned"
        );
        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(*part(&app), before, "{said}: one undo");
    }
}

/// The part with its parameter text placed by the user at (4, 1) from it.
fn placed(s: &mut Symbol) {
    s.fields_user_placed = true;
    s.fields_autoplaced = false;
    s.field_texts[0].text.position = Point::new(14.0, 11.0);
}

fn select_part(app: &mut Signex) {
    app.interaction_state.active_canvas_mut().selected = vec![SelectedItem::new(
        Uuid::from_u128(PART),
        SelectedKind::Symbol,
    )];
}

/// A mirrored part (one mirror axis: a stored angle runs clockwise on
/// screen) set to 90 by its Rotation row or by `set_object_rotation` ends as
/// the clockwise key leaves it, its placed text gone round too; one undo
/// step.
#[test]
fn a_mirrored_part_set_to_an_angle_ends_as_the_rotate_key_leaves_it() {
    let mirrored = |s: &mut Symbol| {
        placed(s);
        s.mirror_x = true;
    };
    let mut keyed = app_with_part(mirrored);
    select_part(&mut keyed);
    let _ = keyed.update(Message::Edit(EditMsg::RotateSelectedClockwise));
    let expected = part(&keyed).clone();
    assert!(
        (expected.rotation - 90.0).abs() < 1e-9,
        "{}",
        expected.rotation
    );
    assert_ne!(part_text(doc(&keyed)), Point::new(14.0, 11.0), "the key");

    for (said, act) in [row(90.0), command("90")] {
        let mut app = app_with_part(mirrored);
        select_part(&mut app);
        let before = part(&app).clone();
        act(&mut app);
        assert_eq!(*part(&app), expected, "{said}");
        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(*part(&app), before, "{said}: one undo");
    }
}

/// The angle a part with placed texts already has, set by its Rotation row
/// or by `set_object_rotation`, is no edit: nothing moves and no undo step.
#[test]
fn the_angle_a_part_with_placed_texts_has_is_no_edit() {
    let turned = |s: &mut Symbol| {
        placed(s);
        s.rotation = 90.0;
    };
    for (said, act) in [row(90.0), command("90")] {
        let mut app = app_with_part(turned);
        select_part(&mut app);
        let before = part(&app).clone();
        act(&mut app);
        assert_eq!(*part(&app), before, "{said}");
        let engine = app.document_state.active_engine().expect("engine");
        assert!(!engine.can_undo(), "{said}: no undo step");
    }
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

fn part_text(sheet: &SchematicSheet) -> Point {
    sheet.symbols[0].field_texts[0].text.position
}
