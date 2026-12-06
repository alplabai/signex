//! #1303: Import Pin Assignments… reads a file into a preview that changes
//! nothing until Apply, and Apply is one undo step across the project's
//! sheets.

use std::path::{Path, PathBuf};

use signex_output::pin_assign::{PinPlan, PinRowState};
use signex_types::schematic::{
    HAlign, Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point,
    SchematicSheet, Symbol, pin_tips,
};
use uuid::Uuid;

use super::{PartPlan, PinImportMsg, PinRowKey};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::ModalId;
use crate::app::{EditMsg, Message, Signex};
use crate::io_ports::{HeadlessAnswers, IoPorts};
use crate::task_driver::TaskDriver;

fn lib_pin(name: &str, number: &str, y: f64) -> LibPin {
    LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, y),
            rotation: 0.0,
            length: 2.54,
            name: name.to_string(),
            number: number.to_string(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    }
}

/// A part with pins PA5 (10) and PB1 (11), both pointing right into the body.
fn mcu() -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "MCU" })).expect("a library symbol");
    lib.pins = vec![lib_pin("PA5", "10", 0.0), lib_pin("PB1", "11", 5.08)];
    lib
}

/// A sheet holding the part U1 (symbol `n`) at `at`.
fn mcu_sheet(n: u128, at: (f64, f64)) -> SchematicSheet {
    let mut doc = SchematicSheet {
        uuid: Uuid::now_v7(),
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(n),
            lib_id: "MCU".to_string(),
            reference: "U1".to_string(),
            position: Point::new(at.0, at.1),
            unit: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    doc.lib_symbols.insert("MCU".to_string(), mcu());
    doc
}

/// The tip of the pin numbered `number` on the sheet's U1.
fn tip_of(doc: &SchematicSheet, number: &str) -> Point {
    let symbol = &doc.symbols[0];
    let lib = doc.body_of(symbol).expect("body");
    pin_tips(lib, symbol)
        .find(|(pin, _)| pin.pin.number == number)
        .map(|(_, tip)| tip)
        .expect("pin")
}

fn net_label(n: u128, text: &str, at: Point) -> Label {
    Label::with_id(Uuid::from_u128(n), text, at, LabelType::Net)
}

/// An app with U1 on `power` and again on `logic`, both open, `power`
/// active, dialogs answered from the returned answers.
fn two_sheets(
    dir: &Path,
    power: SchematicSheet,
    logic: SchematicSheet,
) -> (Signex, HeadlessAnswers, PathBuf, PathBuf) {
    let answers = HeadlessAnswers::default();
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.io = IoPorts::headless(answers.clone());
    let (power_path, logic_path) = (dir.join("power.snxsch"), dir.join("logic.snxsch"));
    add_sheet_with(&mut app, &power_path, power);
    add_sheet_with(&mut app, &logic_path, logic);
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(power_path.clone());
    app.sync_canvas_from_visible_schematic(crate::schematic_runtime::RenderInvalidation::FULL);
    (app, answers, power_path, logic_path)
}

fn plain_sheets(dir: &Path) -> (Signex, HeadlessAnswers, PathBuf, PathBuf) {
    two_sheets(dir, mcu_sheet(1, (100.0, 50.0)), mcu_sheet(2, (50.0, 80.0)))
}

fn send(app: &mut Signex, msg: PinImportMsg) {
    TaskDriver::new()
        .send(app, Message::from(msg))
        .expect("settles");
}

const PINS: &str = "Pin Name,Net\nPA5,LED\nPB1,CLK\n";

/// Pick `text`, written as `name` in `dir`, in the Import dialog.
fn import(app: &mut Signex, answers: &HeadlessAnswers, dir: &Path, name: &str, text: &str) {
    let file = dir.join(name);
    std::fs::write(&file, text).expect("write the pin file");
    answers.set("path", file.display().to_string());
    send(app, PinImportMsg::ImportRequested);
}

fn planned(app: &Signex) -> PinPlan {
    match app.pin_import_plan().expect("a plan").part {
        PartPlan::Planned(plan) => plan,
        other => panic!("expected a planned part, got {other:?}"),
    }
}

fn labels_on(app: &Signex, sheet: &Path) -> Vec<Label> {
    app.document_state.engines[sheet].document().labels.clone()
}

/// A file read through the picker opens the preview on the part whose pins
/// it names, planned over every sheet of the project; typing another
/// reference plans again.
#[test]
fn a_picked_file_builds_the_preview() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, power, logic) = plain_sheets(dir.path());
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);

    let state = app.ui_state.pin_import.as_deref().expect("the preview");
    assert_eq!(state.part_ref, "U1", "the part its pins match");
    assert_eq!(
        state.file.file_name().and_then(|n| n.to_str()),
        Some("pins.csv")
    );
    assert_eq!(app.pin_import_subtitle().as_deref(), Some("pins.csv"));
    let plan = app.pin_import_plan().expect("a plan");
    assert_eq!(plan.paths, vec![power.clone(), logic.clone()]);
    let planned = planned(&app);
    assert_eq!(planned.rows.len(), 4, "two pins on each of two sheets");
    assert!(planned.rows.iter().all(|r| r.state == PinRowState::New));
    assert!(planned.unmatched.is_empty());
    assert!(labels_on(&app, &power).is_empty(), "nothing changes yet");

    send(&mut app, PinImportMsg::PartChanged("U9".to_string()));
    assert!(matches!(
        app.pin_import_plan().expect("plan").part,
        PartPlan::Missing
    ));
    send(&mut app, PinImportMsg::PartChanged(" ".to_string()));
    assert!(matches!(
        app.pin_import_plan().expect("plan").part,
        PartPlan::Blank
    ));
    send(&mut app, PinImportMsg::PartChanged(" U1".to_string()));
    assert_eq!(planned(&app).rows.len(), 4);
}

