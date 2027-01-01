//! The files of an Export Job run and of `export_sheet_png` (#1299), from
//! the same scope as the PDF, BOM and netlist dialogs. The BOM and the
//! netlist are built in `update`, as their dialogs build them; the PDF and
//! the PNG pages are drawn off the UI thread by [`JobWork::render`].
//!
//! The pages print in the default print palette, not the window's theme,
//! so a job writes the same files on every machine (docs/OUTPUT_JOBS.md).

use std::path::Path;

use signex_output::job::{JobPageInputs, NetlistGaps, job_pdf_options};
use signex_output::{BomOptions, ExportContext, NetlistFormat, PdfOptions, PreviewOptions};
use signex_types::output_job::{OutputKind, PlannedOutput};
use signex_types::project::is_base_variant;

use super::{ExportFontNotes, ExportIssues};
use crate::app::Signex;
use crate::app::images::export::ExportImageReads;

/// One output of a run, ready to be written.
pub(crate) enum JobWork {
    /// Bytes built in `update`: a BOM or a netlist.
    File {
        output: String,
        file: String,
        bytes: Vec<u8>,
    },
    /// The pages as one PDF, drawn off the UI thread.
    Pdf {
        output: String,
        file: String,
        ctx: Box<ExportContext>,
        options: Box<PdfOptions>,
        /// The placed images' files, read with the pages (#3650).
        images: ExportImageReads,
        /// What the output says of the project's fonts (#4410).
        fonts: ExportFontNotes,
    },
    /// The pages as PNG files, one a page, drawn off the UI thread.
    Png {
        output: String,
        file: String,
        ctx: Box<ExportContext>,
        options: Box<PreviewOptions>,
        images: ExportImageReads,
        fonts: ExportFontNotes,
    },
    /// A board output's files, made off the UI thread from a copy of the
    /// board (`app::output_job::board_work`).
    Board {
        output: String,
        i18n: std::sync::Arc<signex_i18n::I18n>,
        job: Box<crate::app::fab_outputs::GenerateJob>,
    },
}

/// One file of a run: the output it belongs to and its name in the folder,
/// `/`-separated when an ODB++ folder tree puts it in a subfolder.
#[derive(Clone)]
pub(crate) struct JobFile {
    pub(crate) output: String,
    pub(crate) file: String,
    pub(crate) bytes: Vec<u8>,
}

/// The work of a run and what its scope warned about.
pub(crate) struct JobBuild {
    pub(crate) work: Vec<JobWork>,
    pub(crate) warnings: Vec<String>,
    /// What the BOM checks found, for a run's Validate (mockup row 114).
    pub(crate) bom_errors: usize,
    pub(crate) bom_warnings: usize,
}

impl JobWork {
    /// The files of this output and its warnings. Blocking: run it off the
    /// UI thread. `Err` says why the output could not be built.
    pub(crate) fn render(self) -> Result<(Vec<JobFile>, Vec<String>), String> {
        match self {
            Self::File {
                output,
                file,
                bytes,
            } => Ok((
                vec![JobFile {
                    output,
                    file,
                    bytes,
                }],
                Vec::new(),
            )),
            Self::Pdf {
                output,
                file,
                ctx,
                options,
                images,
                fonts,
            } => {
                // A file that cannot be read is left out and said, as the
                // Export dialog says it.
                let (options, left_out) = images.into_options(*options);
                let pdf = signex_output::job::pdf_file(&output, &file, &ctx, &options)?;
                let warnings = left_out
                    .into_iter()
                    .chain(super::uncovered_chars_warning(&pdf.uncovered_chars))
                    .chain(super::unfinished_notes_warning(pdf.unfinished_notes))
                    .chain(crate::app::images::export::blank_images_warning(
                        &pdf.blank_images,
                    ))
                    .chain(crate::app::timing::export::broken_timing_warning(
                        &pdf.broken_timing_diagrams,
                    ))
                    .chain(fonts.warnings(&pdf.undrawn_fonts))
                    .map(|warning| format!("{output}: {warning}"))
                    .collect();
                Ok((
                    vec![JobFile {
                        output,
                        file: pdf.file.file,
                        bytes: pdf.file.bytes,
                    }],
                    warnings,
                ))
            }
            Self::Png {
                output,
                file,
                ctx,
                options,
                images,
                fonts,
            } => {
                let PreviewOptions { pdf, dpi } = *options;
                let (pdf, left_out) = images.into_options(pdf);
                let options = PreviewOptions { pdf, dpi };
                let png = signex_output::job::png_files(&output, &file, &ctx, &options)?;
                let left_out: Vec<String> = left_out
                    .into_iter()
                    .chain(fonts.warnings(&png.undrawn_fonts))
                    .map(|warning| format!("{output}: {warning}"))
                    .collect();
                let files = png
                    .files
                    .into_iter()
                    .map(|page| JobFile {
                        output: output.clone(),
                        file: page.file,
                        bytes: page.bytes,
                    })
                    .collect();
                Ok((files, left_out.into_iter().chain(png.warnings).collect()))
            }
            Self::Board { output, i18n, job } => {
                crate::app::output_job::render_board(output, &i18n, *job)
            }
        }
    }
}

