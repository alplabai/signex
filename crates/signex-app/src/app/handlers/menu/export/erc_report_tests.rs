use super::*;
use signex_erc::{RuleKind, Severity, Violation};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::Point;

fn violation(rule: RuleKind, severity: Severity, msg: &str, x: f64) -> Violation {
    Violation::new(
        signex_erc::RuleId::builtin(rule),
        rule,
        severity,
        msg,
        Point { x, y: 2.0 },
    )
}

fn app_with_erc() -> Signex {
    let (mut app, _task) = Signex::new();
    app.document_state.erc.violations_by_path.insert(
        PathBuf::from("b.snxsch"),
        vec![violation(
            RuleKind::DanglingWire,
            Severity::Warning,
            "w",
            5.0,
        )],
    );
    app.document_state.erc.violations_by_path.insert(
        PathBuf::from("a.snxsch"),
        vec![
            violation(RuleKind::UnusedPin, Severity::Error, "e", 1.0),
            violation(RuleKind::UnusedPin, Severity::Info, "i", 3.0),
        ],
    );
    app
}

#[test]
fn rows_match_the_messages_panel() {
    let app = app_with_erc();
    let rows = app.erc_report_rows().expect("ERC has run");
    let panel = app.build_erc_diagnostic_entries();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.len(), panel.len());
    for (row, entry) in rows.iter().zip(&panel) {
        assert_eq!(row.sheet_name, entry.sheet_name);
        assert_eq!(row.message, entry.message);
        assert_eq!(row.rule, entry.rule_label);
        assert_eq!((row.x, row.y), (entry.world_x, entry.world_y));
    }
    assert_eq!(rows[0].sheet_name, "a.snxsch");
    assert_eq!(rows[0].severity, ErcReportSeverity::Error);
    assert_eq!(rows[2].sheet_name, "b.snxsch");
}

#[test]
fn menu_entry_refuses_with_a_message_when_erc_never_ran() {
    let (mut app, _task) = Signex::new();
    assert!(app.document_view.error_notice.is_none());
    let _ = app.update(Message::Menu(MenuMessage::ExportErcReport));
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert!(
        notice
            .detail
            .render_en_us()
            .contains("ERC has not been run"),
        "{}",
        notice.detail.render_en_us()
    );
}

#[test]
fn refusal_names_the_real_menu_path() {
    let (mut app, _task) = Signex::new();
    let _ = app.update(Message::Menu(MenuMessage::ExportErcReport));
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert!(
        notice
            .detail
            .render_en_us()
            .contains(&crate::menu_bar::erc_menu_path().render(&*app.ui_state.i18n)),
        "{}",
        notice.detail.render_en_us()
    );
    // ERC moved from Design to the Project menu (maintainer decision 2026-11-07).
    assert!(
        notice.detail.render_en_us().contains("Project"),
        "{}",
        notice.detail.render_en_us()
    );
    assert!(
        !notice.detail.render_en_us().contains("Design"),
        "{}",
        notice.detail.render_en_us()
    );
    assert!(
        !notice.detail.render_en_us().contains("Tools"),
        "{}",
        notice.detail.render_en_us()
    );
}