/// A file no part matches opens with the reference blank, and a reference no
/// symbol has plans nothing and applies nothing.
#[test]
fn a_reference_with_no_match_applies_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, power, _logic) = plain_sheets(dir.path());
    import(
        &mut app,
        &answers,
        dir.path(),
        "pins.csv",
        "pin name,net\nZZ9,X\n",
    );
    let state = app.ui_state.pin_import.as_deref().expect("the preview");
    assert_eq!(state.part_ref, "", "no part takes a pin of the file");
    assert!(matches!(
        app.pin_import_plan().expect("plan").part,
        PartPlan::Blank
    ));

    send(&mut app, PinImportMsg::PartChanged("U9".to_string()));
    send(&mut app, PinImportMsg::PreviewAccepted);
    assert!(app.ui_state.pin_import.is_some(), "the preview stays open");
    assert!(labels_on(&app, &power).is_empty());

    send(&mut app, PinImportMsg::PartChanged("U1".to_string()));
    let planned = planned(&app);
    assert!(planned.rows.is_empty());
    assert_eq!(planned.unmatched.len(), 1, "ZZ9 is on no pin");
    send(&mut app, PinImportMsg::PreviewAccepted);
    assert!(app.ui_state.pin_import.is_some(), "nothing was ticked");
}

/// A file that cannot be read opens nothing and says why, with its name, in
/// Messages.
#[test]
fn a_parse_error_is_a_messages_line_and_opens_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, _power, _logic) = plain_sheets(dir.path());
    let since = crate::diagnostics::recent_entries().last().map(|e| e.id);
    import(
        &mut app,
        &answers,
        dir.path(),
        "wrong.csv",
        "alpha,beta\n1,2\n",
    );
    assert!(app.ui_state.pin_import.is_none());
    let logged = |needle: &str| {
        crate::diagnostics::recent_entries()
            .into_iter()
            .any(|e| Some(e.id) > since && e.message.contains(needle))
    };
    assert!(logged("wrong.csv"), "the line names the file");
    assert!(logged("no pin column"), "and the reason");

    import(&mut app, &answers, dir.path(), "pins.bin", "x");
    assert!(app.ui_state.pin_import.is_none());
    assert!(logged("pins.bin"));
    assert!(logged("not a supported pin file"));
}

