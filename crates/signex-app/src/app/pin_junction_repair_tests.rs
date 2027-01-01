//! Tests of the pin-junction repair; `sheet_with_bare_tap` is shared with
//! other modules' tests.

use super::*;
use crate::test_scope::OwnLines;
use signex_types::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, Symbol, Wire,
};

/// TP1's pin end inside a wire (0,10)-(40,10), with no dot.
pub(crate) fn sheet_with_bare_tap() -> SchematicSheet {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "TP" })).expect("lib symbol");
    lib.pins.push(LibPin {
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
    });
    let mut sheet = SchematicSheet::default();
    sheet.lib_symbols.insert("TP".to_string(), lib);
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "TP".to_string(),
        reference: "TP1".to_string(),
        position: Point::new(20.0, 10.0),
        unit: 1,
        ..Symbol::default()
    });
    sheet.wires.push(Wire {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(0.0, 10.0),
        end: Point::new(40.0, 10.0),
        ..Wire::default()
    });
    sheet
}

fn app_with(sheet: SchematicSheet) -> (Signex, std::path::PathBuf) {
    app_at(sheet, "bare_tap")
}

/// `sheet` open and active as `<stem>.snxsch`.
fn app_at(sheet: SchematicSheet, stem: &str) -> (Signex, std::path::PathBuf) {
    let (mut app, _task) = Signex::new();
    let path = std::path::PathBuf::from(format!("{stem}.snxsch"));
    let engine = signex_engine::Engine::new(sheet).unwrap();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: stem.to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    (app, path)
}

#[test]
fn an_opened_sheet_is_reported_once_and_left_as_it_is() {
    let sheet = sheet_with_bare_tap();
    let path = Path::new("reported_once.snxsch");
    let line = bare_taps_line("reported_once.snxsch", 1);
    // The report is a direct call, on this thread.
    let caught = OwnLines::begin();
    assert_eq!(report_bare_pin_taps(path, &sheet), 1);
    assert_eq!(caught.count(&line), 1);
    assert!(sheet.junctions.is_empty(), "the report changes nothing");
}

/// The report's Messages row offers Repair Pin Junctions as a link.
#[test]
fn the_report_row_links_to_the_repair() {
    let line = bare_taps_line("linked_report.snxsch", 1);
    // The report is a direct call, on this thread.
    let caught = OwnLines::begin();
    report_bare_pin_taps(Path::new("linked_report.snxsch"), &sheet_with_bare_tap());
    let entry = (caught.lines().into_iter())
        .rev()
        .find(|entry| entry.message == line)
        .expect("the report is logged");
    assert_eq!(caught.count(&line), 1);
    let actions = crate::panels::messages_row::row_actions(&entry);
    let [
        crate::panels::messages_row::RowAction::Button(
            crate::panels::PanelMsg::MessageLinkPressed(link),
            _,
        ),
    ] = actions.as_slice()
    else {
        panic!("a link: {actions:?}");
    };
    let named = std::path::PathBuf::from("linked_report.snxsch");
    assert_eq!(
        *link,
        crate::diagnostics::MessageLink::RepairPinJunctions(named)
    );
    let code = crate::diagnostics::diagnostic_code_from_target(
        crate::panels::messages_row::PIN_JUNCTIONS_TARGET,
    );
    assert_eq!(entry.code, code, "the row keeps its own source");
}

/// The link repairs the sheet its row names, not the one in view: that
/// sheet's tab comes to the front and only it gets the dot. A sheet that
/// is no longer open is refused and nothing changes.
#[test]
fn the_link_repairs_the_sheet_its_row_names() {
    let (mut app, named) = app_with(sheet_with_bare_tap());
    let other = std::path::PathBuf::from("in_view.snxsch");
    let engine = signex_engine::Engine::new(sheet_with_bare_tap()).unwrap();
    app.document_state.engines.insert(other.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "in_view".to_string(),
        path: other.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(other.clone());

    let link = crate::diagnostics::MessageLink::RepairPinJunctions(named.clone());
    let pressed = crate::panels::PanelMsg::MessageLinkPressed(link);
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        pressed,
    )));
    let dots = |app: &Signex, path: &std::path::PathBuf| {
        app.document_state.engines[path].document().junctions.len()
    };
    assert_eq!(dots(&app, &named), 1, "the named sheet is repaired");
    assert_eq!(dots(&app, &other), 0, "the sheet in view is not");
    assert_eq!(app.document_state.active_path.as_ref(), Some(&named));

    let gone = std::path::PathBuf::from("closed.snxsch");
    let notice = "closed.snxsch is not open; open it to repair its pin junctions";
    // The repair is a direct call, so it refuses on this thread.
    let caught = OwnLines::begin();
    app.repair_pin_junctions_at(&gone);
    assert_eq!(caught.count(notice), 1);
    assert_eq!(dots(&app, &other), 0, "nothing else is repaired");
}