impl Signex {
    /// The work of `plan` for the project of the open sheet `source`, in
    /// `variant`. `Err` says why nothing can be written.
    pub(crate) fn output_job_work(
        &self,
        source: &Path,
        plan: &[PlannedOutput],
        variant: &str,
    ) -> Result<JobBuild, String> {
        output_job_work(self, source, plan, variant)
    }

    /// The pages of the open sheet `source`'s scope (its project, or the open
    /// loose sheets) as PNG files named from `file` at `dpi`, in the
    /// project's active variant, which comes back with the work.
    pub(crate) fn sheet_png_work(
        &self,
        source: &Path,
        file: &str,
        dpi: u32,
    ) -> Result<(JobWork, String), String> {
        sheet_png_work(self, source, file, dpi)
    }

    /// The scope and print options of every page in `variant`: the first
    /// page's paper, the default print palette, every page, the port cross
    /// references of the scope's sheet numbering, and the placed images'
    /// files still to be read off the UI thread (#3650).
    fn job_pages(
        &self,
        source: &Path,
        ctx: &ExportContext,
        issues: &ExportIssues,
        variant: &str,
    ) -> Result<JobPages, String> {
        job_pages(self, source, ctx, issues, variant)
    }

    /// The BOM of `ctx` in `variant`, as the BOM dialog writes it; its file's
    /// extension picks CSV, HTML or XLSX.
    fn job_bom(
        &self,
        source: &Path,
        ctx: &ExportContext,
        variant: &str,
        output: &PlannedOutput,
        build: &mut JobBuild,
    ) -> Result<JobWork, String> {
        job_bom(self, source, ctx, variant, output, build)
    }
}

fn output_job_work(
    app: &Signex,
    source: &Path,
    plan: &[PlannedOutput],
    variant: &str,
) -> Result<JobBuild, String> {
    let templates = app.ui_state.sheet_templates.set();
    let scope = super::build_export_scope_for_source(&app.document_state, source, templates);
    let (ctx, issues) = scope.ok_or_else(|| format!("{} is not open", source.display()))?;
    if issues.channel_naming_unreadable {
        return Err(channel_naming_refusal());
    }
    super::log_stitch_issues(source, &ctx, &issues);
    let mut build = JobBuild {
        work: Vec::new(),
        warnings: issues.messages(),
        bom_errors: 0,
        bom_warnings: 0,
    };
    for output in plan {
        let work = match output.kind {
            kind if kind.is_board() => app.board_job_work(source, output, variant)?,
            OutputKind::SchematicPdf => {
                let pages = app.job_pages(source, &ctx, &issues, variant)?;
                JobWork::Pdf {
                    output: output.name.clone(),
                    file: output.file.clone(),
                    ctx: Box::new(pages.ctx),
                    options: Box::new(pages.options),
                    images: pages.images,
                    fonts: pages.fonts,
                }
            }
            OutputKind::SchematicPng => {
                let pages = app.job_pages(source, &ctx, &issues, variant)?;
                png_work(output.name.clone(), output.file.clone(), pages, output.dpi)
            }
            OutputKind::Bom => app.job_bom(source, &ctx, variant, output, &mut build)?,
            OutputKind::Netlist => job_netlist(&ctx, &issues, output)?,
            // Board kinds are taken by the first arm.
            _ => return Err(format!("{}: not a schematic output", output.name)),
        };
        build.work.push(work);
    }
    Ok(build)
}

