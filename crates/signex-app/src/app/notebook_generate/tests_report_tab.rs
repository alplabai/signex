//! #2978 (mockup row 201): the report Generate makes opens in its own tab,
//! unsaved; Regenerate replaces it and keeps it unsaved; Save from the tab
//! writes `notebook/generated/design-report.snxnbk` and keeps the tab;
//! closing an unsaved report asks Save, Discard or Cancel. A run with
//! operands (the command line) opens no tab.

use std::path::{Path, PathBuf};

use iced::Size;
use signex_notebook::generate::generated_path;

use super::report_tab::CloseAnswer;
use super::{NotebookGenerateMsg, ReportTabMsg};
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabContextAction, TabKind};
use crate::keymap::AppCommandId;
use crate::layout_probe::{
    LaidOutText, draw_pixels, lay_out_scrollables, lay_out_texts, messages_on_click,
};

fn report_file(dir: &Path) -> PathBuf {
    dir.join(generated_path())
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the tasks land");
}

fn send(app: &mut Signex, msg: ReportTabMsg) {
    let task = app.update(msg.into());
    settle(app, task);
}

/// The project on disk, generated from the dialog.
fn generated(dir: &tempfile::TempDir) -> (Signex, ProjectId) {
    let mut app = project_app(dir);
    let _ = app.update(NotebookGenerateMsg::DialogOpened.into());
    let task = app.update(NotebookGenerateMsg::GenerateClicked.into());
    settle(&mut app, task);
    let id = app.document_state.projects[0].id;
    crate::test_adapter::saves_to_disk(&mut app);
    (app, id)
}

fn report_tab_index(app: &Signex, id: ProjectId) -> Option<usize> {
    app.document_state
        .tabs
        .iter()
        .position(|tab| matches!(tab.kind, TabKind::DesignReport(held) if held == id))
}

fn shown(app: &Signex, id: ProjectId) -> Vec<String> {
    lay_out_texts(app.view_design_report_tab(id), Size::new(1600.0, 1000.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn has(texts: &[String], part: &str) -> bool {
    texts.iter().any(|text| text.contains(part))
}

#[test]
fn generate_opens_the_report_in_its_own_unsaved_tab() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = generated(&dir);
    let path = report_file(dir.path());
    let docs = &app.document_state;
    let idx = report_tab_index(&app, id).expect("the report has a tab");
    assert_eq!(docs.active_tab, idx, "the report tab is in front");
    assert_eq!(docs.tabs[idx].path, path);
    assert!(docs.tabs[idx].title.contains("Design Report"));
    assert!(docs.is_document_dirty(&path), "marked unsaved");
    assert!(!path.exists(), "nothing written before Save");
    let tab = &app.ui_state.notebook_generate.reports[&id];
    assert_eq!(tab.report.text, docs.generated_reports[&id].text);
    assert!(
        tab.outline.sections.iter().any(|s| s.title == "Summary"),
        "{:?}",
        tab.outline.sections
    );
    assert!(
        tab.compiled.is_some() && tab.shown.is_some(),
        "the pages are drawn"
    );
    assert!(tab.page_count() >= 1);
    let texts = shown(&app, id);
    for part in [
        "Unsaved: Save writes notebook/generated/design-report.snxnbk",
        "Regenerate",
        "Generated sections",
        "Sources",
        "Page 1 of",
    ] {
        assert!(has(&texts, part), "{part} missing in {texts:?}");
    }
}

/// The laid-out text that shows `part`, isolation marks left out.
fn laid_out<'t>(texts: &'t [LaidOutText], part: &str) -> &'t LaidOutText {
    texts
        .iter()
        .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "").contains(part))
        .unwrap_or_else(|| panic!("{part} missing"))
}