#[test]
fn repair_adds_the_dots_in_one_undo_step() {
    let (mut app, path) = app_with(sheet_with_bare_tap());
    app.repair_pin_junctions();
    let dots = |app: &Signex| app.document_state.engines[&path].document().junctions.len();
    assert_eq!(dots(&app), 1);
    let engine = app.document_state.engines.get_mut(&path).unwrap();
    assert!(signex_engine::bare_pin_taps(engine.document()).is_empty());
    engine.undo().unwrap();
    assert_eq!(dots(&app), 0, "one undo takes the repair back");
}

#[test]
fn the_repair_message_reaches_the_handler() {
    let (mut app, path) = app_with(sheet_with_bare_tap());
    let message = crate::app::Message::Erc(crate::app::ErcMsg::PinJunctionRepairRequested);
    let _ = app.update(message);
    let junctions = &app.document_state.engines[&path].document().junctions;
    assert_eq!(junctions.len(), 1);
}

/// `repair_pin_junctions` with no operands, on the active sheet.
fn operand_repair(app: &mut Signex) -> crate::app::command::CommandOutcome {
    let command = crate::keymap::AppCommandId::new("repair_pin_junctions").expect("id");
    let args = crate::app::command::CommandArgs::parse_operands(&command, &[]).expect("args");
    app.run_operands_settled(&command, &args).0
}

fn dot_points(app: &Signex, path: &Path) -> Vec<(f64, f64)> {
    let sheet = app.document_state.engines[path].document();
    sheet
        .junctions
        .iter()
        .map(|j| (j.position.x, j.position.y))
        .collect()
}

/// #2684: the menu row and the command are one repair: the same dots on
/// an editable sheet, and the same refusal on a read-only one.
#[test]
fn menu_and_operand_repair_give_the_same_result_and_refusal() {
    use signex_i18n::RenderTranslatable;
    let (mut menu, path) = app_with(sheet_with_bare_tap());
    let (mut operand, _) = app_with(sheet_with_bare_tap());
    menu.repair_pin_junctions();
    let answered = operand_repair(&mut operand);
    assert!(
        matches!(&answered, crate::app::command::CommandOutcome::Answered(v) if v["added"] == 1),
        "{answered:?}"
    );
    assert_eq!(dot_points(&menu, &path), dot_points(&operand, &path));
    assert_eq!(dot_points(&menu, &path).len(), 1);

    let mut newer = sheet_with_bare_tap();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (mut menu, path) = app_with(newer.clone());
    let (mut operand, _) = app_with(newer);
    let refused = menu
        .repair_pin_junctions_on_target()
        .expect_err("a read-only sheet is refused");
    let outcome = operand_repair(&mut operand);
    let crate::app::command::CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert_eq!(reason.render_en_us(), refused);
    menu.repair_pin_junctions();
    assert!(dot_points(&menu, &path).is_empty());
    assert!(dot_points(&operand, &path).is_empty());
}

