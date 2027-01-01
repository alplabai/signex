//! Export handlers — PDF export dialog + netlist export. Split from `menu/export.rs`.

use std::path::PathBuf;

use iced::Task;
use signex_output::{Exporter, NetlistExporter, NetlistOptions};

use super::super::super::super::*;
use crate::app::state::reads::ProjectReads;

impl Signex {
    /// The options the user did not pick in the dialog, taken from the scope
    /// just built, so the preview and the exported PDF print alike: class
    /// styles (a sheet not open in a tab is styled like one that is), the
    /// schematic defaults, the port cross references, the not-fitted
    /// preference and each page's template (#3510).
    pub(super) fn finish_pdf_options(
        &self,
        options: &mut signex_output::PdfOptions,
        source: &std::path::Path,
        ctx: &signex_output::ExportContext,
        issues: &super::ExportIssues,
    ) {
        finish_pdf_options(self, options, source, ctx, issues)
    }

    pub(crate) fn handle_export_pdf_open_dialog(&mut self) -> iced::Task<Message> {
        handle_export_pdf_open_dialog(self)
    }

    /// `request` carries the source document, options and sheet picks
    /// captured at the Export click; the scope is built from it, never from
    /// whichever tab is active now (#833). A source closed in the meantime is
    /// refused. A dismissed save dialog arrives as `Err("cancelled")`.
    pub(crate) fn handle_export_pdf_finished(
        &mut self,
        request: Box<crate::app::state::PdfExportRequest>,
        result: Result<crate::io_ports::SavePick, String>,
    ) -> Task<Message> {
        handle_export_pdf_finished(self, request, result)
    }

    pub(crate) fn handle_export_netlist_requested(&mut self) -> Option<Task<Message>> {
        handle_export_netlist_requested(self)
    }

    pub(crate) fn handle_export_netlist_finished(
        &mut self,
        source: PathBuf,
        result: Result<crate::io_ports::SavePick, String>,
    ) -> Task<Message> {
        handle_export_netlist_finished(self, source, result)
    }

    /// #431 — "Export anyway (incomplete)". The user explicitly chose to ship
    /// the partial netlist. Re-derives the export scope, writes the
    /// best-available (root-reachable) netlist to the pending path, then clears
    /// the prompt. `.NET` has no comment syntax, so the file is a clean,
    /// valid netlist; the omission is reported as a warning (the omitted pages,
    /// one per line) in the Messages panel and the log, so a partial `.net`
    /// never reaches disk without the user having been told.
    pub(crate) fn handle_netlist_export_anyway(&mut self) -> Task<Message> {
        handle_netlist_export_anyway(self)
    }

    /// #431 — "Cancel" on the netlist-incomplete prompt (or click-outside).
    /// Writes nothing; just clears the pending prompt.
    pub(crate) fn handle_netlist_cancel_incomplete(&mut self) {
        handle_netlist_cancel_incomplete(self)
    }
}

fn finish_pdf_options(
    app: &Signex,
    options: &mut signex_output::PdfOptions,
    source: &std::path::Path,
    ctx: &signex_output::ExportContext,
    issues: &super::ExportIssues,
) {
    options.net_class_styles =
        super::class_styles::export_class_styles(&app.document_state, source, ctx);
    options.schematic_defaults = app.document_state.schematic_defaults_for(source);
    options.port_cross_refs = issues
        .sheet_numbering
        .as_ref()
        .map(|numbering| numbering.cross_refs().clone())
        .unwrap_or_default();
    options.draw_not_fitted = app.document_state.settings.cross_out_not_fitted;
    options.sheet_templates = app.pdf_sheet_templates(ctx);
    let exported = ctx.sheets.iter().map(|sheet| &sheet.schematic);
    options.project_faces = app.document_state.export_project_faces(source, exported);
}

