//! The files of the schematic kinds of an output job (#3636): the PDF, the
//! PNG pages, the BOM and the netlist, built from a scope the caller already
//! derived and the options it already resolved.
//!
//! The app's job run and `signex-batch` both build an output's bytes here, so
//! the file names, the paging, the BOM format picked by the file's extension
//! and the order a netlist is refused in are one code path. Everything here is
//! pure: no file is read or written, and no clock is read.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_net::StitchIssue;
use signex_types::output_job::png_page_file;

use crate::{
    BomExporter, BomFormat, BomOptions, ExportContext, Exporter, NetlistExporter, NetlistFormat,
    NetlistOptions, PdfExporter, PdfOptions, PreviewOptions, PreviewRasterizer,
    png_resolution_capped,
};

/// One file of an output: its name relative to the job's folder and its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobFile {
    pub file: String,
    pub bytes: Vec<u8>,
}

/// The files an output made and what it warned about. Each warning is already
/// prefixed with the output's name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JobFiles {
    pub files: Vec<JobFile>,
    pub warnings: Vec<String>,
    /// What the pages say of the project's fonts, as
    /// [`crate::PdfOutput::undrawn_fonts`]; the caller words it.
    pub undrawn_fonts: Vec<(String, crate::UndrawnFont)>,
}

/// A PDF output: its file and what the writer says it could not draw. The
/// caller words the warnings, as the PDF dialog does.
#[derive(Debug, Clone)]
pub struct PdfJob {
    pub file: JobFile,
    pub uncovered_chars: Vec<char>,
    pub unfinished_notes: usize,
    pub blank_images: Vec<String>,
    pub broken_timing_diagrams: Vec<crate::timing::BrokenTiming>,
    /// [`crate::PdfOutput::undrawn_fonts`].
    pub undrawn_fonts: Vec<(String, crate::UndrawnFont)>,
}

/// A BOM output: its file, the lines to warn with, and what its checks found.
#[derive(Debug, Clone)]
pub struct BomJob {
    pub file: JobFile,
    pub warnings: Vec<String>,
    pub check_errors: usize,
    pub check_warnings: usize,
}

/// What went wrong while a scope's netlist was derived, as the refusals read
/// it. [`crate::context::ContextIssues`] and the app's own issue list both
/// lend these three.
#[derive(Debug, Clone, Copy)]
pub struct NetlistGaps<'a> {
    pub stitch: &'a [StitchIssue],
    pub missing_pages: &'a [PathBuf],
    pub unreadable: &'a [(PathBuf, String)],
}

impl NetlistGaps<'_> {
    /// One line per problem, in the scope's stable order.
    pub fn messages(&self) -> Vec<String> {
        crate::context::issue_messages(self.stitch, self.unreadable, self.missing_pages)
    }
}

/// Why a netlist is not written, in the order the refusals are checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetlistRefusal {
    /// A child file is placed more than once and its parts share designators;
    /// the text is the full refusal.
    SharedReference(String),
    /// The netlist has a hole: a missing child or page, a cycle.
    Incomplete,
}

/// The pages of `ctx` as one PDF named `file`. `Err` is prefixed with `name`.
pub fn pdf_file(
    name: &str,
    file: &str,
    ctx: &ExportContext,
    options: &PdfOptions,
) -> Result<PdfJob, String> {
    let pdf = PdfExporter
        .export(ctx, options)
        .map_err(|e| format!("{name}: PDF export failed: {e}"))?;
    Ok(PdfJob {
        file: JobFile {
            file: file.to_string(),
            bytes: pdf.bytes,
        },
        uncovered_chars: pdf.uncovered_chars,
        unfinished_notes: pdf.unfinished_notes,
        blank_images: pdf.blank_images,
        broken_timing_diagrams: pdf.broken_timing_diagrams,
        undrawn_fonts: pdf.undrawn_fonts,
    })
}