/// #2684: after a rename and after a Save As the Messages row's link
/// follows the sheet and repairs it under its new name.
#[test]
fn the_link_follows_a_rename_and_a_save_as() {
    // The link a report about `old` logged after the entry `from`.
    let link_of = |from: Option<u64>, old: &Path| {
        let file = old.file_name().unwrap_or_default().to_string_lossy();
        let line = bare_taps_line(&file, 1);
        crate::diagnostics::entries_since(from)
            .entries
            .into_iter()
            .find(|entry| entry.message == line)
            .and_then(|entry| entry.link)
            .expect("the report is logged with its link")
    };
    let _ = crate::diagnostics::logged_count("installs the logger");

    let (mut app, old) = app_at(sheet_with_bare_tap(), "link_before_rename");
    let before = crate::diagnostics::newest_entry_id();
    report_bare_pin_taps(&old, &sheet_with_bare_tap());
    let renamed = std::path::PathBuf::from("link_after_rename.snxsch");
    app.rekey_document(&old, &renamed);
    let link = link_of(before, &old);
    assert_eq!(
        link,
        crate::diagnostics::MessageLink::RepairPinJunctions(renamed.clone())
    );
    let pressed = crate::panels::PanelMsg::MessageLinkPressed(link);
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        pressed,
    )));
    assert_eq!(
        dot_points(&app, &renamed).len(),
        1,
        "renamed sheet repaired"
    );

    let (mut app, old) = app_at(sheet_with_bare_tap(), "link_before_save_as");
    let before = crate::diagnostics::newest_entry_id();
    report_bare_pin_taps(&old, &sheet_with_bare_tap());
    let saved_as = std::path::PathBuf::from("link_after_save_as.snxsch");
    assert!(app.rekey_active_schematic(saved_as.clone(), |_| false));
    let link = link_of(before, &old);
    assert_eq!(
        link,
        crate::diagnostics::MessageLink::RepairPinJunctions(saved_as.clone())
    );
    app.repair_pin_junctions_at(&saved_as);
    assert_eq!(
        dot_points(&app, &saved_as).len(),
        1,
        "saved-as sheet repaired"
    );
}

/// #4110: the newest missing-junction row about the sheet at `path`.
fn bare_taps_row(path: &Path) -> Option<crate::diagnostics::DiagnosticEntry> {
    let _ = crate::diagnostics::logged_count("installs the logger");
    let link = crate::diagnostics::MessageLink::RepairPinJunctions(path.to_path_buf());
    crate::diagnostics::newest_linked_row(crate::panels::messages_row::PIN_JUNCTIONS_TARGET, &link)
}

/// Whether the panel's copy of the ring still holds a row about `path`.
fn panel_shows_row(app: &Signex, path: &Path) -> bool {
    let link = crate::diagnostics::MessageLink::RepairPinJunctions(path.to_path_buf());
    let target = crate::panels::messages_row::PIN_JUNCTIONS_TARGET;
    (app.document_view.panel_ctx.diagnostics.iter())
        .any(|row| crate::diagnostics::is_linked_row(row, target, &link))
}

/// [`sheet_with_bare_tap`] with a second part, TP2, whose pin end lies
/// inside the same wire at (30,10): two bare contacts.
fn sheet_with_two_bare_taps() -> SchematicSheet {
    let mut sheet = sheet_with_bare_tap();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "TP".to_string(),
        reference: "TP2".to_string(),
        position: Point::new(30.0, 10.0),
        unit: 1,
        ..Symbol::default()
    });
    sheet
}

/// `sheet` open as `<stem>.snxsch`, with its missing-junction row logged
/// as at open and copied into the panel.
fn app_reported(sheet: SchematicSheet, stem: &str) -> (Signex, std::path::PathBuf) {
    let (mut app, path) = app_at(sheet.clone(), stem);
    let _ = crate::diagnostics::logged_count("installs the logger");
    report_bare_pin_taps(&path, &sheet);
    app.sync_diagnostics_panel_ctx();
    (app, path)
}

/// A hand-placed dot at `(x, y)`, through the edit gateway.
fn place_dot(app: &mut Signex, x: f64, y: f64) -> bool {
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(x, y),
        ..signex_types::schematic::Junction::default()
    };
    app.apply_engine_command(
        signex_engine::Command::PlaceJunction { junction },
        true,
        true,
    )
}

/// #4110: Repair Pin Junctions retires the sheet's warning row, in the ring
/// and in the panel; another open sheet's row is left as it was.
#[test]
fn repair_retires_the_missing_junction_row() {
    let (mut app, path) = app_reported(sheet_with_bare_tap(), "recount_repair_4110");
    let other = std::path::PathBuf::from("recount_repair_other_4110.snxsch");
    let engine = signex_engine::Engine::new(sheet_with_bare_tap()).unwrap();
    app.document_state.engines.insert(other.clone(), engine);
    report_bare_pin_taps(&other, &sheet_with_bare_tap());
    let kept = bare_taps_row(&other).expect("the other sheet's row").id;
    assert!(bare_taps_row(&path).is_some(), "logged at open");
    assert!(panel_shows_row(&app, &path));

    app.repair_pin_junctions();
    assert_eq!(dot_points(&app, &path).len(), 1);
    assert!(bare_taps_row(&path).is_none(), "the row is retired");
    assert!(!panel_shows_row(&app, &path), "and gone from the panel");
    let other_row = bare_taps_row(&other).expect("the other sheet's row stays");
    assert_eq!(other_row.id, kept, "untouched");
}

