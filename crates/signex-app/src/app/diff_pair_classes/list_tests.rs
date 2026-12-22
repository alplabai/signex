//! #2952: `list_diff_pairs` answers the project's differential pairs, by
//! directive or by name, as the CLI and an agent read them.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::diff_pair_class::DiffPairClass;
use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchDirective,
    SchematicSheet, Symbol, Wire,
};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::keymap::AppCommandId;

const DIRECTIVE: u128 = 90;

/// A one-pin part, so a wire with a test point at each end is a net.
fn test_point_symbol() -> LibSymbol {
    let pin = LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 0.0,
            name: String::new(),
            number: "1".to_string(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    };
    LibSymbol {
        id: "TP".to_string(),
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: vec![pin],
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

/// One named net per entry: a wire at y = 10·i, its label at the left end
/// and a test point at each end.
fn nets(names: &[&str]) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet
        .lib_symbols
        .insert("TP".to_string(), test_point_symbol());
    for (i, name) in names.iter().enumerate() {
        let y = 10.0 * i as f64;
        sheet.wires.push(Wire {
            uuid: Uuid::now_v7(),
            start: Point::new(0.0, y),
            end: Point::new(10.0, y),
            ..Default::default()
        });
        sheet
            .labels
            .push(Label::new(*name, Point::new(0.0, y), LabelType::Net));
        for x in [0.0, 10.0] {
            sheet.symbols.push(Symbol {
                uuid: Uuid::now_v7(),
                lib_id: "TP".to_string(),
                reference: format!("TP{}", sheet.symbols.len() + 1),
                position: Point::new(x, y),
                ..Default::default()
            });
        }
    }
    sheet
}

/// Project `a.snxsch` + `b.snxsch`, the class `USB90`; `a` is open with a
/// USB pair its directive marks and a CLK pair found by name; `b` is not.
fn app(dir: &std::path::Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    app.document_state.projects[0]
        .data
        .schematic_design
        .diff_pair_classes = vec![DiffPairClass::named("USB90")];
    let mut a = nets(&["USB_D_P", "USB_D_N", "CLK+", "CLK-"]);
    a.directives.push(SchDirective::DiffPair {
        uuid: Uuid::from_u128(DIRECTIVE),
        position: Point::new(5.0, 0.0),
        class: Some("USB90".to_string()),
        display: Default::default(),
    });
    open_with(&mut app.document_state, &dir.join("a.snxsch"), a);
    app
}

/// The answer once its reads land (#4112).
fn run(app: &mut Signex, document: &str) -> CommandOutcome {
    let command = AppCommandId::new("list_diff_pairs").expect("a catalog id");
    let operand = format!("document={document}");
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

fn answer(app: &mut Signex, document: &str) -> Value {
    match run(app, document) {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn the_pairs_of_the_project_are_listed_with_class_and_how_they_were_found() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app(dir.path());
    let project = app.document_state.projects[0].path.display().to_string();
    let value = answer(&mut app, &project);
    assert_eq!(value["count"], 2, "{value}");
    // #4112: b.snxsch is not open and not on disk, so it is named as unread.
    assert_eq!(
        value["unread_sheets"],
        json!([{
            "path": dir.path().join("b.snxsch").display().to_string(),
            "reason": "missing",
        }]),
        "{value}"
    );
    assert_eq!(
        value["pairs"],
        json!([
            {
                "name": "USB_D",
                "positive": "USB_D_P",
                "negative": "USB_D_N",
                "class": "USB90",
                "found_by": "directive",
                "directive": Uuid::from_u128(DIRECTIVE).to_string(),
                "sheet": "a.snxsch",
            },
            {
                "name": "CLK",
                "positive": "CLK+",
                "negative": "CLK-",
                "class": null,
                "found_by": "suffix",
                "directive": null,
                "sheet": "a.snxsch",
            },
        ])
    );
}

/// A sheet of the project names it as well as the project file does, and
/// the list is what `signex_net::listed_pairs` finds on the open sheets.
#[test]
fn a_sheet_of_the_project_names_the_same_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app(dir.path());
    let project = app.document_state.projects[0].path.display().to_string();
    let sheet: PathBuf = dir.path().join("a.snxsch");
    let by_project = answer(&mut app, &project);
    let by_sheet = answer(&mut app, &sheet.display().to_string());
    assert_eq!(by_project, by_sheet);
    let id = app.document_state.projects[0].id;
    let classes = vec![DiffPairClass::named("USB90")];
    let listed = signex_net::listed_pairs(&app.project_open_sheets(id), &classes);
    assert_eq!(by_project["count"], listed.len());
}

/// Write `sheet` to `dir/name`, as a saved sheet that is not open.
fn save(dir: &std::path::Path, name: &str, sheet: SchematicSheet) {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("encode");
    std::fs::write(dir.join(name), text).expect("write sheet");
}

/// #4112: with no sheet open, the pairs are read from the saved sheets: one
/// found by name, one a directive places, the same list as with them open.
#[test]
fn the_pairs_of_sheets_that_are_not_open_are_listed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    app.document_state.projects[0]
        .data
        .schematic_design
        .diff_pair_classes = vec![DiffPairClass::named("USB90")];
    let mut a = nets(&["USB_D_P", "USB_D_N"]);
    a.directives.push(SchDirective::DiffPair {
        uuid: Uuid::from_u128(DIRECTIVE),
        position: Point::new(5.0, 0.0),
        class: Some("USB90".to_string()),
        display: Default::default(),
    });
    save(dir.path(), "a.snxsch", a);
    save(dir.path(), "b.snxsch", nets(&["D+", "D-"]));
    let project = app.document_state.projects[0].path.display().to_string();

    let closed = answer(&mut app, &project);

    assert_eq!(closed["unread_sheets"], json!([]), "{closed}");
    assert_eq!(
        closed["pairs"],
        json!([
            {
                "name": "USB_D",
                "positive": "USB_D_P",
                "negative": "USB_D_N",
                "class": "USB90",
                "found_by": "directive",
                "directive": Uuid::from_u128(DIRECTIVE).to_string(),
                "sheet": "a.snxsch",
            },
            {
                "name": "D",
                "positive": "D+",
                "negative": "D-",
                "class": null,
                "found_by": "suffix",
                "directive": null,
                "sheet": "b.snxsch",
            },
        ]),
        "{closed}"
    );

    // The same pairs with both sheets open.
    for name in ["a.snxsch", "b.snxsch"] {
        let path = dir.path().join(name);
        let text = std::fs::read_to_string(&path).expect("read sheet");
        let sheet = signex_types::format::SnxSchematic::parse(&text)
            .expect("parse")
            .sheet;
        open_with(&mut app.document_state, &path, sheet);
    }
    assert_eq!(answer(&mut app, &project), closed);
}

/// #4112: one saved project read three ways. Closed and then opened
/// unchanged, the list is the same; after an unsaved edit of the pair
/// directive, the list shows the edit, and the suffix pair beside it stays.
#[test]
fn closed_open_and_unsaved_reads_agree_until_the_directive_is_edited() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.document_state.projects[0]
        .data
        .schematic_design
        .diff_pair_classes = vec![DiffPairClass::named("USB90")];
    let mut a = nets(&["USB_D_P", "USB_D_N", "D+", "D-"]);
    a.directives.push(SchDirective::DiffPair {
        uuid: Uuid::from_u128(DIRECTIVE),
        position: Point::new(5.0, 0.0),
        class: Some("USB90".to_string()),
        display: Default::default(),
    });
    save(dir.path(), "a.snxsch", a);
    let project = app.document_state.projects[0].path.display().to_string();
    let path = dir.path().join("a.snxsch");

    let closed = answer(&mut app, &project);
    assert_eq!(closed["unread_sheets"], json!([]), "{closed}");
    assert_eq!(pair_names(&closed), vec!["USB_D", "D"], "{closed}");
    assert_eq!(closed["pairs"][0]["class"], "USB90", "{closed}");
    assert_eq!(closed["pairs"][0]["found_by"], "directive", "{closed}");
    assert_eq!(closed["pairs"][1]["found_by"], "suffix", "{closed}");

    let text = std::fs::read_to_string(&path).expect("read sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("parse")
        .sheet;
    open_with(&mut app.document_state, &path, sheet);
    assert_eq!(answer(&mut app, &project), closed, "opened unchanged");

    // The directive loses its class in memory; the file keeps it.
    let edited = SchDirective::DiffPair {
        uuid: Uuid::from_u128(DIRECTIVE),
        position: Point::new(5.0, 0.0),
        class: None,
        display: Default::default(),
    };
    (app.document_state.engines.get_mut(&path))
        .expect("the open sheet")
        .execute(signex_engine::Command::UpdateDirective { directive: edited })
        .expect("update the directive");

    let unsaved = answer(&mut app, &project);
    let mut expected = closed.clone();
    expected["pairs"][0]["class"] = Value::Null;
    assert_eq!(unsaved, expected, "the unsaved edit is listed");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read sheet"),
        text,
        "the edit is not saved"
    );
}

