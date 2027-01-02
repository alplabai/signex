//! The board STEP export (#2488): ask where to save, make the model off the
//! update thread (reading the parts' models from their libraries and
//! running the MCAD kernel both take a while), then write it through the
//! export write path. While the model is made, the status bar shows how
//! far it is and a click there cancels it (#2498); one export runs at a
//! time.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc;
use signex_i18n::{Translatable, ids};
use signex_renderer::board3d::{
    BoardStep, BoardStepInput, BuildStage, BuildWatch, StepHeader, StepSchema, Unwatched,
    board_step_watched,
};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::BoardOutputMsg;
use crate::app::handlers::board_3d::read_models;
use crate::app::handlers::menu::export::command_file::{MadeFile, OwedExport};
use crate::app::handlers::menu::export::write::CommandTarget;
use crate::app::notebook_project::because;
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::SavePick;

/// Progress messages queued before one is dropped; progress is display
/// only, the result is never dropped.
const PROGRESS_QUEUE: usize = 16;

/// A made STEP model, and the parts' models that could not be read (each
/// drawn as its plain body instead): the source as text, and why.
#[derive(Debug, PartialEq)]
pub struct BoardStepBuilt {
    pub step: BoardStep,
    pub unread_models: Vec<(String, String)>,
}

/// The board STEP export in flight.
pub struct StepExportRun {
    pub board: PathBuf,
    /// Where the file goes.
    pub path: PathBuf,
    /// Set by a click on the status bar; the worker stops at its next step
    /// and nothing is written.
    pub cancel: Arc<AtomicBool>,
    /// How far the model is, 0 to 100.
    pub percent: u8,
    /// Whose file it is.
    pub(super) target: StepTarget,
}

/// Whose file a STEP export makes.
pub(super) enum StepTarget {
    /// The one picked in the save dialog.
    Picked(SavePick),
    /// A command's, decided when it started, with the answer it owes.
    Command {
        target: Box<CommandTarget>,
        owed: Box<OwedExport>,
    },
}

impl StepExportRun {
    /// Whether a cancel was asked for.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// What the model is made from, taken in `update` and moved to the
/// blocking task.
pub(super) struct StepJob {
    board: PcbBoard,
    context: StepContext,
}

/// What a STEP model is made from besides the board: where the parts'
/// models are read from, the schema, the file header and whether the vias
/// are cut. Taken in `update`; Fabrication Outputs (#2489) makes its model
/// with it on its worker.
pub(crate) struct StepContext {
    sources: Vec<FootprintSourceRef>,
    open_libraries: Vec<(Uuid, PathBuf)>,
    schema: StepSchema,
    header: StepHeader,
    product: String,
    include_vias: bool,
    /// Hears the kernel's progress and can stop it (#2498); `None` leaves
    /// the model unwatched.
    watch: Option<Box<dyn BuildWatch + Send>>,
}

impl StepContext {
    /// The context with `watch` hearing the model's progress and able to
    /// stop it: Fabrication Outputs' Generate (#2498).
    pub(crate) fn watched_by(mut self, watch: Box<dyn BuildWatch + Send>) -> Self {
        self.watch = Some(watch);
        self
    }

    /// The context with the via drills cut into the board body, or left
    /// out (#2498); left out is the default.
    pub(crate) fn with_vias(mut self, include_vias: bool) -> Self {
        self.include_vias = include_vias;
        self
    }

