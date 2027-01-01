//! `pdf <project.snxprj> --out FILE`: the schematic PDF without a window.
//!
//! The scope is `signex_output::context::build` and the writer is
//! `PdfExporter`, with the options the Export PDF dialog opens on
//! (`sheet_pdf_options`) and the ones its completion fills in
//! (`handle_export_pdf_finished`): the first sheet's paper, the net-class
//! styles, the project's schematic defaults, the off-sheet cross references,
//! each sheet's frame template, the printed variant
//! (`apply_printed_variant`), the placed images and the project's font
//! faces (`export_fonts`, #4480).
//!
//! What the GUI takes from its own state is fixed here, so a run does not
//! depend on a machine:
//! - the palette is the default theme's (`ThemeId::DEFAULT`), not the theme
//!   picked in Preferences;
//! - the quality is the dialog's default, Medium (300 dpi);
//! - frame templates are the built-ins and the project's `templates/frames`;
//!   the templates of open libraries are not read;
//! - a timing diagram that does not read prints its empty frame (no last
//!   good drawing exists), and rich notes compile in the shared compiler;
//! - the date and time are the port's clock (`SOURCE_DATE_EPOCH`), in UTC;
//! - a project font may take any name but a bundled family's: the fonts
//!   installed on the machine are not asked.
//!
//! The PDF is binary, so `--out` is required: a batch run never writes a PDF
//! to standard output.

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_output::context::apply_printed_variant;
use signex_output::job::{JobPageInputs, job_pdf_options};
use signex_output::pdf::MEDIUM_QUALITY_DPI;
use signex_output::template::FrameSet;
use signex_output::{
    ExportContext, Exporter, PageRange, PageSize, PdfExporter, PdfOptions, PdfOutput,
    SchematicPalette, parse_page_range,
};
use signex_types::schematic::{SheetOrientation, SheetSize};
use signex_types::theme::{ThemeId, canvas_colors};

use crate::args::PdfArgs;
use crate::clock::document_facts;
use crate::erc::deliver;
use crate::exit::ExitStatus;
use crate::export_fonts::read_export_fonts;
use crate::files::ProjectFiles;
use crate::gaps::{has_unread_sheet, page_gaps, status_with_gaps, unread_sheet_names};
use crate::images::{read_job_images, read_placed_images};
use crate::outcome::Outcome;
use crate::project::{Project, ProjectRead, SheetSet};
use crate::scope::{Scope, channel_naming_refusal, refused, scope_from, stitch_notes};
use crate::variant::resolve_variant;

#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod tests;

/// The most characters named in the warning for glyphs no font covers.
const SHOWN_CHARS: usize = 20;

/// Run `pdf` over the project `args.project` names, as `read` read it.
pub(crate) fn run_pdf(args: &PdfArgs, files: &dyn ProjectFiles, read: ProjectRead) -> Outcome {
    let Some(out) = args.out.as_deref() else {
        return Outcome::usage("`pdf` writes a binary file; give `--out FILE`".into());
    };
    let range = match page_range(args.pages.as_deref()) {
        Ok(range) => range,
        Err(reason) => return Outcome::usage(reason),
    };
    let facts = document_facts(files.unix_seconds());
    let scope = match scope_from(files, read, "PDF", true, facts) {
        Ok(scope) => scope,
        Err(outcome) => return outcome,
    };
    let variant = match resolve_variant(&scope.project.data, args.variant.as_deref()) {
        Ok(variant) => variant,
        Err(reason) => {
            let mut notes = scope.notes;
            notes.push(format!("signex-batch: {reason}"));
            return Outcome::usage_with(notes);
        }
    };
    let mut notes = scope.notes.clone();
    if let Some(reason) = channel_naming_refusal(&scope) {
        return refused(notes, format!("PDF export refused: {reason}"));
    }
    // Human-consumed: a partial PDF beats a refusal, so for `all` a hole is
    // said, the pages that exist are printed, and the run exits 1 (#4014).
    // `current` prints the root alone, which an unread sheet cannot be. A
    // page number may have moved with an unread sheet, so a numbered
    // selection is refused: a PDF of the wrong page is worse than none.
    notes.extend(stitch_notes(&scope));
    let numbered = matches!(range, PageRange::Specific(_) | PageRange::Range(..));
    if numbered && has_unread_sheet(&scope.sheets) {
        return refused(notes, numbered_selection_refusal(&scope.sheets));
    }
    let gaps = if matches!(range, PageRange::All) {
        page_gaps(&scope.sheets)
    } else {
        Vec::new()
    };
    let Scope {
        project,
        mut ctx,
        issues,
        frames,
        ..
    } = scope;
    if ctx.sheets.is_empty() {
        return refused(
            notes,
            "Cannot export PDF: the project prints no sheet.".into(),
        );
    }
    let (mut options, image_notes) =
        print_options(files, &mut ctx, &project, &issues, &frames, variant);
    options.page_range = range;
    let fonts = read_export_fonts(files, &project);
    options.project_faces = fonts.faces(ctx.sheets.iter().map(|sheet| &sheet.schematic));
    // The app says a font file it does not load when it reads the
    // project's fonts, before any export.
    notes.extend(fonts.notes.iter().cloned());
    notes.extend(image_notes);
    let output = match PdfExporter.export(&ctx, &options) {
        Ok(output) => output,
        Err(error) => return refused(notes, format!("PDF export failed: {error}")),
    };
    notes.extend(output_notes(&output));
    let undrawn = fonts.warnings(&output.undrawn_fonts);
    notes.extend(
        undrawn
            .into_iter()
            .map(|line| format!("PDF export: {line}")),
    );
    let status = status_with_gaps(ExitStatus::Clean, &gaps, "PDF", &mut notes);
    deliver(Some(out), output.bytes, status, notes, files)
}

