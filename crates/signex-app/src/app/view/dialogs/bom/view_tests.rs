//! Mockup row 112: the laid-out BOM dialog reads as drawn: one variant control, the
//! one not-fitted option, an issue chip, a footer without the variant, and
//! Cancel beside the format-named Export.

use std::path::PathBuf;

use signex_types::schematic::{SchematicSheet, Symbol};

use crate::app::Signex;
use crate::layout_probe::lay_out_texts;

fn symbol(reference: &str, footprint: &str) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "10k".to_string(),
        footprint: footprint.to_string(),
        ..Default::default()
    }
}

/// The dialog open over one sheet whose R1 has no footprint.
fn app_with_dialog() -> Signex {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![symbol("R1", ""), symbol("R2", "R_0603")],
        ..Default::default()
    };
    let path = PathBuf::from("bom-view-112.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _boot) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "bom-view-112".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.handle_bom_preview_open();
    app
}

/// Every text the dialog lays out, without the bidi isolation marks the
/// catalog puts around arguments.
fn shown(app: &Signex) -> Vec<String> {
    lay_out_texts(app.view_bom_preview_body(), iced::Size::new(1000.0, 700.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_dialog_reads_as_drawn() {
    let app = app_with_dialog();
    let texts = shown(&app);
    let has = |label: &str| texts.iter().any(|t| t == label);
    for label in [
        "Variant",
        "Grouped",
        "Ungrouped",
        "Flat",
        "Include not-fitted (DNP), excluded-from-BOM and off-board parts",
        "CSV",
        "XLSX",
        "HTML",
        "Cancel",
        "Export CSV\u{2026}",
    ] {
        assert!(has(label), "{label:?} not in {texts:#?}");
    }
    // Warnings are counted on the chip that opens the Rules tab.
    assert!(
        texts
            .iter()
            .any(|t| t.ends_with(" warnings") || t.ends_with(" warning")),
        "{texts:#?}"
    );
    // The variant is shown once (the toolbar), never in the footer, and the
    // two include options are gone.
    for gone in ["Include DNP", "Include Not Fitted", "Export\u{2026}"] {
        assert!(!has(gone), "{gone:?} in {texts:#?}");
    }
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("Current variant") || t.starts_with("Variant: ") || t == "|"),
        "{texts:#?}"
    );
    let status = texts
        .iter()
        .find(|t| t.contains(" lines · "))
        .expect("the footer status");
    assert!(
        status.contains(" parts") || status.contains(" part"),
        "{status}"
    );
}

/// The dialog's toolbar, grid, sidebar and footer build in both Graphite
/// themes.
#[test]
fn the_dialog_builds_in_both_graphite_themes() {
    use signex_types::theme::{ThemeId, theme_tokens};

    let mut app = app_with_dialog();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let texts = shown(&app);
        for label in ["Variant", "Grouped", "Cancel", "Export CSV\u{2026}"] {
            assert!(
                texts.iter().any(|t| t == label),
                "{theme:?}: {label:?} not in {texts:#?}"
            );
        }
    }
}

/// Mockup row 112: the Columns list ends with its last row (Lifecycle, the
/// row after Alternates since #1297) wholly inside the card, with no rule
/// under it, in both themes.
#[test]
fn the_last_columns_row_sits_inside_the_list() {
    use signex_types::theme::{ThemeId, theme_tokens};

    use crate::layout_probe::lay_out_containers;

    let mut app = app_with_dialog();
    let _ = app.update(crate::app::Message::BomPreview(
        crate::app::BomPreviewMsg::SetSidebarTab(crate::app::state::BomSidebarTab::Columns),
    ));
    let window = iced::Size::new(1000.0, 700.0);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let list = lay_out_containers(app.view_bom_preview_body(), window)
            .into_iter()
            .find(|(id, _)| *id == super::sidebar::columns_list_id())
            .map(|(_, bounds)| bounds)
            .expect("the Columns list");
        let texts = lay_out_texts(app.view_bom_preview_body(), window);
        let last = texts
            .iter()
            .filter(|t| t.text == "Lifecycle" && t.bounds.y >= list.y)
            .max_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y))
            .expect("the Lifecycle row");
        let bottom = last.bounds.y + last.bounds.height;
        assert!(
            last.bounds.y >= list.y && bottom <= list.y + list.height,
            "{theme:?}: {last:?} outside {list:?}"
        );
        // The row ends within one row height (28 px) of the card's bottom.
        assert!(
            list.y + list.height - bottom < 28.0,
            "{theme:?}: {bottom} vs {list:?}"
        );
    }
}

/// #3463 (mockup row 112): General ends with Prices, a Boards field that
/// names the columns it prices, and the cached-price note with the count of
/// unpriced lines (every line here: no library price is cached).
#[test]
fn general_shows_the_prices_section_with_the_boards_field() {
    let mut app = app_with_dialog();
    let texts = shown(&app);
    let has = |label: &str| texts.iter().any(|t| t == label);
    for label in ["PRICES", "Boards", "→ Buy Qty, Ext. Price"] {
        assert!(has(label), "{label:?} not in {texts:#?}");
    }
    assert!(inputs(&app).iter().any(|t| t == "1"), "{:?}", inputs(&app));
    let lines = app
        .document_view
        .bom_preview
        .as_ref()
        .unwrap()
        .table
        .rows
        .len();
    let note = match lines {
        1 => "Prices are the cached distributor prices. 1 line has no cached price.".to_string(),
        n => format!("Prices are the cached distributor prices. {n} lines have no cached price."),
    };
    assert!(has(note.as_str()), "{note:?} not in {texts:#?}");

    let _ = app.update(crate::app::Message::BomPreview(
        crate::app::BomPreviewMsg::BoardsChanged("100".into()),
    ));
    assert!(
        inputs(&app).iter().any(|t| t == "100"),
        "{:?}",
        inputs(&app)
    );
    let options = &app.document_view.bom_preview.as_ref().unwrap().options;
    assert_eq!(options.boards, 100);
}

/// What the dialog's text inputs show.
fn inputs(app: &Signex) -> Vec<String> {
    crate::layout_probe::lay_out_inputs(app.view_bom_preview_body(), iced::Size::new(1000.0, 700.0))
        .into_iter()
        .map(|t| t.text)
        .collect()
}

/// #3463 (mockup row 112): the header names the file the BOM is for, in the
/// window and in a borderless window's title bar, not "BOM preview".
#[test]
fn the_header_names_the_document_the_bom_is_for() {
    let app = app_with_dialog();
    assert_eq!(
        app.detached_modal_subtitle(crate::app::state::ModalId::BomPreview)
            .as_deref(),
        Some("bom-view-112.snxsch")
    );
    let texts = shown(&app);
    assert!(!texts.iter().any(|t| t == "BOM preview"), "{texts:#?}");
}

/// The primary button follows the format picked in the side bar.
#[test]
fn the_export_button_follows_the_format() {
    let mut app = app_with_dialog();
    let _ = app.update(crate::app::Message::BomPreview(
        crate::app::BomPreviewMsg::SetFormat(signex_output::BomFormat::Xlsx),
    ));
    let texts = shown(&app);
    assert!(
        texts.iter().any(|t| t == "Export XLSX\u{2026}"),
        "{texts:#?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Export CSV\u{2026}"),
        "{texts:#?}"
    );
}