    /// Whether the via drills are cut into the board body (for tests).
    #[cfg(test)]
    pub(crate) fn includes_vias(&self) -> bool {
        self.include_vias
    }
}

fn start_board_step(
    app: &mut Signex,
    board: PathBuf,
    path: PathBuf,
    job: StepJob,
    target: StepTarget,
) -> Task<Message> {
    let cancel = Arc::new(AtomicBool::new(false));
    app.ui_state.board_output.step_export = Some(StepExportRun {
        board: board.clone(),
        path: path.clone(),
        cancel: cancel.clone(),
        percent: 0,
        target,
    });
    let stream = iced::stream::channel(PROGRESS_QUEUE, async move |mut out| {
        let progress = out.clone();
        let worker = crate::io_ports::worker::run_job(move || {
            let mut watch = StepWatch {
                cancel,
                progress,
                last: None,
            };
            make_board_step(job, &mut watch)
        });
        let built = worker
            .await
            .unwrap_or_else(|e| Err(format!("the STEP build stopped: {e}")));
        out.send(Message::from(BoardOutputMsg::StepBuilt {
            board,
            path,
            built,
        }))
        .await
        .ignore("the runtime stopped listening; nothing is left to tell");
    });
    Task::run(stream, |message| message)
}

fn end_step_target(app: &mut Signex, target: StepTarget, reason: Translatable) -> Task<Message> {
    match target {
        StepTarget::Picked(_) => Task::none(),
        StepTarget::Command { owed, .. } => app.refuse_owed_export(*owed, reason),
    }
}

impl Signex {
    /// The save dialog for the STEP model of the board in view.
    pub(super) fn request_board_step(&mut self) -> Task<Message> {
        let Some((board, _)) = self.board_in_view() else {
            self.explain_no_board();
            return Task::none();
        };
        let target = self.save_target(Some(&board));
        let picker = self.ui_state.io.picker.clone();
        let i18n = self.ui_state.i18n.clone();
        let file_name = target.file_name("board", "", "step");
        Task::perform(
            async move {
                target
                    .dialog(
                        picker
                            .dialog()
                            .title_in(&i18n, ids::BOARD_STEP_EXPORT_TITLE),
                    )
                    .await
                    .filter_in(&i18n, ids::FILE_FILTER_STEP_EXT, &["step", "stp"])
                    .set_file_name(file_name)
                    .save_file()
                    .await
            },
            move |path| match path {
                Some(path) => Message::from(BoardOutputMsg::StepPathChosen { board, path }),
                None => Message::noop(),
            },
        )
    }

    /// Make the STEP model of the open board at `board`, as it is now, for
    /// the picked `path`. Refused while another STEP export runs.
    pub(super) fn build_board_step(
        &mut self,
        board: &Path,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        if self.ui_state.board_output.step_export.is_some() {
            let line = signex_i18n::t!(self.ui_state.i18n, ids::BOARD_STEP_RUNNING);
            crate::diagnostics::log_warning(line.into_string());
            return Task::none();
        }
        // The dialog's file takes the default schema and no via cuts.
        let Some(job) = self.board_step_job(board, &path, StepSchema::default(), false) else {
            self.refuse_board_gone(board);
            return Task::none();
        };
        let target = StepTarget::Picked(path.clone());
        self.start_board_step(board.to_path_buf(), path.into_path(), job, target)
    }

    /// Make the model of `job` off the update thread for `path`, written as
    /// `target` says; its progress comes back as `StepProgressed` and the
    /// model as `StepBuilt`. The caller has checked no STEP export runs.
    pub(super) fn start_board_step(
        &mut self,
        board: PathBuf,
        path: PathBuf,
        job: StepJob,
        target: StepTarget,
    ) -> Task<Message> {
        start_board_step(self, board, path, job, target)
    }

    /// The export in flight reached `percent`.
    pub(super) fn step_export_progressed(&mut self, percent: u8) {
        if let Some(run) = self.ui_state.board_output.step_export.as_mut() {
            run.percent = percent.min(100);
        }
    }

    /// Ask the export in flight to stop; its `StepBuilt` still arrives and
    /// ends the run, writing nothing.
    pub(super) fn cancel_board_step(&mut self) {
        if let Some(run) = &self.ui_state.board_output.step_export {
            run.cancel.store(true, Ordering::Relaxed);
            log::info!("STEP export: cancelling {}", run.path.display());
        }
    }