fn handle_export_pdf_open_dialog(app: &mut Signex) -> iced::Task<Message> {
    // A board exports through Board Print / PDF (#2402).
    if app.has_active_pcb() {
        return app.dispatch_board_output_message(crate::app::BoardOutputMsg::PrintRequested);
    }
    let anchor = app.document_state.active_path.clone();
    app.commit_drafts_in_scope_of(anchor.as_deref());
    if !app.document_state.has_active_engine() {
        log::warn!("PDF export: no active schematic");
        return iced::Task::none();
    }
    // PDF Export now opens the unified Print Preview modal — the
    // user gets the rasterized preview AND every PDF setting in a
    // single overlay instead of a settings-only dialog. The
    // Print-Preview "Export PDF" button drives the file picker
    // directly (see `handle_print_preview_export`).
    app.handle_print_preview_requested()
}

fn handle_export_pdf_finished(
    app: &mut Signex,
    request: Box<crate::app::state::PdfExportRequest>,
    result: Result<crate::io_ports::SavePick, String>,
) -> Task<Message> {
    match result {
        Ok(pick) => super::settled::PdfFile { request, pick }.start_settled(app),
        Err(e) => {
            log::info!("PDF export not written: {e}");
            Task::none()
        }
    }
}

/// Write the pages `request` prints to `save_path`. Their project is of one
/// state now (`settled::PdfFile`).
pub(super) fn write_pdf(
    app: &mut Signex,
    request: crate::app::state::PdfExportRequest,
    save_path: crate::io_ports::SavePick,
) -> Task<Message> {
    let docs = &app.document_state;
    let is_listed_before = (request.listed.as_ref()).is_some_and(|it| !it.taken.still_holds(docs));
    match pdf_job(app, request) {
        // Building the PDF and writing it both run off the UI thread.
        Ok(job) => app.export_pdf(job, save_path),
        Err(reason) => {
            app.refuse_export(reason);
            match is_listed_before {
                // The dialog lists the pages as they are now.
                true => app.rerasterize_print_preview(),
                false => Task::none(),
            }
        }
    }
}

/// Whether `ctx` has other pages than were `listed`, the project read again
/// since.
fn has_other_pages(
    app: &Signex,
    listed: &crate::app::state::ListedPages,
    ctx: &signex_output::ExportContext,
) -> bool {
    let pages = (ctx.sheets.iter())
        .map(|sheet| (sheet.path.clone(), sheet.placement.clone()))
        .collect();
    listed.is_replaced_by(&pages, &app.document_state)
}

/// The pages and options `request` prints, from its document as it is now,
/// or why there is nothing to print.
pub(super) fn pdf_job(
    app: &mut Signex,
    request: crate::app::state::PdfExportRequest,
) -> Result<super::write::PdfJob, signex_i18n::Translatable> {
    let crate::app::state::PdfExportRequest {
        source,
        mut options,
        files,
        descended_placement,
        listed,
    } = request;

    // The pages print the date of this export (`read_clock`).
    app.read_clock();
    let templates = app.ui_state.sheet_templates.set().clone();
    let (mut ctx, issues) =
        super::build_export_scope_for_source(&app.document_state, &source, &templates).ok_or_else(
            || {
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PDF_SOURCE_CLOSED)
                    .arg("path", source.display().to_string())
            },
        )?;
    if issues.channel_naming_unreadable {
        return Err(signex_i18n::ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE.into());
    }
    if listed.is_some_and(|listed| has_other_pages(app, &listed, &ctx)) {
        return Err(
            signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PDF_PAGES_CHANGED)
                .arg("path", source.display().to_string()),
        );
    }
    app.finish_pdf_options(&mut options, &source, &ctx, &issues);
    // Human-consumed deliverable: a partial PDF beats a refusal — the
    // user may well be printing or reviewing mid-refactor with a child
    // file genuinely absent from disk. So this degrades rather than
    // blocks, but it degrades *loudly*, once, from this user action.
    app.report_stitch_issues(&source, &ctx, &issues);
    super::sheet_numbers::log_numbering_issues(issues.sheet_numbering.as_ref());

    app.retire_dead_placement(&issues, &source, &options.page_range);
    // Filter sheets to the user's file picks from the Settings tab.
    if !super::isolate_undeclared_current(
        &mut ctx,
        &issues,
        &app.document_state,
        &source,
        descended_placement.as_ref(),
        &options.page_range,
    ) {
        ctx.sheets
            .retain(|s| files.contains(&(s.path.clone(), s.placement.clone())));
    }
    if ctx.sheets.is_empty() {
        return Err(signex_i18n::ids::NOTICE_PDF_NO_FILES.into());
    }
    super::apply_printed_variant(&mut ctx.metadata, &mut options.variant);
    let exported = ctx.sheets.iter().map(|sheet| &sheet.schematic);
    let fonts = super::ExportFontNotes::of(&app.document_state, &source, exported);
    Ok(super::write::PdfJob {
        ctx,
        options,
        source,
        fonts,
    })
}

