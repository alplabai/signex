//! The margin lane beside the preview (mockup rows 196 and 199): a
//! reference's card, a target's measurement timeline and the cards of the
//! stale attachments. What it shows is read with each compile
//! (`compile.rs`, `Lane`) and from the project's notebook read (the
//! resolved references); this module handles what its controls publish.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{Translatable, ids, t};
use signex_notebook::attachment::mark_still_valid;
use signex_notebook::bench::record;
use signex_notebook::edit::{StaleTarget, locate};
use signex_notebook::{NOTEBOOK_DIR, Reference, ReferenceReport, reference_card};

use super::open::MAIN_FILE;
use super::{NotebookMsg, TimelineTarget, ViewMode};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// The notebook file's references resolved against the design, once
    /// the project's notebook read for `id` has landed.
    pub(crate) fn notebook_references_report(&self, id: ProjectId) -> Option<&ReferenceReport> {
        notebook_references_report(self, id)
    }

    /// The design the references were resolved against, with the report
    /// of [`Self::notebook_references_report`].
    pub(crate) fn notebook_references_design(
        &self,
        id: ProjectId,
    ) -> Option<&signex_notebook::DesignIndex> {
        notebook_references_design(self, id)
    }

    /// A References row was pressed: its card shows in the margin lane, or
    /// the lane's card closes with `None`. A card opened here is not level
    /// with a reference on the page; one opened from the page sets its
    /// anchor after this (`page_map::show_page_reference`).
    pub(super) fn notebook_reference_shown(
        &mut self,
        id: ProjectId,
        reference: Option<&Reference>,
    ) {
        notebook_reference_shown(self, id, reference)
    }

    /// Open the timeline of `reference` in the margin lane: a tab beside
    /// the ones already open, shown, read with a compile.
    pub(super) fn notebook_timeline_opened(
        &mut self,
        id: ProjectId,
        reference: Reference,
    ) -> Task<Message> {
        notebook_timeline_opened(self, id, reference)
    }

    /// A quantity was picked in the timeline's header: the lane shows its
    /// readings only, read with a compile (#3390).
    pub(super) fn notebook_timeline_quantity_picked(
        &mut self,
        id: ProjectId,
        quantity: String,
    ) -> Task<Message> {
        notebook_timeline_quantity_picked(self, id, quantity)
    }

    /// A timeline reading was pressed: the cursor moves to its block when
    /// it is in the notebook file.
    pub(super) fn notebook_block_shown(&mut self, id: ProjectId, file: &str, line: u32) {
        notebook_block_shown(self, id, file, line)
    }

    /// Export CSV under the timeline: where to write it.
    pub(super) fn pick_notebook_timeline_csv(&mut self, id: ProjectId) -> Task<Message> {
        pick_notebook_timeline_csv(self, id)
    }

    /// Write the timeline the lane shows to `path` as CSV, off the UI
    /// thread; the outcome is said in Messages.
    pub(super) fn write_notebook_timeline_csv(
        &mut self,
        id: ProjectId,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        write_notebook_timeline_csv(self, id, path)
    }

    /// Mark still valid on a stale card: the attachment `file` stores the
    /// part values of the design now. It is found again in the text as it
    /// is now (the card was drawn from an earlier compile), and only in the
    /// notebook file the tab holds: one in a chapter is refused. An edit of
    /// the notebook's text, written on Save. A refusal is said in Messages.
    pub(super) fn mark_notebook_attachment_valid_in_tab(
        &mut self,
        id: ProjectId,
        file: &str,
        source_file: &str,
    ) -> Task<Message> {
        mark_notebook_attachment_valid_in_tab(self, id, file, source_file)
    }

    fn mark_attachment_valid_in_tab(
        &mut self,
        id: ProjectId,
        file: &str,
        source_file: &str,
    ) -> Result<Task<Message>, Translatable> {
        mark_attachment_valid_in_tab(self, id, file, source_file)
    }
}

fn notebook_references_report(app: &Signex, id: ProjectId) -> Option<&ReferenceReport> {
    let annotations = &app.ui_state.annotations;
    annotations
        .target
        .as_ref()
        .filter(|(project, _)| *project == id)?;
    let scan = annotations.scan.as_ref()?;
    scan.references
        .iter()
        .find(|file| file.name == MAIN_FILE)
        .map(|file| &file.report)
}

