//! Background rasterisation of the PDF export preview.
//!
//! `update()` only snapshots the export context and options into a
//! [`PreviewRasterJob`]; the render runs on a blocking thread inside a `Task`
//! and comes back as a `PrintPreviewMsg`, applied only if it is still the
//! newest request (see `PreviewState::apply_raster`). A job superseded before
//! it starts skips the render, and the previous task is aborted when a new
//! one launches, so fast typing cannot pile up renders.
//!
//! Rasterising is lazy: a layout job lays out every page (cheap) but draws
//! only the page on screen; any other page is drawn by a page job when the
//! user navigates to it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::Task;
use signex_output::{ExportContext, PreviewOptions, PreviewRasterizer};

use crate::app::images::export::ExportImageReads;

use super::super::super::super::*;

/// What a job draws.
enum RasterWork {
    /// Lay out all pages, drawing the one at `focus` (clamped to the layout).
    Layout { focus: usize },
    /// Draw the page at `position` of an already laid-out preview.
    Page { position: usize },
}

/// Everything a rasterisation needs, detached from the live app state.
pub(super) struct PreviewRasterJob {
    generation: u64,
    latest: Arc<AtomicU64>,
    pub(super) ctx: Arc<ExportContext>,
    pub(super) options: PreviewOptions,
    work: RasterWork,
    /// The placed images' files a layout job reads before it draws (#3249).
    images: Option<ExportImageReads>,
}

impl PreviewRasterJob {
    /// A job that lays out the preview and draws page `focus`.
    pub(super) fn layout(
        generation: u64,
        latest: Arc<AtomicU64>,
        ctx: Arc<ExportContext>,
        options: PreviewOptions,
        focus: usize,
    ) -> Self {
        Self {
            generation,
            latest,
            ctx,
            options,
            work: RasterWork::Layout { focus },
            images: None,
        }
    }

    /// This job reading the placed images' files on its thread, so the
    /// preview draws the pictures the PDF embeds (#3249).
    pub(super) fn reading_images(mut self, images: ExportImageReads) -> Self {
        self.images = Some(images);
        self
    }

    /// A job that draws one page of the preview laid out for `generation`.
    pub(super) fn page(
        generation: u64,
        latest: Arc<AtomicU64>,
        ctx: Arc<ExportContext>,
        options: PreviewOptions,
        position: usize,
    ) -> Self {
        Self {
            generation,
            latest,
            ctx,
            options,
            work: RasterWork::Page { position },
            images: None,
        }
    }

    /// Render now, on the calling thread.
    pub(super) fn run(mut self) -> PrintPreviewMsg {
        let generation = self.generation;
        // Queued behind a newer request: nobody will apply this result.
        let superseded = self.latest.load(Ordering::SeqCst) != generation;
        match self.work {
            RasterWork::Layout { focus } => {
                let mut images = None;
                let mut image_warnings = Vec::new();
                let (outline, pages) = if superseded {
                    (Vec::new(), Vec::new())
                } else {
                    if let Some(reads) = self.images.take() {
                        let read = reads.read();
                        image_warnings = read.warnings;
                        self.options.pdf.images = read.images.clone();
                        images = Some(Arc::new(read.images));
                    }
                    let outline = PreviewRasterizer.outline(&self.ctx, &self.options);
                    let focus = focus.min(outline.len().saturating_sub(1));
                    let pages = PreviewRasterizer.rasterize_preview_pages(
                        &self.ctx,
                        &self.options,
                        &[focus],
                    );
                    (outline, pages)
                };
                PrintPreviewMsg::Rasterized {
                    generation,
                    outline: Arc::new(outline),
                    pages: Arc::new(pages),
                    images,
                    image_warnings,
                }
            }
            RasterWork::Page { position } => {
                let pages = if superseded {
                    Vec::new()
                } else {
                    PreviewRasterizer.rasterize_preview_pages(&self.ctx, &self.options, &[position])
                };
                PrintPreviewMsg::PagesRasterized {
                    generation,
                    pages: Arc::new(pages),
                }
            }
        }
    }