    /// The inputs of the STEP model of the open board at `board`; `None`
    /// when it is not open.
    pub(super) fn board_step_job(
        &self,
        board: &Path,
        path: &Path,
        schema: StepSchema,
        include_vias: bool,
    ) -> Option<StepJob> {
        let pcb = self.document_state.pcb_board(board)?.clone();
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let context = self
            .step_context(&pcb, file_name, super::file_title(board), schema)
            .with_vias(include_vias);
        Some(StepJob {
            board: pcb,
            context,
        })
    }

    /// What the STEP model of `pcb` is made from besides the board, for a
    /// file named `file_name` whose product is `product`; the vias are left
    /// out unless [`StepContext::with_vias`] says otherwise.
    pub(crate) fn step_context(
        &self,
        pcb: &PcbBoard,
        file_name: String,
        product: String,
        schema: StepSchema,
    ) -> StepContext {
        let mut seen = HashSet::new();
        let sources: Vec<FootprintSourceRef> = pcb
            .footprints
            .iter()
            .filter_map(|f| f.library_ref.clone())
            .filter(|source| seen.insert(source.clone()))
            .collect();
        let open_libraries = self
            .library
            .open_libraries
            .iter()
            .map(|l| (l.library_id, l.root.clone()))
            .collect();
        StepContext {
            sources,
            open_libraries,
            schema,
            header: StepHeader {
                file_name,
                timestamp: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                system: format!("Signex {}", env!("CARGO_PKG_VERSION")),
            },
            product,
            include_vias: false,
            watch: None,
        }
    }

    /// Write a made STEP model to `path`, or say why it could not be made.
    /// The export in flight for `path` ends here; when it was cancelled, or
    /// none is in flight, nothing is written, whatever came back.
    pub(super) fn write_board_step(
        &mut self,
        board: &Path,
        path: PathBuf,
        built: Result<Arc<BoardStepBuilt>, String>,
    ) -> Task<Message> {
        let Some(run) = self.end_step_run(&path) else {
            return Task::none();
        };
        if run.is_cancelled() {
            let name = super::file_title(board);
            let line = signex_i18n::t!(
                self.ui_state.i18n,
                ids::BOARD_STEP_CANCELLED,
                "board" => name.as_str()
            );
            crate::diagnostics::log_info(line.into_string());
            let reason = Translatable::new(ids::BOARD_STEP_CANCELLED).arg("board", name);
            return self.end_step_target(run.target, reason);
        }
        let built = match built {
            Ok(built) => built,
            Err(why) => {
                let reason = Translatable::new(ids::BOARD_STEP_FAILED).arg("why", why);
                self.report_export_failure(reason.clone());
                return self.end_step_target(run.target, reason);
            }
        };
        let mut warnings = step_warnings(&built);
        let pockets = built.step.pockets_left_out;
        if pockets > 0 {
            let line = signex_i18n::t!(
                self.ui_state.i18n,
                ids::FAB_OUTPUTS_NOTE_POCKETS,
                "count" => pockets
            );
            warnings.push(line.into_string());
        }
        let log = format!(
            "Wrote {} (STEP model of {}, {} part(s), {} bytes)",
            path.display(),
            super::file_title(board),
            built.step.parts,
            built.step.bytes.len()
        );
        let bytes = Arc::try_unwrap(built)
            .map(|built| built.step.bytes)
            .unwrap_or_else(|shared| shared.step.bytes.clone());
        let (target, owed) = match run.target {
            StepTarget::Picked(pick) => {
                return self.write_export(pick, bytes, "STEP", log, None, warnings);
            }
            StepTarget::Command { target, owed } => (*target, *owed),
        };
        // What the caller may do can have changed while the model was made.
        if let Some(turned_away) = self.turn_away_owed_change(owed.waiting(), board) {
            return turned_away;
        }
        // The rename may have started while the model was made.
        if let Err(why) = self.refuse_while_project_moves(&path, "export to") {
            return self.refuse_owed_export(owed, because(why.to_string()));
        }
        let made = MadeFile {
            what: "STEP",
            bytes,
            success_log: log,
            warnings,
        };
        self.write_owed_to(owed, target, made)
    }

