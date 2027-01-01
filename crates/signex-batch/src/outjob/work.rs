//! The files of the run's outputs, made in memory before anything is written.
//!
//! The per-kind work is `signex_output::job` (`pdf_file`, `png_files`,
//! `bom_file`, `netlist_file`), the code the app's job run calls; the options
//! are the app job's (`job_print_options`, `job_bom_options`), so an output of
//! a job is the file the app's job writes. As in the app, the BOM
//! and the netlist are built first (their checks feed Validate) and the pages
//! and the board's files (`board_work`) are made after Validate has let the
//! run go on.

use std::sync::Arc;

use signex_output::bom::board_left_out;
use signex_output::job::{NetlistGaps, bom_file, netlist_file, pdf_file, png_files};
use signex_output::{BomOptions, ExportContext, NetlistFormat, PdfOptions, PreviewOptions};
use signex_types::output_job::{DrcStatus, OutputKind, PlannedOutput};
use signex_types::pcb::PcbBoard;

use super::board_work::{self, BoardWork};
use super::plan::Job;
use crate::board::LoadedBoard;
use crate::export_fonts::{ExportFonts, read_export_fonts};
use crate::files::ProjectFiles;
use crate::gaps::{BomGaps, page_gaps};
use crate::library_columns::{LibraryColumns, read_library_columns};
use crate::outcome::Outcome;
use crate::pdf::{drawing_notes, job_print_options};
use crate::scope::{Scope, refused};
use crate::variant::named_variant;

/// One output of the run, ready to be made.
pub(super) enum Work {
    /// Bytes built already: a BOM or a netlist.
    File {
        output: String,
        file: String,
        bytes: Vec<u8>,
    },
    /// The pages as one PDF, drawn after Validate.
    Pdf {
        output: String,
        file: String,
        ctx: Box<ExportContext>,
        options: Box<PdfOptions>,
        /// The placed images left out, said with the drawing's warnings.
        left_out: Vec<String>,
        /// The run's read of the project's fonts, which words the families
        /// the drawing could not draw.
        fonts: Arc<ExportFonts>,
    },
    /// The pages as PNG files, one a page, drawn after Validate.
    Png {
        output: String,
        file: String,
        ctx: Box<ExportContext>,
        options: Box<PreviewOptions>,
        left_out: Vec<String>,
        fonts: Arc<ExportFonts>,
    },
    /// The files of a board output, made after Validate.
    Board(Box<BoardWork>),
}

/// One file of the run: the output it belongs to and its name in the folder.
pub(super) struct Made {
    pub(super) output: String,
    pub(super) file: String,
    pub(super) bytes: Vec<u8>,
}

/// The work of the run, what its scope warned about, what the BOM checks
/// found (the input of Validate), and what each output leaves out.
pub(super) struct Built {
    pub(super) work: Vec<Work>,
    pub(super) warnings: Vec<String>,
    pub(super) bom_errors: usize,
    pub(super) bom_warnings: usize,
    /// Each gap of an output, led by its name (`gaps.rs`, #4014).
    pub(super) gaps: Vec<String>,
}

/// What an output of `kind` leaves out of the design, computed as the direct
/// command of that kind computes it. Every kind is named, so a new one does
/// not build until it is classified.
fn output_gaps(scope: &Scope, kind: OutputKind) -> Vec<&'static str> {
    match kind {
        OutputKind::SchematicPdf | OutputKind::SchematicPng => page_gaps(&scope.sheets),
        // The job's BOM writes no computed column, so no cell can fail.
        OutputKind::Bom => BomGaps::of_scope(&scope.sheets, &scope.issues, &scope.ctx).names(),
        // A netlist with a hole is refused instead (`netlist`).
        OutputKind::Netlist => Vec::new(),
        // Made from the saved board, not the sheets; `plan::refuse_unsupported`
        // took the STEP model and the assembly PDF.
        OutputKind::Gerber
        | OutputKind::NcDrill
        | OutputKind::PickAndPlace
        | OutputKind::TestPoints
        | OutputKind::Ipc2581
        | OutputKind::Odb
        | OutputKind::Step
        | OutputKind::AssemblyPdf => Vec::new(),
    }
}

/// Each enabled output of a kind this build does not know: said on
/// standard error with its name and kind, and a gap of the run (#4014).
fn unknown_kind_gaps(job: &Job, notes: &mut Vec<String>, gaps: &mut Vec<String>) {
    for skipped in &job.skipped_kinds {
        notes.push(format!(
            "Export Job: output '{}' is of kind '{}', which this Signex does not write; it was left out",
            skipped.name, skipped.kind
        ));
        gaps.push(format!(
            "{}: kind '{}' is not written by this Signex",
            skipped.name, skipped.kind
        ));
    }
}