/// The names of the pairs an answer lists, in its order.
fn pair_names(value: &Value) -> Vec<String> {
    (value["pairs"].as_array().expect("pairs").iter())
        .map(|pair| pair["name"].as_str().unwrap_or("-").to_string())
        .collect()
}

/// #4112 review: in a confined run (a headless run or a command client) a
/// declared page outside the project folder is refused, even when the person
/// holds it open: it is named in `unread_sheets` as `refused` and none of its
/// pairs, held or on disk, are listed (#3080). A closed page inside the folder
/// is still read. The person's own list takes the held page.
#[test]
fn a_confined_list_names_a_held_page_outside_the_folder_as_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("tempdir");
    let far = outside.path().join("c.snxsch");
    let far_name = far.display().to_string();
    let mut app = app_workspace(
        &dir.path().to_string_lossy(),
        &["a.snxsch", "b.snxsch", far_name.as_str()],
    );
    save(dir.path(), "a.snxsch", nets(&["CLK+", "CLK-"]));
    save(dir.path(), "b.snxsch", nets(&["D+", "D-"]));
    save(outside.path(), "c.snxsch", nets(&["X+", "X-"]));
    open_with(&mut app.document_state, &far, nets(&["HELD+", "HELD-"]));
    let project = app.document_state.projects[0].path.display().to_string();

    let person = answer(&mut app, &project);
    assert!(
        pair_names(&person).contains(&"HELD".to_string()),
        "{person}"
    );

    app.agent.serving = true;
    let confined = answer(&mut app, &project);

    assert_eq!(
        confined["unread_sheets"],
        json!([{ "path": far_name, "reason": "refused" }]),
        "{confined}"
    );
    assert_eq!(pair_names(&confined), vec!["CLK", "D"], "{confined}");
    assert_eq!(confined["count"], 2, "{confined}");
}

/// #4112: a sheet that exists but is not a sheet is named with why, and
/// the pairs of the sheets read are still listed.
#[test]
fn a_sheet_that_cannot_be_read_is_named_with_why() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    save(dir.path(), "a.snxsch", nets(&["CLK+", "CLK-"]));
    std::fs::write(dir.path().join("b.snxsch"), "not a sheet").expect("write");
    let project = app.document_state.projects[0].path.display().to_string();

    let value = answer(&mut app, &project);

    assert_eq!(value["count"], 1, "{value}");
    assert_eq!(value["pairs"][0]["name"], "CLK", "{value}");
    assert_eq!(
        value["unread_sheets"],
        json!([{
            "path": dir.path().join("b.snxsch").display().to_string(),
            "reason": "not_a_sheet",
        }]),
        "{value}"
    );
}

#[test]
fn a_document_outside_any_project_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app(dir.path());
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let loose = elsewhere.path().join("loose.snxsch");
    let outcome = run(&mut app, &loose.display().to_string());
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert!(!reason.render_en_us().is_empty());
}