    /// The export made no file: refuse the command that asked, if one did.
    fn end_step_target(&mut self, target: StepTarget, reason: Translatable) -> Task<Message> {
        end_step_target(self, target, reason)
    }

    /// Ends the export in flight for `path` and returns it.
    fn end_step_run(&mut self, path: &Path) -> Option<StepExportRun> {
        self.ui_state
            .board_output
            .step_export
            .take_if(|run| run.path == path)
    }
}

/// Hears the kernel's progress on the worker: sends the overall percent
/// when it moves, and stops the work once the run is cancelled.
struct StepWatch {
    cancel: Arc<AtomicBool>,
    progress: mpsc::Sender<Message>,
    last: Option<u8>,
}

impl BuildWatch for StepWatch {
    fn progressed(&mut self, stage: BuildStage, done: usize, total: usize) {
        let percent = overall_percent(stage, done, total);
        if self.last == Some(percent) {
            return;
        }
        self.last = Some(percent);
        self.progress
            .try_send(Message::from(BoardOutputMsg::StepProgressed(percent)))
            .ignore("progress is display only; a full queue skips an update");
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// The whole export's percent: the board body is the first half, the
/// file's faces the second.
pub(crate) fn overall_percent(stage: BuildStage, done: usize, total: usize) -> u8 {
    let part = if total == 0 {
        1.0
    } else {
        done.min(total) as f64 / total as f64
    };
    let start = match stage {
        BuildStage::Body => 0.0,
        BuildStage::StepFaces => 50.0,
    };
    (start + 50.0 * part).round().clamp(0.0, 100.0) as u8
}

/// Read the parts' models and make the STEP model. Blocking: IO and kernel
/// work.
fn make_board_step(
    job: StepJob,
    watch: &mut dyn BuildWatch,
) -> Result<Arc<BoardStepBuilt>, String> {
    make_step_watched(&job.board, job.context, watch).map(Arc::new)
}

/// Read the parts' models named in `context` and make the STEP model of
/// `board`. Blocking: IO and kernel work.
pub(crate) fn make_step_of(
    board: &PcbBoard,
    context: StepContext,
) -> Result<BoardStepBuilt, String> {
    make_step_watched(board, context, &mut Unwatched)
}

/// [`make_step_of`], `watch` hearing the kernel's progress and able to stop
/// it; a watch the context carries ([`StepContext::watched_by`]) hears it
/// instead.
fn make_step_watched(
    board: &PcbBoard,
    mut context: StepContext,
    watch: &mut dyn BuildWatch,
) -> Result<BoardStepBuilt, String> {
    let mut own = context.watch.take();
    let watch: &mut dyn BuildWatch = match own.as_mut() {
        Some(own) => own.as_mut(),
        None => watch,
    };
    let read = read_models(&context.sources, &context.open_libraries);
    let models: HashMap<_, _> = read.models.into_iter().collect();
    let step = board_step_watched(
        &BoardStepInput {
            board,
            models: &models,
            schema: context.schema,
            header: context.header,
            product: context.product,
            include_vias: context.include_vias,
        },
        watch,
    )
    .map_err(|e| e.to_string())?;
    Ok(BoardStepBuilt {
        step,
        unread_models: read.failures,
    })
}

/// What a made STEP model warns of: holes left out and models not read.
pub(super) fn step_warnings(built: &BoardStepBuilt) -> Vec<String> {
    let dropped = built.step.dropped_holes;
    let holes = (dropped > 0).then(|| {
        format!(
            "STEP export: {dropped} hole(s) left out of the board body, each meets a hole cut before it or is a cutout crossing the board outline"
        )
    });
    let unread = built.unread_models.iter().map(|(source, why)| {
        format!(
            "STEP export: the model of {source} could not be read ({why}); its plain body is used"
        )
    });
    holes.into_iter().chain(unread).collect()
}
