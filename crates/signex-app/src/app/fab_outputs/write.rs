//! The Generate job: build the files from a copy of the board and write
//! them, each crash-safely. Runs on a worker, never inside `update`.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use signex_output::fab::{BuildRequest, FabNote, build_files};
use signex_types::pcb::PcbBoard;

use super::documents::{DocumentsJob, MadeFile, make_documents};
use super::{BoardNote, FabOutputKinds, FabProblem, StopFlag};
use crate::app::folder_export::{FolderFile, FolderTarget};

/// The extensions of the files Generate writes; a file of the same stem
/// with one of them, left by an earlier run, is reported as stale.
const FAB_EXTENSIONS: [&str; 10] = [
    "gbr", "drl", "csv", "ipc", "gbrjob", "xml", "tar", "pdf", "svg", "step",
];

/// What one Generate wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabWritten {
    /// The files written: the fabrication files in the order the job file
    /// lists them, then the assembly drawings and the STEP model.
    pub files: Vec<String>,
    pub folder: PathBuf,
    pub notes: Vec<FabNote>,
    /// What the assembly drawings and the STEP model leave out (#2489).
    pub board_notes: Vec<BoardNote>,
    /// Files of the same name stem already in the folder that this run did
    /// not write (a layer or a kind dropped since), sorted. They are left
    /// in place, never deleted, and reported.
    pub stale: Vec<String>,
}

/// Everything one Generate makes, taken in `update` and moved to the
/// worker.
pub(crate) struct GenerateJob {
    pub board: PcbBoard,
    /// Write the board's panel (#2410) when it has one.
    pub whole_panel: bool,
    pub name: String,
    pub kinds: FabOutputKinds,
    pub documents: DocumentsJob,
    /// The standard `board`'s designators are shown under (#1416): the
    /// test netlist writes them stored.
    pub designator_standard: Option<signex_types::designator::DesignatorStandard>,
    /// How the Gerber images are written: an Export Job's Gerber output's
    /// settings (#1299), the writer's own from the dialog.
    pub gerber: signex_types::output_job::GerberSettings,
    /// The board-edge clearance each pour keeps (#4299), from the rules a
    /// check of `board` applies.
    pub edge_gaps: pcb_geom::EdgeGaps,
    /// The dialog's Stop (#2498): once set, nothing is written; `None`
    /// cannot be stopped.
    pub stop: Option<StopFlag>,
}

/// One written file as the `fabrication_outputs` answer lists it (#2470):
/// its name in the output folder, its kind, its size and the SHA-256 of its
/// bytes in lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    pub name: String,
    pub kind: &'static str,
    pub bytes: usize,
    pub sha256: String,
}

impl FileFacts {
    fn of(file: &MadeFile) -> Self {
        Self {
            name: file.name.clone(),
            kind: file.kind,
            bytes: file.bytes.len(),
            sha256: Sha256::digest(&file.bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }
    }
}

/// What a Generate wrote, with each file's facts in the same order.
pub type Listed = (FabWritten, Vec<FileFacts>);

/// Run `job`: make every file first, then write them all; when one cannot
/// be made, or Stop was asked for by then (#2498), nothing is written.
pub(crate) fn run_generate(
    job: GenerateJob,
    target: FolderTarget,
) -> Result<FabWritten, FabProblem> {
    run_generate_listed(job, target).map(|(written, _)| written)
}

/// [`run_generate`], with the facts of every file it wrote.
pub(crate) fn run_generate_listed(
    job: GenerateJob,
    target: FolderTarget,
) -> Result<Listed, FabProblem> {
    let made = make_generate(job)?;
    let facts = made.files.iter().map(FileFacts::of).collect();
    write_made(made.files, target, &made.name, made.notes, made.board_notes)
        .map(|written| (written, facts))
}

/// The files one Generate makes, not written yet: an Export Job run (#1299)
/// writes them with the rest of its outputs.
pub(crate) struct Made {
    pub name: String,
    pub files: Vec<MadeFile>,
    pub notes: Vec<FabNote>,
    pub board_notes: Vec<BoardNote>,
}

/// Make every file of `job`; when one cannot be made, none is.
pub(crate) fn make_generate(job: GenerateJob) -> Result<Made, FabProblem> {
    let built = build_files(
        job.board,
        &BuildRequest {
            kinds: &job.kinds,
            name: &job.name,
            whole_panel: job.whole_panel,
            designator_standard: job.designator_standard,
            gerber: &job.gerber,
            edge_gaps: &job.edge_gaps,
        },
    )?;
    let (board, name, notes) = (built.board, built.name, built.notes);
    let mut made = built.files;
    let mut board_notes = Vec::new();
    made.extend(make_documents(
        &board,
        &built.edge_gaps,
        &name,
        job.documents,
        &mut board_notes,
    )?);
    // Stop asked for by now (#2498): nothing is written, so the folder's
    // older files stay as they were. A STEP model it stopped has already
    // come back as an error; the dialog reports either as stopped.
    if job.stop.as_ref().is_some_and(StopFlag::is_set) {
        return Err(FabProblem::Stopped);
    }
    Ok(Made {
        name,
        files: made,
        notes,
        board_notes,
    })
}

/// Build `board`'s fabrication files and write them into `folder`,
/// creating it. A file of the same name is replaced. The copper images hold
/// the zones' copper, pour fills included (#2216), as the canvas and the
/// board PDF draw it; board and footprint text is written in the board
/// stroke font (#2368).
#[cfg(test)]
pub(crate) fn write_fab_outputs(
    board: &PcbBoard,
    options: &signex_output::fab::FabOptions,
    folder: &Path,
) -> Result<FabWritten, FabProblem> {
    let mut made = Vec::new();
    let none = pcb_geom::EdgeGaps::none();
    let notes = signex_output::fab::fab_files(board, &none, options, &mut made)
        .map_err(FabProblem::Refused)?;
    let target = FolderTarget::outside_projects(folder);
    write_made(made, target, options.name.trim(), notes, Vec::new())
}

/// Write `made` into the folder of `target`, creating it, each file
/// crash-safely, and list the older files of stem `name` beside them.
fn write_made(
    made: Vec<MadeFile>,
    target: FolderTarget,
    name: &str,
    notes: Vec<FabNote>,
    board_notes: Vec<BoardNote>,
) -> Result<FabWritten, FabProblem> {
    let into = target.folder().to_path_buf();
    let folder = into.as_path();
    let files: Vec<String> = made.iter().map(|file| file.name.clone()).collect();
    let made = made
        .into_iter()
        .map(|file| FolderFile {
            name: file.name,
            bytes: file.bytes,
        })
        .collect();
    target
        .write(made)
        .map_err(|stopped| FabProblem::WriteFailed(stopped.said()))?;
    // Every file is written by now, so a folder that cannot be listed is
    // logged, not turned into a failed write.
    let stale = stale_files(folder, name, &files).unwrap_or_else(|e| {
        crate::diagnostics::log_warning(format!("{}: {e}", folder.display()));
        Vec::new()
    });
    Ok(FabWritten {
        files,
        folder: into,
        notes,
        board_notes,
        stale,
    })
}

/// The `<stem>-*` fabrication files in `folder` that are not in `written`.
fn stale_files(folder: &Path, stem: &str, written: &[String]) -> std::io::Result<Vec<String>> {
    let prefix = format!("{stem}-");
    let mut stale = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let fab_extension = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| FAB_EXTENSIONS.contains(&e));
        if fab_extension && name.starts_with(&prefix) && !written.contains(&name) {
            stale.push(name);
        }
    }
    stale.sort();
    Ok(stale)
}
