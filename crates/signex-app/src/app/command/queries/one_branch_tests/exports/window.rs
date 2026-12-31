//! The exports a person starts in the window, by the same rule as those of a
//! command (#4445): one waits for the reload, writes nothing when a sheet
//! stays behind or no time is left, and reads again when its project changed
//! before its first file.

use std::time::Duration;

use iced::Task;

use super::super::{AFTER, BEFORE, BOARD, OPEN, Scene, brought_by};
use super::said;
use crate::app::Message;
use crate::app::fab_outputs::{FabOutputsMsg, FabOutputsState};
use crate::app::handlers::menu::export::tests::pdf_request_all_sheets;
use crate::app::notebook_generate::{NotebookGenerateMsg, ReportTabMsg};
use crate::app::notebook_pdf::NotebookPdfMsg;
use crate::app::output_job::OutputJobMsg;
use crate::io_ports::{FolderPick, SavePick};

/// Where the exports to a file or a folder write, in the project's folder.
const PDF: &str = "sheets.pdf";
const PAGES: &str = "pages";
const FAB: &str = "fab";
const NOTEBOOK_PDF: &str = "notebook.pdf";

/// An export of the window.
struct WindowExport {
    name: &'static str,
    /// What the person did before the switch: the dialog they opened.
    open: fn(&mut Scene),
    /// The press that starts it.
    press: fn(&mut Scene) -> Task<Message>,
    /// Whether there is a file, or a report to save.
    is_made: fn(&Scene) -> bool,
}

/// The exports that take all they write in the step they start in.
const AT_ONCE: [WindowExport; 3] = [
    WindowExport {
        name: "PDF",
        open: |_| {},
        press: press_pdf,
        is_made: |scene| scene.folder.join(PDF).exists(),
    },
    WindowExport {
        name: "sheet PNG",
        open: |_| {},
        press: press_sheet_png,
        is_made: |scene| scene.folder.join(PAGES).exists(),
    },
    WindowExport {
        name: "Fabrication Outputs",
        open: open_fab_outputs,
        press: |scene| scene.app.update(FabOutputsMsg::GenerateRequested.into()),
        is_made: |scene| scene.folder.join(FAB).exists(),
    },
];

/// The exports that write once their work landed.
const LATER: [WindowExport; 2] = [
    WindowExport {
        name: "notebook PDF",
        open: open_notebook_pdf,
        press: |scene| scene.app.update(NotebookPdfMsg::ExportRequested.into()),
        is_made: |scene| scene.folder.join(NOTEBOOK_PDF).exists(),
    },
    WindowExport {
        name: "design report",
        open: |scene| scene.send(NotebookGenerateMsg::DialogOpened),
        press: |scene| {
            scene
                .app
                .update(NotebookGenerateMsg::GenerateClicked.into())
        },
        is_made: |scene| report_text(scene).is_some(),
    },
];

fn window_exports() -> impl Iterator<Item = WindowExport> {
    AT_ONCE.into_iter().chain(LATER)
}

fn press_pdf(scene: &mut Scene) -> Task<Message> {
    let request = pdf_request_all_sheets(&scene.app, &scene.folder.join(OPEN));
    let pick = SavePick::for_test(scene.folder.join(PDF));
    (scene.app).handle_export_pdf_finished(Box::new(request), Ok(pick))
}

fn press_sheet_png(scene: &mut Scene) -> Task<Message> {
    let picked = OutputJobMsg::PngFolderPicked {
        source: scene.folder.join(OPEN),
        folder: Some(FolderPick::for_test(scene.folder.join(PAGES))),
    };
    scene.app.update(picked.into())
}

fn open_fab_outputs(scene: &mut Scene) {
    let mut dialog = FabOutputsState::new(scene.folder.join(BOARD), "board".into());
    dialog.folder = scene.folder.join(FAB).display().to_string();
    scene.app.ui_state.fab_outputs = Some(Box::new(dialog));
}

fn open_notebook_pdf(scene: &mut Scene) {
    scene.send(NotebookPdfMsg::Requested { current_page: None });
    scene.send(NotebookPdfMsg::PathEdited(NOTEBOOK_PDF.into()));
}

/// The text of the design report held for the project, before it is saved.
fn report_text(scene: &Scene) -> Option<&str> {
    let docs = &scene.app.document_state;
    let held = docs.generated_reports.get(&docs.projects[0].id)?;
    Some(held.text.as_str())
}

impl Scene {
    fn send(&mut self, message: impl Into<Message>) {
        let task = self.app.update(message.into());
        self.settle(task);
    }

    /// Whether the person was told every one of `words`, in Messages or on
    /// the notice.
    fn is_told(&self, words: &[&str]) -> bool {
        let notice = self.app.document_view.error_notice.as_ref();
        let detail = notice.map(|notice| notice.detail_text(&self.app.ui_state.i18n));
        let on_notice = |text: String| words.iter().all(|word| text.contains(word));
        detail.is_some_and(on_notice) || said(words)
    }

