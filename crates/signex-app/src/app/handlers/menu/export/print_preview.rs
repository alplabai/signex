//! Print-preview modal handlers. Split from `menu/export.rs`.

use iced::Task;
use signex_output::{PageRange, PdfOptions, PreviewOptions};

use super::page_list::parse_page_list;
use super::raster_job::PreviewRasterJob;
use crate::app::state::RasterSource;
use crate::app::state::reads::ProjectReads;

use super::super::super::super::*;

impl Signex {
    pub(crate) fn handle_print_preview_requested(&mut self) -> iced::Task<Message> {
        handle_print_preview_requested(self)
    }

    /// Show page `idx`, rasterising it first if it has not been drawn yet.
    pub(crate) fn handle_print_preview_select_page(&mut self, idx: usize) -> Task<Message> {
        handle_print_preview_select_page(self, idx)
    }

    pub(crate) fn handle_print_preview_set_colour_mode(
        &mut self,
        mode: signex_output::ColourMode,
    ) -> Task<Message> {
        handle_print_preview_set_colour_mode(self, mode)
    }

    pub(crate) fn handle_print_preview_set_page_range_all(&mut self) -> Task<Message> {
        handle_print_preview_set_page_range_all(self)
    }

    pub(crate) fn handle_print_preview_set_page_range_current(&mut self) -> Task<Message> {
        handle_print_preview_set_page_range_current(self)
    }

    pub(crate) fn handle_print_preview_set_page_range_specific(&mut self) -> Task<Message> {
        handle_print_preview_set_page_range_specific(self)
    }

    pub(crate) fn handle_print_preview_set_specific_page_input(
        &mut self,
        value: String,
    ) -> Task<Message> {
        handle_print_preview_set_specific_page_input(self, value)
    }

    pub(crate) fn handle_print_preview_set_include_title_block(
        &mut self,
        include: bool,
    ) -> Task<Message> {
        handle_print_preview_set_include_title_block(self, include)
    }

    pub(crate) fn handle_print_preview_export(&mut self) -> Option<Task<Message>> {
        handle_print_preview_export(self)
    }

    pub(crate) fn handle_print_preview_close(&mut self) -> iced::Task<Message> {
        handle_print_preview_close(self)
    }

    /// The one place the preview ends, whether through the modal's own close
    /// or the OS window's X (`SecondaryWindowClosed`): remember the page setup
    /// under the document the preview was opened for, cancel any render still
    /// running, and drop the state.
    pub(crate) fn dismiss_print_preview(&mut self) {
        dismiss_print_preview(self)
    }

    /// Public alias so the dispatcher can poke a re-rasterise after
    /// mutating `pdf_options` directly. The private function below
    /// was the original entry point; this just lifts visibility.
    pub(crate) fn handle_print_preview_rerender(&mut self) -> Task<Message> {
        handle_print_preview_rerender(self)
    }

    /// Start a background re-render of the preview for the current options.
    /// The returned `Task` delivers `PrintPreviewMsg::Rasterized`.
    pub(super) fn rerasterize_print_preview(&mut self) -> Task<Message> {
        rerasterize_print_preview(self)
    }

    /// Snapshot the current options and sheet set into a render job, and
    /// invalidate every earlier one. `None` when no preview is open or the
    /// file picker leaves nothing to render.
    pub(super) fn preview_raster_job(&mut self) -> Option<PreviewRasterJob> {
        preview_raster_job(self)
    }

    /// Scroll-wheel zoom on the preview image. `delta_y` follows the
    /// usual sign convention (positive = scroll up = zoom in). The
    /// step is `ZOOM_STEP` per wheel notch, clamped to
    /// `[ZOOM_MIN, ZOOM_MAX]`. Snapping back below 1× resets the pan
    /// since there's nothing to pan over once the image fits the
    /// viewport.
    pub(crate) fn handle_print_preview_zoom(&mut self, delta_y: f32) {
        handle_print_preview_zoom(self, delta_y)
    }

