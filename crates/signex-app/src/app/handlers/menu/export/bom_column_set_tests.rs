//! #3164 (mockup row 218): the BOM dialog adds, edits and removes computed
//! columns, works the expression out as it is typed, and loads, saves and
//! resets a BOM template.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_output::{BomColumn, BomOptions, ComputedCell, ComputedColumn};
use signex_types::bom_template::{encode_bom_template, parse_bom_template};
use signex_types::schematic::{SchematicSheet, Symbol};

use crate::app::contracts::ExportWriteOutcome;
use crate::app::state::TemplateMenu;
use crate::app::{BomColumnSetMsg, BomPreviewMsg, Message, Signex};
use crate::test_scope::OwnLines;
use signex_output::bom::{columns_of_template, template_of_columns};

fn resistor(reference: &str) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "10kΩ".to_string(),
        footprint: "R_0603".to_string(),
        ..Default::default()
    }
}

/// The dialog over one sheet holding RC1 and RC2, with `VCC` when given.
fn app_with_dialog(vcc: Option<&str>) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![resistor("RC1"), resistor("RC2")],
        variables: vcc
            .map(|v| BTreeMap::from([("VCC".to_string(), v.to_string())]))
            .unwrap_or_default(),
        ..Default::default()
    };
    let path = PathBuf::from("bom-column-set-3164.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _boot) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "bom-column-set-3164".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.handle_bom_preview_open();
    app
}

fn send(app: &mut Signex, msg: BomColumnSetMsg) {
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnSet(msg)));
}

fn preview(app: &Signex) -> &crate::app::state::BomPreviewState {
    app.document_view.bom_preview.as_ref().expect("dialog open")
}

/// Open the add form and type `name` and `expression`.
fn type_column(app: &mut Signex, name: &str, expression: &str) {
    send(app, BomColumnSetMsg::AddFormOpened);
    send(app, BomColumnSetMsg::FormNameChanged(name.into()));
    send(
        app,
        BomColumnSetMsg::FormExpressionChanged(expression.into()),
    );
}

fn power() -> ComputedColumn {
    ComputedColumn::new("Power", "= VCC^2 / Value").unwrap()
}

#[test]
fn the_form_previews_the_first_line_and_adds_a_ticked_column() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "VCC^2 / Value");
    let form = preview(&app).column_set.form.as_ref().expect("form open");
    assert_eq!(
        form.preview.first,
        Some((
            vec!["RC1".to_string(), "RC2".to_string()],
            ComputedCell::Value {
                text: "2.5mW".into()
            }
        ))
    );
    assert!(form.preview.failures.is_empty());
    assert!(
        form.fields
            .iter()
            .any(|(name, value)| name == "Qty" && value == "2")
    );

    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let p = preview(&app);
    assert!(p.column_set.form.is_none());
    assert_eq!(p.column_set.computed, vec![power()]);
    assert_eq!(
        p.options.columns.last(),
        Some(&BomColumn::Computed(power()))
    );
    assert_eq!(
        p.table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Value {
            text: "2.5mW".into()
        })
    );
}

#[test]
fn the_preview_lists_lines_that_cannot_be_worked_out_and_a_refused_expression() {
    let mut app = app_with_dialog(None);
    type_column(&mut app, "Power", "= VCC^2 / Value");
    let form = preview(&app).column_set.form.as_ref().unwrap();
    assert!(matches!(
        form.preview.first,
        Some((_, ComputedCell::Error { .. }))
    ));
    assert_eq!(form.preview.failures.len(), 1);
    assert_eq!(form.preview.failures[0].line, 1);
    assert!(
        form.preview.failures[0].error.contains("VCC"),
        "{:?}",
        form.preview.failures
    );

    send(
        &mut app,
        BomColumnSetMsg::FormExpressionChanged("= VCC^".into()),
    );
    let form = preview(&app).column_set.form.as_ref().unwrap();
    assert!(form.preview.refused.is_some());
    assert_eq!(form.preview.first, None);
    // A refused expression is not added.
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    assert!(preview(&app).column_set.computed.is_empty());
    assert!(preview(&app).column_set.form.is_some());
}

#[test]
fn a_taken_or_blank_name_is_not_added() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    type_column(&mut app, "Power", "= Qty");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    type_column(&mut app, " ", "= Qty");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    assert_eq!(preview(&app).column_set.computed, vec![power()]);
}

#[test]
fn editing_a_column_keeps_its_place() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let slot = preview(&app).options.columns.len() - 1;
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragStart(slot)));
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragDrop(0)));
    assert_eq!(
        preview(&app).options.columns[0],
        BomColumn::Computed(power())
    );

    send(&mut app, BomColumnSetMsg::EditFormOpened("Power".into()));
    let form = preview(&app).column_set.form.as_ref().unwrap();
    assert_eq!(form.editing.as_deref(), Some("Power"));
    assert_eq!(form.expression, "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormNameChanged("Watts".into()));
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let watts = ComputedColumn::new("Watts", "= VCC^2 / Value").unwrap();
    let p = preview(&app);
    assert_eq!(p.options.columns[0], BomColumn::Computed(watts.clone()));
    assert_eq!(p.column_set.computed, vec![watts]);
    assert!(p.table.rows[0].computed.contains_key("Watts"));
}

