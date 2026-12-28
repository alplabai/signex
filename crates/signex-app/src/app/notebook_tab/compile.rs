//! Compiles as you type (mockup row 195): each edit asks for a compile; one
//! runs at a time off the UI thread and an edit made meanwhile asks for one
//! more when it lands, so the preview never falls behind by more than one
//! compile. An error keeps the last good compile on screen under its
//! banner instead of a blank page. The same job reads what the margin lane
//! shows (mockup row 199): the measurement counts, the stale attachments
//! and the open timeline, against the part values of the open sheets.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use iced::widget::image;
use signex_notebook::attachment::DesignValues;
use signex_notebook::measurement::Timeline;
use signex_notebook::report::{AttachmentState, Summary, attachments_report, lane_timeline_report};
use signex_notebook::{
    CompileOptions, CompiledNotebook, IsoDate, NotebookSources, NotebookStatus, OverdueCompile,
    PageColours, PageImage, SourceSpot, compile_with_inputs_watched, preview_inputs,
};

use super::{NotebookMsg, NotebookTab};
use crate::app::notebook_cells::{RecordRead, RecordUse, ResultRecord, page_cells, result_record};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// Pixels per typographic point of the preview page at Fit width: sharp at
/// the zoom a page fits the pane in; the image widget scales it to the
/// pane. A percentage zoom draws at its own scale (`page_map::Zoom`).
pub(crate) const PREVIEW_PIXELS_PER_PT: f64 = 2.0;
/// Pixels per point of a page thumbnail in the Pages panel.
pub(super) const THUMBNAIL_PIXELS_PER_PT: f64 = 0.25;

/// What the margin lane shows of one compile (mockup row 199).
#[derive(Debug, Default)]
pub struct Lane {
    /// The status strip's counts.
    pub summary: Summary,
    /// Every attachment with its stale mark.
    pub attachments: Vec<AttachmentState>,
    /// The timeline of the target the lane shows, if one is open: one
    /// quantity at a time (#3390).
    pub timeline: Option<Timeline>,
    /// Every quantity measured on that target, for the header's pick list.
    pub timeline_quantities: Vec<String>,
    /// The open timeline this compile read; Export CSV compares it with
    /// the one open now (#3390).
    pub timeline_read: Option<super::TimelineTarget>,
    /// The part values the stale marks were judged against, which Mark
    /// still valid writes.
    pub values: DesignValues,
}

/// What one compile gave.
#[derive(Debug)]
pub struct CompileOutcome {
    /// The text generation it read.
    pub generation: u64,
    pub status: NotebookStatus,
    pub notebook: Option<Arc<CompiledNotebook>>,
    pub elapsed_ms: u64,
    /// The wall clock when it finished, `14:02:18`.
    pub finished_at: String,
    /// The preview page, drawn in the theme's page colours.
    pub page: Option<(usize, Arc<PageImage>)>,
    /// Every page small, for the Pages panel; empty when it was not shown.
    pub thumbnails: Vec<Arc<PageImage>>,
    pub lane: Lane,
    /// The Python cells' counts and where each is (#2977).
    pub cells: crate::app::notebook_cells::CellsOutcome,
    /// The timing blocks' drawing cache after this compile and their
    /// problems (#3522).
    pub timing: super::timing::TimingOutcome,
    /// The thread of a compile stopped at its limit, which still runs
    /// (#3080).
    pub overdue: Option<OverdueCompile>,
}

/// A page ready for the image widget.
#[derive(Debug, Clone)]
pub struct ShownPage {
    pub page: usize,
    pub handle: image::Handle,
    /// The drawn image's width and height in pixels: the zoom's scale.
    pub pixels: (u32, u32),
}

/// The compiles of one tab.
#[derive(Debug, Default)]
pub struct CompileState {
    /// The text generation a running compile read.
    pub running: Option<u64>,
    /// An edit landed while a compile ran: compile again when it lands.
    pub owed: bool,
    /// The thread of the last compile stopped at its limit: no compile
    /// starts while it still runs (#3080).
    pub overdue: Option<OverdueCompile>,
    /// The newest compile, which may have failed.
    pub last: Option<Arc<CompileOutcome>>,
    /// The newest compile that gave pages.
    pub last_good: Option<Arc<CompileOutcome>>,
    /// The preview page of the last good compile.
    pub shown: Option<ShownPage>,
    /// The thumbnails of the last good compile.
    pub thumbnails: Vec<image::Handle>,
}