    /// The page toolbar's Fit button: back to the whole page, no pan.
    pub(crate) fn handle_print_preview_zoom_fit(&mut self) {
        handle_print_preview_zoom_fit(self)
    }

    pub(crate) fn handle_print_preview_section_toggled(
        &mut self,
        section: crate::app::state::PdfSection,
    ) {
        handle_print_preview_section_toggled(self, section)
    }

    /// The Watermark, PDF Layers and Bookmarks controls (#1298), and the
    /// Timing diagrams switch (#3522). Only the switch changes the
    /// rasterised page (`PdfOptionMsg::redraws_pages`): the preview draws
    /// the watermark over it. The dispatcher routes every
    /// `PrintPreviewMsg::PdfOption` here.
    pub(crate) fn handle_print_preview_pdf_option(&mut self, msg: PdfOptionMsg) {
        handle_print_preview_pdf_option(self, msg)
    }

    /// Press on the preview viewport — arms pan-drag. Subsequent
    /// `last_mouse_pos` updates are converted into pan offsets in
    /// `handle_layout_drag_moved`. Snaps to the current pan as the
    /// origin so the page doesn't jump on press. Reads the cursor
    /// from `interaction_state` rather than from the message so the
    /// press location matches what `last_mouse_pos` says now (iced
    /// builds messages eagerly at view-render time, so coords on
    /// the message would be up to one frame stale).
    pub(crate) fn handle_print_preview_pan_start(&mut self) {
        handle_print_preview_pan_start(self)
    }

    pub(crate) fn handle_print_preview_pan_finished(&mut self) {
        handle_print_preview_pan_finished(self)
    }

    pub(crate) fn handle_print_preview_toggle_file(
        &mut self,
        page: crate::app::state::PageKey,
    ) -> Task<Message> {
        handle_print_preview_toggle_file(self, page)
    }

    pub(crate) fn handle_print_preview_select_all_files(&mut self) -> Task<Message> {
        handle_print_preview_select_all_files(self)
    }

    pub(crate) fn handle_print_preview_clear_all_files(&mut self) -> Task<Message> {
        handle_print_preview_clear_all_files(self)
    }

    /// `None` is the picker's Base row, stored as Base by name so the export
    /// never falls back to the project's active variant (#2430). Re-renders:
    /// the title block prints the variant.
    pub(crate) fn handle_print_preview_set_variant(
        &mut self,
        variant: Option<String>,
    ) -> Task<Message> {
        handle_print_preview_set_variant(self, variant)
    }
}