/// A new pin is ticked, a conflict is not, a pin that already carries the
/// net is shown but cannot be ticked.
#[test]
fn the_default_ticks_are_new_on_conflict_off_same_not_tickable() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut power = mcu_sheet(1, (100.0, 50.0));
    let (pa5, pb1) = (tip_of(&power, "10"), tip_of(&power, "11"));
    power.labels.push(net_label(10, "LED", pa5));
    power.labels.push(net_label(11, "OLD", pb1));
    let (mut app, answers, power_path, _logic) =
        two_sheets(dir.path(), power, mcu_sheet(2, (50.0, 80.0)));
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);

    let planned = planned(&app);
    let state = app.ui_state.pin_import.as_deref().expect("the preview");
    let row = |sheet: usize, number: &str| {
        planned
            .rows
            .iter()
            .find(|r| r.sheet == sheet && r.pin_number == number)
            .expect("row")
    };
    assert_eq!(row(0, "10").state, PinRowState::Same);
    assert_eq!(
        row(0, "11").state,
        PinRowState::Conflict {
            existing: "OLD".to_string()
        }
    );
    assert_eq!(row(1, "10").state, PinRowState::New);
    assert!(!state.is_ticked(row(0, "10")));
    assert!(!state.is_ticked(row(0, "11")));
    assert!(state.is_ticked(row(1, "10")));
    assert!(state.is_ticked(row(1, "11")));

    // A press flips a conflict on and a new pin off; a Same row stays off.
    for key in [row(0, "10"), row(0, "11"), row(1, "11")].map(PinRowKey::of) {
        send(&mut app, PinImportMsg::RowToggled(key));
    }
    let state = app.ui_state.pin_import.as_deref().expect("the preview");
    assert!(!state.is_ticked(row(0, "10")), "already labelled stays off");
    assert!(state.is_ticked(row(0, "11")), "the conflict was ticked");
    assert!(!state.is_ticked(row(1, "11")), "the new pin was unticked");
    assert_eq!(state.ticked_rows(&planned).len(), 2);

    send(&mut app, PinImportMsg::PreviewAccepted);
    let mut texts: Vec<String> = labels_on(&app, &power_path)
        .into_iter()
        .map(|l| l.text)
        .collect();
    texts.sort();
    assert_eq!(
        texts,
        ["CLK", "LED"],
        "the ticked conflict replaces the old label"
    );
}

/// A ticked conflict at a labelled tip leaves exactly one label there, with
/// the file's name, and one Undo brings the old label back.
#[test]
fn a_ticked_conflict_replaces_the_label_at_the_tip_and_undo_restores_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut power = mcu_sheet(1, (100.0, 50.0));
    let pb1 = tip_of(&power, "11");
    power.labels.push(net_label(11, "OLD", pb1));
    let (mut app, answers, power_path, _logic) =
        two_sheets(dir.path(), power, mcu_sheet(2, (50.0, 80.0)));
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);
    let planned = planned(&app);
    let row = (planned.rows.iter())
        .find(|r| r.sheet == 0 && r.pin_number == "11")
        .expect("row");
    assert_eq!(row.replaces, [Uuid::from_u128(11)]);
    // Tick only that conflict: untick the new rows.
    for r in planned.rows.iter().filter(|r| r.state == PinRowState::New) {
        send(&mut app, PinImportMsg::RowToggled(PinRowKey::of(r)));
    }
    send(&mut app, PinImportMsg::RowToggled(PinRowKey::of(row)));

    send(&mut app, PinImportMsg::PreviewAccepted);
    let at_tip: Vec<Label> = labels_on(&app, &power_path)
        .into_iter()
        .filter(|l| l.position == pb1)
        .collect();
    assert_eq!(at_tip.len(), 1, "exactly one label on the tip");
    assert_eq!(at_tip[0].text, "CLK");

    let _ = app.update(Message::Edit(EditMsg::Undo));
    let back = labels_on(&app, &power_path);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].text, "OLD", "one Undo restores the old label");
    assert_eq!(back[0].uuid, Uuid::from_u128(11));
}