#[test]
fn an_unticked_column_stays_defined_and_remove_takes_it_out() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ToggleColumn(
        BomColumn::Computed(power()),
    )));
    assert!(
        !preview(&app)
            .options
            .columns
            .contains(&BomColumn::Computed(power()))
    );
    assert_eq!(preview(&app).column_set.computed, vec![power()]);

    let _ = app.update(Message::BomPreview(BomPreviewMsg::ToggleColumn(
        BomColumn::Computed(power()),
    )));
    send(&mut app, BomColumnSetMsg::RowMenuToggled("Power".into()));
    assert_eq!(preview(&app).column_set.row_menu.as_deref(), Some("Power"));
    send(&mut app, BomColumnSetMsg::ComputedRemoved("Power".into()));
    let p = preview(&app);
    assert!(p.column_set.computed.is_empty());
    assert!(p.column_set.row_menu.is_none());
    assert!(!p.options.columns.contains(&BomColumn::Computed(power())));
}

#[test]
fn removing_a_column_moves_the_sort_with_the_columns_after_it() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let p = app.document_view.bom_preview.as_mut().unwrap();
    p.options.columns.insert(0, BomColumn::Computed(power()));
    p.options.columns.pop();
    let last = p.options.columns.len() - 1;
    p.sort = Some((last, false));
    send(&mut app, BomColumnSetMsg::ComputedRemoved("Power".into()));
    assert_eq!(preview(&app).sort, Some((last - 1, false)));
}

#[test]
fn a_loaded_template_replaces_the_column_set() {
    let mut app = app_with_dialog(Some("5V"));
    let text = "format = \"snxbomt/1\"\n\n[[columns]]\ncolumn = \"designator\"\n\n\
                [[columns]]\nname = \"Power\"\nexpression = \"= VCC^2 / Value\"\n";
    send(
        &mut app,
        BomColumnSetMsg::TemplateRead(Some((PathBuf::from("/t/power.snxbomt"), Ok(text.into())))),
    );
    let p = preview(&app);
    assert_eq!(
        p.options.columns,
        vec![BomColumn::Designator, BomColumn::Computed(power())]
    );
    assert_eq!(p.column_set.computed, vec![power()]);
    assert_eq!(p.column_set.template_name.as_deref(), Some("power"));
    assert!(!p.column_set.is_unsaved(&p.options.columns));
    assert_eq!(p.sort, Some((0, true)));
    assert_eq!(
        p.table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Value {
            text: "2.5mW".into()
        })
    );
}

#[test]
fn a_file_that_is_not_a_template_changes_nothing_and_is_said() {
    let mut app = app_with_dialog(Some("5V"));
    let before = preview(&app).options.columns.clone();
    let needle = "BOM template /t/bad-3164.snxbomt not loaded";
    // The read result is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    send(
        &mut app,
        BomColumnSetMsg::TemplateRead(Some((
            PathBuf::from("/t/bad-3164.snxbomt"),
            Ok("format = \"snxbomt/9\"\n".into()),
        ))),
    );
    assert_eq!(preview(&app).options.columns, before);
    assert_eq!(preview(&app).column_set.template_name, None);
    assert_eq!(caught.count(needle), 1);
}

/// #3489: the reason a template was not loaded follows its full path and is
/// kept in Messages.
#[test]
fn a_template_not_loaded_says_why_after_a_long_path() {
    let mut app = app_with_dialog(Some("5V"));
    let path = crate::diagnostics::long_test_dir().join("unread.snxbomt");
    // The read result is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    send(
        &mut app,
        BomColumnSetMsg::TemplateRead(Some((path.clone(), Err("permission denied zq3489".into())))),
    );
    assert_eq!(preview(&app).column_set.template_name, None);
    assert!(caught.said_whole(&path, "not loaded: permission denied zq3489"));
}

#[test]
fn load_with_unsaved_changes_asks_first() {
    let mut app = app_with_dialog(Some("5V"));
    send(&mut app, BomColumnSetMsg::TemplateMenuToggled);
    assert_eq!(
        preview(&app).column_set.template_menu,
        Some(TemplateMenu::Actions)
    );
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ToggleColumn(
        BomColumn::Description,
    )));
    send(&mut app, BomColumnSetMsg::TemplateLoadChosen);
    assert_eq!(
        preview(&app).column_set.template_menu,
        Some(TemplateMenu::ConfirmLoad)
    );
    send(&mut app, BomColumnSetMsg::TemplateLoadConfirmed);
    assert_eq!(preview(&app).column_set.template_menu, None);
}