/// Build the work of every planned output from `scope` and the project's
/// `board`. `Err` is a refusal (exit 1) that wrote nothing: `notes` are the
/// lines before its reason.
pub(super) fn build(
    files: &dyn ProjectFiles,
    scope: &Scope,
    job: &Job,
    board: Option<&LoadedBoard>,
    notes: &mut Vec<String>,
) -> Result<Built, Outcome> {
    let mut built = Built {
        work: Vec::new(),
        warnings: scope.issues.messages(),
        bom_errors: 0,
        bom_warnings: 0,
        gaps: Vec::new(),
    };
    let outputs = &job.run.plan.outputs;
    // The libraries are read once, for every BOM of the run.
    let libraries = outputs
        .iter()
        .any(|output| output.kind == OutputKind::Bom)
        .then(|| read_library_columns(files, &scope.project, &scope.ctx));
    if let Some(libraries) = &libraries {
        notes.extend(libraries.notes.iter().cloned());
    }
    // The project's fonts are read once, for every page output of the run,
    // and what they refuse is said once (#4480).
    let has_pages = (outputs.iter()).any(|output| {
        matches!(
            output.kind,
            OutputKind::SchematicPdf | OutputKind::SchematicPng
        )
    });
    let fonts = Arc::new(match has_pages {
        true => read_export_fonts(files, &scope.project),
        false => ExportFonts::default(),
    });
    notes.extend(fonts.notes.iter().cloned());
    for output in outputs {
        let made = match output.kind {
            OutputKind::SchematicPdf => pages(files, scope, job, output, &fonts, false),
            OutputKind::SchematicPng => pages(files, scope, job, output, &fonts, true),
            OutputKind::Bom => bom(scope, job, output, board, libraries.as_ref(), &mut built),
            OutputKind::Netlist => netlist(scope, output),
            // `plan::refuse_unsupported` took the STEP model and the assembly
            // PDF.
            kind if kind.is_board() => {
                board_work::plan(&scope.project, board, output, &job.variant)
                    .map(|work| (Work::Board(Box::new(work)), Vec::new()))
            }
            other => Err(format!(
                "{}: {} is not written by this run",
                output.name,
                other.id()
            )),
        };
        match made {
            Ok((work, notes_of_output)) => {
                notes.extend(notes_of_output);
                built.work.push(work);
                built.gaps.extend(
                    output_gaps(scope, output.kind)
                        .into_iter()
                        .map(|gap| format!("{}: {gap}", output.name)),
                );
            }
            Err(reason) => return Err(refused(notes.clone(), reason)),
        }
    }
    unknown_kind_gaps(job, notes, &mut built.gaps);
    Ok(built)
}

/// The PDF or PNG pages of the scope in the run's variant, with the placed
/// images read through the port, the port cross references and the
/// project's faces of `fonts`, as in the app's job (#3650, #4480).
fn pages(
    files: &dyn ProjectFiles,
    scope: &Scope,
    job: &Job,
    output: &PlannedOutput,
    fonts: &Arc<ExportFonts>,
    png: bool,
) -> Result<(Work, Vec<String>), String> {
    let mut ctx = scope.ctx.clone();
    let (mut options, left_out) = job_print_options(
        files,
        &mut ctx,
        &scope.project,
        &scope.issues,
        &scope.frames,
        job.variant.clone(),
    )?;
    options.project_faces = fonts.faces(ctx.sheets.iter().map(|sheet| &sheet.schematic));
    let fonts = Arc::clone(fonts);
    let work = match png {
        true => Work::Png {
            output: output.name.clone(),
            file: output.file.clone(),
            ctx: Box::new(ctx),
            options: Box::new(PreviewOptions {
                pdf: options,
                dpi: f64::from(output.dpi),
            }),
            left_out,
            fonts,
        },
        false => Work::Pdf {
            output: output.name.clone(),
            file: output.file.clone(),
            ctx: Box::new(ctx),
            options: Box::new(options),
            left_out,
            fonts,
        },
    };
    Ok((work, Vec::new()))
}

/// The options the app's job run starts a BOM with (`job_bom`): the variant
/// and the parts the project's `board` leaves out (`board_left_out`, as the
/// app reads them from the board); no alternates. A project with no board
/// leaves nothing out. The price and lifecycle books are filled by the caller.
pub(super) fn job_bom_options(variant: &str, board: Option<&PcbBoard>) -> BomOptions {
    BomOptions {
        active_variant: named_variant(variant),
        board_left_out: board.map(board_left_out).unwrap_or_default(),
        ..BomOptions::default()
    }
}