impl CompileState {
    /// True when the newest compile failed.
    pub fn failed(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|outcome| !outcome.status.compiled)
    }

    /// True while a compile stopped at its limit still runs on its thread.
    pub fn overdue_running(&self) -> bool {
        self.overdue
            .as_ref()
            .is_some_and(OverdueCompile::is_running)
    }

    /// What the margin lane shows: of the newest compile.
    pub fn lane(&self) -> Option<&Lane> {
        self.last.as_ref().map(|outcome| &outcome.lane)
    }
}

/// What a compile job reads, gathered in `update`.
struct CompileJob {
    generation: u64,
    sources: NotebookSources,
    /// The notebook folder, for the attachments the pages print.
    folder: PathBuf,
    /// What the part values are read from, on the worker (#3019).
    design: Option<crate::app::notebook_measurements::DesignInputs>,
    timeline: Option<super::TimelineTarget>,
    page: usize,
    /// The cursor's place when the preview follows it: the page drawn is
    /// the one it prints on (#3101).
    follow: Option<SourceSpot>,
    /// The pixels per point the preview page is drawn at (the zoom's).
    scale: f64,
    /// The names of the stale references the preview marks (#3093).
    stale: Vec<String>,
    colours: PageColours,
    thumbnails: bool,
    /// What the page prints of the Python cells (#2977); `None` with no
    /// project folder.
    cells: Option<crate::app::notebook_cells::CellsInput>,
    /// The tab's timing drawings, so only a block whose source changed is
    /// drawn again and a broken one keeps its last good drawing (#3522).
    timing: signex_notebook::timing::TimingCache,
    /// This computer's record of the cells' saved results; `None` with no
    /// project folder.
    record: Option<ResultRecord>,
}

impl CompileJob {
    /// Compile, draw the preview page and, when asked, the thumbnails; read
    /// the margin lane's counts, attachments and timeline.
    fn run(mut self) -> CompileOutcome {
        let started = Instant::now();
        let kept = self
            .record
            .take()
            .map_or_else(RecordRead::default, |record| record.read());
        // An attachment is read only inside the project, as the PDF reads
        // it, in a person's preview too: a link a cell or a received project
        // planted under `notebook/` shows no file from outside (#3080).
        let project_dir = self.folder.parent().map(Path::to_path_buf);
        for path in self.sources.missing_attachments() {
            let Some(project_dir) = project_dir.as_deref() else {
                break;
            };
            let file = self.folder.join(&path);
            let read = crate::app::notebook_project::read_notebook_file(Some(project_dir), &file);
            if let Ok(bytes) = read {
                let _held = self.sources.insert(&path, bytes);
            }
        }
        let values = self
            .design
            .as_ref()
            .map(crate::app::notebook_measurements::DesignInputs::values)
            .unwrap_or_default();
        self.sources.set_design_values(values.clone());
        let today = today();
        // The cells print their cached results (mockup row 200); a compile
        // never runs one: Run, Run all and export do.
        let (page_cells, cells) = self
            .cells
            .as_ref()
            .map(|input| page_cells(input, &self.sources, &values, &kept))
            .unwrap_or_default();
        let cache = std::mem::take(&mut self.timing);
        let (page_timings, timing) = super::timing::draw(cache, &self.sources);
        let options = CompileOptions {
            today,
            cells: page_cells,
            timings: Some(page_timings),
            // The preview's Calculations say when they were computed.
            computed_at: Some(chrono::Local::now().format("%H:%M").to_string()),
        };
        // The preview style: kind glyphs, amber stale references, and the
        // reference links the page map reads; the PDF export passes none.
        let inputs = preview_inputs(&self.stale);
        let (compilation, overdue) = compile_with_inputs_watched(&self.sources, &options, &inputs);
        let status = NotebookStatus::of(&self.sources, &compilation);
        let notebook = compilation.notebook.map(Arc::new);
        let page = notebook.as_ref().and_then(|notebook| {
            let followed = self
                .follow
                .as_ref()
                .and_then(|spot| notebook.page_of(spot))
                .map_or(self.page, |at| at.page);
            let index = followed.min(notebook.page_count().saturating_sub(1));
            let drawn = notebook.render_page(index, self.scale)?;
            Some((index, Arc::new(self.colours.apply(&drawn))))
        });
        let thumbnails = match (&notebook, self.thumbnails) {
            (Some(notebook), true) => (0..notebook.page_count())
                .filter_map(|index| notebook.render_page(index, THUMBNAIL_PIXELS_PER_PT))
                .map(|drawn| Arc::new(self.colours.apply(&drawn)))
                .collect(),
            _ => Vec::new(),
        };
        let report = attachments_report(&self.sources);
        let timeline = self.timeline.as_ref().map(|open| {
            lane_timeline_report(
                &self.sources,
                &open.shown,
                open.quantity.as_deref(),
                open.from.as_ref(),
            )
        });
        let (timeline, timeline_quantities) = match timeline {
            Some(report) => (Some(report.timeline), report.quantities),
            None => (None, Vec::new()),
        };
        let lane = Lane {
            summary: report.summary,
            attachments: report.attachments,
            timeline,
            timeline_quantities,
            timeline_read: self.timeline.clone(),
            values,
        };
        CompileOutcome {
            generation: self.generation,
            status,
            notebook,
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            finished_at: chrono::Local::now().format("%H:%M:%S").to_string(),
            page,
            thumbnails,
            lane,
            cells,
            timing,
            overdue,
        }
    }
}