#[test]
fn a_saved_template_becomes_the_one_in_use_and_holds_the_columns() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let columns = preview(&app).options.columns.clone();
    assert!(preview(&app).column_set.is_unsaved(&columns));
    // The text Save as… writes reads back as the same columns.
    let text = encode_bom_template(&template_of_columns(&columns)).unwrap();
    let read = columns_of_template(&parse_bom_template(&text).unwrap()).unwrap();
    assert_eq!(read, columns);

    let outcome = ExportWriteOutcome {
        path: PathBuf::from("/t/amp-bom.snxbomt"),
        result: Ok(()),
        success_log: String::new(),
        advisory: None,
        warnings: Vec::new(),
        preview_source: None,
    };
    send(
        &mut app,
        BomColumnSetMsg::TemplateWritten {
            columns: columns.clone(),
            outcome: Box::new(outcome.clone()),
        },
    );
    let p = preview(&app);
    assert_eq!(p.column_set.template_name.as_deref(), Some("amp-bom"));
    assert!(!p.column_set.is_unsaved(&p.options.columns));

    // A failed write names nothing.
    let mut app = app_with_dialog(Some("5V"));
    send(
        &mut app,
        BomColumnSetMsg::TemplateWritten {
            columns,
            outcome: Box::new(ExportWriteOutcome {
                result: Err("disk full".into()),
                ..outcome
            }),
        },
    );
    assert_eq!(preview(&app).column_set.template_name, None);
}

#[test]
fn reset_goes_back_to_the_default_columns() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    send(&mut app, BomColumnSetMsg::TemplateReset);
    let p = preview(&app);
    assert_eq!(p.options.columns, BomOptions::default().columns);
    assert!(p.column_set.computed.is_empty());
    assert_eq!(p.column_set.template_name, None);
}

#[test]
fn column_set_edits_wait_while_an_export_is_pending() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Power", "= VCC^2 / Value");
    app.document_view
        .bom_preview
        .as_mut()
        .unwrap()
        .export_pending = true;
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    send(&mut app, BomColumnSetMsg::TemplateReset);
    let p = preview(&app);
    assert!(p.column_set.computed.is_empty());
    assert!(p.column_set.form.is_some(), "the form stays open");
}

/// #3463 (mockup row 218): Insert field adds the field in braces.
#[test]
fn an_inserted_field_lands_at_the_end_of_the_expression() {
    assert_eq!(super::computed_form::with_field("", "Qty"), "= {Qty}");
    assert_eq!(
        super::computed_form::with_field("= Power *", "Qty"),
        "= Power * {Qty}"
    );
    assert_eq!(
        super::computed_form::with_field("= 2 *", "Unit Cost"),
        "= 2 * {Unit Cost}"
    );
    let mut app = app_with_dialog(Some("5V"));
    send(&mut app, BomColumnSetMsg::AddFormOpened);
    send(&mut app, BomColumnSetMsg::FieldListToggled);
    send(&mut app, BomColumnSetMsg::FieldInserted("Qty".into()));
    let form = preview(&app).column_set.form.as_ref().unwrap();
    assert_eq!(form.expression, "= {Qty}");
    assert!(!form.fields_open);
    assert_eq!(
        form.preview.first.as_ref().map(|(_, cell)| cell.clone()),
        Some(ComputedCell::Value { text: "2".into() })
    );
}

/// #3463: a column typed with fields in braces is stored as typed and gives
/// the cell the bare names give, and a template saved with bare names
/// before braces still loads and evaluates.
#[test]
fn braced_and_bare_expressions_give_the_same_cells() {
    let mut app = app_with_dialog(Some("5V"));
    type_column(&mut app, "Braced", "{VCC}^2 / {Value}");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let braced = ComputedColumn::new("Braced", "= {VCC}^2 / {Value}").unwrap();
    assert_eq!(preview(&app).column_set.computed, vec![braced]);

    let text = "format = \"snxbomt/1\"\n\n[[columns]]\nname = \"Power\"\n\
                expression = \"= VCC^2 / Value\"\n";
    send(
        &mut app,
        BomColumnSetMsg::TemplateRead(Some((PathBuf::from("/t/bare.snxbomt"), Ok(text.into())))),
    );
    assert_eq!(preview(&app).column_set.computed, vec![power()]);
    let power_cell = ComputedCell::Value {
        text: "2.5mW".into(),
    };
    assert_eq!(
        preview(&app).table.rows[0].computed.get("Power"),
        Some(&power_cell)
    );

    type_column(&mut app, "Braced", "= {VCC}^2 / {Value}");
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    let p = preview(&app);
    assert_eq!(p.table.rows[0].computed.get("Braced"), Some(&power_cell));
}