fn handle_print_preview_requested(app: &mut Signex) -> iced::Task<Message> {
    // A board prints through Board Print / PDF (#2402).
    if app.has_active_pcb() {
        return app.dispatch_board_output_message(crate::app::BoardOutputMsg::PrintRequested);
    }
    // The date the pages print is the time of this action (`read_clock`).
    app.read_clock();
    let anchor = app.document_state.active_path.clone();
    app.commit_drafts_in_scope_of(anchor.as_deref());
    if !app.document_state.has_active_engine() {
        log::warn!("Print preview: no active schematic");
        return iced::Task::none();
    }

    let (ctx, issues) = match super::build_export_scope(&app.document_state) {
        Some(c) => c,
        None => {
            log::warn!("Print preview: no active schematic");
            return iced::Task::none();
        }
    };
    if app.refused_for_channel_naming(&issues) {
        return iced::Task::none();
    }
    // Opening the modal is a user action, so the stitch issues surface
    // here — once. `rerasterize_print_preview` below must stay silent: it
    // fires on every settings toggle and on every keystroke in the
    // specific-page input.
    // The preview is pinned to the document it is built for; Export
    // writes this one even after a tab switch (#852).
    let Some(source) = app.document_state.active_path.clone() else {
        crate::diagnostics::log_warning("Print preview: no active document");
        return iced::Task::none();
    };
    app.report_stitch_issues(&source, &ctx, &issues);
    super::sheet_numbers::log_numbering_issues(issues.sheet_numbering.as_ref());

    // The sheet's own paper, the theme's palette and the project's
    // active variant, as the headless export starts from too.
    let mut pdf_opts = app.sheet_pdf_options(&ctx, &source);
    // Reopening for the same document restores what the user set up
    // last time (this session only), the watermark colour included.
    let remembered = app.document_view.page_setup_memory.get(&source);
    if let Some(remembered) = remembered {
        remembered.restore_into(&mut pdf_opts);
    }
    let remembered_colour = remembered.and_then(|r| r.watermark_colour());

    // Open-modal default quality is Medium — same value seeded
    // into `PreviewState.quality` below, so the very first
    // rasterisation matches what the picker shows.
    let initial_quality = crate::app::state::PdfQuality::Medium300;
    log_if_preview_downscaled(&pdf_opts, initial_quality.preview_dpi());
    let variants = app
        .document_state
        .active_document_project()
        .map(|p| p.data.variant_definitions.clone())
        .unwrap_or_default();
    // Seed the file picker off the export context's own sheet set —
    // open-modal default is "export everything", and user toggles
    // take the box from checked to unchecked. Reading `ctx` rather
    // than re-deriving from the project keeps the picker and the
    // exported pages in lockstep for loose documents too.
    let sheet_files: Vec<(crate::app::state::PageKey, String)> = ctx
        .sheets
        .iter()
        .map(|s| ((s.path.clone(), s.placement.clone()), s.sheet_name.clone()))
        .collect();
    let selected_files: std::collections::HashSet<crate::app::state::PageKey> =
        sheet_files.iter().map(|(p, _)| p.clone()).collect();
    let page_setup = crate::app::state::PageSetupInputs::from_options(&pdf_opts);
    let mut dialog = crate::app::state::PdfDialogState::default();
    dialog.watermark.revision = ctx.metadata.revision.clone();
    dialog.watermark.date = export_date(&app.ui_state.io.clock);
    if let Some(rgb) = remembered_colour {
        dialog.watermark.pick_colour(rgb);
    }
    let preview = crate::app::state::PreviewState {
        source,
        pages: Vec::new(),
        raster_source: None,
        selected: 0,
        pdf_options: pdf_opts,
        page_setup,
        specific_page_input: "1".to_string(),
        range_note: None,
        zoom: 1.0,
        dialog,
        pan: (0.0, 0.0),
        panning: None,
        sheet_files,
        selected_files,
        variants,
        quality: initial_quality,
        raster_generation: 0,
        listed_from: None,
        // Filed under this document on close, wherever the active tab
        // has moved to by then.
        source_path: app.document_state.active_path.clone(),
        export_status: None,
        unfinished_notes_said: None,
        fonts_past_budget_said: None,
    };
    // The first render runs in the background like every later one; the
    // modal opens at once with an empty page area.
    // The job comes from the same builder as every later render, so the
    // first page carries the options the export does (#3735).
    app.document_view.preview = Some(preview);
    let raster = app.rerasterize_print_preview();
    // Open Export PDF as its own OS window so the user can drag it off
    // the app's client area — matches the Annotate / ERC modals.
    Task::batch([
        raster,
        app.handle_detach_modal(crate::app::state::ModalId::PrintPreview),
    ])
}

fn handle_print_preview_select_page(app: &mut Signex, idx: usize) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut()
        && idx < preview.pages.len()
    {
        preview.selected = idx;
    }
    app.rasterize_selected_preview_page()
}