/// #3469 (row 201): in the light theme the page step's label and the
/// Sources rows are drawn in the theme's ink. The probe draws with white
/// as the window's text colour, so a label left to inherit it vanishes on
/// the light page, as it did in the app.
#[test]
fn the_page_label_and_sources_show_in_the_light_theme() {
    use signex_types::theme::{ThemeId, theme_tokens};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    app.document_view.panel_ctx.tokens = theme_tokens(ThemeId::GraphiteLight);
    let window = Size::new(1600.0, 1000.0);
    let source = app.ui_state.notebook_generate.reports[&id]
        .report
        .summary
        .sources
        .first()
        .map(|s| format!("{} · {}", s.section, s.from))
        .expect("the report names a source");
    let texts = lay_out_texts(app.view_design_report_tab(id), window);
    let pixels = draw_pixels(app.view_design_report_tab(id), window);
    let stride = window.width as usize;
    // Some pixel of the text is dark: ink on the light page, not white.
    let inked = |part: &str| {
        let b = laid_out(&texts, part).bounds;
        let xs = (b.x.max(0.0) as usize)..((b.x + b.width) as usize).min(stride);
        let ys = (b.y.max(0.0) as usize)..((b.y + b.height) as usize).min(window.height as usize);
        ys.flat_map(|y| xs.clone().map(move |x| (y * stride + x) * 4))
            .any(|at| pixels[at..at + 3].iter().all(|&c| c < 0x90))
    };
    assert!(inked("Page 1 of"), "the page label is not drawn in ink");
    assert!(inked(&source), "{source} is not drawn in ink");
}

/// #3469 (row 201): the side list's scrollbar takes its own gutter, so the
/// section page numbers at the right end are not drawn under it.
#[test]
fn the_side_list_scrollbar_keeps_clear_of_the_page_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = generated(&dir);
    // Short enough that the side list scrolls.
    let window = Size::new(1600.0, 300.0);
    let texts = lay_out_texts(app.view_design_report_tab(id), window);
    let heading = laid_out(&texts, "Generated sections").bounds.center();
    let side = lay_out_scrollables(app.view_design_report_tab(id), window)
        .into_iter()
        .find(|s| s.bounds.contains(heading))
        .expect("the side list scrolls");
    assert!(
        side.content.height > side.bounds.height,
        "the side list must overflow for this check: {side:?}"
    );
    assert!(
        side.content.width < side.bounds.width,
        "the content runs under the scrollbar: {side:?}"
    );
}

#[test]
fn regenerate_replaces_the_report_and_keeps_it_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let fresh = app.document_state.generated_reports[&id].text.clone();
    let generation = app.ui_state.notebook_generate.reports[&id].generation;
    // A report that differs from what a run makes now.
    app.document_state
        .generated_reports
        .get_mut(&id)
        .unwrap()
        .text = "stale".into();
    app.ui_state
        .notebook_generate
        .reports
        .get_mut(&id)
        .unwrap()
        .report
        .text = "stale".into();
    let pressed = messages_on_click(
        app.view_design_report_tab(id),
        Size::new(1600.0, 1000.0),
        "Regenerate",
    );
    assert_eq!(pressed.len(), 1, "Regenerate sends one message");
    let task = app.update(pressed.into_iter().next().unwrap());
    assert!(app.ui_state.notebook_generate.reports[&id].regenerating);
    settle(&mut app, task);
    let tab = &app.ui_state.notebook_generate.reports[&id];
    assert!(!tab.regenerating);
    assert_eq!(tab.report.text, fresh, "the tab shows the new report");
    assert_eq!(tab.generation, generation + 1);
    assert_eq!(app.document_state.generated_reports[&id].text, fresh);
    let path = report_file(dir.path());
    assert!(app.document_state.is_document_dirty(&path), "still unsaved");
    assert!(!path.exists(), "Regenerate writes nothing");
    assert_eq!(
        app.document_state
            .tabs
            .iter()
            .filter(|tab| tab.kind.as_design_report() == Some(id))
            .count(),
        1,
        "the same tab"
    );
}

#[test]
fn save_from_the_tab_writes_the_report_and_keeps_the_tab() {
    let dir = tempfile::tempdir().unwrap();
    let notebook = dir.path().join("notebook").join("design.snxnbk");
    std::fs::create_dir_all(notebook.parent().unwrap()).unwrap();
    std::fs::write(&notebook, "= Mine\n").unwrap();
    let (mut app, id) = generated(&dir);
    let text = app.document_state.generated_reports[&id].text.clone();
    send(&mut app, ReportTabMsg::SavePressed { project_id: id });
    let path = report_file(dir.path());
    assert_eq!(std::fs::read_to_string(&path).expect("written"), text);
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(app.document_state.generated_reports.is_empty());
    assert!(report_tab_index(&app, id).is_some(), "the tab stays (Q44)");
    assert_eq!(
        app.ui_state.notebook_generate.reports[&id].report.text,
        text
    );
    assert!(has(
        &shown(&app, id),
        "Saved to notebook/generated/design-report.snxnbk"
    ));
    assert_eq!(std::fs::read_to_string(&notebook).unwrap(), "= Mine\n");
}