    /// Hand the render to the blocking pool; the result arrives as a message.
    /// A worker that panicked comes back as `RasterFailed`; one that was
    /// cancelled (superseded) as an empty, stale-checked render.
    pub(super) fn into_task(self) -> Task<Message> {
        let generation = self.generation;
        Task::perform(
            async move {
                // ast-grep-ignore: no-raw-blocking-spawn (needs the JoinHandle: abort, is_cancelled)
                let worker = tokio::task::spawn_blocking(move || self.run());
                // Aborting this task must also drop a render still queued.
                let _abort_on_drop = AbortOnDrop(worker.abort_handle());
                match worker.await {
                    Ok(msg) => msg,
                    Err(error) => worker_failure(generation, error),
                }
            },
            Message::PrintPreview,
        )
    }
}

/// What the drawn pages say once per layout: rich notes printed as their
/// source (#3275), and texts in project fonts past a page's outline points
/// shown in the bundled default (#4480).
#[derive(Debug, Clone, Copy)]
struct PageNotes {
    unfinished: usize,
    past_budget: usize,
}

impl PageNotes {
    fn on(pages: &[(usize, signex_output::PreviewPage)]) -> Self {
        let sum = |count: fn(&signex_output::PreviewPage) -> usize| {
            pages.iter().map(|(_, page)| count(page)).sum()
        };
        Self {
            unfinished: sum(|page| page.unfinished_notes),
            past_budget: sum(|page| page.texts_past_budget),
        }
    }

    /// Say each note the pages of layout `generation` just drawn hold: once
    /// per layout, so pages drawn later for it say nothing more, and a new
    /// layout says it again. A count is what the drawn pages hold so far.
    fn warn(
        self,
        preview: &mut crate::app::state::PreviewState,
        i18n: &signex_i18n::I18n,
        generation: u64,
    ) {
        use signex_i18n::ids;
        let said = &mut preview.unfinished_notes_said;
        if let Some(count) = first_in_layout(said, generation, self.unfinished) {
            warn_count(i18n, ids::OVERLAY_RICH_NOTE_PREVIEW_UNFINISHED, count);
        }
        let said = &mut preview.fonts_past_budget_said;
        if let Some(count) = first_in_layout(said, generation, self.past_budget) {
            warn_count(i18n, ids::PROJECT_FONTS_PREVIEW_PAST_BUDGET, count);
        }
    }
}

/// `count`, when it is the first one above zero layout `generation` says;
/// marks the layout as said.
fn first_in_layout(said: &mut Option<u64>, generation: u64, count: usize) -> Option<usize> {
    if count == 0 || *said == Some(generation) {
        return None;
    }
    *said = Some(generation);
    Some(count)
}

/// A catalog line kept whole in Messages: the project font line runs past
/// the 160 bytes a plain log record keeps (#3401).
fn warn_count(i18n: &signex_i18n::I18n, id: signex_i18n::MessageId, count: usize) {
    let args = [("count", signex_i18n::Arg::from(count))];
    crate::diagnostics::log_worded_warning(i18n.message_plain(id, &args));
}

fn worker_failure(generation: u64, error: tokio::task::JoinError) -> PrintPreviewMsg {
    if error.is_cancelled() {
        return PrintPreviewMsg::Rasterized {
            generation,
            outline: Arc::new(Vec::new()),
            pages: Arc::new(Vec::new()),
            images: None,
            image_warnings: Vec::new(),
        };
    }
    PrintPreviewMsg::RasterFailed {
        generation,
        reason: panic_reason(error),
    }
}

/// The panic message, when the payload is the usual `&str` / `String`.
fn panic_reason(error: tokio::task::JoinError) -> String {
    if !error.is_panic() {
        return error.to_string();
    }
    let payload = error.into_panic();
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the render panicked".to_string())
}

/// Aborts the blocking job (if it has not started) when the awaiting task is
/// dropped, e.g. because a newer render superseded it.
struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Signex {
    /// Run `job` as an abortable task and remember its handle so the next
    /// request (or the preview closing) cancels it.
    pub(super) fn launch_raster(&mut self, job: PreviewRasterJob) -> Task<Message> {
        launch_raster(self, job)
    }
}

fn launch_raster(app: &mut Signex, job: PreviewRasterJob) -> Task<Message> {
    let (task, handle) = job.into_task().abortable();
    app.document_view.raster_queue.track(handle);
    task
}