fn handle_print_preview_set_colour_mode(
    app: &mut Signex,
    mode: signex_output::ColourMode,
) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.pdf_options.colour_mode = mode;
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_set_page_range_all(app: &mut Signex) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.pdf_options.page_range = PageRange::All;
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_set_page_range_current(app: &mut Signex) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.pdf_options.page_range = PageRange::Current;
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_set_page_range_specific(app: &mut Signex) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        if preview.specific_page_input.trim().is_empty() {
            preview.specific_page_input = "1".to_string();
        }
        // The preview shows what the box names, as Export prints it. Text
        // the box refuses stays there, marked; Export refuses it.
        let pages = parse_page_list(&preview.specific_page_input).unwrap_or_else(|| match &preview
            .pdf_options
            .page_range
        {
            PageRange::Specific(kept) => kept.clone(),
            _ => vec![1],
        });
        preview.pdf_options.page_range = PageRange::Specific(pages);
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_set_specific_page_input(app: &mut Signex, value: String) -> Task<Message> {
    let pages = parse_page_list(&value);
    let reads = pages.is_some();
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.specific_page_input = value;
        if let Some(pages) = pages {
            preview.pdf_options.page_range = PageRange::Specific(pages);
        }
    }
    if reads {
        app.rerasterize_print_preview()
    } else {
        Task::none()
    }
}

fn handle_print_preview_set_include_title_block(app: &mut Signex, include: bool) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.pdf_options.include_title_block = include;
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_export(app: &mut Signex) -> Option<Task<Message>> {
    // No commit here: the preview was built from a snapshot taken when it
    // opened (after its own commit), so a later one could not reach what
    // this export writes, and the document on screen may not be its own.
    // The last outcome is stale the moment Export is clicked again, also
    // when validation refuses below.
    // The watermark's date line carries the day of the export.
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.export_status = None;
        preview.dialog.watermark.date = export_date(&app.ui_state.io.clock);
    }
    // Pull the (possibly edited) options out of the live preview
    // and drive the OS save-file dialog directly. The intermediate
    // settings-only dialog was removed when PDF Export started
    // opening Print Preview as the unified modal.
    let (source, pdf_options, files, listed) = match app.document_view.preview.as_ref() {
        Some(preview) => {
            // The watermark and the PDF layers only while switched on.
            let mut options = preview.output_options();
            if matches!(options.page_range, PageRange::Specific(_)) {
                let Some(pages) = parse_page_list(&preview.specific_page_input) else {
                    app.refuse_export(signex_i18n::ids::NOTICE_EXPORT_PAGE_INVALID);
                    return Some(Task::none());
                };
                options.page_range = PageRange::Specific(pages);
            }
            if preview.selected_files.is_empty() {
                app.refuse_export(signex_i18n::ids::NOTICE_EXPORT_NO_FILES);
                return Some(Task::none());
            }
            // Quality is the only Settings field not stored
            // directly on `pdf_options` — the picker shows a
            // PdfQuality enum, the exporter wants a DPI float.
            // Mapping happens here so the rest of the options
            // struct can stay authoritative.
            options.dpi = preview.quality.export_dpi();
            (
                preview.source.clone(),
                options,
                preview.selected_files.clone(),
                preview.listed_pages(),
            )
        }
        None => return Some(Task::none()),
    };

    // Modal stays open across Export — the user might want to tweak
    // settings + re-export to a different filename without re-opening
    // Print Preview. The options, sheet picks and source are captured
    // here and ride inside `PdfFinished`, so a second Export click while
    // this save dialog is open gets its own copy (#852).
    let descended_placement = app.document_view.tab_placements.get(&source).cloned();
    let request = Box::new(crate::app::state::PdfExportRequest {
        source,
        descended_placement,
        options: pdf_options,
        files,
        listed,
    });

    let target = app.save_target(Some(&request.source));
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    let file_name = target.file_name("schematic", "", "pdf");
    Some(Task::perform(
        async move {
            use signex_i18n::ids;
            target
                .dialog(picker.dialog().title_in(&i18n, ids::FILE_DIALOG_EXPORT_PDF))
                .await
                .filter_in(&i18n, ids::FILE_FILTER_PDF, &["pdf"])
                .set_file_name(file_name)
                .save_file()
                .await
        },
        move |path| {
            Message::Export(ExportMsg::PdfFinished {
                request,
                result: path.ok_or_else(|| "cancelled".to_string()),
            })
        },
    ))
}

fn handle_print_preview_close(app: &mut Signex) -> iced::Task<Message> {
    app.dismiss_print_preview();
    // Close the detached OS window if the modal was popped out.
    app.close_detached_modal(crate::app::state::ModalId::PrintPreview)
}