/// The BOM of the scope in the run's variant, its format picked by the file's
/// extension, with the library columns the project's libraries give, in the
/// options of [`job_bom_options`].
fn bom(
    scope: &Scope,
    job: &Job,
    output: &PlannedOutput,
    board: Option<&LoadedBoard>,
    libraries: Option<&LibraryColumns>,
    built: &mut Built,
) -> Result<(Work, Vec<String>), String> {
    let mut options = job_bom_options(&job.variant, board.map(|loaded| &loaded.board));
    let no_names = std::collections::HashMap::new();
    let names = match libraries {
        Some(libraries) => {
            options.price_book = libraries.price_book.clone();
            options.lifecycle_book = libraries.lifecycle_book.clone();
            &libraries.names
        }
        None => &no_names,
    };
    let bom = bom_file(&output.name, &output.file, &scope.ctx, names, options)?;
    built.bom_errors += bom.check_errors;
    built.bom_warnings += bom.check_warnings;
    built.warnings.extend(bom.warnings);
    let work = Work::File {
        output: output.name.clone(),
        file: bom.file.file,
        bytes: bom.file.bytes,
    };
    Ok((work, Vec::new()))
}

/// The `.NET` netlist of the scope; one with a hole in it is refused, as the
/// app's run refuses it.
fn netlist(scope: &Scope, output: &PlannedOutput) -> Result<(Work, Vec<String>), String> {
    let gaps = NetlistGaps {
        stitch: &scope.issues.stitch,
        missing_pages: &scope.issues.missing_pages,
        unreadable: &scope.issues.unreadable,
    };
    let file = netlist_file(
        &output.name,
        &output.file,
        &scope.ctx,
        &gaps,
        NetlistFormat::default(),
    )?;
    let work = Work::File {
        output: output.name.clone(),
        file: file.file,
        bytes: file.bytes,
    };
    Ok((work, Vec::new()))
}

/// Draw the pages of `work`, after Validate. The files in the order of the
/// plan, and the warnings of the drawing; `Err` is the reason an output could
/// not be made. The board files state the design rule check status `drc`,
/// Validate's (#4259).
pub(super) fn render(work: Vec<Work>, drc: &DrcStatus) -> Result<(Vec<Made>, Vec<String>), String> {
    let mut made = Vec::new();
    let mut warnings = Vec::new();
    for item in work {
        match item {
            Work::File {
                output,
                file,
                bytes,
            } => made.push(Made {
                output,
                file,
                bytes,
            }),
            Work::Pdf {
                output,
                file,
                ctx,
                options,
                left_out,
                fonts,
            } => {
                let pdf = pdf_file(&output, &file, &ctx, &options)?;
                // In the app's order: the images left out, then what the
                // drawing could not do, then the families it could not draw.
                let said = drawing_notes(
                    &pdf.uncovered_chars,
                    pdf.unfinished_notes,
                    &pdf.blank_images,
                    pdf.broken_timing_diagrams.len(),
                );
                warnings.extend(
                    left_out
                        .into_iter()
                        .chain(said)
                        .chain(fonts.warnings(&pdf.undrawn_fonts))
                        .map(|line| format!("{output}: {line}")),
                );
                made.push(Made {
                    output,
                    file: pdf.file.file,
                    bytes: pdf.file.bytes,
                });
            }
            Work::Png {
                output,
                file,
                ctx,
                options,
                left_out,
                fonts,
            } => {
                let png = png_files(&output, &file, &ctx, &options)?;
                warnings.extend(
                    left_out
                        .into_iter()
                        .chain(fonts.warnings(&png.undrawn_fonts))
                        .map(|line| format!("{output}: {line}"))
                        .chain(png.warnings),
                );
                made.extend(png.files.into_iter().map(|page| Made {
                    output: output.clone(),
                    file: page.file,
                    bytes: page.bytes,
                }));
            }
            Work::Board(work) => {
                let (files, said) = board_work::make(*work, drc)?;
                made.extend(files);
                warnings.extend(said);
            }
        }
    }
    Ok((made, warnings))
}

#[cfg(test)]
mod tests {
    use signex_types::pcb::SymbolLink;
    use signex_types::pcb_component::ComponentType;
    use signex_types::schematic::InstancePath;
    use uuid::Uuid;

    use super::super::board_fixture::fab_board;
    use super::*;

    /// The app's job BOM (`job_bom`) sets the variant and the parts the
    /// board leaves out, and no alternates; a project with no board leaves
    /// nothing out.
    #[test]
    fn the_job_bom_has_the_variant_the_boards_exclusions_and_no_alternates() {
        let base = job_bom_options("Base", None);
        assert_eq!(base.active_variant, None);
        assert!(base.alternates.is_empty());
        assert!(base.board_left_out.is_empty());

        let link = SymbolLink::new(InstancePath::root(), [Uuid::from_u128(1)]);
        let mut board = fab_board();
        board.footprints[0].schematic_link = Some(link.clone());
        board.footprints[0].component.component_type = ComponentType::Mechanical;
        board.footprints[1].schematic_link =
            Some(SymbolLink::new(InstancePath::root(), [Uuid::from_u128(2)]));
        let lite = job_bom_options("Lite", Some(&board));
        assert_eq!(lite.active_variant.as_deref(), Some("Lite"));
        assert!(lite.alternates.is_empty());
        assert_eq!(lite.board_left_out, [link]);
    }
}