impl Signex {
    /// Apply a finished background layout. A result superseded by a newer
    /// request, or arriving after the modal closed, is dropped. The page on
    /// screen is drawn if the user navigated off the one the job drew.
    pub(crate) fn handle_print_preview_rasterized(
        &mut self,
        generation: u64,
        outline: &[signex_output::PreviewPageInfo],
        pages: Arc<Vec<(usize, signex_output::PreviewPage)>>,
        images: Option<Arc<signex_output::svg::ExportImages>>,
        image_warnings: &[String],
    ) -> Task<Message> {
        handle_print_preview_rasterized(self, generation, outline, pages, images, image_warnings)
    }

    /// Apply pages drawn on demand; a result for a superseded layout is
    /// dropped.
    pub(crate) fn handle_print_preview_pages_rasterized(
        &mut self,
        generation: u64,
        pages: Arc<Vec<(usize, signex_output::PreviewPage)>>,
    ) {
        handle_print_preview_pages_rasterized(self, generation, pages)
    }

    /// Draw the selected page in the background if it has not been drawn (or
    /// asked for) yet. Shares the current generation, so it does not cancel
    /// the renders already running for it.
    pub(crate) fn rasterize_selected_preview_page(&mut self) -> Task<Message> {
        rasterize_selected_preview_page(self)
    }
}

fn handle_print_preview_rasterized(
    app: &mut Signex,
    generation: u64,
    outline: &[signex_output::PreviewPageInfo],
    pages: Arc<Vec<(usize, signex_output::PreviewPage)>>,
    images: Option<Arc<signex_output::svg::ExportImages>>,
    image_warnings: &[String],
) -> Task<Message> {
    let Some(preview) = app.document_view.preview.as_mut() else {
        return Task::none();
    };
    // The pictures the layout job read draw on every page asked for
    // later in this layout (#3249).
    if let Some(images) = images
        && let Some(source) = preview.raster_source.as_mut()
        && source.generation == generation
    {
        source.options.pdf.images = Arc::unwrap_or_clone(images);
    }
    let pages = Arc::try_unwrap(pages).unwrap_or_else(|shared| (*shared).clone());
    let notes = PageNotes::on(&pages);
    let outcome = preview.apply_raster(generation, outline, pages);
    if outcome == crate::app::state::RasterOutcome::Applied {
        log::info!(
            "Print preview: laid out {} page(s), drew the shown one",
            preview.pages.len()
        );
        // Once per layout: the files whose pictures it leaves out.
        for warning in image_warnings {
            crate::diagnostics::log_warning(warning);
        }
        notes.warn(preview, &app.ui_state.i18n, generation);
    }
    if outcome == crate::app::state::RasterOutcome::Empty {
        // Only a real empty range reaches here; a crashed render is
        // `RasterFailed` (#1092).
        log::warn!("Print preview: no pages rendered");
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::export(
            signex_i18n::ids::NOTICE_PREVIEW_NO_PAGES,
        ));
    }
    app.rasterize_selected_preview_page()
}

fn handle_print_preview_pages_rasterized(
    app: &mut Signex,
    generation: u64,
    pages: Arc<Vec<(usize, signex_output::PreviewPage)>>,
) {
    let Some(preview) = app.document_view.preview.as_mut() else {
        return;
    };
    let pages = Arc::try_unwrap(pages).unwrap_or_else(|shared| (*shared).clone());
    let notes = PageNotes::on(&pages);
    if preview.apply_pages(generation, pages) {
        notes.warn(preview, &app.ui_state.i18n, generation);
    } else {
        log::debug!("Print preview: dropped a superseded page render");
    }
}

fn rasterize_selected_preview_page(app: &mut Signex) -> Task<Message> {
    let Some(request) = app
        .document_view
        .preview
        .as_mut()
        .and_then(|preview| preview.take_selected_page_request())
    else {
        return Task::none();
    };
    let (_, latest) = app.document_view.raster_queue.current();
    app.launch_raster(PreviewRasterJob::page(
        request.generation,
        latest,
        request.ctx,
        request.options,
        request.position,
    ))
}

impl Signex {
    /// A background rasterisation crashed. The newest one is reported in
    /// the Messages panel and the error card; the previous pages stay up.
    pub(crate) fn handle_print_preview_raster_failed(&mut self, generation: u64, reason: &str) {
        handle_print_preview_raster_failed(self, generation, reason)
    }
}