/// A ticked conflict on a named net with no label on the tip places its label
/// and deletes the label further along the wire.
#[test]
fn a_ticked_conflict_on_a_named_net_places_a_label_and_deletes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut power = mcu_sheet(1, (100.0, 50.0));
    let pb1 = tip_of(&power, "11");
    let far = Point::new(pb1.x - 10.0, pb1.y);
    power.wires.push(signex_types::schematic::Wire {
        uuid: Uuid::from_u128(20),
        start: pb1,
        end: far,
        ..Default::default()
    });
    power.labels.push(net_label(21, "BUS", far));
    let (mut app, answers, power_path, _logic) =
        two_sheets(dir.path(), power, mcu_sheet(2, (50.0, 80.0)));
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);
    let planned = planned(&app);
    let row = (planned.rows.iter())
        .find(|r| r.sheet == 0 && r.pin_number == "11")
        .expect("row");
    assert!(matches!(row.state, PinRowState::Conflict { .. }));
    assert!(row.replaces.is_empty(), "the far label is not the tip's");
    for r in planned.rows.iter().filter(|r| r.state == PinRowState::New) {
        send(&mut app, PinImportMsg::RowToggled(PinRowKey::of(r)));
    }
    send(&mut app, PinImportMsg::RowToggled(PinRowKey::of(row)));

    send(&mut app, PinImportMsg::PreviewAccepted);
    let labels = labels_on(&app, &power_path);
    assert!(
        labels.iter().any(|l| l.text == "BUS" && l.position == far),
        "the label along the wire stays"
    );
    assert!(labels.iter().any(|l| l.text == "CLK" && l.position == pb1));
    assert_eq!(labels.len(), 2);
}

/// Apply across several sheets records its undo group as a Pin import.
#[test]
fn the_multi_sheet_apply_records_a_pin_import_undo_group() {
    use crate::app::UndoGroupKind;
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, _power, _logic) = plain_sheets(dir.path());
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);
    send(&mut app, PinImportMsg::PreviewAccepted);
    let kinds: Vec<UndoGroupKind> = (app.document_state.undo_groups.values())
        .map(|group| group.kind)
        .collect();
    assert_eq!(kinds, [UndoGroupKind::PinImport]);
}

/// Apply puts a net label named for the net on every pin tip, on both
/// sheets, reading outward, and one Undo takes them all back.
#[test]
fn apply_places_the_labels_at_the_tips_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, power, logic) = plain_sheets(dir.path());
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);

    send(&mut app, PinImportMsg::PreviewAccepted);

    assert!(app.ui_state.pin_import.is_none(), "Apply closes it");
    for sheet in [&power, &logic] {
        let document = app.document_state.engines[sheet.as_path()].document();
        let labels = &document.labels;
        assert_eq!(labels.len(), 2, "{}", sheet.display());
        for (number, net) in [("10", "LED"), ("11", "CLK")] {
            let label = labels.iter().find(|l| l.text == net).expect("label");
            assert_eq!(label.label_type, LabelType::Net);
            assert_eq!(label.position, tip_of(document, number));
            // The pins point right into the body, so the label reads left.
            assert_eq!((label.rotation, label.justify), (0.0, HAlign::Right));
        }
        assert!(app.document_state.is_document_dirty(sheet));
    }

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(labels_on(&app, &power).is_empty());
    assert!(
        labels_on(&app, &logic).is_empty(),
        "one Undo takes the import back on both sheets"
    );
}

