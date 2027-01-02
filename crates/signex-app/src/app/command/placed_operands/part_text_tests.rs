//! #4070: `set_part_text` shows, hides and places a part's designator, value
//! and parameter texts from operands (the command-client path), each call one
//! engine edit and one undo step.

use std::path::Path;

use serde_json::Value;
use signex_engine::{Command, SymbolTextField};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{HAlign, Point, SchematicSheet, Symbol, TextProp, VAlign};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::sheet_target::PartText;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::commands::part_texts::{PartTextChange, part_text_command};
use crate::keymap::AppCommandId;

const PART: u128 = 1;
const PORT: u128 = 2;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn value_text() -> TextProp {
    TextProp {
        position: Point::new(10.0, 14.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Center,
        hidden: false,
    }
}

/// R1 (10k, Tolerance 1%) and a power port VCC.
fn part() -> Symbol {
    let mut part = Symbol {
        uuid: id(PART),
        lib_id: "Device:R".into(),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(10.0, 10.0),
        val_text: Some(value_text()),
        ..Default::default()
    };
    part.fields.insert("Tolerance".into(), "1%".into());
    part
}

fn sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![
            part(),
            Symbol {
                uuid: id(PORT),
                lib_id: "power:VCC".into(),
                reference: "#PWR01".into(),
                value: "VCC".into(),
                is_power: true,
                position: Point::new(40.0, 10.0),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn app_with(dir: &Path, sheet: SchematicSheet) -> Signex {
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet);
    app
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

fn run(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("set_part_text").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

#[test]
fn a_parameter_is_shown_placed_and_hidden_one_undo_step_each() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), sheet());
    let r1: &str = &format!("id={}", id(PART));

    let shown = answered(run(&mut app, &[r1, "text=Tolerance", "shown=true"]));
    assert_eq!(shown["part_text"]["text"], "Tolerance");
    assert_eq!(shown["part_text"]["shown"], true);
    let first = doc(&app).symbols[0].field_texts[0].clone();
    assert!(doc(&app).symbols[0].shows_field_text("Tolerance"));

    let placed = answered(run(
        &mut app,
        &[
            r1,
            "text=Tolerance",
            "show_name=true",
            "at=30,40",
            "rotation=90",
            "font_size=2",
            "font=Roboto",
            "justify_h=right",
            "justify_v=top",
        ],
    ));
    assert_eq!(placed["part_text"]["at"], serde_json::json!([30.0, 40.0]));
    assert_eq!(placed["part_text"]["justify_h"], "right");
    let text = &doc(&app).symbols[0].field_texts[0];
    assert_eq!(text.uuid, first.uuid, "the text keeps its id");
    assert!(text.show_name);
    assert_eq!(
        text.text,
        TextProp {
            position: Point::new(30.0, 40.0),
            rotation: 90.0,
            font_size: 2.0,
            font_family: Some("Roboto".into()),
            style: Default::default(),
            justify_h: HAlign::Right,
            justify_v: VAlign::Top,
            hidden: false,
        }
    );

    answered(run(&mut app, &[r1, "text=Tolerance", "shown=false"]));
    assert!(!doc(&app).symbols[0].shows_field_text("Tolerance"));
    assert_eq!(
        doc(&app).symbols[0].field_texts[0].text.position,
        Point::new(30.0, 40.0),
        "hiding keeps its place"
    );

    for _ in 0..3 {
        undo(&mut app);
    }
    assert!(doc(&app).symbols[0].field_texts.is_empty());
}

#[test]
fn the_designator_and_the_value_texts_are_set_the_same_way() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), sheet());
    let r1: &str = &format!("id={}", id(PART));

    answered(run(
        &mut app,
        &[r1, "text=value", "shown=false", "font_size=2.5"],
    ));
    let value = doc(&app).symbols[0].val_text.clone().expect("value text");
    assert!(value.hidden);
    assert_eq!(value.font_size, 2.5);
    assert_eq!(value.position, value_text().position, "the rest is kept");

    let designator = answered(run(&mut app, &[r1, "text=designator", "at=12,6"]));
    assert_eq!(designator["part_text"]["show_name"], Value::Null);
    let reference = doc(&app).symbols[0]
        .ref_text
        .clone()
        .expect("designator text");
    assert_eq!(reference.position, Point::new(12.0, 6.0));

    undo(&mut app);
    assert_eq!(doc(&app).symbols[0].ref_text, None);
    undo(&mut app);
    assert_eq!(doc(&app).symbols[0].val_text, Some(value_text()));
}