fn handle_print_preview_raster_failed(app: &mut Signex, generation: u64, reason: &str) {
    let Some(preview) = app.document_view.preview.as_ref() else {
        return;
    };
    if !preview.is_current_raster(generation) {
        log::debug!("Print preview: dropped a superseded render failure: {reason}");
        return;
    }
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.forget_requested_pages();
    }
    crate::diagnostics::log_error(
        "Print preview render failed",
        &anyhow::anyhow!(reason.to_string()),
    );
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::export(
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PREVIEW_RENDER_FAILED)
            .arg("reason", reason.to_string()),
    ));
}

#[cfg(test)]
mod tests {
    use signex_i18n::RenderTranslatable;

    use super::*;
    use crate::test_scope::OwnLines;

    fn join_error_of(f: impl FnOnce() + Send + 'static) -> tokio::task::JoinError {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        rt.block_on(async { tokio::task::spawn_blocking(f).await.unwrap_err() })
    }

    #[test]
    fn a_panicking_render_is_a_failure_not_an_empty_range() {
        let error = join_error_of(|| panic!("glyph cache poisoned"));
        match worker_failure(7, error) {
            PrintPreviewMsg::RasterFailed { generation, reason } => {
                assert_eq!(generation, 7);
                assert_eq!(reason, "glyph cache poisoned");
            }
            other => panic!("expected RasterFailed, got {other:?}"),
        }
    }

    #[test]
    fn a_formatted_panic_message_is_kept() {
        let page = 3;
        let error = join_error_of(move || panic!("page {page} has no sheet"));
        let PrintPreviewMsg::RasterFailed { reason, .. } = worker_failure(1, error) else {
            panic!("expected RasterFailed");
        };
        assert_eq!(reason, "page 3 has no sheet");
    }

    fn app_with_preview_at(generation: u64) -> crate::app::Signex {
        let (mut app, _boot) = crate::app::Signex::new();
        let mut preview = crate::app::state::PreviewState::blank_for_tests();
        preview.begin_raster(generation);
        app.document_view.preview = Some(preview);
        app
    }

    #[test]
    fn the_newest_render_failure_shows_the_card_and_reaches_messages() {
        let reason = "raster-1092-newest-unique-reason";
        // The failure is handled on this thread.
        let caught = OwnLines::begin();
        let mut app = app_with_preview_at(5);

        app.handle_print_preview_raster_failed(5, reason);

        let notice = app.document_view.error_notice.as_ref().expect("error card");
        let detail = notice.detail.render_en_us();
        assert!(detail.contains(reason), "card names the reason: {detail}");
        assert_eq!(caught.count(reason), 1, "one Messages entry");
    }

    #[test]
    fn a_superseded_render_failure_is_dropped_silently() {
        let reason = "raster-1092-superseded-unique-reason";
        // A failure is handled on this thread, so a line would be seen here.
        let caught = OwnLines::begin();
        let mut app = app_with_preview_at(6);

        app.handle_print_preview_raster_failed(5, reason);

        assert!(
            app.document_view.error_notice.is_none(),
            "no card for a stale render"
        );
        assert_eq!(caught.count(reason), 0, "nothing reaches Messages");
    }

    /// How many lines applying a one-page layout whose page prints
    /// `unfinished` notes as their source says on this thread.
    fn lines_said_by_a_layout(unfinished: usize) -> u64 {
        let mut app = app_with_preview_at(3);
        let outline = [signex_output::PreviewPageInfo {
            page_number: 1,
            sheet_count: 1,
            width_px: 1,
            height_px: 1,
        }];
        let page = signex_output::PreviewPage {
            page_number: 1,
            sheet_count: 1,
            width_px: 1,
            height_px: 1,
            rgba: vec![0, 0, 0, 255],
            unfinished_notes: unfinished,
            texts_past_budget: 0,
        };
        let before = crate::diagnostics::said_on_this_thread();
        let _task =
            app.handle_print_preview_rasterized(3, &outline, Arc::new(vec![(0, page)]), None, &[]);
        crate::diagnostics::said_on_this_thread() - before
    }

    /// How many Messages lines hold `words`, Fluent's isolation marks taken
    /// out and whitespace folded as Messages folds it. Each test below uses
    /// its own count, so its words are its own.
    fn lines_saying(caught: &OwnLines, words: &str) -> usize {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = words.as_str();
        (caught.messages().into_iter())
            .map(|message| message.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|message| message.contains(words))
            .count()
    }

