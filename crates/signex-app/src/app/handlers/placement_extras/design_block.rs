//! Place Design Block (#1667): the content of another sheet file lands on
//! the cursor. Sheet symbols in that file are left out (each names a child
//! file relative to its own sheet), and the Messages panel says how many.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::DesignBlock;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::SchematicSheet;

use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::engine_ids::app_ids;
use crate::app::handlers::paste::PasteSeed;
use crate::app::project_sheets::{ProjectSheetPlan, plan_project_sheets_for};
use crate::app::projector::log_notice;
use crate::app::state::commands::file_blocks::{design_block, left_out_notice};
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{EditMsg, Message, PlacementExtrasMsg, Signex};

const WHAT: &str = "Place design block";

fn extras(msg: PlacementExtrasMsg) -> Message {
    Message::Edit(EditMsg::Extras(msg))
}

/// What a design block read reads: the block's sheet file and, when the
/// paste numbering counts them, the project's sheets for the designators
/// they use (#3552).
pub(crate) struct BlockSheetRead {
    path: PathBuf,
    /// The project's sheets, and the state of it they are of.
    project: Option<(ProjectSheetPlan, ReadHold)>,
}

/// A block file read for the cursor of the sheet `target`, asked for at
/// `epoch`. One whose numbering counts the project's designators starts once
/// the project is of one state (#4445), any other once `target` is.
struct BlockRead {
    path: PathBuf,
    target: PathBuf,
    epoch: u64,
    counts_project: bool,
}

impl BlockRead {
    fn read(self, project: Option<(ProjectSheetPlan, ReadHold)>) -> Task<Message> {
        let Self {
            path,
            target,
            epoch,
            ..
        } = self;
        let read = BlockSheetRead {
            path: path.clone(),
            project,
        };
        let read = async move {
            crate::io_ports::worker::run_job(move || read_block_sheet(&read))
                .await
                .unwrap_or_else(|error| BlockSheet::failed(format!("the read failed: {error}")))
        };
        Task::perform(read, move |block| {
            extras(PlacementExtrasMsg::DesignBlockRead {
                path,
                target,
                epoch,
                sheet: block.sheet,
                seed: block.seed,
            })
        })
    }
}

impl SettledWork for BlockRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let project = (self.counts_project).then(|| {
            (
                plan_project_sheets_for(&app.document_state, &self.target),
                hold,
            )
        });
        self.read(project)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        crate::diagnostics::log_worded_warning(format!("{WHAT}: {}", why.render_en_us()));
        app.number_reuse_block(self.epoch, false);
        let dropped = app.place_dropped_snippet(self.epoch);
        Task::batch([dropped, app.finish_update()])
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

/// Read the block at `path` again when the project changed since `seed` was
/// read with it. `None`: the read counts, or the cursor it was for is gone.
pub(super) fn read_again(
    app: &mut Signex,
    (path, target, epoch): (&Path, &Path, u64),
    seed: Option<&PasteSeed>,
) -> Option<Task<Message>> {
    let hold = seed?.hold.clone()?;
    let is_wanted =
        epoch == app.interaction_state.placement_epoch && app.sheet_in_view() == Some(target);
    if !is_wanted || hold.holds(&app.document_state) {
        return None;
    }
    let block = BlockRead {
        path: path.to_path_buf(),
        target: target.to_path_buf(),
        epoch,
        counts_project: true,
    };
    Some(app.start_again_settled(hold, Box::new(block)))
}

/// What a design block read found.
pub(crate) struct BlockSheet {
    sheet: Result<Arc<SchematicSheet>, String>,
    seed: Option<Arc<PasteSeed>>,
}

impl BlockSheet {
    /// A read that did not finish: no sheet, no numbers.
    fn failed(why: String) -> Self {
        Self {
            sheet: Err(why),
            seed: None,
        }
    }
}

/// Read the block's sheet and, when asked, the designators of the
/// project's sheets. Blocking: run it off the UI thread.
pub(crate) fn read_block_sheet(read: &BlockSheetRead) -> BlockSheet {
    let seed = (read.project.as_ref()).map(|(plan, hold)| {
        Arc::new(PasteSeed {
            hold: Some(hold.clone()),
            ..PasteSeed::of(&plan.assemble())
        })
    });
    BlockSheet {
        sheet: read_sheet_file(&read.path),
        seed,
    }
}

/// Read the picked sheet at `path`, whatever its name. Blocking: run it off
/// the UI thread.
fn read_sheet_file(path: &Path) -> Result<Arc<SchematicSheet>, String> {
    match crate::app::project_sheets::load_picked_sheet_file(path) {
        Ok(Some(sheet)) => Ok(Arc::new(sheet)),
        Ok(None) => Err(format!("there is no file at {}", path.display())),
        Err(error) => Err(error),
    }
}