fn dismiss_print_preview(app: &mut Signex) {
    if let Some(preview) = app.document_view.preview.take()
        && let Some(path) = preview.source_path.clone()
    {
        let remembered = crate::app::state::RememberedPageSetup::capture(&preview.pdf_options)
            .with_watermark_colour(preview.dialog.watermark.settings.colour_rgb);
        app.document_view.page_setup_memory.insert(path, remembered);
    }
    app.document_view.raster_queue.supersede_all();
    // Reset the modal's drag offset so the next open re-centres
    // — matches Annotate / ERC close behaviour.
    app.ui_state
        .modal_offsets
        .remove(&crate::app::state::ModalId::PrintPreview);
    app.ui_state.modal_dragging = None;
}

fn handle_print_preview_rerender(app: &mut Signex) -> Task<Message> {
    app.rerasterize_print_preview()
}

fn rerasterize_print_preview(app: &mut Signex) -> Task<Message> {
    match app.preview_raster_job() {
        Some(job) => app.launch_raster(job),
        None => Task::none(),
    }
}

fn preview_raster_job(app: &mut Signex) -> Option<PreviewRasterJob> {
    app.read_clock();
    let (pdf_opts, preview_dpi, source) = {
        let preview = app.document_view.preview.as_ref()?;
        (
            preview.pdf_options.clone(),
            preview.quality.preview_dpi(),
            preview.source.clone(),
        )
    };

    // Rasterise the document the preview was opened for, not whichever tab
    // is active now: Export prints `preview.source`, so the two must agree.
    let templates = app.ui_state.sheet_templates.set().clone();
    let (mut ctx, issues) =
        match super::build_export_scope_for_source(&app.document_state, &source, &templates) {
            Some(scope) => scope,
            None => {
                crate::diagnostics::log_warning(format!(
                    "Print preview: the source document {} is no longer open",
                    source.display()
                ));
                return None;
            }
        };
    if issues.channel_naming_unreadable {
        return None;
    }
    // Class styles follow the context's own netlist, so sheets that are
    // not open in a tab are styled in the preview as in the export.
    let mut pdf_opts = pdf_opts;
    super::apply_printed_variant(&mut ctx.metadata, &mut pdf_opts.variant);
    app.finish_pdf_options(&mut pdf_opts, &source, &ctx, &issues);
    // Re-seed the picker from the freshly built context. `sheet_files` was
    // captured once at modal open; if the active document changed while the
    // preview was up, the stale list names paths no longer in `ctx` and the
    // filter below empties it — a blank preview with no explanation. Keep
    // each surviving path's checked state and default genuinely-new sheets
    // to checked, matching the open-modal "export everything" default.
    let docs = &app.document_state;
    let listed_from = docs.project_taken(docs.whole_read_of(&source, ProjectReads::Sheets));
    let file_filter = {
        let preview = app.document_view.preview.as_mut()?;
        preview.listed_from = Some(listed_from);
        let known: std::collections::HashSet<crate::app::state::PageKey> =
            preview.sheet_files.iter().map(|(p, _)| p.clone()).collect();
        let current: std::collections::HashSet<crate::app::state::PageKey> = ctx
            .sheets
            .iter()
            .map(|s| (s.path.clone(), s.placement.clone()))
            .collect();
        // The watermark's revision line follows the title block.
        preview.dialog.watermark.revision = ctx.metadata.revision.clone();
        preview.selected_files.retain(|p| current.contains(p));
        for path in &current {
            if !known.contains(path) {
                preview.selected_files.insert(path.clone());
            }
        }
        preview.sheet_files = ctx
            .sheets
            .iter()
            .map(|s| ((s.path.clone(), s.placement.clone()), s.sheet_name.clone()))
            .collect();
        preview.selected_files.clone()
    };
    // Drop sheets the user unticked under Sheets. An empty filter set
    // means "no sheet ticked": the preview shows a still-valid empty
    // page area so the dialog stays usable.
    app.retire_dead_placement(&issues, &source, &pdf_opts.page_range);
    let descended = app.document_view.tab_placements.get(&source);
    if !super::isolate_undeclared_current(
        &mut ctx,
        &issues,
        &app.document_state,
        &source,
        descended,
        &pdf_opts.page_range,
    ) {
        ctx.sheets
            .retain(|sheet| file_filter.contains(&(sheet.path.clone(), sheet.placement.clone())));
    }
    // Taken even when nothing is rendered below: a render still in flight
    // for the superseded sheet set must not land on the placeholder.
    let (generation, latest) = app.document_view.raster_queue.begin();
    // A sheet number no printed page carries selects nothing (#1081): the
    // placeholder names it rather than blaming the file picker.
    let range_note = if ctx.sheets.is_empty() {
        None
    } else {
        signex_output::check_page_range(&pdf_opts.page_range, &ctx.sheets)
            .err()
            .map(|error| unprinted_range_note(&error))
    };
    // The placed images are read on the job's thread, as the PDF does (#3249).
    let images = app.export_image_reads(&ctx, &pdf_opts);
    let preview = app.document_view.preview.as_mut()?;
    preview.begin_raster(generation);
    let nothing_to_render = ctx.sheets.is_empty() || range_note.is_some();
    preview.range_note = range_note;
    if nothing_to_render {
        // Don't blow up with a "no pages" error in the empty-set
        // case — the user is mid-toggle. Drop the preview pages
        // so the modal shows a placeholder instead.
        preview.pages.clear();
        preview.raster_source = None;
        preview.selected = 0;
        preview.pan = (0.0, 0.0);
        preview.panning = None;
        return None;
    }

    log_if_preview_downscaled(&pdf_opts, preview_dpi);
    let options = PreviewOptions {
        pdf: pdf_opts,
        dpi: preview_dpi,
    };
    let ctx = std::sync::Arc::new(ctx);
    preview.raster_source = Some(RasterSource::new(
        generation,
        std::sync::Arc::clone(&ctx),
        options.clone(),
    ));
    Some(
        PreviewRasterJob::layout(generation, latest, ctx, options, preview.selected)
            .reading_images(images),
    )
}