/// #4110: a dot placed by hand on the last bare contact retires the row; a
/// dot elsewhere leaves it as it was.
#[test]
fn a_hand_placed_dot_on_the_last_contact_retires_the_row() {
    let (mut app, path) = app_reported(sheet_with_bare_tap(), "recount_hand_4110");
    let logged = bare_taps_row(&path).expect("logged at open").id;

    assert!(place_dot(&mut app, 0.0, 10.0), "a dot on the wire's end");
    let row = bare_taps_row(&path).expect("the contact is still bare");
    assert_eq!(row.id, logged, "the row is left as it was");

    assert!(place_dot(&mut app, 20.0, 10.0));
    assert!(bare_taps_row(&path).is_none(), "no bare contact is left");
    assert!(!panel_shows_row(&app, &path));
}

/// #4110: fixing one of two contacts restates the row with the new count;
/// an edit that leaves the count as it was keeps the row as it was.
#[test]
fn fixing_one_of_two_contacts_updates_the_count() {
    let (mut app, path) = app_reported(sheet_with_two_bare_taps(), "recount_two_4110");
    let file = path.file_name().unwrap().to_string_lossy().to_string();
    let logged = bare_taps_row(&path).expect("logged at open");
    assert_eq!(logged.message, bare_taps_line(&file, 2));

    let far = Wire {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(100.0, 100.0),
        end: Point::new(140.0, 100.0),
        ..Wire::default()
    };
    let placed = signex_engine::Command::PlaceWireSegmentAsIs { wire: far };
    assert!(app.apply_engine_command(placed, true, true));
    let row = bare_taps_row(&path).expect("still two");
    assert_eq!(
        row.id, logged.id,
        "an edit that keeps the count keeps the row"
    );

    assert!(place_dot(&mut app, 20.0, 10.0));
    let row = bare_taps_row(&path).expect("one contact is left");
    assert_eq!(row.message, bare_taps_line(&file, 1));
    assert_ne!(row.id, logged.id, "the old row is replaced");
    let stale = crate::diagnostics::recent_entries();
    assert!(
        !stale.iter().any(|entry| entry.id == logged.id),
        "the count of two is retired"
    );
}

/// #4110: a closed sheet keeps its last row, whatever happens to other
/// sheets; the same row of an open sheet is recounted.
#[test]
fn a_closed_sheets_row_is_left_alone() {
    let closed = std::path::PathBuf::from("recount_closed_4110.snxsch");
    let _ = crate::diagnostics::logged_count("installs the logger");
    report_bare_pin_taps(&closed, &sheet_with_bare_tap());
    let logged = bare_taps_row(&closed).expect("logged").id;
    let (mut app, path) = app_reported(sheet_with_bare_tap(), "recount_open_4110");

    app.recount_bare_pin_taps(&closed, crate::app::core::event::ChangeCause::Edit);
    app.repair_pin_junctions();
    let row = bare_taps_row(&closed).expect("a closed sheet keeps its row");
    assert_eq!(row.id, logged);

    assert!(
        bare_taps_row(&path).is_none(),
        "the open sheet's is retired"
    );
}

/// #4110: undoing the repair brings the contact back, and with it the
/// row; a plain edit on a sheet with no row logs none.
#[test]
fn undoing_the_repair_brings_the_row_back() {
    let (mut app, path) = app_reported(sheet_with_bare_tap(), "recount_undo_4110");
    app.repair_pin_junctions();
    assert!(bare_taps_row(&path).is_none());

    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
    assert!(dot_points(&app, &path).is_empty(), "the repair is undone");
    let file = path.file_name().unwrap().to_string_lossy().to_string();
    let row = bare_taps_row(&path).expect("the row is back");
    assert_eq!(row.message, bare_taps_line(&file, 1));

    let (mut quiet, quiet_path) = app_at(sheet_with_bare_tap(), "recount_no_row_4110");
    assert!(place_dot(&mut quiet, 0.0, 10.0));
    assert!(bare_taps_row(&quiet_path).is_none(), "an edit logs no row");
}