/// #4394: `bold` and `italic` set the text's style, each on its own, one
/// undo step a call, and the answer says what is stored.
#[test]
fn bold_and_italic_set_a_part_texts_style() {
    use signex_types::schematic::TextStyle;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), sheet());
    let r1: &str = &format!("id={}", id(PART));

    let bold = answered(run(&mut app, &[r1, "text=value", "bold=true"]));
    assert_eq!(bold["part_text"]["bold"], true);
    assert_eq!(bold["part_text"]["italic"], false);
    answered(run(&mut app, &[r1, "text=value", "italic=true"]));
    let value = doc(&app).symbols[0].val_text.clone().expect("value text");
    assert_eq!(
        value.style,
        TextStyle {
            bold: true,
            italic: true
        }
    );
    assert_eq!(value.position, value_text().position, "the rest is kept");

    let shown = answered(run(
        &mut app,
        &[r1, "text=Tolerance", "shown=true", "bold=true"],
    ));
    assert_eq!(shown["part_text"]["bold"], true);
    assert!(doc(&app).symbols[0].field_texts[0].text.style.bold);

    for _ in 0..3 {
        undo(&mut app);
    }
    assert_eq!(doc(&app).symbols[0].val_text, Some(value_text()));
    assert!(doc(&app).symbols[0].field_texts.is_empty());
}

#[test]
fn what_cannot_be_set_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut locked = sheet();
    locked.symbols[0].locked = true;
    let mut app = app_with(dir.path(), sheet());
    let r1: &str = &format!("id={}", id(PART));
    let port: &str = &format!("id={}", id(PORT));
    for (operands, needle) in [
        (vec![r1, "text=Power", "shown=true"], "no parameter"),
        (vec![r1, "text=footprint", "shown=true"], "no parameter"),
        (vec![r1, "text=value", "show_name=true"], "parameter's text"),
        (vec![r1, "text=Tolerance"], "name what to set"),
        (vec![r1, "text=value", "justify_h=middle"], "`justify_h`"),
        (vec![port, "text=value", "shown=false"], "fixed to the port"),
    ] {
        let reason = refusal(run(&mut app, &operands));
        assert!(reason.contains(needle), "{operands:?}: {reason}");
    }
    let r1_part = &doc(&app).symbols[0];
    assert!(r1_part.field_texts.is_empty());
    assert_eq!(r1_part.val_text, Some(value_text()));

    let other = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(other.path(), locked);
    let reason = refusal(run(&mut app, &[r1, "text=Tolerance", "shown=true"]));
    assert!(reason.contains("locked"), "{reason}");
    assert!(doc(&app).symbols[0].field_texts.is_empty());
}

#[test]
fn a_first_parameter_text_is_placed_as_the_eye_places_it() {
    let symbol = part();
    let change = PartTextChange {
        font_size: Some(2.0),
        ..PartTextChange::default()
    };
    let which = PartText::from_word(" Tolerance ");
    let command = part_text_command(&symbol, &which, &change, id(7)).expect("a command");
    let mut want = symbol.new_field_text("Tolerance", id(7));
    want.text.font_size = 2.0;
    match command {
        Command::SetSymbolFieldText {
            symbol_id,
            name,
            text,
        } => {
            assert_eq!((symbol_id, name.as_str()), (id(PART), "Tolerance"));
            assert_eq!(text, Some(want));
        }
        other => panic!("not a parameter text edit: {other:?}"),
    }
    let value = part_text_command(&symbol, &PartText::Value, &change, id(7)).expect("value");
    assert!(matches!(
        value,
        Command::SetSymbolTextProp {
            field: SymbolTextField::Value,
            ..
        }
    ));
}
