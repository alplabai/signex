//! The board as binary glTF (`export_board_glb`): the 3D view's scene of the
//! board, every layer shown and each part as its library model or 3D Body,
//! made off the update thread and written through the export write path
//! under the command's `WriteRule`. The parts the project's active variant
//! leaves out are decided on the same worker, the project's closed sheets
//! read there, whatever the cross-out preference; a sheet it cannot take
//! refuses the export. The parts' models are read from the open libraries;
//! a confined run reads each library's files only inside its own folder.
//! One glTF export runs at a time. Rules: `docs/BOARD_OUTPUT.md`, "GLB
//! export".

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids, t};
use signex_library::footprint_model::board_model_sources;
use signex_renderer::board3d::{
    Board3dInput, BoardGlbInput, BoardScene3d, board_glb, build_board_scene, part_name,
};
use signex_renderer::pcb::PcbLayerView;
use signex_types::pcb::PcbBoard;

use super::BoardOutputMsg;
use super::operands::{CommandFile, write_waiting_file};
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::handlers::board_3d::component_models;
use crate::app::handlers::menu::export::write::WriteRule;
use crate::app::handlers::pcb_drc_bodies::DrcLibraries;
use crate::app::project_tab::{WholeReadError, read_failed};
use crate::app::runtime::footprint_fit::{BoardFitCapture, board_fit_capture};
use crate::app::state::LoadedProject;
use crate::app::{Message, Signex};
use crate::pcb_canvas::layer_style::board_3d_colors;

/// A made glTF file: its bytes, how many parts it holds, and what it warns
/// of.
#[derive(Debug, PartialEq)]
pub struct BoardGlbBuilt {
    pub bytes: Vec<u8>,
    pub parts: usize,
    /// Holes left out of the board body (`BoardScene3d::dropped_holes`).
    pub dropped_holes: usize,
    /// Board sketch pockets not cut.
    pub pockets_left_out: usize,
    /// The parts' models that could not be read, each drawn as its plain
    /// body: the source as text, and why.
    pub unread_models: Vec<(String, String)>,
    /// The footprints with no part in the file (their placement could not
    /// be read, or their model holds no triangles), by name.
    pub left_out: Vec<String>,
}

/// Why a glTF file was not made.
#[derive(Debug, Clone, PartialEq)]
pub enum GlbFailure {
    /// A sheet of the project could not be taken, so which parts are fitted
    /// is unknown.
    SheetsUnread(WholeReadError),
    /// The scene could not be written, or the worker stopped.
    Build(String),
}

/// The command a glTF export answers: where the file goes, how it may land,
/// who waits for it and what it is answered with once written.
#[derive(Debug, Clone, PartialEq)]
pub struct GlbRun {
    pub(crate) path: PathBuf,
    pub(crate) rule: WriteRule,
    pub(crate) waiting: WaitingCommand,
    pub(crate) answer: Value,
}

/// What the file is made from, taken in `update` and moved to the worker.
struct GlbJob {
    board: PcbBoard,
    /// The board's file stem, which names the file's root node.
    name: String,
    /// What the parts' fits are decided from; `None` for a board in no
    /// project, whose parts are all fitted.
    fits: Option<BoardFitCapture>,
    /// The open libraries the parts' models are read from.
    libraries: DrcLibraries,
    /// Whether the run is confined: each library's files are then read only
    /// inside its own folder, and a file that leads out is not read.
    confined: bool,
    include_vias: bool,
}

impl Signex {
    /// Make the glTF file of the open board at `board`, as it is now, off
    /// the update thread; it comes back as `GlbBuilt` for `run`. The via
    /// drills are cut when `include_vias`.
    pub(super) fn build_board_glb(
        &mut self,
        board: &Path,
        run: GlbRun,
        include_vias: bool,
    ) -> Task<Message> {
        build_board_glb(self, board, run, include_vias)
    }

    /// Write a made glTF file as `run` says and answer its command once it
    /// is written, or refuse the command with why it could not be made.
    /// The export in flight for `run`'s path ends here.
    pub(super) fn write_board_glb(
        &mut self,
        board: &Path,
        run: GlbRun,
        built: Result<Arc<BoardGlbBuilt>, GlbFailure>,
    ) -> Task<Message> {
        write_board_glb(self, board, run, built)
    }
}