/// Today, for `datetime.today()` in the preview and a new lab notebook.
pub(super) fn today() -> Option<IsoDate> {
    use chrono::Datelike as _;
    let now = chrono::Local::now().date_naive();
    IsoDate::new(
        now.year(),
        u8::try_from(now.month()).ok()?,
        u8::try_from(now.day()).ok()?,
    )
}

/// The page colours of the preview under `tokens`: the theme's paper and
/// text (decided as drawn: the page follows the theme, the PDF is white).
pub(crate) fn page_colours(tokens: &signex_types::theme::ThemeTokens) -> PageColours {
    PageColours {
        paper: [tokens.paper.r, tokens.paper.g, tokens.paper.b],
        ink: [tokens.text.r, tokens.text.g, tokens.text.b],
    }
}

/// An image the image widget shows.
pub(crate) fn handle(image: &PageImage) -> image::Handle {
    image::Handle::from_rgba(image.width, image.height, image.rgba.clone())
}

impl Signex {
    /// The part values the tab's newest compile judged the stale marks
    /// against (each part under its instance designator, #3019): what Mark
    /// still valid in the margin lane writes.
    pub(crate) fn notebook_design_values(&self, id: ProjectId) -> DesignValues {
        notebook_design_values(self, id)
    }

    /// Compile `id`'s notebook as typed, or note that one is owed when a
    /// compile is running.
    pub(crate) fn request_notebook_compile(&mut self, id: ProjectId) -> Task<Message> {
        request_notebook_compile(self, id)
    }

    /// A compile landed: keep it, show its page when it gave pages, and run
    /// the compile an edit owed meanwhile. A compile that is not the one
    /// running (the tab was reopened, or a later one started) is dropped.
    /// A compile of the text as it is now writes the Issue of a failing
    /// Measurement (`failing.rs`, #3097). A compile stopped at its limit
    /// whose thread still runs is waited for off the UI thread, and one
    /// that panicked is said in Messages (#3080).
    pub(super) fn notebook_compiled(
        &mut self,
        id: ProjectId,
        outcome: Arc<CompileOutcome>,
    ) -> Task<Message> {
        notebook_compiled(self, id, outcome)
    }

    /// The thread of a compile stopped at its limit ended: run the compile
    /// an edit owed meanwhile (#3080).
    pub(super) fn notebook_overdue_compile_ended(&mut self, id: ProjectId) -> Task<Message> {
        notebook_overdue_compile_ended(self, id)
    }

    /// Draw page `page` of the last good compile for the preview.
    pub(super) fn draw_notebook_page(&mut self, id: ProjectId, page: usize) -> Task<Message> {
        draw_notebook_page(self, id, page)
    }

    /// A page drawn after a page change: shown when it is still of the last
    /// good compile and still the page asked for.
    pub(super) fn notebook_page_drawn(
        &mut self,
        id: ProjectId,
        generation: u64,
        page: usize,
        image: &PageImage,
    ) {
        notebook_page_drawn(self, id, generation, page, image)
    }
}

fn notebook_design_values(app: &Signex, id: ProjectId) -> DesignValues {
    app.ui_state
        .notebook_tabs
        .get(&id)
        .and_then(|tab| tab.compile.lane())
        .map(|lane| lane.values.clone())
        .unwrap_or_default()
}