impl Signex {
    /// Ask for the sheet file to place.
    pub(super) fn design_block_dialog(&mut self) -> Task<Message> {
        if self.fragment_target(WHAT).is_none() {
            return Task::none();
        }
        self.pick_block_file(ids::FILE_DIALOG_PLACE_DESIGN_BLOCK, None)
    }

    /// Place Snippet without operands (#1283): the same dialog, opened on
    /// the snippets folder of the sheet's project, else of the user's
    /// library. The picked snippet then lands on the cursor as a design
    /// block does.
    pub(super) fn snippet_dialog(&mut self) -> Task<Message> {
        let Some(target) = self.fragment_target("Place snippet") else {
            return Task::none();
        };
        let folder = [ReuseScope::Project, ReuseScope::Library]
            .into_iter()
            .find_map(|scope| self.reuse_root(scope, Some(&target)).ok())
            .map(|root| ReuseKind::Snippet.folder(&root));
        self.pick_block_file(ids::FILE_DIALOG_PLACE_SNIPPET, folder)
    }

    /// A Snippets panel card (#3141): the snippet at `path` read and put on
    /// the cursor, as the dialog's pick is. Gives the placement epoch the
    /// read runs under, or `None` (said in Messages) when no sheet takes it.
    pub(crate) fn read_snippet_for_cursor(
        &mut self,
        path: PathBuf,
    ) -> Option<(u64, Task<Message>)> {
        self.fragment_target("Place snippet")?;
        let epoch = self.interaction_state.placement_epoch;
        Some((epoch, self.read_design_block(Some(path))))
    }

    /// The sheet file dialog of a design block, titled `title`, opened on
    /// `folder` when one is given.
    fn pick_block_file(
        &self,
        title: signex_i18n::MessageId,
        folder: Option<PathBuf>,
    ) -> Task<Message> {
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, title)
            .filter_in(i18n, ids::FILE_FILTER_SCHEMATIC, &["snxsch"])
            .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
        let dialog = match folder {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        };
        Task::perform(dialog.pick_file(), |path| {
            extras(PlacementExtrasMsg::DesignBlockPicked(path))
        })
    }

    /// Read the picked file off the UI thread, for the active sheet.
    pub(super) fn read_design_block(&mut self, path: Option<PathBuf>) -> Task<Message> {
        let Some(path) = path else {
            return Task::none();
        };
        let Some(target) = self.fragment_target(WHAT) else {
            return Task::none();
        };
        let epoch = self.interaction_state.placement_epoch;
        let counts_project = self.block_numbering_reads_project(epoch);
        let read = if counts_project {
            (self.document_state).whole_read_of(&target, ProjectReads::Sheets)
        } else {
            WholeRead::of_document(&target)
        };
        let block = BlockRead {
            path,
            target,
            epoch,
            counts_project,
        };
        self.start_settled(read, Box::new(block))
    }

    /// Whether a block read asked for at `epoch` also reads the designators
    /// of every project sheet: the numbering in force counts them, or it is
    /// the Reuse Block's read, which numbers Keep unless taken (#3552).
    fn block_numbering_reads_project(&self, epoch: u64) -> bool {
        let mode = self
            .document_state
            .settings
            .effective_paste_designators(self.interaction_state.paste_designators_override);
        mode.reads_project() || self.ui_state.snippets.reuse_block_read == Some(epoch)
    }

    /// The file was read: put its content on the cursor, numbered from
    /// `seed` when the read brought the project's designators. Whether it
    /// was put there: a read that went stale or failed puts nothing.
    pub(super) fn design_block_read(
        &mut self,
        path: &Path,
        target: &Path,
        epoch: u64,
        sheet: Result<Arc<SchematicSheet>, String>,
        seed: Option<&PasteSeed>,
    ) -> bool {
        if !self.fragment_read_is_current(target, epoch, WHAT) {
            return false;
        }
        match self.design_block_from(path, sheet) {
            Ok(block) => {
                if let Some(seed) = seed {
                    seed.report_unreadable();
                    self.keep_paste_counters(target.to_path_buf(), seed);
                }
                self.arm_fragment(block.copied, target);
                true
            }
            Err(reason) => {
                crate::diagnostics::log_warning(format!("{WHAT}: {reason}"));
                false
            }
        }
    }

    /// The design block in `sheet`, read from `path`, or why there is none.
    /// Says in the Messages panel what was left out.
    pub(crate) fn design_block_from(
        &self,
        path: &Path,
        sheet: Result<Arc<SchematicSheet>, String>,
    ) -> Result<DesignBlock, String> {
        let sheet =
            sheet.map_err(|error| format!("{} could not be read ({error})", path.display()))?;
        let grid_mm = self.fragment_grid_mm();
        let block = design_block(path, &sheet, grid_mm, &mut app_ids())?;
        if let Some(left_out) = left_out_notice(path, block.skipped_sheet_symbols) {
            log_notice(&self.ui_state.i18n, &left_out);
        }
        Ok(block)
    }
}