fn build_board_glb(
    app: &mut Signex,
    board: &Path,
    run: GlbRun,
    include_vias: bool,
) -> Task<Message> {
    let Some(job) = board_glb_job(app, board, include_vias) else {
        app.refuse_board_gone(board);
        let reason =
            Translatable::new(ids::BOARD_OUTPUT_BOARD_GONE).arg("board", super::file_title(board));
        return refuse_run(app, board, run.waiting, reason);
    };
    app.ui_state.board_output.glb_export = Some(run.path.clone());
    let board = board.to_path_buf();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || make_board_glb(job))
                .await
                .unwrap_or_else(|e| Err(GlbFailure::Build(format!("the glTF build stopped: {e}"))))
        },
        move |built| {
            Message::from(BoardOutputMsg::GlbBuilt {
                board,
                run: Box::new(run),
                built: built.map(Arc::new),
            })
        },
    )
}

/// The inputs of the glTF file of the open board at `board`; `None` when it
/// is not open.
fn board_glb_job(app: &Signex, board: &Path, include_vias: bool) -> Option<GlbJob> {
    let pcb = app.document_state.pcb_board(board)?;
    let project = app.document_state.document_project(board);
    let libraries = app.session_library_roots();
    let confined = app
        .document_read_confinement(project.map(LoadedProject::dir), board)
        .is_some();
    Some(GlbJob {
        board: pcb.clone(),
        name: super::file_title(board),
        fits: board_fit_capture(app, board),
        libraries,
        confined,
        include_vias,
    })
}

fn write_board_glb(
    app: &mut Signex,
    board: &Path,
    run: GlbRun,
    built: Result<Arc<BoardGlbBuilt>, GlbFailure>,
) -> Task<Message> {
    end_glb_run(app, &run.path);
    let built = match built {
        Ok(built) => built,
        Err(failure) => {
            let reason = glb_failure_text(app, failure);
            app.report_export_failure(reason.clone());
            return refuse_run(app, board, run.waiting, reason);
        }
    };
    let GlbRun {
        path,
        rule,
        waiting,
        mut answer,
    } = run;
    let warnings = glb_warnings(app, &built);
    answer["parts"] = json!(built.parts);
    answer["warnings"] = json!(warnings);
    let success_log = format!(
        "Wrote {} (glTF model of {}, {} part(s), {} bytes)",
        path.display(),
        super::file_title(board),
        built.parts,
        built.bytes.len()
    );
    let bytes = Arc::try_unwrap(built)
        .map(|built| built.bytes)
        .unwrap_or_else(|shared| shared.bytes.clone());
    let file = CommandFile {
        id: "export_board_glb",
        board: board.to_path_buf(),
        what: "glTF",
        path,
        rule,
        bytes,
        success_log,
        warnings,
        answer,
    };
    write_waiting_file(app, waiting, file)
}

/// Answer the command `waiting` stands for with `reason`; nothing was
/// written.
fn refuse_run(
    app: &mut Signex,
    board: &Path,
    waiting: WaitingCommand,
    reason: Translatable,
) -> Task<Message> {
    app.finish_completed_command(waiting, board, move |_| CommandOutcome::Disabled { reason })
}

/// What a made glTF file warns of: holes and pockets left out, models not
/// read, footprints with no part.
pub(super) fn glb_warnings(app: &Signex, built: &BoardGlbBuilt) -> Vec<String> {
    let mut warnings = Vec::new();
    let dropped = built.dropped_holes;
    if dropped > 0 {
        warnings.push(format!(
            "glTF export: {dropped} hole(s) left out of the board body, each meets a hole cut before it or is a cutout crossing the board outline"
        ));
    }
    let pockets = built.pockets_left_out;
    if pockets > 0 {
        let line = t!(
            app.ui_state.i18n,
            ids::FAB_OUTPUTS_NOTE_POCKETS,
            "count" => pockets
        );
        warnings.push(line.into_string());
    }
    for (source, why) in &built.unread_models {
        warnings.push(format!(
            "glTF export: the model of {source} could not be read ({why}); its plain body is used"
        ));
    }
    for name in &built.left_out {
        warnings.push(format!(
            "glTF export: {name} is left out, as its placement could not be read or its model holds no triangles"
        ));
    }
    warnings
}