#[test]
fn closing_an_unsaved_report_asks_and_cancel_or_discard_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let path = report_file(dir.path());
    let idx = report_tab_index(&app, id).unwrap();
    let task = app.handle_tab_context_action(TabContextAction::Close(idx));
    settle(&mut app, task);
    assert!(report_tab_index(&app, id).is_some(), "the close waits");
    assert!(app.ui_state.notebook_generate.reports[&id].close_asked);
    assert!(has(&shown(&app, id), "The design report is not saved."));
    send(
        &mut app,
        ReportTabMsg::CloseAnswered {
            project_id: id,
            answer: CloseAnswer::Cancel,
        },
    );
    assert!(report_tab_index(&app, id).is_some());
    assert!(!app.ui_state.notebook_generate.reports[&id].close_asked);
    assert!(app.document_state.is_document_dirty(&path));

    let idx = report_tab_index(&app, id).unwrap();
    let task = app.handle_tab_context_action(TabContextAction::Close(idx));
    settle(&mut app, task);
    send(
        &mut app,
        ReportTabMsg::CloseAnswered {
            project_id: id,
            answer: CloseAnswer::Discard,
        },
    );
    assert!(report_tab_index(&app, id).is_none(), "Discard closes");
    assert!(app.document_state.generated_reports.is_empty());
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(!app.ui_state.notebook_generate.reports.contains_key(&id));
    assert!(!path.exists());
}

#[test]
fn save_in_the_close_prompt_writes_the_report_then_closes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let text = app.document_state.generated_reports[&id].text.clone();
    let idx = report_tab_index(&app, id).unwrap();
    let task = app.handle_tab_context_action(TabContextAction::Close(idx));
    settle(&mut app, task);
    send(
        &mut app,
        ReportTabMsg::CloseAnswered {
            project_id: id,
            answer: CloseAnswer::Save,
        },
    );
    let path = report_file(dir.path());
    assert_eq!(std::fs::read_to_string(&path).expect("written"), text);
    assert!(report_tab_index(&app, id).is_none(), "closed once written");
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn a_saved_report_closes_without_asking() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    send(&mut app, ReportTabMsg::SavePressed { project_id: id });
    let idx = report_tab_index(&app, id).unwrap();
    let task = app.handle_tab_context_action(TabContextAction::Close(idx));
    settle(&mut app, task);
    assert!(report_tab_index(&app, id).is_none());
}

/// Closing a tab some other way (Close All) keeps the held report for Save
/// All and the quit prompt, as any unsaved document.
#[test]
fn close_all_keeps_the_held_report_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let task = app.handle_tab_context_action(TabContextAction::CloseAll);
    settle(&mut app, task);
    assert!(report_tab_index(&app, id).is_none());
    let path = report_file(dir.path());
    assert!(app.document_state.generated_reports.contains_key(&id));
    assert!(app.document_state.dirty_document_paths().contains(&path));
}

#[test]
fn the_command_line_run_opens_no_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let command = AppCommandId::new("generate_design_notebook").expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str(), "save=true"])
        .expect("operands parse");
    let outcome = app.run_operands_settled(&command, &args).0;
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let id = app.document_state.projects[0].id;
    assert!(report_tab_index(&app, id).is_none());
    assert!(report_file(dir.path()).exists(), "the command writes");
}

/// Dialogs answered from the returned answers: the ports of a headless
/// run (ADR-0006 N12), the project confined as such a run confines it.
fn answered(app: &mut Signex) -> crate::io_ports::HeadlessAnswers {
    let answers = crate::io_ports::HeadlessAnswers::default();
    app.configure_headless(answers.clone());
    answers
}