fn sheet_png_work(
    app: &Signex,
    source: &Path,
    file: &str,
    dpi: u32,
) -> Result<(JobWork, String), String> {
    let templates = app.ui_state.sheet_templates.set();
    let scope = super::build_export_scope_for_source(&app.document_state, source, templates);
    let (ctx, issues) = scope.ok_or_else(|| format!("{} is not open", source.display()))?;
    if issues.channel_naming_unreadable {
        return Err(channel_naming_refusal());
    }
    super::log_stitch_issues(source, &ctx, &issues);
    let variant = app
        .document_state
        .document_project(source)
        .map_or(signex_types::project::BASE_VARIANT, |project| {
            project.data.active_variant_name()
        })
        .to_string();
    let pages = app.job_pages(source, &ctx, &issues, &variant)?;
    let work = png_work("PNG".to_string(), file.to_string(), pages, dpi);
    Ok((work, variant))
}

/// The PNG output named `output` of `pages`, its files named from `file`.
fn png_work(output: String, file: String, pages: JobPages, dpi: u32) -> JobWork {
    JobWork::Png {
        output,
        file,
        ctx: Box::new(pages.ctx),
        options: Box::new(PreviewOptions {
            pdf: pages.options,
            dpi: f64::from(dpi),
        }),
        images: pages.images,
        fonts: pages.fonts,
    }
}

/// The pages of a run's PDF or PNG output, ready to be drawn off the UI
/// thread ([`Signex::job_pages`]).
struct JobPages {
    ctx: ExportContext,
    options: PdfOptions,
    images: ExportImageReads,
    /// What the output says of the project's fonts (#4410).
    fonts: ExportFontNotes,
}

fn job_pages(
    app: &Signex,
    source: &Path,
    ctx: &ExportContext,
    issues: &ExportIssues,
    variant: &str,
) -> Result<JobPages, String> {
    let inputs = JobPageInputs {
        port_cross_refs: issues
            .sheet_numbering
            .as_ref()
            .map(|numbering| numbering.cross_refs().clone())
            .unwrap_or_default(),
        images: Default::default(),
        net_class_styles: super::class_styles::export_class_styles(
            &app.document_state,
            source,
            ctx,
        ),
        schematic_defaults: app.document_state.schematic_defaults_for(source),
        sheet_templates: app.pdf_sheet_templates(ctx),
    };
    let (ctx, mut options) = job_pdf_options(ctx, inputs, variant)?;
    options.timing_last_good = app.ui_state.timing.renders.last_good();
    // The project's faces, from where File ▸ Export PDF takes them.
    let exported = || ctx.sheets.iter().map(|sheet| &sheet.schematic);
    options.project_faces = (app.document_state).export_project_faces(source, exported());
    let fonts = ExportFontNotes::of(&app.document_state, source, exported());
    let images = app.export_image_reads(&ctx, &options);
    Ok(JobPages {
        ctx,
        options,
        images,
        fonts,
    })
}

fn job_bom(
    app: &Signex,
    source: &Path,
    ctx: &ExportContext,
    variant: &str,
    output: &PlannedOutput,
    build: &mut JobBuild,
) -> Result<JobWork, String> {
    let options = BomOptions {
        active_variant: (!is_base_variant(variant)).then(|| variant.to_string()),
        price_book: crate::library::bom_prices::price_book(&app.library),
        lifecycle_book: crate::library::bom_prices::lifecycle_book_in(&app.library, None),
        board_left_out: app.board_left_out_of_bom(source),
        ..BomOptions::default()
    };
    let bom = signex_output::job::bom_file(
        &output.name,
        &output.file,
        ctx,
        &app.library.drift.names,
        options,
    )?;
    build.bom_errors += bom.check_errors;
    build.bom_warnings += bom.check_warnings;
    build.warnings.extend(bom.warnings);
    Ok(JobWork::File {
        output: output.name.clone(),
        file: bom.file.file,
        bytes: bom.file.bytes,
    })
}

/// The `.NET` netlist of `ctx`. A netlist is read by a board tool, so a
/// run refuses one with a hole in it, as the dialog does by default.
fn job_netlist(
    ctx: &ExportContext,
    issues: &ExportIssues,
    output: &PlannedOutput,
) -> Result<JobWork, String> {
    let gaps = NetlistGaps {
        stitch: &issues.stitch,
        missing_pages: &issues.missing_pages,
        unreadable: &issues.unreadable,
    };
    let netlist = signex_output::job::netlist_file(
        &output.name,
        &output.file,
        ctx,
        &gaps,
        NetlistFormat::default(),
    )?;
    Ok(JobWork::File {
        output: output.name.clone(),
        file: netlist.file,
        bytes: netlist.bytes,
    })
}

fn channel_naming_refusal() -> String {
    "the project's channel naming settings cannot be read, so its channel names would be wrong"
        .to_string()
}