/// Why a numbered `--pages` selection is refused while `set` left a sheet
/// unread: the numbers count placements in walk order, so a missing sheet can
/// move every later number (Hakan, 2026-12-18, #4014).
fn numbered_selection_refusal(set: &SheetSet) -> String {
    format!(
        "PDF export refused: page numbers cannot be verified because a sheet of the project \
         was not read ({}); nothing was written. Print `--pages all` or `--pages current`, \
         or restore the sheet",
        unread_sheet_names(set).join(", ")
    )
}

/// `--pages` as the Pages field takes it: `all`, `current`, or sheet numbers
/// and ranges such as `1-2, 4`. Left out, every page.
fn page_range(text: Option<&str>) -> Result<PageRange, String> {
    let Some(text) = text else {
        return Ok(PageRange::All);
    };
    parse_page_range(text).map_err(|list| {
        format!(
            "`--pages` is all, current or sheet numbers and ranges such as `1-2, 4`, not `{list}`"
        )
    })
}

/// The options a print of `ctx` in `variant` is written with: the dialog's
/// defaults and what the export fills in, the printed variant applied to
/// `ctx` (`apply_printed_variant`), and the placed images read through the
/// port, with a note for each one left out.
pub(crate) fn print_options(
    files: &dyn ProjectFiles,
    ctx: &mut ExportContext,
    project: &Project,
    issues: &signex_output::context::ContextIssues,
    frames: &FrameSet,
    variant: String,
) -> (PdfOptions, Vec<String>) {
    let mut options = default_options(ctx, project, issues, frames);
    options.variant = Some(variant);
    apply_printed_variant(&mut ctx.metadata, &mut options.variant);
    let (images, image_notes) = read_placed_images(files, &project.dir, ctx, &options);
    options.images = images;
    (options, image_notes)
}

/// [`print_options`] for an Export Job's PDF and PNG outputs: what the app's
/// job run fills in (`job_pages`): the first sheet's paper, the net class
/// styles, the schematic defaults, the frame templates, the variant, the port
/// cross references of the sheet numbering and the placed images, read through
/// the port; a file left out comes back as a warning in the app's words
/// (#3650). The palette and the resolution stay `PdfOptions`' own (the print
/// palette, 96 dpi).
///
/// The build is `signex_output::job::job_pdf_options`, the one the app's job
/// run calls; `Err` is its reason for a scope with no page.
pub(crate) fn job_print_options(
    files: &dyn ProjectFiles,
    ctx: &mut ExportContext,
    project: &Project,
    issues: &signex_output::context::ContextIssues,
    frames: &FrameSet,
    variant: String,
) -> Result<(PdfOptions, Vec<String>), String> {
    let mut inputs = page_inputs(ctx, project, frames);
    inputs.port_cross_refs = issues
        .sheet_numbering
        .as_ref()
        .map(|numbering| numbering.cross_refs().clone())
        .unwrap_or_default();
    let (printed, mut options) = job_pdf_options(ctx, inputs, &variant)?;
    *ctx = printed;
    // Read once the printed variant is known: a part it leaves out draws no
    // picture to read (#4373).
    let (images, left_out) = read_job_images(files, &project.dir, ctx, &options);
    options.images = images;
    Ok((options, left_out))
}