fn handle_export_netlist_requested(app: &mut Signex) -> Option<Task<Message>> {
    let anchor = app.document_state.active_path.clone();
    app.commit_drafts_in_scope_of(anchor.as_deref());
    if let Some(anchor) = anchor.as_deref() {
        app.report_part_field_issues_in_scope_of(anchor);
    }
    if !app.document_state.has_active_engine() {
        log::warn!("Netlist export: no active schematic");
        return Some(Task::none());
    }

    // The save dialog outlives any tab switch; pin the export to the
    // document it was started from (#852).
    let source = app.document_state.active_path.clone()?;
    let format = NetlistOptions::default().format;
    let target = app.save_target(Some(&source));
    let picker = app.ui_state.io.picker.clone();
    let file_name = format.file_name(target.stem().unwrap_or("schematic"));
    let base = picker.dialog().title_in(
        &app.ui_state.i18n,
        signex_i18n::ids::FILE_DIALOG_EXPORT_NETLIST,
    );
    let i18n = app.ui_state.i18n.clone();
    Some(Task::perform(
        async move {
            target
                .dialog(base)
                .await
                .filter_in(&i18n, netlist_filter(format), &[format.extension()])
                .set_file_name(file_name)
                .save_file()
                .await
        },
        move |path| {
            if let Some(path) = path {
                Message::Export(ExportMsg::NetlistFinished {
                    source,
                    result: Ok(path),
                })
            } else {
                Message::noop()
            }
        },
    ))
}

fn handle_export_netlist_finished(
    app: &mut Signex,
    source: PathBuf,
    result: Result<crate::io_ports::SavePick, String>,
) -> Task<Message> {
    match result {
        Ok(pick) => super::settled::NetlistFile { source, pick }.start_settled(app),
        Err(e) => {
            log::info!("Netlist export cancelled: {e}");
            Task::none()
        }
    }
}

