//! #3164 (mockup row 218): the Columns tab draws the Add computed column…
//! button, the inline form with its preview and field list, and a computed
//! column with its fx tag; the footer draws the Template button. Light and
//! Dark.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_types::schematic::{SchematicSheet, Symbol};
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::state::BomSidebarTab;
use crate::app::{BomColumnSetMsg, BomPreviewMsg, Message, Signex};
use crate::layout_probe::lay_out_texts;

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

/// The dialog on its Columns tab over R1 and R2 (`VCC` 5 V) and J2, whose
/// value is not a number.
fn app_on_columns() -> Signex {
    let mut j2 = resistor("J2");
    j2.value = "Conn_01x04".into();
    j2.lib_id = "Connector:Conn_01x04".into();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![resistor("R1"), resistor("R2"), j2],
        variables: BTreeMap::from([("VCC".to_string(), "5V".to_string())]),
        ..Default::default()
    };
    let path = PathBuf::from("bom-column-set-view-3164.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _boot) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "bom-column-set-view-3164".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.handle_bom_preview_open();
    let _ = app.update(Message::BomPreview(BomPreviewMsg::SetSidebarTab(
        BomSidebarTab::Columns,
    )));
    app
}

/// Draw the dialog in Graphite Light or Dark.
fn set_theme(app: &mut Signex, dark: bool) {
    let id = if dark {
        ThemeId::GraphiteDark
    } else {
        ThemeId::GraphiteLight
    };
    app.document_view.panel_ctx.tokens = theme_tokens(id);
}

fn send(app: &mut Signex, msg: BomColumnSetMsg) {
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnSet(msg)));
}

fn shown(app: &Signex) -> Vec<String> {
    lay_out_texts(app.view_bom_preview_body(), iced::Size::new(1000.0, 1400.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn has(texts: &[String], wanted: &str) -> bool {
    texts.iter().any(|t| t == wanted)
}

#[test]
fn the_columns_tab_and_footer_draw_the_add_button_and_template() {
    for dark in [false, true] {
        let mut app = app_on_columns();
        set_theme(&mut app, dark);
        let texts = shown(&app);
        assert!(has(&texts, "Add computed column…"), "{texts:#?}");
        assert!(has(&texts, "Template"), "{texts:#?}");
    }
}

#[test]
fn the_form_draws_its_fields_preview_and_failed_lines() {
    for dark in [false, true] {
        let mut app = app_on_columns();
        set_theme(&mut app, dark);
        send(&mut app, BomColumnSetMsg::AddFormOpened);
        send(&mut app, BomColumnSetMsg::FormNameChanged("Power".into()));
        send(
            &mut app,
            BomColumnSetMsg::FormExpressionChanged("VCC^2 / Value".into()),
        );
        send(&mut app, BomColumnSetMsg::FieldListToggled);
        let texts = shown(&app);
        for wanted in [
            "NEW COMPUTED COLUMN",
            "Name",
            "Expression",
            "Insert field",
            "Fields",
            "Qty",
            // #3463: the field list and the hint write fields in braces.
            "{Qty}",
            "fields in braces · + − × ÷ and round()",
            "Add column",
            "\u{2014}",
        ] {
            assert!(has(&texts, wanted), "{wanted}: {texts:#?}");
        }
        assert!(
            texts.iter().any(|t| t.starts_with("Preview · line 1 (")),
            "{texts:#?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("(J2): ")),
            "the line that fails is listed with its reason: {texts:#?}"
        );
        assert!(!has(&texts, "Add computed column…"), "{texts:#?}");
    }
}

#[test]
fn a_computed_column_is_listed_with_its_fx_tag_and_row_menu() {
    let mut app = app_on_columns();
    send(&mut app, BomColumnSetMsg::AddFormOpened);
    send(&mut app, BomColumnSetMsg::FormNameChanged("Twice".into()));
    send(
        &mut app,
        BomColumnSetMsg::FormExpressionChanged("= Qty * 2".into()),
    );
    send(&mut app, BomColumnSetMsg::FormSubmitted);
    send(&mut app, BomColumnSetMsg::RowMenuToggled("Twice".into()));
    let texts = shown(&app);
    for wanted in ["Twice", "fx", "Edit", "Remove", "Add computed column…"] {
        assert!(has(&texts, wanted), "{wanted}: {texts:#?}");
    }
}

#[test]
fn the_template_menu_names_the_template_in_use() {
    let mut app = app_on_columns();
    let set = &app.document_view.bom_preview.as_ref().unwrap().column_set;
    let i18n = app.ui_state.i18n.as_ref();
    let words = super::template_menu::template_in_use(set, i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(words, "Template · BOM default");
    app.document_view
        .bom_preview
        .as_mut()
        .unwrap()
        .column_set
        .template_name = Some("amp".into());
    let set = &app.document_view.bom_preview.as_ref().unwrap().column_set;
    let i18n = app.ui_state.i18n.as_ref();
    let words = super::template_menu::template_in_use(set, i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(words, "Template · amp");
}
