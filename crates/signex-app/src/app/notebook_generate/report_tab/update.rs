//! The design report tab's events: open it on the report a run made,
//! Regenerate, Save, the page step, the compile that draws the pages, and
//! the close prompt.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use iced::keyboard::{self, Key};
use signex_notebook::generate::{GeneratedNotebook, generated_path, report_sources};
use signex_notebook::{
    CompileOptions, CompiledNotebook, DiagnosticSeverity, PageColours, PageImage, compile, outline,
};

use super::{CloseAnswer, ReportPreview, ReportTab, ReportTabMsg};
use crate::app::notebook_generate::GenerateRequest;
use crate::app::notebook_tab::{
    OutlinePages, PREVIEW_PIXELS_PER_PT, ShownPage, page_colours, page_handle,
};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};

/// Blocking: compile the report `text` and draw `page` in `colours`.
fn draw(text: &str, page: usize, colours: PageColours) -> Result<ReportPreview, String> {
    let sources = report_sources(text);
    let compilation = compile(&sources, &CompileOptions::default());
    let Some(notebook) = compilation.notebook else {
        let errors: Vec<String> = compilation
            .diagnostics
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .map(|d| format!("line {}: {}", d.line, d.message))
            .collect();
        return Err(errors.join("; "));
    };
    let outline_pages = OutlinePages::of(&outline(&sources), &notebook);
    let page = draw_page(&notebook, page, colours);
    Ok(ReportPreview {
        notebook: Arc::new(notebook),
        outline_pages,
        page,
    })
}

/// Blocking: draw `page` of `notebook`, or its last page when it has fewer.
fn draw_page(
    notebook: &CompiledNotebook,
    page: usize,
    colours: PageColours,
) -> Option<(usize, Arc<PageImage>)> {
    let index = page.min(notebook.page_count().checked_sub(1)?);
    let drawn = notebook.render_page(index, PREVIEW_PIXELS_PER_PT)?;
    Some((index, Arc::new(colours.apply(&drawn))))
}

fn shown(page: usize, image: &PageImage) -> ShownPage {
    ShownPage {
        page,
        handle: page_handle(image),
        pixels: (image.width, image.height),
    }
}

