//! Pin ends that touch a wire mid-span with no dot (2026-11-18).
//!
//! An edit that makes such a contact gets its dot from the engine. A sheet
//! saved before that, or by another tool, is opened as it is: opening never
//! changes a file. Messages says how many pins touch a wire without a
//! junction, once per open, and Repair Pin Junctions adds the dots as one undo
//! step (`signex_engine::pin_junction_repairs`).

use std::path::Path;

use signex_types::schematic::SchematicSheet;

use super::Signex;
use crate::app::mutation_gateway::MutationOutcome;

/// The Messages line for `count` bare contacts in the file `file`.
pub(crate) fn bare_taps_line(file: &str, count: usize) -> String {
    let pins = if count == 1 {
        "1 pin touches".to_string()
    } else {
        format!("{count} pins touch")
    };
    format!("{file}: {pins} a wire without a junction; Repair Pin Junctions adds the dots")
}

/// Tell Messages how many pin ends of the sheet opened from `path` lie inside
/// a wire with no dot; the sheet is left as it is. The count reported. Its
/// Messages row links to Repair Pin Junctions on that sheet, wherever the view
/// is when the link is pressed (`panels::messages_row::row_action`).
pub(crate) fn report_bare_pin_taps(path: &Path, sheet: &SchematicSheet) -> usize {
    let count = signex_engine::bare_pin_taps(sheet).len();
    if count > 0 {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        crate::diagnostics::log_warning_with_link(
            crate::panels::messages_row::PIN_JUNCTIONS_TARGET,
            bare_taps_line(&file, count),
            crate::diagnostics::MessageLink::RepairPinJunctions(path.to_path_buf()),
        );
    }
    count
}

impl Signex {
    /// Repair Pin Junctions on the sheet at `path`, the one a Messages row
    /// names: its tab comes to the front first. A sheet no longer open is
    /// refused with a notice; the sheet in view is left alone.
    pub(crate) fn repair_pin_junctions_at(&mut self, path: &Path) {
        if !self.activate_tab_for_path(path) {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            crate::diagnostics::log_warning(format!(
                "{file} is not open; open it to repair its pin junctions"
            ));
            return;
        }
        self.repair_pin_junctions();
    }

    /// Repair Pin Junctions from the menu: [`Self::repair_pin_junctions_on_target`]
    /// on the active sheet. A refusal is already in Messages: the read-only
    /// notice or the gateway's line; with no sheet open there is nothing to
    /// say.
    pub(crate) fn repair_pin_junctions(&mut self) {
        if let Err(reason) = self.repair_pin_junctions_on_target() {
            crate::diagnostics::log_debug(format!("Repair Pin Junctions: {reason}"));
        }
    }

    /// The one Repair Pin Junctions (#2684), for the menu and for the
    /// `repair_pin_junctions` command: a dot on every bare contact of the
    /// sheet an edit acts on (an agent's target, else the active sheet), one
    /// undo step. Refused on a read-only sheet before anything is computed.
    /// Says in Messages how many dots it added, or that there was nothing to
    /// repair; the count added.
    pub(crate) fn repair_pin_junctions_on_target(&mut self) -> Result<usize, String> {
        if let Some(reason) = self.refuse_if_active_read_only() {
            return Err(reason);
        }
        let engine = self
            .document_state
            .edit_engine()
            .ok_or("no schematic is open")?;
        let mut ids = signex_types::object_id::UuidV7Ids;
        let repairs = signex_engine::pin_junction_repairs(engine.document(), &mut ids);
        if repairs.is_empty() {
            crate::diagnostics::log_info("No pin touches a wire without a junction");
            return Ok(0);
        }
        let count = repairs.len();
        let (outcome, reason) = self.apply_engine_commands_reporting(repairs, true, true);
        if outcome == MutationOutcome::Failed {
            return Err(reason.unwrap_or_else(|| "the engine refused the repair".into()));
        }
        crate::diagnostics::log_info(format!("Added {count} pin junction(s)"));
        Ok(count)
    }

    /// The Messages links that act on the document at `from` follow it to
    /// `to` after a rename or a Save As (#2684): the logged ring and the
    /// panel's copy of it.
    pub(crate) fn rekey_message_links(&mut self, from: &Path, to: &Path) {
        crate::diagnostics::rekey_links(from, to);
        let shown = self.document_view.panel_ctx.diagnostics.iter_mut();
        crate::diagnostics::rekey_entry_links(shown, from, to);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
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
        let before = crate::diagnostics::logged_count(&line);
        assert_eq!(report_bare_pin_taps(path, &sheet), 1);
        assert_eq!(crate::diagnostics::logged_count(&line), before + 1);
        assert!(sheet.junctions.is_empty(), "the report changes nothing");
    }

    /// The report's Messages row offers Repair Pin Junctions as a link.
    #[test]
    fn the_report_row_links_to_the_repair() {
        let line = bare_taps_line("linked_report.snxsch", 1);
        let before = crate::diagnostics::logged_count(&line); // installs the logger
        report_bare_pin_taps(Path::new("linked_report.snxsch"), &sheet_with_bare_tap());
        let entry = (crate::diagnostics::recent_entries().into_iter())
            .rev()
            .find(|entry| entry.message == line)
            .expect("the report is logged");
        assert_eq!(crate::diagnostics::logged_count(&line), before + 1);
        let (link, _) = crate::panels::messages_row::row_action(&entry).expect("a link");
        let named = std::path::PathBuf::from("linked_report.snxsch");
        assert_eq!(
            link,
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
        let before = crate::diagnostics::logged_count(notice);
        app.repair_pin_junctions_at(&gone);
        assert_eq!(crate::diagnostics::logged_count(notice), before + 1);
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
        sheet.junctions.iter().map(|j| (j.position.x, j.position.y)).collect()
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
        assert_eq!(dot_points(&app, &renamed).len(), 1, "renamed sheet repaired");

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
        assert_eq!(dot_points(&app, &saved_as).len(), 1, "saved-as sheet repaired");
    }
}