/// #2059: the refusal reads as the `format!`-built English did, and the card
/// renders the menu path when it is drawn, so a language switch re-renders
/// the path with the rest of the card.
#[test]
fn the_refusal_card_renders_the_menu_path_in_the_view() {
    const DETAIL: &str = "Cannot export the ERC report: ERC has not been run. \
                          Run ERC (Project ▸ Electrical Rules Check) first, then export.";
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let _ = app.update(Message::Menu(MenuMessage::ExportErcReport));
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert_eq!(notice.detail.render_en_us(), DETAIL);

    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    let texts = |app: &Signex| -> Vec<String> {
        crate::layout_probe::lay_out_texts(app.view(window), iced::Size::new(1400.0, 900.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    };
    let en = texts(&app);
    assert!(en.iter().any(|t| t == DETAIL), "{en:#?}");
    app.ui_state.i18n = std::sync::Arc::new(signex_i18n::I18n::new(
        &signex_i18n::LanguagePref::Locale("en-XA".into()),
    ));
    let xa = texts(&app);
    assert!(
        !xa.iter().any(|t| t.contains("Electrical Rules Check")),
        "the menu path follows the language switch: {xa:#?}"
    );
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    let card = notice.detail.render(&*app.ui_state.i18n);
    let path = crate::menu_bar::erc_menu_path().render(&*app.ui_state.i18n);
    assert!(card.contains(&path), "{card:?} names {path:?}");
    assert!(
        xa.contains(&card),
        "the card still shows, in en-XA: {xa:#?}"
    );
}

#[test]
fn picking_a_path_without_erc_surfaces_the_refusal() {
    let (mut app, _task) = Signex::new();
    let _ = app.update(Message::Export(ExportMsg::ErcReportPathChosen(Ok(
        PathBuf::from("erc.csv"),
    ))));
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert!(
        notice.detail.render_en_us().contains("has not been run"),
        "{}",
        notice.detail.render_en_us()
    );
}

#[test]
fn erc_ran_clean_exports_a_header_only_report_without_refusal() {
    let (mut app, _task) = Signex::new();
    app.document_state
        .erc
        .violations_by_path
        .insert(PathBuf::from("clean.snxsch"), Vec::new());
    assert_eq!(app.erc_report_rows().expect("ERC has run").len(), 0);
    let _ = app.update(Message::Export(ExportMsg::ErcReportPathChosen(Ok(
        PathBuf::from("erc.txt"),
    ))));
    assert!(app.document_view.error_notice.is_none());
}

#[test]
fn same_file_name_in_two_directories_gets_distinct_sheet_keys() {
    let (mut app, _task) = Signex::new();
    for dir in ["one", "two"] {
        app.document_state.erc.violations_by_path.insert(
            PathBuf::from(dir).join("power.snxsch"),
            vec![violation(RuleKind::UnusedPin, Severity::Error, "e", 1.0)],
        );
    }
    let rows = app.erc_report_rows().expect("ERC has run");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].sheet_name, rows[1].sheet_name);
    assert_ne!(rows[0].sheet_key, rows[1].sheet_key);
}

#[test]
fn html_report_from_the_panel_rows_escapes_net_names() {
    let mut app = app_with_erc();
    app.document_state.erc.violations_by_path.insert(
        PathBuf::from("c.snxsch"),
        vec![violation(
            RuleKind::SinglePinNet,
            Severity::Warning,
            "Net '<script>x()</script>' connects only one pin, R1.1",
            7.0,
        )],
    );
    let opts = app.erc_report_options(ErcReportFormat::Html);
    let ctx = ExportContext {
        sheets: Vec::new(),
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };
    let html = String::from_utf8(ErcReportExporter.export(&ctx, &opts).expect("html").bytes)
        .expect("utf-8");
    assert!(!html.contains("<script"));
    assert!(html.contains("Net &#39;&lt;script&gt;x()&lt;/script&gt;&#39;"));
    assert!(html.contains("c.snxsch"));
}

#[test]
fn waivers_map_into_the_report_with_their_status() {
    use crate::panels::{ErcViolationWaiverEntry, ErcWaiverStatus};
    let entry = ErcViolationWaiverEntry {
        rule_id: "builtin::unused_pin".into(),
        objects: vec!["u".into()],
        message: "Pin on TP1 is not connected".into(),
        reason: "test point".into(),
        author: "A. Designer".into(),
        date: "2026-10-29".into(),
        status: ErcWaiverStatus::Lapsed,
        severity: Some(ErcSeverityLite::Warning),
    };
    let w = report_waiver(&entry);
    assert_eq!(w.status, ErcReportWaiverStatus::Lapsed);
    assert_eq!((w.reason.as_str(), w.waived_count), ("test point", 0));
    assert_eq!(w.severity, Some(ErcReportSeverity::Warning));
    let net = report_net_waiver(&crate::panels::ErcWaiverEntry {
        rule_id: "user::r".into(),
        net: "VBUS".into(),
        hidden: 2,
    });
    assert_eq!(net.kind, ErcReportWaiverKind::PerNet);
    assert_eq!(net.waived_count, 2);
}

#[test]
fn report_sheet_paths_are_relative_to_the_project_folder() {
    let dir = std::path::Path::new("/home/me/proj");
    assert_eq!(
        report_sheet_path(&dir.join("sheets").join("power.snxsch"), Some(dir)),
        std::path::Path::new("sheets")
            .join("power.snxsch")
            .display()
            .to_string()
    );
    let outside = std::path::Path::new("/elsewhere/x.snxsch");
    assert_eq!(
        report_sheet_path(outside, Some(dir)),
        outside.display().to_string()
    );
}

#[test]
fn the_report_is_formatted_and_written_off_the_update_thread() {
    let mut app = app_with_erc();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("erc.html");
    let task = app.handle_erc_report_path_chosen(Ok(path.clone()));
    assert!(!path.exists(), "nothing is written inside update");
    crate::app::handlers::menu::export::write::settle(&mut app, task);
    let html = std::fs::read_to_string(&path).expect("written");
    assert!(html.starts_with("<!DOCTYPE html>"));
}