    /// The Print Preview line for `count` unfinished notes, in `app`'s
    /// language, as Messages shows it.
    fn preview_line(app: &crate::app::Signex, count: usize) -> String {
        app.ui_state.i18n.message_plain(
            signex_i18n::ids::OVERLAY_RICH_NOTE_PREVIEW_UNFINISHED,
            &[("count", signex_i18n::Arg::from(count))],
        )
    }

    /// #3275: a preview page that prints a stopped or busy rich note as its
    /// source says so once in Messages, in the preview's own words.
    #[test]
    fn a_layout_printing_an_unfinished_note_warns_once() {
        let words = preview_line(&app_with_preview_at(0), 2);
        let words = words.as_str();
        assert_eq!(
            words,
            "Print Preview: 2 rich text notes are shown as their source because they did not \
             finish compiling",
            "the en-US wording"
        );
        // Both layouts are applied on this thread.
        let caught = OwnLines::begin();
        let quiet = lines_said_by_a_layout(0);
        assert_eq!(
            lines_said_by_a_layout(2),
            quiet + 1,
            "one warning for the unfinished notes"
        );
        assert_eq!(lines_saying(&caught, words), 1, "the preview's own words");
    }

    fn one_page_info() -> signex_output::PreviewPageInfo {
        signex_output::PreviewPageInfo {
            page_number: 1,
            sheet_count: 2,
            width_px: 1,
            height_px: 1,
        }
    }

    fn drawn_page(unfinished: usize) -> signex_output::PreviewPage {
        signex_output::PreviewPage {
            page_number: 1,
            sheet_count: 2,
            width_px: 1,
            height_px: 1,
            rgba: vec![0, 0, 0, 255],
            unfinished_notes: unfinished,
            texts_past_budget: 0,
        }
    }

    /// A drawn page showing `past` texts in project fonts in the bundled
    /// default, past its outline points (#4480).
    fn page_past_budget(past: usize) -> signex_output::PreviewPage {
        signex_output::PreviewPage {
            texts_past_budget: past,
            ..drawn_page(0)
        }
    }

    /// Begin the layout `generation` of `app`'s preview with a source, as
    /// opening the preview or changing its options does, so pages drawn
    /// later for it are applied.
    fn begin_layout(app: &mut crate::app::Signex, generation: u64) {
        let preview = app.document_view.preview.as_mut().expect("a preview");
        preview.begin_raster(generation);
        let ctx = signex_output::ExportContext {
            sheets: Vec::new(),
            metadata: Default::default(),
            netlist: None,
            netlist_sheets: Vec::new(),
            netlist_placements: Vec::new(),
            current_sheet: None,
        };
        preview.raster_source = Some(crate::app::state::RasterSource::new(
            generation,
            Arc::new(ctx),
            signex_output::PreviewOptions::default(),
        ));
    }

    /// Lay out two pages for `generation`, drawing the first with
    /// `first` unfinished notes, then draw the second with `second`; the
    /// lines this thread said.
    fn lines_said_by_two_pages(
        app: &mut crate::app::Signex,
        generation: u64,
        first: usize,
        second: usize,
    ) -> u64 {
        begin_layout(app, generation);
        let outline = [one_page_info(), one_page_info()];
        let before = crate::diagnostics::said_on_this_thread();
        let first_page = Arc::new(vec![(0, drawn_page(first))]);
        let _task =
            app.handle_print_preview_rasterized(generation, &outline, first_page, None, &[]);
        let second_page = Arc::new(vec![(1, drawn_page(second))]);
        app.handle_print_preview_pages_rasterized(generation, second_page);
        crate::diagnostics::said_on_this_thread() - before
    }

    /// #3275: lazily drawn pages do not each warn. Two drawn pages with
    /// unfinished notes say it once per layout, with the count known when
    /// it is said; a new layout says it again.
    #[test]
    fn two_drawn_pages_with_unfinished_notes_warn_once_per_layout() {
        let mut app = app_with_preview_at(1);
        let words = preview_line(&app, 1);
        let words = words.as_str();
        // The pages are applied on this thread.
        let caught = OwnLines::begin();
        let quiet = lines_said_by_two_pages(&mut app, 1, 0, 0);
        assert_eq!(
            lines_said_by_two_pages(&mut app, 2, 1, 1),
            quiet + 1,
            "one warning for both pages"
        );
        assert_eq!(lines_saying(&caught, words), 1, "the preview's own words");
        assert_eq!(
            lines_said_by_two_pages(&mut app, 3, 1, 1),
            quiet + 1,
            "a new layout warns again"
        );
    }

