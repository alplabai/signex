//! The tab's export popover and Re-sync (mockup row 171). SVG and PDF… on
//! the toolbar open the popover for that format; its Export runs
//! `export_block_diagram` through the translator with the popover's file,
//! format and colours, the same handler the command line runs. Re-sync
//! runs `regenerate_block_diagram apply=true` on this diagram
//! (`Signex::request_block_diagram_sync`), which merges into the open diagram
//! as one undo step (`block_diagram_sync`).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{ids, t};
use signex_output::BlockDiagramFormat;

use super::ExportEvent;
use super::state::ExportDraft;
use crate::app::command::{CommandOutcome, OperandValue, translator};
use crate::app::{Message, Signex};

/// The file stem of `path`, which the popover's file is named after.
fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// The popover's file as a path: relative to the diagram's folder.
fn export_path(diagram: &Path, file: &str) -> PathBuf {
    let given = Path::new(file.trim());
    if given.is_absolute() {
        return given.to_path_buf();
    }
    diagram
        .parent()
        .map_or_else(|| given.to_path_buf(), |dir| dir.join(given))
}

impl Signex {
    /// Re-sync from the toolbar, the out-of-sync banner or a new diagram's
    /// first fill: what the palette's regenerate sends, with the changes
    /// applied, on the diagram at `path` (the tab that asked, whether or not
    /// it is still in view).
    pub(super) fn resync_block_diagram(&mut self, path: &Path) -> Task<Message> {
        resync_block_diagram(self, path)
    }

    pub(super) fn block_diagram_export_event(
        &mut self,
        path: &Path,
        event: ExportEvent,
    ) -> Task<Message> {
        block_diagram_export_event(self, path, event)
    }

    /// Export with what the popover holds. It closes once the export
    /// starts; a refusal keeps it open and says why in Messages.
    fn export_from_popover(&mut self, path: &Path) -> Task<Message> {
        export_from_popover(self, path)
    }
}

fn resync_block_diagram(app: &mut Signex, path: &Path) -> Task<Message> {
    app.request_block_diagram_sync(Some(path.to_path_buf()), true, true)
}

fn block_diagram_export_event(app: &mut Signex, path: &Path, event: ExportEvent) -> Task<Message> {
    let stem = stem(path);
    let Some(tab) = app.open_diagram_view_mut(path) else {
        return Task::none();
    };
    match event {
        ExportEvent::Opened(kind) => tab.export = Some(ExportDraft::new(kind, &stem)),
        ExportEvent::Cancelled => tab.export = None,
        ExportEvent::ExportPressed => return app.export_from_popover(path),
        edit => {
            if let Some(draft) = tab.export.as_mut() {
                edit_draft(draft, edit, &stem);
            }
        }
    }
    Task::none()
}

fn export_from_popover(app: &mut Signex, path: &Path) -> Task<Message> {
    let Some(draft) = app
        .open_diagram_view(path)
        .and_then(|tab| tab.export.clone())
    else {
        return Task::none();
    };
    let target = export_path(path, &draft.file);
    let variant = app
        .open_diagram_view(path)
        .and_then(|tab| tab.power.variant.clone());
    let mut operands = vec![
        (
            "path",
            OperandValue::Path(target.to_string_lossy().into_owned()),
        ),
        ("kind", OperandValue::Text(draft.kind.id().to_string())),
        ("monochrome", OperandValue::Bool(draft.monochrome)),
        ("title_block", OperandValue::Bool(draft.title_block)),
    ];
    // An SVG is the diagram alone; a PDF prints the pages ticked.
    if draft.kind == BlockDiagramFormat::Pdf {
        let pages: Vec<&str> = draft.pages.iter().map(|page| page.token()).collect();
        let orientation = if draft.portrait {
            "portrait"
        } else {
            "landscape"
        };
        operands.extend([
            ("pages", OperandValue::Text(pages.join(","))),
            ("paper", OperandValue::Text(draft.paper.token().to_string())),
            ("orientation", OperandValue::Text(orientation.to_string())),
        ]);
        if let Some(variant) = variant {
            operands.push(("variant", OperandValue::Text(variant)));
        }
    }
    let (outcome, task) = translator::run(app, "export_block_diagram", path, operands);
    if let CommandOutcome::Disabled { reason } = outcome {
        let i18n = &app.ui_state.i18n;
        let line = t!(
            i18n,
            ids::BLOCK_DIAGRAM_EXPORT_FAILED,
            "document" => super::file_name(path),
            "reason" => reason.render(i18n)
        );
        crate::diagnostics::log_warning(line.into_string());
        return task;
    }
    if let Some(tab) = app.open_diagram_view_mut(path) {
        tab.export = None;
    }
    task
}

fn edit_draft(draft: &mut ExportDraft, event: ExportEvent, stem: &str) {
    match event {
        ExportEvent::KindPicked(kind) => draft.pick_kind(kind, stem),
        ExportEvent::FileEdited(file) => draft.file = file,
        ExportEvent::MonochromePicked(on) => draft.monochrome = on,
        ExportEvent::TitleBlockToggled(on) => draft.title_block = on,
        ExportEvent::PageToggled(page, on) => draft.set_page(page, on),
        ExportEvent::PaperPicked(paper) => draft.paper = paper,
        ExportEvent::PortraitPicked(on) => draft.portrait = on,
        ExportEvent::Opened(_) | ExportEvent::Cancelled | ExportEvent::ExportPressed => {}
    }
}

/// The formats the popover offers, in order.
pub(super) const KINDS: [BlockDiagramFormat; 2] = BlockDiagramFormat::ALL;