/// The notice of `failure`: a sheet the read could not take names that
/// sheet; a failed read names that read's own reason.
fn glb_failure_text(app: &Signex, failure: GlbFailure) -> Translatable {
    match failure {
        GlbFailure::SheetsUnread(why) => {
            let why = sheets_unread_text(app, &why);
            Translatable::new(ids::BOARD_GLB_SHEETS_UNREAD).arg("why", why)
        }
        GlbFailure::Build(why) => Translatable::new(ids::BOARD_GLB_FAILED).arg("why", why),
    }
}

/// The sentence of a sheets read that failed.
fn sheets_unread_text(app: &Signex, why: &WholeReadError) -> String {
    let i18n = &app.ui_state.i18n;
    match why {
        WholeReadError::Parts(why) => read_failed(i18n, why).to_string(),
        WholeReadError::SheetUnreadable { path, why } => t!(
            i18n,
            ids::BOARD_GLB_SHEET_UNREADABLE,
            "path" => path.display().to_string(),
            "why" => why.as_str()
        )
        .to_string(),
        WholeReadError::SheetMissing(path) => t!(
            i18n,
            ids::BOARD_GLB_SHEET_MISSING,
            "path" => path.display().to_string()
        )
        .to_string(),
        WholeReadError::ReferenceRefused { parent, reference } => t!(
            i18n,
            ids::BOARD_GLB_SHEET_REFUSED,
            "parent" => parent.display().to_string(),
            "reference" => reference.as_str()
        )
        .to_string(),
    }
}

/// Ends the export in flight for `path`.
fn end_glb_run(app: &mut Signex, path: &Path) {
    let state = &mut app.ui_state.board_output;
    if state.glb_export.as_deref() == Some(path) {
        state.glb_export = None;
    }
}

/// Decide which parts are fitted (reading the project's closed sheets),
/// read the parts' models, build the board's scene as the 3D view does,
/// every layer shown, and write it as binary glTF. Blocking: reads sheets
/// and library models.
fn make_board_glb(job: GlbJob) -> Result<BoardGlbBuilt, GlbFailure> {
    let not_fitted = match job.fits {
        Some(fits) => fits
            .not_fitted(&job.board)
            .map_err(GlbFailure::SheetsUnread)?,
        None => BTreeSet::new(),
    };
    let libraries = if job.confined {
        job.libraries.kept_to_their_folders()
    } else {
        job.libraries
    };
    let read = component_models(libraries.read(&board_model_sources(&job.board)));
    let models: HashMap<_, _> = read.models.into_iter().collect();
    let view = PcbLayerView::default();
    let scene = build_board_scene(&Board3dInput {
        board: &job.board,
        view: &view,
        models: &models,
        colors: board_3d_colors(),
        include_vias: job.include_vias,
    });
    let glb = board_glb(&BoardGlbInput {
        scene: &scene,
        name: &job.name,
        not_fitted: &not_fitted,
    })
    .map_err(|e| GlbFailure::Build(e.to_string()))?;
    Ok(BoardGlbBuilt {
        bytes: glb.bytes,
        parts: glb.parts,
        dropped_holes: scene.dropped_holes,
        pockets_left_out: scene.pockets_left_out,
        unread_models: read.failures,
        left_out: left_out_parts(&job.board, &scene),
    })
}

/// The footprints of `board` with no part in `scene`, named as the file
/// names a part.
fn left_out_parts(board: &PcbBoard, scene: &BoardScene3d) -> Vec<String> {
    board
        .footprints
        .iter()
        .enumerate()
        .filter(|(_, footprint)| scene.part(footprint.uuid).is_none())
        .map(|(n, footprint)| part_name(footprint, n))
        .collect()
}