fn handle_print_preview_zoom(app: &mut Signex, delta_y: f32) {
    if let Some(preview) = app.document_view.preview.as_mut() {
        let factor = if delta_y > 0.0 {
            crate::app::state::PreviewState::ZOOM_STEP
        } else if delta_y < 0.0 {
            1.0 / crate::app::state::PreviewState::ZOOM_STEP
        } else {
            return;
        };
        preview.zoom = (preview.zoom * factor).clamp(
            crate::app::state::PreviewState::ZOOM_MIN,
            crate::app::state::PreviewState::ZOOM_MAX,
        );
        if preview.zoom <= 1.0 {
            preview.pan = (0.0, 0.0);
        }
    }
}

fn handle_print_preview_zoom_fit(app: &mut Signex) {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.zoom = 1.0;
        preview.pan = (0.0, 0.0);
        preview.panning = None;
    }
}

fn handle_print_preview_section_toggled(app: &mut Signex, section: crate::app::state::PdfSection) {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.dialog.sections.toggle(section);
    }
}

fn handle_print_preview_pdf_option(app: &mut Signex, msg: PdfOptionMsg) {
    let Some(preview) = app.document_view.preview.as_mut() else {
        return;
    };
    let dialog = &mut preview.dialog;
    let options = &mut preview.pdf_options;
    match msg {
        PdfOptionMsg::WatermarkToggled(on) => dialog.watermark.is_on = on,
        PdfOptionMsg::WatermarkPresetPicked(preset) => dialog.watermark.pick_preset(preset),
        PdfOptionMsg::WatermarkTextChanged(text) => dialog.watermark.set_text(text),
        PdfOptionMsg::WatermarkOpacityChanged(text) => dialog.watermark.set_opacity(text),
        PdfOptionMsg::WatermarkAngleChanged(text) => dialog.watermark.set_angle(text),
        PdfOptionMsg::WatermarkColourChanged(text) => dialog.watermark.set_colour(text),
        PdfOptionMsg::WatermarkColourPicked(rgb) => dialog.watermark.pick_colour(rgb),
        PdfOptionMsg::WatermarkPagesPicked(pages) => dialog.watermark.settings.pages = pages,
        PdfOptionMsg::WatermarkRevisionToggled(on) => dialog.watermark.with_revision = on,
        PdfOptionMsg::PdfLayersToggled(on) => dialog.layers.is_on = on,
        PdfOptionMsg::PdfLayerVisibilityToggled(layer, visible) => {
            dialog.layers.set_visible(layer, visible);
        }
        PdfOptionMsg::BookmarkSheetsToggled(on) => options.bookmark_sheets = on,
        PdfOptionMsg::BookmarkPartsToggled(on) => options.bookmark_parts = on,
        PdfOptionMsg::PartBookmarkOrderPicked(order) => options.part_bookmark_order = order,
        PdfOptionMsg::TimingDiagramsToggled(on) => options.include_timing_diagrams = on,
    }
}