fn request_notebook_compile(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let colours = page_colours(&app.document_view.panel_ctx.tokens);
    let design = app.document_state.project_by_id(id).and_then(|project| {
        crate::app::notebook_measurements::DesignInputs::of(
            project,
            crate::app::project_sheets::open_sheets_snapshot(&app.document_state),
        )
    });
    let stale: Vec<String> = app
        .notebook_references_report(id)
        .map(|report| report.stale().map(|r| r.reference.name()).collect())
        .unwrap_or_default();
    let project_dir = app
        .document_state
        .project_by_id(id)
        .map(|project| project.dir().to_path_buf());
    let runtime = app.ui_state.notebook_tabs.cells.runtime.status();
    // The page is the window's, whoever's edit it shows.
    let record = project_dir
        .as_deref()
        .map(|dir| result_record(app, &app.window_subject(), dir, RecordUse::Read));
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    let Some(text) = &tab.text else {
        return Task::none();
    };
    // A compile stopped at its limit still spinning holds the next one
    // too, so edits do not pile up threads (#3080).
    if tab.compile.running.is_some() || tab.compile.overdue_running() {
        tab.compile.owed = true;
        return Task::none();
    }
    let follow = if tab.preview.held {
        None
    } else {
        super::page_map::cursor_spot(doc, tab)
    };
    let job = CompileJob {
        generation: text.generation,
        sources: doc.compile_sources(),
        folder: doc
            .path
            .parent()
            .map_or_else(PathBuf::new, std::path::Path::to_path_buf),
        design,
        timeline: tab.timeline.clone(),
        page: tab.page,
        follow,
        scale: tab.preview.zoom.render_pixels_per_pt(),
        stale,
        colours,
        thumbnails: tab.panel == super::SidePanel::Pages,
        cells: project_dir.map(|project_dir| crate::app::notebook_cells::CellsInput {
            project_dir,
            runtime,
            last_run: tab.cells.last_run.clone(),
            waiting: tab.cells.asking.is_some(),
            refused: tab.cells.refused,
        }),
        timing: tab.timing.cache.clone(),
        record,
    };
    tab.compile.running = Some(job.generation);
    tab.compile.owed = false;
    let generation = job.generation;
    let compiled = Task::perform(run_compile(move || job.run(), generation), move |outcome| {
        Message::from(NotebookMsg::Compiled {
            project_id: id,
            outcome: Arc::new(outcome),
        })
    });
    // The status bar names the runtime: look at it once.
    Task::batch([compiled, app.check_cells_runtime_once()])
}

fn notebook_compiled(
    app: &mut Signex,
    id: ProjectId,
    outcome: Arc<CompileOutcome>,
) -> Task<Message> {
    log_panicked_compile(&outcome);
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    if tab.compile.running != Some(outcome.generation) {
        return Task::none();
    }
    let overdue = (outcome.overdue.clone()).filter(OverdueCompile::is_running);
    land(tab, outcome);
    let next = if tab.compile.owed {
        app.request_notebook_compile(id)
    } else {
        app.open_failing_measurements_in_tab(id)
    };
    match overdue {
        Some(thread) => Task::batch([overdue_compile_ended(id, &thread), next]),
        None => next,
    }
}

fn notebook_overdue_compile_ended(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    if tab.compile.overdue_running() {
        return Task::none();
    }
    tab.compile.overdue = None;
    if tab.compile.owed && tab.compile.running.is_none() {
        return app.request_notebook_compile(id);
    }
    Task::none()
}

fn draw_notebook_page(app: &mut Signex, id: ProjectId, page: usize) -> Task<Message> {
    let colours = page_colours(&app.document_view.panel_ctx.tokens);
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    let Some(good) = tab.compile.last_good.clone() else {
        return Task::none();
    };
    let Some(notebook) = good.notebook.clone() else {
        return Task::none();
    };
    let page = page.min(notebook.page_count().saturating_sub(1));
    tab.page = page;
    tab.count_card_on_page();
    let generation = good.generation;
    let scale = tab.preview.zoom.render_pixels_per_pt();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                notebook
                    .render_page(page, scale)
                    .map(|drawn| colours.apply(&drawn))
            })
            .await
            .ok()
            .flatten()
        },
        move |drawn| match drawn {
            Some(image) => Message::from(NotebookMsg::PageDrawn {
                project_id: id,
                generation,
                page,
                image: Arc::new(image),
            }),
            None => Message::noop(),
        },
    )
}