/// The pages of `ctx` as PNG files, one a page, named from `file` by print
/// position (`board.png` gives `board-1.png`, `board-2.png`). Refuses when no
/// page prints or one cannot be drawn; warns when the resolution was capped.
pub fn png_files(
    name: &str,
    file: &str,
    ctx: &ExportContext,
    options: &PreviewOptions,
) -> Result<JobFiles, String> {
    let expected = PreviewRasterizer.outline(ctx, options).len();
    if expected == 0 {
        return Err(format!("{name}: no page to draw"));
    }
    let pages = PreviewRasterizer.render_png(ctx, options);
    if pages.len() != expected {
        return Err(format!(
            "{name}: {} of {expected} pages could not be drawn",
            expected - pages.len()
        ));
    }
    let mut warnings = Vec::new();
    if png_resolution_capped(options) {
        warnings.push(format!(
            "{name}: at {} dpi the page is past {} pixels a side, so it was drawn at a lower resolution",
            options.dpi,
            crate::MAX_PREVIEW_EDGE_PX
        ));
    }
    // Named by print position, so two pages never share a file.
    let files = pages
        .into_iter()
        .enumerate()
        .map(|(i, page)| JobFile {
            file: png_page_file(file, i + 1),
            bytes: page.bytes,
        })
        .collect();
    let printed = crate::pdf::page_range::preview_page_indices(
        &options.pdf.page_range,
        &ctx.sheets,
        ctx.current_sheet_index(),
    );
    let undrawn_fonts = (options.pdf.project_faces).undrawn_in(
        printed
            .iter()
            .filter_map(|&i| ctx.sheets.get(i).map(|s| &s.schematic)),
    );
    Ok(JobFiles {
        files,
        warnings,
        undrawn_fonts,
    })
}

/// The BOM of `ctx` named `file`, whose extension picks CSV, HTML or XLSX
/// (anything else is CSV); `options.format` is set from it. `library_names`
/// maps a symbol's library id to its name.
pub fn bom_file(
    name: &str,
    file: &str,
    ctx: &ExportContext,
    library_names: &HashMap<String, String>,
    mut options: BomOptions,
) -> Result<BomJob, String> {
    options.library_names.clone_from(library_names);
    let mut warnings = Vec::new();
    if ctx.netlist_sheets.is_empty() {
        warnings.push(format!(
            "{name}: the project hierarchy could not be derived, so parts on child sheets are not listed"
        ));
    }
    options.format = BomFormat::from_output_path(Path::new(file));
    let bom = BomExporter
        .export(ctx, &options)
        .map_err(|e| format!("{name}: BOM export failed: {e}"))?;
    let report = &bom.validation_report;
    let (check_errors, check_warnings) = (report.error_count(), report.warning_count());
    if !report.issues.is_empty() {
        warnings.push(format!(
            "{name}: the BOM checks found {check_errors} error(s) and {check_warnings} warning(s)"
        ));
    }
    Ok(BomJob {
        file: JobFile {
            file: file.to_string(),
            bytes: bom.bytes,
        },
        warnings,
        check_errors,
        check_warnings,
    })
}

/// Why the netlist of `ctx` must not be written, if it must not. A netlist is
/// read by a board tool, so a shared designator is refused before a hole.
pub fn netlist_refusal(ctx: &ExportContext, gaps: &NetlistGaps<'_>) -> Option<NetlistRefusal> {
    if let Some(reason) = crate::context::shared_reference_refusal(gaps.stitch, ctx) {
        return Some(NetlistRefusal::SharedReference(reason));
    }
    crate::context::netlist_is_incomplete(gaps.stitch, gaps.missing_pages, gaps.unreadable)
        .then_some(NetlistRefusal::Incomplete)
}

/// The netlist of `ctx` in `format` named `file`. A run never writes a
/// netlist with a hole in it, as the dialog does by default.
pub fn netlist_file(
    name: &str,
    file: &str,
    ctx: &ExportContext,
    gaps: &NetlistGaps<'_>,
    format: NetlistFormat,
) -> Result<JobFile, String> {
    match netlist_refusal(ctx, gaps) {
        Some(NetlistRefusal::SharedReference(reason)) => return Err(format!("{name}: {reason}")),
        Some(NetlistRefusal::Incomplete) => {
            return Err(format!(
                "{name}: the project netlist is incomplete, and a run never writes a partial netlist: {}",
                gaps.messages().join("; ")
            ));
        }
        None => {}
    }
    let options = NetlistOptions {
        format,
        ..NetlistOptions::default()
    };
    let netlist = NetlistExporter
        .export(ctx, &options)
        .map_err(|e| format!("{name}: netlist export failed: {e}"))?;
    Ok(JobFile {
        file: file.to_string(),
        bytes: netlist.bytes,
    })
}