impl Signex {
    pub(crate) fn dispatch_report_tab_message(&mut self, msg: ReportTabMsg) -> Task<Message> {
        use ReportTabMsg as M;
        match msg {
            M::RegeneratePressed { project_id } => self.regenerate_report(project_id),
            M::SavePressed { project_id } => self.save_report_from_tab(project_id, false),
            M::PagePicked { project_id, page } => self.pick_report_page(project_id, page),
            M::Compiled {
                project_id,
                generation,
                result,
            } => {
                self.report_compiled(project_id, generation, &result);
                Task::none()
            }
            M::PageDrawn {
                project_id,
                generation,
                page,
                image,
            } => {
                if let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&project_id)
                    && tab.generation == generation
                    && tab.page == page
                    && let Some(image) = image
                {
                    tab.shown = Some(shown(page, &image));
                }
                Task::none()
            }
            M::CloseAnswered { project_id, answer } => self.answer_report_close(project_id, answer),
            M::ExportPdfPressed { project_id } => self.ask_report_pdf_path(project_id),
            M::ExportPdfPathChosen {
                project_id,
                path,
                notebook,
            } => self.build_report_pdf(project_id, path, notebook),
            M::ExportPdfBuilt { path, result } => self.write_report_pdf(path, result),
        }
    }

    /// Where `id`'s report is written, which its tab's path is.
    pub(crate) fn report_tab_path(&self, id: ProjectId) -> Option<PathBuf> {
        let project = self.document_state.project_by_id(id)?;
        Some(project.dir().join(generated_path()))
    }

    /// The index of `id`'s design report tab, if it is open.
    pub(crate) fn report_tab_index(&self, id: ProjectId) -> Option<usize> {
        self.document_state
            .tabs
            .iter()
            .position(|tab| tab.kind.as_design_report() == Some(id))
    }

    /// Whether `id` holds a report that is not saved.
    pub(crate) fn report_is_unsaved(&self, id: ProjectId) -> bool {
        self.document_state.generated_reports.contains_key(&id)
    }

    /// A run of the dialog or of Regenerate landed: `id`'s report tab
    /// shows `report`, opened and brought to the front, and its pages are
    /// drawn off the UI thread.
    pub(in crate::app::notebook_generate) fn show_report_tab(
        &mut self,
        id: ProjectId,
        report: GeneratedNotebook,
        request: GenerateRequest,
        generated_at: String,
    ) -> Task<Message> {
        let Some(path) = self.report_tab_path(id) else {
            return Task::none();
        };
        let colours = page_colours(&self.document_view.panel_ctx.tokens);
        let previous = self.ui_state.notebook_generate.reports.remove(&id);
        let text = report.text.clone();
        let tab = ReportTab {
            outline: outline(&report_sources(&report.text)),
            report,
            request,
            generated_at,
            generation: previous.as_ref().map_or(0, |tab| tab.generation + 1),
            compiled: None,
            outline_pages: OutlinePages::default(),
            page: previous.as_ref().map_or(0, |tab| tab.page),
            // The page drawn before stays until the new one is drawn.
            shown: previous.and_then(|tab| tab.shown),
            drawing: true,
            problem: None,
            regenerating: false,
            close_asked: false,
            close_after_save: false,
        };
        let (generation, page) = (tab.generation, tab.page);
        self.ui_state.notebook_generate.reports.insert(id, tab);
        self.bring_report_tab_forward(id, path);
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || draw(&text, page, colours))
                    .await
                    .map_err(|error| format!("the compile did not finish: {error}"))
                    .and_then(|drawn| drawn)
            },
            move |result| {
                Message::from(ReportTabMsg::Compiled {
                    project_id: id,
                    generation,
                    result: Arc::new(result),
                })
            },
        )
    }

    /// Open `id`'s report tab at `path` at the end of the strip, or focus it.
    fn bring_report_tab_forward(&mut self, id: ProjectId, path: PathBuf) {
        let idx = match self.report_tab_index(id) {
            Some(idx) => idx,
            None => {
                let kind = TabKind::DesignReport(id);
                // A page tab: "<project> — Design Report".
                let title = self.page_tab_title(&kind).unwrap_or_default();
                self.document_state.tabs.push(TabInfo {
                    title,
                    path,
                    project_id: Some(id),
                    kind,
                });
                self.document_state.tabs.len() - 1
            }
        };
        if idx != self.document_state.active_tab {
            self.park_active_schematic_session();
            self.document_state.active_tab = idx;
        }
        self.sync_active_tab();
        self.refresh_panel_ctx();
    }

    fn report_compiled(
        &mut self,
        id: ProjectId,
        generation: u64,
        result: &Result<ReportPreview, String>,
    ) {
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return;
        };
        if tab.generation != generation {
            return;
        }
        tab.drawing = false;
        match result {
            Ok(preview) => {
                tab.compiled = Some(preview.notebook.clone());
                tab.outline_pages = preview.outline_pages.clone();
                tab.problem = None;
                if let Some((page, image)) = &preview.page {
                    tab.page = *page;
                    tab.shown = Some(shown(*page, image));
                }
            }
            Err(why) => {
                tab.compiled = None;
                tab.shown = None;
                tab.problem = Some(why.clone());
            }
        }
    }

    /// Regenerate: the run that made the report, again, still unsaved.
    fn regenerate_report(&mut self, id: ProjectId) -> Task<Message> {
        let Some(tab) = self.ui_state.notebook_generate.reports.get(&id) else {
            return Task::none();
        };
        if tab.regenerating {
            return Task::none();
        }
        let request = GenerateRequest {
            save: false,
            update: false,
            ..tab.request.clone()
        };
        let started = self.start_notebook_generate(request, None);
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return Task::none();
        };
        match started {
            Ok(task) => {
                tab.regenerating = true;
                tab.problem = None;
                task
            }
            Err(why) => {
                tab.problem = Some(why);
                Task::none()
            }
        }
    }

    /// A run from the dialog or Regenerate made nothing: the report tab of
    /// its project, when regenerating, says why.
    pub(in crate::app::notebook_generate) fn report_not_regenerated(
        &mut self,
        project: &std::path::Path,
        why: &str,
    ) {
        let Some(id) = self
            .document_state
            .projects
            .iter()
            .find(|loaded| loaded.path == project)
            .map(|loaded| loaded.id)
        else {
            return;
        };
        if let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id)
            && tab.regenerating
        {
            tab.regenerating = false;
            tab.problem = Some(why.to_string());
        }
    }

    /// Save from the tab: the held report is written in a task (as Save All
    /// writes it); with `close_after`, the tab closes once it is written.
    fn save_report_from_tab(&mut self, id: ProjectId, close_after: bool) -> Task<Message> {
        let Some(path) = self.report_tab_path(id) else {
            return Task::none();
        };
        if self.generated_report_at(&path) != Some(id) {
            // Nothing held: the report is already saved.
            return if close_after {
                self.close_report_tab_of(id)
            } else {
                Task::none()
            };
        }
        let asked_by = self.window_subject();
        let started = self.begin_generated_report_save_at(&path, asked_by);
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return started.unwrap_or_else(|_| Task::none());
        };
        match started {
            Ok(task) => {
                tab.close_after_save = close_after;
                tab.problem = None;
                task
            }
            Err(error) => {
                tab.problem = Some(error.to_string());
                // The card offers Save Project As for an unbound folder.
                self.report_save_failure("Failed to save the design report", &error);
                Task::none()
            }
        }
    }

    /// A write of `id`'s report landed: a failure shows on the tab and
    /// keeps it open; a Save picked in the close prompt closes it once
    /// nothing is held.
    pub(in crate::app::notebook_generate) fn report_tab_saved(
        &mut self,
        id: ProjectId,
        failed: Option<String>,
    ) -> Task<Message> {
        let held = self.report_is_unsaved(id);
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return Task::none();
        };
        let close = std::mem::take(&mut tab.close_after_save);
        if let Some(why) = failed {
            tab.problem = Some(why);
            return Task::none();
        }
        if close && !held {
            return self.close_report_tab_of(id);
        }
        Task::none()
    }

    /// Close tab `idx` asked for by the person: a design report that is not
    /// saved asks first (Save, Discard, Cancel), its tab brought forward.
    /// `None` when the tab is not one that asks.
    pub(crate) fn ask_before_closing_report(&mut self, idx: usize) -> Option<Task<Message>> {
        let id = self.document_state.tabs.get(idx)?.kind.as_design_report()?;
        if !self.report_is_unsaved(id) {
            return None;
        }
        let tab = self.ui_state.notebook_generate.reports.get_mut(&id)?;
        tab.close_asked = true;
        if idx != self.document_state.active_tab {
            self.park_active_schematic_session();
            self.document_state.active_tab = idx;
            self.sync_active_tab();
        }
        Some(Task::none())
    }

    fn answer_report_close(&mut self, id: ProjectId, answer: CloseAnswer) -> Task<Message> {
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return Task::none();
        };
        tab.close_asked = false;
        match answer {
            CloseAnswer::Cancel => Task::none(),
            CloseAnswer::Save => self.save_report_from_tab(id, true),
            CloseAnswer::Discard => {
                if let Some(path) = self.report_tab_path(id) {
                    self.discard_generated_report_at(&path);
                }
                self.close_report_tab_of(id)
            }
        }
    }

    fn close_report_tab_of(&mut self, id: ProjectId) -> Task<Message> {
        match self.report_tab_index(id) {
            Some(idx) => self.close_tab_now(idx),
            None => Task::none(),
        }
    }

    /// `close_tab`'s arm for a design report tab: the tab and its view go;
    /// a report still held stays for Save All and the close and quit
    /// prompts, as any closed document with unsaved work does.
    pub(crate) fn close_design_report_tab(
        &mut self,
        idx: usize,
        keep_session: bool,
    ) -> Task<Message> {
        let Some(id) = self
            .document_state
            .tabs
            .get(idx)
            .and_then(|tab| tab.kind.as_design_report())
        else {
            return Task::none();
        };
        self.document_state.tabs.remove(idx);
        self.ui_state.notebook_generate.reports.remove(&id);
        let len = self.document_state.tabs.len();
        let active = self.document_state.active_tab;
        if active > 0 && (idx < active || active >= len) {
            self.document_state.active_tab = active - 1;
        }
        if keep_session {
            self.settle_document_tiling();
        } else {
            self.sync_active_tab();
        }
        self.refresh_panel_ctx();
        Task::none()
    }

    /// The page step or a section row: draw `page` of the compiled report.
    fn pick_report_page(&mut self, id: ProjectId, page: usize) -> Task<Message> {
        let colours = page_colours(&self.document_view.panel_ctx.tokens);
        let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) else {
            return Task::none();
        };
        let Some(notebook) = tab.compiled.clone() else {
            return Task::none();
        };
        let Some(last) = notebook.page_count().checked_sub(1) else {
            return Task::none();
        };
        let page = page.min(last);
        if tab.page == page && tab.shown.as_ref().is_some_and(|s| s.page == page) {
            return Task::none();
        }
        tab.page = page;
        let generation = tab.generation;
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || draw_page(&notebook, page, colours))
                    .await
                    .ok()
                    .flatten()
                    .map(|(_, image)| image)
            },
            move |image| {
                Message::from(ReportTabMsg::PageDrawn {
                    project_id: id,
                    generation,
                    page,
                    image,
                })
            },
        )
    }

    /// Ctrl+S on the design report tab shown in `window`: Save.
    pub(crate) fn design_report_key(
        &self,
        window: iced::window::Id,
        event: &keyboard::Event,
    ) -> Option<Message> {
        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
            return None;
        };
        let shown = self
            .document_state
            .tab_shown_in_window(window, &self.ui_state)?;
        let project_id = shown.kind.as_design_report()?;
        let save = modifiers.command()
            && !modifiers.alt()
            && !modifiers.shift()
            && matches!(key.as_ref(), Key::Character(c) if c.eq_ignore_ascii_case("s"));
        save.then(|| Message::from(ReportTabMsg::SavePressed { project_id }))
    }
}