fn notebook_references_design(
    app: &Signex,
    id: ProjectId,
) -> Option<&signex_notebook::DesignIndex> {
    app.notebook_references_report(id)?;
    app.ui_state.annotations.scan.as_ref()?.design.as_deref()
}

fn notebook_reference_shown(app: &mut Signex, id: ProjectId, reference: Option<&Reference>) {
    let card = reference.and_then(|reference| {
        let report = app.notebook_references_report(id)?;
        let entry = report.get(reference)?;
        let scan = app.ui_state.annotations.scan.as_ref()?;
        let design = scan.design.as_deref()?;
        let badges = crate::panels::annotations::notebook_badges(scan);
        let stale = report.stale_count();
        Some((reference_card(entry, design, &badges, stale), stale))
    });
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        if card.is_some() && tab.view == ViewMode::Source {
            tab.view = ViewMode::Split;
        }
        tab.card = card;
        tab.count_card_on_page();
        tab.preview.card_anchor = None;
    }
}

fn notebook_timeline_opened(
    app: &mut Signex,
    id: ProjectId,
    reference: Reference,
) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    let mut targets = tab
        .timeline
        .take()
        .map(|open| open.targets)
        .unwrap_or_default();
    if !targets.contains(&reference) {
        targets.push(reference.clone());
    }
    // The card in the lane names a measurement of this target: its
    // quantity shows first (#3390, Q8).
    let from = tab
        .card
        .as_ref()
        .filter(|(card, _)| card.reference == reference)
        .and_then(|(card, _)| card.last_measurement.as_ref())
        .and_then(|block| block.id.clone());
    tab.timeline = Some(TimelineTarget {
        targets,
        shown: reference,
        quantity: None,
        from,
    });
    if tab.view == ViewMode::Source {
        tab.view = ViewMode::Split;
    }
    app.request_notebook_compile(id)
}

fn notebook_timeline_quantity_picked(
    app: &mut Signex,
    id: ProjectId,
    quantity: String,
) -> Task<Message> {
    let Some(open) = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .and_then(|tab| tab.timeline.as_mut())
    else {
        return Task::none();
    };
    open.quantity = Some(quantity);
    app.request_notebook_compile(id)
}

fn notebook_block_shown(app: &mut Signex, id: ProjectId, file: &str, line: u32) {
    let in_main = file.is_empty() || file == MAIN_FILE;
    if in_main {
        app.notebook_line_picked(id, line);
    }
}

fn pick_notebook_timeline_csv(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let folder = app
        .document_state
        .project_by_id(id)
        .map(|project| project.dir().to_path_buf())
        .unwrap_or_default();
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    Task::perform(
        async move {
            picker
                .dialog()
                .title_in(&i18n, ids::NOTEBOOK_TIMELINE_EXPORT_TITLE)
                .filter_in(&i18n, ids::FILE_FILTER_CSV_EXT, &["csv"])
                .set_directory(folder)
                .set_file_name("timeline.csv".to_string())
                .save_file()
                .await
        },
        move |path| {
            Message::from(NotebookMsg::TimelineExportChosen {
                project_id: id,
                path,
            })
        },
    )
}

