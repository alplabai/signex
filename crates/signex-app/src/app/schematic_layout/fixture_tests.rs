//! A project with one open A4 sheet holding parts U1, R1 and C1 and a net
//! label, for the schematic layout slice's tests and the canvas menu's.

use std::path::PathBuf;

use serde_json::Value;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{
    Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol,
};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// The parts of the sheet, by designator, and the net label's text.
pub(crate) const PARTS: [&str; 3] = ["U1", "R1", "C1"];
pub(crate) const NET: &str = "SDA";

fn part(reference: &str, x: f64) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        position: Point::new(x, 100.0),
        ..Symbol::default()
    }
}

/// The app with the project open and its A4 sheet `top.snxsch` in view.
pub(crate) fn sheet_app(dir: &tempfile::TempDir) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    for (i, reference) in PARTS.iter().enumerate() {
        sheet.symbols.push(part(reference, 50.0 + 30.0 * i as f64));
    }
    sheet
        .labels
        .push(Label::new(NET, Point::new(30.0, 60.0), LabelType::Net));
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("top.snxsch"), text).expect("write sheet");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    app.ui_state.snap_enabled = false;
    app.open_or_focus_sheet_path(dir.path().join("top.snxsch"));
    app.refresh_panel_ctx();
    app
}

/// The sheet in view.
pub(crate) fn sheet_path(app: &Signex) -> PathBuf {
    app.document_state
        .active_path
        .clone()
        .expect("a sheet in view")
}

/// Select the parts `references` of the sheet in view.
pub(crate) fn select_parts(app: &mut Signex, references: &[&str]) {
    let path = sheet_path(app);
    let sheet = app.document_state.engines[&path].document();
    let items: Vec<SelectedItem> = references
        .iter()
        .filter_map(|r| sheet.symbols.iter().find(|s| s.reference == *r))
        .map(|s| SelectedItem::new(s.uuid, SelectedKind::Symbol))
        .collect();
    app.replace_selection(items);
}

/// Select the net label.
pub(crate) fn select_label(app: &mut Signex) {
    let path = sheet_path(app);
    let sheet = app.document_state.engines[&path].document();
    let label = sheet.labels.iter().find(|l| l.text == NET).expect("label");
    let item = SelectedItem::new(label.uuid, SelectedKind::Label);
    app.replace_selection(vec![item]);
}

/// Run catalog command `id` on the project with `operands`; its answer.
pub(crate) fn command(app: &mut Signex, id: &str, operands: &[&str]) -> Value {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    match app.run_operands_settled(&command, &args).0 {
        CommandOutcome::Answered(value) => value,
        other => panic!("{id} did not answer: {other:?}"),
    }
}

/// The project's stored layout rules.
pub(crate) fn layout_rules(app: &Signex) -> Option<signex_types::project::LayoutRules> {
    let rules = app.document_state.projects[0].data.rules.as_ref();
    rules.and_then(|rules| rules.layout.clone())
}

/// The project's modules.
pub(crate) fn modules(app: &Signex) -> Vec<signex_types::project::Module> {
    let layout = app.document_state.projects[0].data.layout.as_ref();
    layout.map(|l| l.modules.clone()).unwrap_or_default()
}