/// Cancel, and Esc in the window, close the preview and change nothing.
#[test]
fn cancel_closes_the_preview_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, power, logic) = plain_sheets(dir.path());
    import(&mut app, &answers, dir.path(), "pins.csv", PINS);
    assert_eq!(
        app.detached_modal_escape_message(ModalId::PinImport)
            .map(|m| format!("{m:?}")),
        Some(format!(
            "{:?}",
            Message::from(PinImportMsg::PreviewCancelled)
        )),
        "Esc in the preview window is its Cancel"
    );
    send(&mut app, PinImportMsg::PreviewCancelled);
    assert!(app.ui_state.pin_import.is_none());
    assert!(labels_on(&app, &power).is_empty());
    assert!(labels_on(&app, &logic).is_empty());
}

/// The live File ▸ Import ▸ Pin Assignments… row of the bar the app would
/// draw now, as its enabled flag and click message.
fn menu_row(app: &Signex) -> (bool, crate::menu_bar::MenuMessage) {
    use crate::menu_bar::model::{ItemState, MenuEntry, menu_bar_model};
    let ctx = crate::menu_bar::MenuContext {
        commands: app.command_context(None),
        ..crate::menu_bar::MenuContext::default()
    };
    let model = menu_bar_model(&ctx);
    let file = model
        .menus
        .iter()
        .find(|m| m.title == "File")
        .expect("File");
    let import = file
        .entries
        .iter()
        .find_map(|e| match e {
            MenuEntry::Submenu(s) if s.title == "Import" => Some(s),
            _ => None,
        })
        .expect("File > Import");
    let row = import
        .entries
        .iter()
        .find_map(|e| match e {
            MenuEntry::Item(i) if i.label == "Pin Assignments…" => Some(i),
            _ => None,
        })
        .expect("File > Import > Pin Assignments… row");
    let ItemState::Live { action, is_enabled } = &row.state else {
        panic!("the row must be live, not a stub");
    };
    (*is_enabled, action.clone())
}

/// Clicking File ▸ Import ▸ Pin Assignments… opens the same flow as the
/// message: a picked file opens the preview; a cancelled picker opens
/// nothing.
#[test]
fn the_menu_row_opens_the_pin_import_picker_flow() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, _power, _logic) = plain_sheets(dir.path());
    let (enabled, action) = menu_row(&app);
    assert!(enabled, "a schematic is in view");
    assert!(matches!(
        &action,
        crate::menu_bar::MenuMessage::Command(id) if id.as_str() == "import_pin_assignments"
    ));

    TaskDriver::new()
        .send(&mut app, Message::Menu(action.clone()))
        .expect("settles");
    assert!(
        app.ui_state.pin_import.is_none(),
        "the picker answered None"
    );

    let file = dir.path().join("pins.csv");
    std::fs::write(&file, PINS).expect("write the pin file");
    answers.set("path", file.display().to_string());
    TaskDriver::new()
        .send(&mut app, Message::Menu(action))
        .expect("settles");
    assert!(app.ui_state.pin_import.is_some(), "the preview opens");
}

/// The command, run by id as the palette does, reaches the same flow.
#[test]
fn the_command_opens_the_pin_import_flow() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, answers, _power, _logic) = plain_sheets(dir.path());
    let id = crate::keymap::AppCommandId::new("import_pin_assignments").expect("an id");
    let message = crate::app::command::bridge::core_to_message(
        &id,
        &crate::app::command::CommandArgs::none(),
    )
    .expect("the command resolves");
    let file = dir.path().join("pins.csv");
    std::fs::write(&file, PINS).expect("write the pin file");
    answers.set("path", file.display().to_string());
    TaskDriver::new().send(&mut app, message).expect("settles");
    assert!(app.ui_state.pin_import.is_some());
}