fn notebook_page_drawn(
    app: &mut Signex,
    id: ProjectId,
    generation: u64,
    page: usize,
    image: &PageImage,
) {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return;
    };
    let current = tab
        .compile
        .last_good
        .as_ref()
        .is_some_and(|good| good.generation == generation);
    if current && tab.page == page {
        tab.compile.shown = Some(ShownPage {
            page,
            handle: handle(image),
            pixels: (image.width, image.height),
        });
    }
}

/// Run a compile's `work` off the UI thread. A worker that panics answers
/// with a failed compile of `generation`, the one it ran for, so it lands
/// and the next edit compiles again (#3022).
pub(super) async fn run_compile(
    work: impl FnOnce() -> CompileOutcome + Send + 'static,
    generation: u64,
) -> CompileOutcome {
    match crate::io_ports::worker::run_job(work).await {
        Ok(outcome) => outcome,
        Err(error) => {
            crate::diagnostics::log_warning(format!(
                "[notebook] the compile did not finish: {error}"
            ));
            CompileOutcome::failed_to_run(error.to_string(), generation)
        }
    }
}

/// Say in Messages that `outcome`'s compile panicked, with the panic's
/// text: once, as the compile lands in `update`, since signex-notebook
/// logs nothing (#3080). The line carries the hint alone ("the compiler
/// stopped with: …"), so the panic text fits the record's length cut.
fn log_panicked_compile(outcome: &CompileOutcome) {
    let panics = outcome.status.problems.iter();
    for problem in panics.filter(|problem| problem.message == signex_notebook::PANICKED_NOTEBOOK) {
        crate::diagnostics::log_warning(format!("[notebook] {}", problem.hints.join("; ")));
    }
}

/// Say when `thread`, a compile stopped at its limit, ends (#3080). Awaited
/// as a future, not on a blocking thread, so quitting while it still runs
/// does not wait for it.
fn overdue_compile_ended(id: ProjectId, thread: &OverdueCompile) -> Task<Message> {
    Task::perform(thread.ended(), move |()| {
        Message::from(NotebookMsg::OverdueCompileEnded { project_id: id })
    })
}

/// Keep `outcome` on `tab`: always as the newest compile, and as the last
/// good one when it gave pages. A compile stopped at its limit is kept
/// with its thread, which holds the next compile while it runs (#3080).
pub(super) fn land(tab: &mut NotebookTab, outcome: Arc<CompileOutcome>) {
    tab.compile.running = None;
    if let Some(thread) = &outcome.overdue {
        tab.compile.overdue = Some(thread.clone());
    }
    // A worker that died drew nothing: the cache it took stays the tab's.
    if let Some(cache) = &outcome.timing.cache {
        tab.timing.cache = cache.clone();
    }
    if outcome.status.compiled {
        if let Some((page, image)) = &outcome.page {
            tab.page = *page;
            tab.compile.shown = Some(ShownPage {
                page: *page,
                handle: handle(image),
                pixels: (image.width, image.height),
            });
        }
        if !outcome.thumbnails.is_empty() {
            tab.compile.thumbnails = outcome
                .thumbnails
                .iter()
                .map(|thumb| handle(thumb.as_ref()))
                .collect();
        }
        tab.compile.last_good = Some(outcome.clone());
        tab.count_card_on_page();
    }
    tab.compile.last = Some(outcome);
}

impl CompileOutcome {
    /// The outcome of a compile whose worker died: one error, no pages.
    pub(super) fn failed_to_run(error: String, generation: u64) -> Self {
        let sources = NotebookSources::new(super::open::MAIN_FILE, Vec::new());
        let compilation = signex_notebook::Compilation {
            notebook: None,
            diagnostics: vec![signex_notebook::Diagnostic {
                severity: signex_notebook::DiagnosticSeverity::Error,
                file: String::new(),
                line: 0,
                column: 0,
                message: format!("the compile did not finish: {error}"),
                hints: Vec::new(),
            }],
        };
        CompileOutcome {
            // The generation it ran for, so it lands and the next edit
            // compiles again (#3022).
            generation,
            status: NotebookStatus::of(&sources, &compilation),
            notebook: None,
            elapsed_ms: 0,
            finished_at: chrono::Local::now().format("%H:%M:%S").to_string(),
            page: None,
            thumbnails: Vec::new(),
            lane: Lane::default(),
            cells: Default::default(),
            timing: Default::default(),
            overdue: None,
        }
    }
}