/// Caner 2026-12-17 (row 201): Export PDF… on the report tab opens the
/// save dialog; the path it names gets the compiled report as a PDF, and
/// only then is anything written.
#[test]
fn export_pdf_writes_the_report_to_the_chosen_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let texts = shown(&app, id);
    assert!(has(&texts, "Export PDF…"), "on the toolbar: {texts:?}");
    let answers = answered(&mut app);
    let pdf = dir.path().join("out").join("report.pdf");
    std::fs::create_dir_all(pdf.parent().unwrap()).unwrap();
    answers.set("path", pdf.to_string_lossy());
    send(&mut app, ReportTabMsg::ExportPdfPressed { project_id: id });
    let bytes = std::fs::read(&pdf).expect("the PDF is written");
    assert!(bytes.starts_with(b"%PDF"), "a PDF");
    assert!(
        !report_file(dir.path()).exists(),
        "the report itself stays unsaved"
    );
}

/// The report Export PDF… was pressed on is the one exported: a
/// Regenerate that lands while the dialog is up (its compile not in yet)
/// neither swaps the report nor swallows the export.
#[test]
fn a_regenerate_during_the_dialog_still_exports_the_report_pressed_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let answers = answered(&mut app);
    let pdf = dir.path().join("pressed.pdf");
    answers.set("path", pdf.to_string_lossy());
    let pressed = app.update(ReportTabMsg::ExportPdfPressed { project_id: id }.into());
    // As a landed Regenerate leaves the tab until its compile is in.
    let tab = app.ui_state.notebook_generate.reports.get_mut(&id).unwrap();
    tab.compiled = None;
    tab.generation += 1;
    settle(&mut app, pressed);
    let bytes = std::fs::read(&pdf).expect("the PDF is written");
    assert!(bytes.starts_with(b"%PDF"), "a PDF");
}

/// A PDF that could not be made is an export failure in the notice, in
/// the catalog's words, not a failed Regenerate on the tab; also once the
/// tab is closed.
#[test]
fn a_failed_report_pdf_is_an_export_failure_notice() {
    use signex_i18n::RenderTranslatable as _;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    let failed = |app: &mut Signex| {
        app.document_view.error_notice = None;
        send(
            app,
            ReportTabMsg::ExportPdfBuilt {
                path: dir.path().join("failed.pdf"),
                result: std::sync::Arc::new(Err("no room".to_string())),
            },
        );
        let notice = app
            .document_view
            .error_notice
            .clone()
            .expect("an export failure notice");
        let detail = notice
            .detail
            .render_en_us()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(detail, "The PDF was not exported: no room");
        assert!(!detail.contains("regenerated"), "{detail}");
    };
    failed(&mut app);
    assert_eq!(
        app.ui_state.notebook_generate.reports[&id].problem, None,
        "not a Regenerate problem"
    );
    app.ui_state.notebook_generate.reports.remove(&id);
    failed(&mut app);
}

/// A project closed while Export PDF…'s dialog is up exports nothing, and
/// the export notice says the project was closed rather than dropping the
/// export unseen.
#[test]
fn a_project_closed_during_the_dialog_is_an_export_notice() {
    use crate::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};
    use signex_i18n::RenderTranslatable as _;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    // Saved, so Close Project closes without asking.
    send(&mut app, ReportTabMsg::SavePressed { project_id: id });
    let answers = answered(&mut app);
    let pressed = app.update(ReportTabMsg::ExportPdfPressed { project_id: id }.into());
    let _resolve = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _closed = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));
    assert!(
        app.document_state.project_by_id(id).is_none(),
        "the project is closed"
    );
    app.document_view.error_notice = None;
    let before = files_under(dir.path());
    let pdf = dir.path().join("closed.pdf");
    answers.set("path", pdf.to_string_lossy());
    settle(&mut app, pressed);
    let notice = app
        .document_view
        .error_notice
        .clone()
        .expect("an export failure notice");
    let detail = notice
        .detail
        .render_en_us()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(
        detail,
        "The PDF was not exported because the project was closed."
    );
    assert!(!pdf.exists(), "no PDF");
    assert_eq!(files_under(dir.path()), before, "nothing written");
}

/// A cancelled save dialog writes nothing.
#[test]
fn a_cancelled_export_pdf_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = generated(&dir);
    // No answer: the dialog is cancelled.
    let _answers = answered(&mut app);
    let before = files_under(dir.path());
    send(&mut app, ReportTabMsg::ExportPdfPressed { project_id: id });
    assert_eq!(files_under(dir.path()), before, "nothing written");
}

/// Every file under `dir`, sorted.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}