/// Write the netlist of the sheets `source` belongs to, to `save_path`, or
/// ask first when it is incomplete. Their project is of one state now
/// (`settled::NetlistFile`).
pub(super) fn write_netlist(
    app: &mut Signex,
    source: PathBuf,
    save_path: crate::io_ports::SavePick,
) -> Task<Message> {
    app.read_clock();
    let templates = app.ui_state.sheet_templates.set().clone();
    let (ctx, issues) =
        match super::build_export_scope_for_source(&app.document_state, &source, &templates) {
            Some(c) => c,
            None => {
                crate::diagnostics::log_warning(format!(
                    "Netlist export refused: the source document {} is no longer open.",
                    source.display()
                ));
                return Task::none();
            }
        };
    if app.refused_for_channel_naming(&issues) {
        return Task::none();
    }
    app.report_stitch_issues(&source, &ctx, &issues);

    // Not a hole the user can accept: the file would be wrong, not partial.
    if let Some(refusal) = issues.shared_reference_refusal(&ctx) {
        app.refuse_export(crate::app::state::untranslated(refusal));
        return Task::none();
    }

    // Machine-consumed deliverable: this file is imported into a PCB, and
    // a hole in it becomes missing components on the board plus nets that
    // stayed split where they should have merged through the missing
    // sheet's ports. There is no "read the warning and judge" step
    // downstream, so refuse-by-default and write nothing rather than hand
    // the layout tool a plausible-looking wrong netlist. (The PDF, which a
    // human reads, takes the opposite call.)
    //
    // #431: instead of a dead-end error, raise a two-choice prompt — the
    // refusal stays the default (nothing written until the user acts), but
    // "Export anyway (incomplete)" writes the partial `.net` and reports
    // the omission to the Messages panel (`.NET` has no comment syntax, so
    // the file itself stays clean). See
    // `handle_netlist_export_anyway`.
    if issues.netlist_is_incomplete() {
        let docs = &app.document_state;
        let taken = docs.project_taken(docs.whole_read_of(&source, ProjectReads::Sheets));
        // Snapshot the export scope alongside the omitted-page messages, so
        // "Export anyway" writes from exactly this derivation. The bytes and
        // the omitted-page warning then always describe the same project
        // state, even if the document changes while the prompt is up (#431
        // review).
        app.document_view.netlist_incomplete_prompt =
            Some(crate::app::state::NetlistIncompletePrompt {
                save_path,
                messages: issues.messages(),
                ctx,
                omitted: issues.omitted_pages(),
                taken: Some((source, taken)),
            });
        return Task::none();
    }

    match NetlistExporter.export(&ctx, &NetlistOptions::default()) {
        Ok(output) => {
            let success_log = format!(
                "Wrote {} ({} bytes)",
                save_path.display(),
                output.bytes.len(),
            );
            return app.write_export(
                save_path,
                output.bytes,
                "netlist",
                success_log,
                None,
                Vec::new(),
            );
        }
        Err(e) => {
            app.report_export_failure(
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_NETLIST_EXPORT_FAILED)
                    .arg("error", e.to_string()),
            );
        }
    }

    Task::none()
}

fn handle_netlist_export_anyway(app: &mut Signex) -> Task<Message> {
    let Some(prompt) = app.document_view.netlist_incomplete_prompt.take() else {
        return Task::none();
    };
    let save_path = prompt.save_path;
    // The branch the prompt was raised for is gone: the netlist is taken
    // again, and asked about again when it is still incomplete (#4445).
    if let Some((source, taken)) = prompt.taken
        && !taken.still_holds(&app.document_state)
    {
        let pick = save_path;
        return super::settled::NetlistFile { source, pick }.start_settled(app);
    }

    // Write from the scope SNAPSHOTTED when the prompt was raised, never a
    // fresh re-derivation (#431 review, CRITICAL): the warning names the
    // pages omitted at prompt time, so the bytes must come from that same
    // derivation. Re-deriving here would let a mid-modal document edit make
    // the warning describe a different project state than the file written.
    match NetlistExporter.export(&prompt.ctx, &NetlistOptions::default()) {
        Ok(output) => {
            let success_log = format!(
                "Wrote INCOMPLETE netlist {} ({} bytes) — user chose Export anyway",
                save_path.display(),
                output.bytes.len(),
            );
            // One short line each: the Messages panel truncates long
            // entries, which would cut the page name off.
            let mut warnings = vec![
                "Export: wrote an INCOMPLETE netlist (Export anyway) — not a wiring \
                     reference. Omitted:"
                    .to_owned(),
            ];
            warnings.extend(
                prompt
                    .messages
                    .iter()
                    .map(|message| format!("Export: INCOMPLETE — {message}")),
            );
            return app.write_export(
                save_path,
                output.bytes,
                "netlist",
                success_log,
                None,
                warnings,
            );
        }
        Err(e) => {
            app.report_export_failure(
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_NETLIST_EXPORT_FAILED)
                    .arg("error", e.to_string()),
            );
        }
    }

    Task::none()
}

fn handle_netlist_cancel_incomplete(app: &mut Signex) {
    app.document_view.netlist_incomplete_prompt = None;
}

/// The catalog name of a netlist format's save-dialog filter.
pub(super) fn netlist_filter(format: signex_output::NetlistFormat) -> signex_i18n::MessageId {
    use signex_output::NetlistFormat;
    match format {
        NetlistFormat::Listing => signex_i18n::ids::FILE_FILTER_NETLIST_LISTING,
        NetlistFormat::NetText => signex_i18n::ids::FILE_FILTER_NETLIST_NET_TEXT,
    }
}