    /// #3275: a page drawn on demand is the first to print an unfinished
    /// note: the page path says it, once.
    #[test]
    fn a_page_drawn_later_warns_when_the_layout_did_not() {
        let mut app = app_with_preview_at(1);
        let words = preview_line(&app, 3);
        let words = words.as_str();
        // The pages are applied on this thread.
        let caught = OwnLines::begin();
        let quiet = lines_said_by_two_pages(&mut app, 1, 0, 0);
        assert_eq!(
            lines_said_by_two_pages(&mut app, 2, 0, 3),
            quiet + 1,
            "the page drawn later warns"
        );
        assert_eq!(lines_saying(&caught, words), 1, "the preview's own words");
        let more = Arc::new(vec![(1, drawn_page(3))]);
        let said = crate::diagnostics::said_on_this_thread();
        app.handle_print_preview_pages_rasterized(2, more);
        assert_eq!(
            crate::diagnostics::said_on_this_thread(),
            said,
            "said once per layout"
        );
    }

    /// Lay out two pages for `generation`, the first and the second
    /// showing `first` and `second` texts past their outline points; the
    /// lines this thread said.
    fn lines_said_by_two_pages_past_budget(
        app: &mut crate::app::Signex,
        generation: u64,
        first: usize,
        second: usize,
    ) -> u64 {
        begin_layout(app, generation);
        let outline = [one_page_info(), one_page_info()];
        let before = crate::diagnostics::said_on_this_thread();
        let first_page = Arc::new(vec![(0, page_past_budget(first))]);
        let _task =
            app.handle_print_preview_rasterized(generation, &outline, first_page, None, &[]);
        let second_page = Arc::new(vec![(1, page_past_budget(second))]);
        app.handle_print_preview_pages_rasterized(generation, second_page);
        crate::diagnostics::said_on_this_thread() - before
    }

    /// #4480: texts past a page's outline points are said once per layout,
    /// in the project fonts' own words, however many pages hold them; the
    /// page drawn later says it when the first did not, and a new layout
    /// says it again.
    #[test]
    fn texts_past_the_page_points_are_said_once_per_layout() {
        let mut app = app_with_preview_at(1);
        let line = |count: usize| {
            app.ui_state.i18n.message_plain(
                signex_i18n::ids::PROJECT_FONTS_PREVIEW_PAST_BUDGET,
                &[("count", signex_i18n::Arg::from(count))],
            )
        };
        let (one, four) = (line(1), line(4));
        assert!(
            one.starts_with(
                "Print Preview: a text in the project's fonts is shown in the bundled default font"
            ),
            "the en-US wording: {one}"
        );
        // The pages are applied on this thread.
        let caught = OwnLines::begin();
        let quiet = lines_said_by_two_pages_past_budget(&mut app, 1, 0, 0);
        assert_eq!(
            lines_said_by_two_pages_past_budget(&mut app, 2, 4, 2),
            quiet + 1,
            "one line for both pages"
        );
        assert_eq!(
            lines_saying(&caught, &four),
            1,
            "the count of the first page"
        );
        assert_eq!(
            lines_said_by_two_pages_past_budget(&mut app, 3, 0, 1),
            quiet + 1,
            "the page drawn later says it in a new layout"
        );
        assert_eq!(lines_saying(&caught, &one), 1, "in its own words");
    }

    /// #4480: a page with both notes says each once; neither keeps the
    /// other from being said.
    #[test]
    fn a_page_with_both_notes_says_each() {
        let both = signex_output::PreviewPage {
            texts_past_budget: 1,
            ..drawn_page(1)
        };
        let mut app = app_with_preview_at(1);
        let notes = preview_line(&app, 1);
        let fonts = app.ui_state.i18n.message_plain(
            signex_i18n::ids::PROJECT_FONTS_PREVIEW_PAST_BUDGET,
            &[("count", signex_i18n::Arg::from(1_usize))],
        );
        // The page is applied on this thread.
        let caught = OwnLines::begin();
        begin_layout(&mut app, 2);
        let outline = [one_page_info()];
        let _task =
            app.handle_print_preview_rasterized(2, &outline, Arc::new(vec![(0, both)]), None, &[]);
        assert_eq!(lines_saying(&caught, &notes), 1, "the rich note line");
        assert_eq!(lines_saying(&caught, &fonts), 1, "the project font line");
    }
}
