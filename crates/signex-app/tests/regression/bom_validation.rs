//! #355 — the BOM export modal surfaces the `signex-bom` validation report
//! and per-rule toggles. Drives the real message path (`ExportBom` menu ->
//! `BomPreviewMsg::SetRule` -> `ExportMsg::BomFinished`) against a real
//! engine and a real temp dir.

use signex_app::app::{BomPreviewMsg, ExportMsg, Message, Signex};
use signex_app::menu_bar::MenuMessage;
use signex_i18n::RenderTranslatable;
use signex_output::BomRule;
use signex_types::schematic::{SchematicSheet, Symbol};
use std::path::PathBuf;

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

/// Two `R1`s, one without a footprint: missing-footprint + duplicate
/// designator (plus missing-MPN, which each test switches off).
pub(crate) fn app_with_faulty_bom() -> Signex {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![symbol("R1", ""), symbol("R1", "R_0603")],
        ..Default::default()
    };
    let path = PathBuf::from("bom-validation.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _t) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(signex_app::app::TabInfo {
        title: "bom-validation".to_string(),
        path: path.clone(),
        project_id: None,
        kind: signex_app::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn issue_rules(app: &Signex) -> Vec<BomRule> {
    let preview = app
        .document_view
        .bom_preview
        .as_ref()
        .expect("preview open");
    preview
        .validation_report
        .issues
        .iter()
        .map(|i| i.rule)
        .collect()
}

fn set_rule(app: &mut Signex, rule: BomRule, on: bool) {
    let _ = app.update(Message::BomPreview(BomPreviewMsg::SetRule(rule, on)));
}

#[test]
fn opening_the_modal_runs_validation_and_toggles_change_the_report() {
    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    set_rule(&mut app, BomRule::MissingMpn, false);
    let rules = issue_rules(&app);
    assert_eq!(rules.len(), 2, "{rules:?}");
    assert!(rules.contains(&BomRule::MissingFootprint));
    assert!(rules.contains(&BomRule::DuplicateDesignator));

    set_rule(&mut app, BomRule::DuplicateDesignator, false);
    assert_eq!(issue_rules(&app), vec![BomRule::MissingFootprint]);

    set_rule(&mut app, BomRule::DuplicateDesignator, true);
    assert_eq!(issue_rules(&app).len(), 2);
}

#[test]
fn a_rollup_change_refreshes_the_report() {
    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    set_rule(&mut app, BomRule::MissingMpn, false);
    assert_eq!(issue_rules(&app).len(), 2);
    // Clear the stored report, then trigger a rollup: the handler must
    // recompute it rather than leave it stale.
    app.document_view
        .bom_preview
        .as_mut()
        .expect("preview open")
        .validation_report
        .issues
        .clear();
    let _ = app.update(Message::BomPreview(
        BomPreviewMsg::NotFittedIncludedToggled(true),
    ));
    assert_eq!(issue_rules(&app).len(), 2);
}

/// Mockup row 112 and docs/DECISIONS.md (2026-11-19): the one not-fitted
/// option of the BOM dialog sets both domain flags, and the export it starts
/// carries them.
#[test]
fn the_not_fitted_option_reaches_the_export_with_both_flags() {
    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    let _ = app.update(Message::BomPreview(
        BomPreviewMsg::NotFittedIncludedToggled(true),
    ));
    let options = &app
        .document_view
        .bom_preview
        .as_ref()
        .expect("preview open")
        .options;
    assert!(options.include_dnp, "DNP parts are included");
    assert!(options.include_not_fitted, "not-fitted parts are included");
}

/// Mockup row 112: the toolbar filter hides lines, never parts of the file: the
/// export written while a filter hides every line still lists every part.
#[test]
fn a_filter_hiding_every_line_still_exports_every_part() {
    let dir = std::env::temp_dir().join(format!("signex-bom-112-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let out = dir.join("bom.csv");

    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    let _ = app.update(Message::BomPreview(BomPreviewMsg::FilterChanged(
        "matches nothing".into(),
    )));
    let preview = app
        .document_view
        .bom_preview
        .as_ref()
        .expect("preview open");
    assert!(
        preview.visible_lines.is_empty(),
        "the filter hides every line"
    );
    let options = preview.options.clone();

    let finished = Message::Export(ExportMsg::BomFinished {
        source: app.document_state.active_path.clone().expect("active"),
        options: Box::new(options),
        result: Ok(signex_app::io_ports::SavePick::for_test(out.clone())),
    });
    let task = app.update(finished);
    crate::settle_support::settle_task(&mut app, task);

    let csv = std::fs::read_to_string(&out).expect("the BOM is written");
    assert!(csv.contains("R1"), "{csv}");
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn export_with_issues_still_writes_and_reports_the_summary() {
    let dir = std::env::temp_dir().join(format!("signex-bom-355-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let out = dir.join("bom.csv");

    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    set_rule(&mut app, BomRule::MissingMpn, false);
    let options = app
        .document_view
        .bom_preview
        .as_ref()
        .expect("preview open")
        .options
        .clone();

    let finished = Message::Export(ExportMsg::BomFinished {
        source: app.document_state.active_path.clone().expect("active"),
        options: Box::new(options),
        result: Ok(signex_app::io_ports::SavePick::for_test(out.clone())),
    });
    let task = app.update(finished);
    assert!(!out.exists(), "the BOM write must not run inside update");
    crate::settle_support::settle_task(&mut app, task);

    assert!(out.exists(), "advisory validation must not block the write");
    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("summary must be surfaced, not dropped");
    assert!(notice.title.render_en_us().contains("Issues"), "{notice:?}");
    assert!(
        notice.detail.render_en_us().contains("1 error, 1 warning"),
        "{notice:?}"
    );
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// A column resize must end on a button release anywhere, in any window.
/// Releasing away from the 4 px handle never reaches the handle's own
/// `on_release`, so the global drag-end has to be live and has to clear the
/// resize; otherwise the column keeps following the cursor.
#[test]
fn column_resize_ends_on_a_global_release_away_from_the_handle() {
    use signex_app::app::UiMsg;

    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    assert!(!app.is_pointer_drag_active());

    let _ = app.update(Message::Ui(UiMsg::DragMove(100.0, 10.0)));
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnResizeStart(0)));
    assert!(
        app.is_pointer_drag_active(),
        "an active column resize must keep the global drag subscription live"
    );

    let _ = app.update(Message::Ui(UiMsg::DragMove(160.0, 10.0)));
    let width_while_dragging = app
        .document_view
        .bom_preview
        .as_ref()
        .unwrap()
        .column_widths[&0];

    // The release arrives through the global drag-end path, not the handle.
    let _ = app.update(Message::Ui(UiMsg::DragEnd(iced::window::Id::unique())));
    let preview = app.document_view.bom_preview.as_ref().unwrap();
    assert!(
        preview.column_resize.is_none(),
        "DragEnd must end the resize"
    );
    assert!(!app.is_pointer_drag_active());

    let _ = app.update(Message::Ui(UiMsg::DragMove(400.0, 10.0)));
    let preview = app.document_view.bom_preview.as_ref().unwrap();
    assert_eq!(
        preview.column_widths[&0], width_while_dragging,
        "the column must stop following the cursor after the release"
    );
}

/// #592: a dropped column takes the slot of the header it is released on,
/// whichever direction it was dragged.
#[test]
fn a_dragged_column_takes_the_slot_of_the_header_it_is_dropped_on() {
    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    let columns = |app: &Signex| {
        app.document_view
            .bom_preview
            .as_ref()
            .unwrap()
            .options
            .columns
            .clone()
    };
    let start = columns(&app);
    assert!(start.len() >= 4, "need four columns, have {start:?}");

    // Drag right: column 0 onto column 2 lands at index 2.
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragStart(0)));
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragDrop(2)));
    let after_right = columns(&app);
    assert_eq!(after_right[2], start[0]);
    assert_eq!(&after_right[..2], &start[1..3]);

    // Drag left: column 3 onto column 1 lands at index 1.
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragStart(3)));
    let _ = app.update(Message::BomPreview(BomPreviewMsg::ColumnDragDrop(1)));
    let after_left = columns(&app);
    assert_eq!(after_left[1], after_right[3]);
    assert_eq!(after_left[2], after_right[1]);
}

#[test]
fn a_failed_bom_write_reaches_the_user_after_the_task_runs() {
    let dir = std::env::temp_dir().join(format!("signex-bom-859-{}", uuid::Uuid::now_v7()));
    // The parent "directory" is a regular file, so the off-thread write fails.
    std::fs::create_dir_all(&dir).expect("temp dir");
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"x").expect("write blocker");
    let out = blocker.join("bom.csv");

    let mut app = app_with_faulty_bom();
    let _ = app.update(Message::Menu(MenuMessage::ExportBom));
    let options = app
        .document_view
        .bom_preview
        .as_ref()
        .expect("preview open")
        .options
        .clone();
    let finished = Message::Export(ExportMsg::BomFinished {
        source: app.document_state.active_path.clone().expect("active"),
        options: Box::new(options),
        result: Ok(signex_app::io_ports::SavePick::for_test(out.clone())),
    });
    let task = app.update(finished);
    assert!(
        app.document_view.error_notice.is_none(),
        "the write has not run yet"
    );
    crate::settle_support::settle_task(&mut app, task);

    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("a failed write must be reported");
    assert!(
        notice.detail.render_en_us().contains("could not write BOM"),
        "{notice:?}"
    );
    assert!(!out.exists());
}
