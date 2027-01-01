//! #4400: `set_object_text` sets the font of a sheet symbol's name and file
//! name and of a sheet entry, each call one undo step.

use serde_json::{Value, json};
use signex_types::schematic::{ChildSheet, Point, SchematicSheet, SheetPin, SheetTextFont};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;

const CHILD: Uuid = Uuid::from_u128(0x4400_0011);
const PIN: Uuid = Uuid::from_u128(0x4400_0012);
const NOT_DRAWN_WHY: &str =
    "the canvas does not draw this text; its font shows in SVG and PDF export only";

/// #4436: a harness-typed sheet entry draws its type, not its name, on
/// the canvas and in export, so its font is said to be stored but drawn
/// nowhere; a plain entry's is drawn.
#[test]
fn a_harness_typed_entry_says_its_font_is_not_drawn() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let mut typed = sheet();
    typed.harness.entry_types.insert(PIN, "SPI_BUS".into());
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), typed);
    let answer = answered(run(&mut app, PIN, "text", &["font=Roboto", "bold=true"]));
    assert_eq!(answer["text"]["font_drawn"], json!(false));
    assert_eq!(
        answer["text"]["font_why"],
        json!(
            "the font is stored but not drawn, on the canvas or in export, \
             while the entry has a harness type"
        )
    );

    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.path().join("plain.snxsch"), sheet());
    let answer = answered(run(&mut app, PIN, "text", &["font=Iosevka"]));
    assert_eq!(answer["text"].get("font_drawn"), None);
}

fn sheet() -> SchematicSheet {
    SchematicSheet {
        child_sheets: vec![ChildSheet {
            uuid: CHILD,
            name: "Power".into(),
            filename: "power.snxsch".into(),
            position: Point::new(20.0, 20.0),
            size: (30.0, 20.0),
            stroke_width: 0.0,
            fill: Default::default(),
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: PIN,
                name: "VIN".into(),
                direction: "input".into(),
                position: Point::new(20.0, 25.0),
                rotation: 180.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        ..Default::default()
    }
}

fn run(app: &mut Signex, id: Uuid, field: &str, rest: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("set_object_text").expect("a catalog id");
    let mut operands = vec![format!("id={id}"), format!("field={field}")];
    operands.extend(rest.iter().map(ToString::to_string));
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn fonts(app: &Signex) -> [SheetTextFont; 3] {
    let child = &app
        .document_state
        .active_engine()
        .expect("engine")
        .document()
        .child_sheets[0];
    [
        child.name_font.clone(),
        child.filename_font.clone(),
        child.pins[0].font.clone(),
    ]
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn each_sheet_text_takes_its_font_in_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet());
    for (at, (id, field)) in [(CHILD, "name"), (CHILD, "file_name"), (PIN, "text")]
        .into_iter()
        .enumerate()
    {
        let answer = answered(run(
            &mut app,
            id,
            field,
            &["font=Iosevka", "font_size=2.0", "bold=true"],
        ));
        let mut expected = json!({
            "field": field,
            "font": "Iosevka",
            "font_size": 2.0,
            "bold": true,
            "italic": false,
        });
        // #4436: the canvas draws no file name, so its answer says so.
        if field == "file_name" {
            expected["font_drawn"] = json!(false);
            expected["font_why"] = json!(NOT_DRAWN_WHY);
        }
        assert_eq!(answer["text"], expected);
        let set = fonts(&app)[at].clone();
        assert_eq!(set.size, Some(2.0));
        assert!(set.style.bold);

        let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
        assert!(fonts(&app)[at].is_default(), "one step for {field}");
    }
}

#[test]
fn a_sheet_text_takes_no_value_and_needs_something_to_set() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet());
    for (field, rest, needle) in [
        ("name", &["value=Other"][..], "in Properties"),
        ("name", &[][..], "name what to set"),
        ("value", &["bold=true"][..], "no `value`"),
    ] {
        match run(&mut app, CHILD, field, rest) {
            CommandOutcome::Disabled { reason } => {
                use signex_i18n::RenderTranslatable;
                let reason = reason.render_en_us();
                assert!(reason.contains(needle), "{field} {rest:?}: {reason}");
            }
            other => panic!("not refused: {other:?}"),
        }
    }
    assert!(fonts(&app).iter().all(SheetTextFont::is_default));
}