    /// The person was told that nothing was written because of the open
    /// sheet, and nothing was.
    fn assert_told_of_the_open_sheet(&self, export: &WindowExport) {
        let sheet = self.folder.join(OPEN).display().to_string();
        let name = export.name;
        assert!(!(export.is_made)(self), "`{name}` made its output");
        assert!(self.is_told(&["Nothing was written", &sheet]), "{name}");
    }
}

/// The scene with the dialog of `export` open, before the switch.
fn scene_with(export: &WindowExport) -> Scene {
    let _ = crate::diagnostics::init_logging();
    let mut scene = Scene::exporting();
    // The dialogs open on the project in view.
    let docs = &mut scene.app.document_state;
    docs.active_project = docs.projects.first().map(|project| project.id);
    (export.open)(&mut scene);
    scene
}

#[test]
fn every_window_export_waits_for_the_reload_and_then_writes() {
    for export in window_exports() {
        let name = export.name;
        let mut scene = scene_with(&export);
        let reloads = scene.switch();
        scene.assert_sheets_are_of_two_branches();

        let waits = (export.press)(&mut scene);
        assert!(scene.is_waiting(), "`{name}` did not wait");
        assert!(!(export.is_made)(&scene), "`{name}` wrote while it waited");
        scene.settle(reloads);
        scene.settle(waits);

        assert!((export.is_made)(&scene), "`{name}` made nothing");
        assert!(scene.app.agent.readings.is_empty(), "{name}");
    }
}

#[test]
fn a_sheet_left_behind_refuses_every_window_export_by_its_name() {
    for export in window_exports() {
        let mut scene = scene_with(&export);
        let reloads = scene.switch();
        scene.leave_the_open_sheet_behind(reloads);

        let task = (export.press)(&mut scene);
        scene.settle(task);

        scene.assert_told_of_the_open_sheet(&export);
    }
}

#[test]
fn every_window_export_with_no_time_left_is_refused_by_the_name_of_the_document() {
    for export in window_exports() {
        let mut scene = scene_with(&export);
        scene.app.agent.read_wait = Duration::ZERO;
        let _reloads = scene.switch();

        let task = (export.press)(&mut scene);
        scene.settle(task);

        scene.assert_told_of_the_open_sheet(&export);
    }
}

/// With no time to wait, an export that waited would be refused.
#[test]
fn with_no_switch_no_window_export_waits() {
    for export in window_exports() {
        let name = export.name;
        let mut scene = scene_with(&export);
        scene.app.agent.read_wait = Duration::ZERO;

        let task = (export.press)(&mut scene);
        assert!(!scene.is_waiting(), "{name}");
        scene.settle(task);

        assert!((export.is_made)(&scene), "`{name}` made nothing");
    }
}

/// The switch lands after the export read its project and before it writes.
#[test]
fn a_window_export_whose_project_changed_before_its_first_file_reads_again() {
    for export in LATER {
        let name = export.name;
        let mut scene = scene_with(&export);
        let work = (export.press)(&mut scene);
        let made = brought_by(work);
        let reloads = scene.switch();

        let left = scene.report(made);

        assert!(scene.is_waiting(), "`{name}` went on with what it had read");
        assert!(!(export.is_made)(&scene), "`{name}` kept what it had read");
        scene.settle(reloads);
        scene.settle(left);
        assert!((export.is_made)(&scene), "`{name}` made nothing");
    }
}

#[test]
fn a_window_export_whose_project_changed_with_no_time_left_makes_nothing() {
    for export in LATER {
        let mut scene = scene_with(&export);
        scene.app.agent.read_wait = Duration::ZERO;
        let work = (export.press)(&mut scene);
        let made = brought_by(work);
        let _reloads = scene.switch();

        let left = scene.report(made);
        scene.settle(left);

        scene.assert_told_of_the_open_sheet(&export);
    }
}

/// The report lists the parts with no price, which every part here is.
#[test]
fn a_report_generated_again_after_a_switch_is_of_the_new_branch() {
    let [_, report] = LATER;
    let mut scene = scene_with(&report);
    scene.send(NotebookGenerateMsg::GenerateClicked);
    let first = report_text(&scene).expect("a report").to_string();
    assert!(BEFORE.iter().all(|part| first.contains(part)), "{first}");
    let reloads = scene.switch();
    scene.assert_sheets_are_of_two_branches();

    let project_id = scene.app.document_state.projects[0].id;
    let pressed = ReportTabMsg::RegeneratePressed { project_id };
    let waits = scene.app.update(pressed.into());
    assert!(scene.is_waiting());
    assert_eq!(report_text(&scene), Some(first.as_str()), "still the first");
    scene.settle(reloads);
    scene.settle(waits);

    let text = report_text(&scene).expect("a report");
    assert!(AFTER.iter().all(|part| text.contains(part)), "{text}");
    assert!(!BEFORE.iter().any(|part| text.contains(part)), "{text}");
}