/// What the batch resolves for a job's pages: the net class styles, the
/// schematic defaults and the frame templates.
fn page_inputs(ctx: &ExportContext, project: &Project, frames: &FrameSet) -> JobPageInputs {
    let data = &project.data;
    JobPageInputs {
        net_class_styles: ctx
            .netlist
            .as_ref()
            .map(|netlist| signex_net::element_class_styles(netlist, &data.net_classes))
            .unwrap_or_default(),
        schematic_defaults: data.schematic_defaults.resolve(),
        sheet_templates: frames.for_pages(
            ctx.sheets
                .iter()
                .map(|sheet| (sheet.path.as_path(), &sheet.schematic)),
        ),
        ..JobPageInputs::default()
    }
}

/// What the Export dialog's print starts from: the first sheet's paper and
/// [`page_inputs`].
fn job_defaults(ctx: &ExportContext, project: &Project, frames: &FrameSet) -> PdfOptions {
    let (size, orientation) = ctx
        .sheets
        .first()
        .map(|sheet| sheet.schematic.sheet_size())
        .unwrap_or((SheetSize::IsoA4, SheetOrientation::Landscape));
    let (page_size, orientation) = PageSize::from_sheet_size(&size, orientation);
    let inputs = page_inputs(ctx, project, frames);
    PdfOptions {
        page_size,
        orientation,
        net_class_styles: inputs.net_class_styles,
        schematic_defaults: inputs.schematic_defaults,
        sheet_templates: inputs.sheet_templates,
        ..PdfOptions::default()
    }
}

/// The options Export PDF starts from, with what the export fills in from the
/// scope: the job's, then the default theme's palette, the port cross
/// references and the dialog's default quality, Medium.
fn default_options(
    ctx: &ExportContext,
    project: &Project,
    issues: &signex_output::context::ContextIssues,
    frames: &FrameSet,
) -> PdfOptions {
    PdfOptions {
        palette: SchematicPalette::from(&canvas_colors(ThemeId::DEFAULT)),
        port_cross_refs: issues
            .sheet_numbering
            .as_ref()
            .map(|numbering| numbering.cross_refs().clone())
            .unwrap_or_default(),
        dpi: MEDIUM_QUALITY_DPI,
        ..job_defaults(ctx, project, frames)
    }
}

/// What the writer says it could not draw, as the GUI warns after a write.
fn output_notes(output: &PdfOutput) -> Vec<String> {
    drawing_notes(
        &output.uncovered_chars,
        output.unfinished_notes,
        &output.blank_images,
        output.broken_timing_diagrams.len(),
    )
}

/// The warnings for what a PDF could not draw: glyphs no font covers, rich
/// notes left unfinished, placed images that read blank, and timing diagrams
/// that did not draw (their count). Shared with the PDF output of `outjob`.
pub(crate) fn drawing_notes(
    uncovered_chars: &[char],
    unfinished_notes: usize,
    blank_images: &[String],
    broken_timing: usize,
) -> Vec<String> {
    let mut notes = Vec::new();
    if !uncovered_chars.is_empty() {
        let listed: String = uncovered_chars.iter().take(SHOWN_CHARS).collect();
        let more = if uncovered_chars.len() > SHOWN_CHARS {
            "..."
        } else {
            ""
        };
        notes.push(format!(
            "PDF export: {} character(s) have no glyph in the bundled fonts and were drawn as empty boxes: {listed}{more}",
            uncovered_chars.len()
        ));
    }
    if unfinished_notes > 0 {
        notes.push(
            Translatable::new(ids::OVERLAY_RICH_NOTE_EXPORT_UNFINISHED)
                .arg("count", unfinished_notes)
                .render_en_us(),
        );
    }
    if !blank_images.is_empty() {
        notes.push(
            Translatable::new(ids::IMAGES_PDF_BLANK)
                .arg("count", blank_images.len())
                .arg("files", blank_images.join(", "))
                .render_en_us(),
        );
    }
    if broken_timing > 0 {
        notes.push(format!(
            "PDF export: {broken_timing} timing diagram(s) did not draw and print greyed"
        ));
    }
    notes
}