fn handle_print_preview_pan_start(app: &mut Signex) {
    let (x, y) = app.interaction_state.last_mouse_pos;
    if let Some(preview) = app.document_view.preview.as_mut() {
        // Pan is meaningless at zoom ≤ 1 — the image fits the
        // viewport. Skip arming so the press still falls through
        // as a no-op (the user can still scroll-wheel to zoom).
        if preview.zoom > 1.0 {
            preview.panning = Some((preview.pan, x, y));
        }
    }
}

fn handle_print_preview_pan_finished(app: &mut Signex) {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.panning = None;
    }
}

fn handle_print_preview_toggle_file(
    app: &mut Signex,
    page: crate::app::state::PageKey,
) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut()
        && !preview.selected_files.remove(&page)
    {
        preview.selected_files.insert(page);
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_select_all_files(app: &mut Signex) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.selected_files = preview.sheet_files.iter().map(|(p, _)| p.clone()).collect();
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_clear_all_files(app: &mut Signex) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.selected_files.clear();
    }
    app.rerasterize_print_preview()
}

fn handle_print_preview_set_variant(app: &mut Signex, variant: Option<String>) -> Task<Message> {
    if let Some(preview) = app.document_view.preview.as_mut() {
        preview.pdf_options.variant =
            Some(variant.unwrap_or_else(|| signex_types::project::BASE_VARIANT.to_string()));
    }
    app.rerasterize_print_preview()
}

/// Today by `clock` as `YYYY-MM-DD`, the date the watermark's revision line
/// prints.
pub(super) fn export_date(clock: &crate::io_ports::Clock) -> String {
    clock.now().format("%Y-%m-%d").to_string()
}

/// The preview placeholder for a page range that selects no printed page.
fn unprinted_range_note(error: &signex_output::pdf::PdfError) -> String {
    use signex_output::pdf::PdfError;
    match error {
        PdfError::NotPrinted(number) => format!("No printed page is Sheet {number}."),
        PdfError::OutOfRange(number, count) => {
            format!("There is no Sheet {number}: the sheet count is {count}.")
        }
        other => other.to_string(),
    }
}

/// A huge Custom page is previewed at a lower resolution than the quality
/// picker says; tell the Messages panel so the softer preview is explained.
pub(crate) fn log_if_preview_downscaled(pdf_opts: &PdfOptions, dpi: f64) {
    let (w_mm, h_mm) = pdf_opts.page_size.dimensions_mm(pdf_opts.orientation);
    if signex_output::preview_raster_size(w_mm, h_mm, dpi).3 {
        crate::diagnostics::log_warning(format!(
            "Print preview: {w_mm} x {h_mm} mm page drawn at reduced resolution (longest side capped at {} px); the export is unaffected.",
            signex_output::MAX_PREVIEW_EDGE_PX
        ));
    }
}