fn write_notebook_timeline_csv(
    app: &mut Signex,
    id: ProjectId,
    path: Option<PathBuf>,
) -> Task<Message> {
    let Some(path) = path else {
        return Task::none();
    };
    // The person picked the file (the save dialog asks before it is
    // replaced); it is still a CSV and never a Signex document.
    let folder = app
        .document_state
        .project_by_id(id)
        .map(|project| project.dir().to_path_buf())
        .unwrap_or_default();
    let path = match crate::app::notebook_project::export_target(&folder, &path, "csv", true) {
        Ok(path) => path,
        Err(why) => {
            crate::diagnostics::log_info(
                signex_i18n::RenderTranslatable::localized(&why, &app.ui_state.i18n).into_string(),
            );
            return Task::none();
        }
    };
    let i18n = app.ui_state.i18n.clone();
    let csv = match app.ui_state.notebook_tabs.get(&id).map(shown_timeline_csv) {
        Some(Ok(Some(csv))) => csv,
        Some(Err(open)) => {
            let quantity = match open.quantity.as_deref() {
                None => "none".to_string(),
                Some("") => t!(i18n, ids::NOTEBOOK_TIMELINE_QUANTITY_UNNAMED).into_string(),
                Some(picked) => picked.to_string(),
            };
            crate::diagnostics::log_info(
                t!(
                    i18n, ids::NOTEBOOK_TIMELINE_EXPORT_UNREAD,
                    "target" => open.shown.name(), "quantity" => quantity
                )
                .into_string(),
            );
            return Task::none();
        }
        Some(Ok(None)) | None => return Task::none(),
    };
    Task::perform(
        async move {
            let target = path.clone();
            let written = crate::io_ports::worker::run_job(move || {
                signex_types::atomic_io::atomic_write(&target, csv.as_bytes())
                    .map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| error.to_string())
            .and_then(|done| done);
            let shown = path.display().to_string();
            let ok = written.is_ok();
            let line = match written {
                Ok(()) => t!(i18n, ids::NOTEBOOK_TIMELINE_EXPORTED, "path" => shown),
                Err(why) => t!(
                    i18n, ids::NOTEBOOK_TIMELINE_EXPORT_FAILED,
                    "path" => shown, "why" => why
                ),
            };
            (ok, line.into_string())
        },
        |(ok, line)| {
            if ok {
                crate::diagnostics::log_info(line);
            } else {
                crate::diagnostics::log_warning(line);
            }
            Message::noop()
        },
    )
}

fn mark_notebook_attachment_valid_in_tab(
    app: &mut Signex,
    id: ProjectId,
    file: &str,
    source_file: &str,
) -> Task<Message> {
    match app.mark_attachment_valid_in_tab(id, file, source_file) {
        Ok(task) => task,
        Err(why) => {
            crate::diagnostics::log_info(
                signex_i18n::RenderTranslatable::localized(&why, &app.ui_state.i18n).into_string(),
            );
            Task::none()
        }
    }
}

fn mark_attachment_valid_in_tab(
    app: &mut Signex,
    id: ProjectId,
    file: &str,
    source_file: &str,
) -> Result<Task<Message>, Translatable> {
    let doc = app
        .document_state
        .notebooks
        .get(&id)
        .ok_or_else(|| Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN))?;
    let values = app.notebook_design_values(id);
    let marked = marked_valid(doc, file, source_file, &values)?;
    app.replace_notebook_tab_file_text(id, &marked)
}

/// The CSV of the timeline `tab`'s lane shows, or `Err` with the timeline
/// open now while the lane still holds one read for another target, picked
/// quantity or opening card: its compile has not landed (#3390, Q10). A
/// lane read for the open timeline is written as shown, a fallback quantity
/// included.
fn shown_timeline_csv(tab: &super::NotebookTab) -> Result<Option<String>, &super::TimelineTarget> {
    let (Some(lane), Some(open)) = (tab.compile.lane(), &tab.timeline) else {
        return Ok(None);
    };
    let Some(timeline) = &lane.timeline else {
        return Ok(None);
    };
    match &lane.timeline_read {
        Some(read) if read.reads_as(open) => Ok(Some(timeline.to_csv())),
        _ => Err(open),
    }
}

/// The notebook file text of `doc` with the attachment `file` (written in
/// `source_file` when the card was drawn) storing `values`: found again
/// where it is now; refused when it is in a chapter or no longer there.
pub(super) fn marked_valid(
    doc: &signex_notebook::NotebookDocument,
    file: &str,
    source_file: &str,
    values: &signex_notebook::attachment::DesignValues,
) -> Result<String, Translatable> {
    let what = format!("the attachment {file}");
    let in_chapter = |chapter: &str| {
        Translatable::new(ids::NOTEBOOK_TAB_CMD_IN_CHAPTER)
            .arg("what", what.clone())
            .arg("file", format!("{NOTEBOOK_DIR}/{chapter}"))
    };
    let not_found = || Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_FOUND).arg("what", what.clone());
    if !source_file.is_empty() && source_file != MAIN_FILE {
        return Err(in_chapter(source_file));
    }
    let found = record(&doc.compile_sources());
    let target = StaleTarget::Attachment(file.to_string());
    let (now_in, line) = locate(&found, &target).ok_or_else(not_found)?;
    if now_in != MAIN_FILE {
        return Err(in_chapter(&now_in));
    }
    let text = match doc.written_text() {
        Some(Ok(text)) => text,
        _ => return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN)),
    };
    mark_still_valid(&text, line, values).ok_or_else(not_found)
}
