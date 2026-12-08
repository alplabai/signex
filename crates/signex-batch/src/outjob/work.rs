//! The files of the run's outputs, made in memory before anything is written.
//!
//! The per-kind work is `signex_output::job` (`pdf_file`, `png_files`,
//! `bom_file`, `netlist_file`), the code the app's job run calls; the options
//! are the ones `signex-batch pdf`, `bom` and `netlist` write with, so an
//! output of a job is the file the subcommand writes. As in the app, the BOM
//! and the netlist are built first (their checks feed Validate) and the pages
//! are drawn after Validate has let the run go on.

use signex_output::job::{NetlistGaps, bom_file, netlist_file, pdf_file, png_files};
use signex_output::{BomOptions, ExportContext, NetlistFormat, PdfOptions, PreviewOptions};
use signex_types::output_job::{OutputKind, PlannedOutput};

use super::plan::Job;
use crate::files::ProjectFiles;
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
    },
    /// The pages as PNG files, one a page, drawn after Validate.
    Png {
        output: String,
        file: String,
        ctx: Box<ExportContext>,
        options: Box<PreviewOptions>,
        left_out: Vec<String>,
    },
}

/// One file of the run: the output it belongs to and its name in the folder.
pub(super) struct Made {
    pub(super) output: String,
    pub(super) file: String,
    pub(super) bytes: Vec<u8>,
}

/// The work of the run, what its scope warned about, and what the BOM checks
/// found (the input of Validate).
pub(super) struct Built {
    pub(super) work: Vec<Work>,
    pub(super) warnings: Vec<String>,
    pub(super) bom_errors: usize,
    pub(super) bom_warnings: usize,
}

/// Build the work of every planned output from `scope`. `Err` is a refusal
/// (exit 1) that wrote nothing: `notes` are the lines before its reason.
pub(super) fn build(
    files: &dyn ProjectFiles,
    scope: &Scope,
    job: &Job,
    notes: &mut Vec<String>,
) -> Result<Built, Outcome> {
    let mut built = Built {
        work: Vec::new(),
        warnings: scope.issues.messages(),
        bom_errors: 0,
        bom_warnings: 0,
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
    for output in outputs {
        let made = match output.kind {
            OutputKind::SchematicPdf => pages(files, scope, job, output, false),
            OutputKind::SchematicPng => pages(files, scope, job, output, true),
            OutputKind::Bom => bom(scope, job, output, libraries.as_ref(), &mut built),
            OutputKind::Netlist => netlist(scope, output),
            // `plan::refuse_unsupported` took the board kinds.
            other => Err(format!(
                "{}: {} is not a schematic output",
                output.name,
                other.id()
            )),
        };
        match made {
            Ok((work, notes_of_output)) => {
                notes.extend(notes_of_output);
                built.work.push(work);
            }
            Err(reason) => return Err(refused(notes.clone(), reason)),
        }
    }
    Ok(built)
}

/// The PDF or PNG pages of the scope in the run's variant, with the placed
/// images read through the port and the port cross references, as in the
/// app's job (#3650).
fn pages(
    files: &dyn ProjectFiles,
    scope: &Scope,
    job: &Job,
    output: &PlannedOutput,
    png: bool,
) -> Result<(Work, Vec<String>), String> {
    let mut ctx = scope.ctx.clone();
    let (options, left_out) = job_print_options(
        files,
        &mut ctx,
        &scope.project,
        &scope.issues,
        &scope.frames,
        job.variant.clone(),
    )?;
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
        },
        false => Work::Pdf {
            output: output.name.clone(),
            file: output.file.clone(),
            ctx: Box::new(ctx),
            options: Box::new(options),
            left_out,
        },
    };
    Ok((work, Vec::new()))
}

/// The options the app's job run starts a BOM with (`job_bom`): the variant
/// and nothing else. No alternates, and `board_left_out` stays empty: the app
/// reads it from the board, which this run does not read, so the parts the
/// board leaves out are not applied yet (#3646). The price and lifecycle books
/// are filled by the caller.
pub(super) fn job_bom_options(variant: &str) -> BomOptions {
    BomOptions {
        active_variant: named_variant(variant),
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
    libraries: Option<&LibraryColumns>,
    built: &mut Built,
) -> Result<(Work, Vec<String>), String> {
    let mut options = job_bom_options(&job.variant);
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
/// not be made.
pub(super) fn render(work: Vec<Work>) -> Result<(Vec<Made>, Vec<String>), String> {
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
            } => {
                let pdf = pdf_file(&output, &file, &ctx, &options)?;
                // In the app's order: the images left out, then what the
                // drawing could not do.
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
            } => {
                let png = png_files(&output, &file, &ctx, &options)?;
                warnings.extend(
                    left_out
                        .into_iter()
                        .map(|line| format!("{output}: {line}"))
                        .chain(png.warnings),
                );
                made.extend(png.files.into_iter().map(|page| Made {
                    output: output.clone(),
                    file: page.file,
                    bytes: page.bytes,
                }));
            }
        }
    }
    Ok((made, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's job BOM (`job_bom`) sets the variant and nothing else of the
    /// project's: no alternates and no parts the board leaves out.
    #[test]
    fn the_job_bom_has_the_variant_and_no_alternates_or_board_exclusions() {
        let base = job_bom_options("Base");
        assert_eq!(base.active_variant, None);
        assert!(base.alternates.is_empty());
        assert!(base.board_left_out.is_empty());

        let lite = job_bom_options("Lite");
        assert_eq!(lite.active_variant.as_deref(), Some("Lite"));
        assert!(lite.alternates.is_empty());
        assert!(lite.board_left_out.is_empty());
    }
}
