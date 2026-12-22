//! Place Design Block (#1667): the content of another sheet file lands on
//! the cursor. Sheet symbols in that file are left out (each names a child
//! file relative to its own sheet), and the Messages panel says how many.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::DesignBlock;
use signex_i18n::ids;
use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::SchematicSheet;

use crate::app::agent::RunFolders;
use crate::app::handlers::paste::PasteSeed;
use crate::app::project_sheets::{ProjectSheetPlan, plan_project_sheets_for};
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
    project: Option<ProjectSheetPlan>,
    /// A headless run's folders: a project sheet outside them refuses the
    /// block whole.
    run: Option<RunFolders>,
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
    let run = read.run.as_ref();
    let seed = (read.project.as_ref()).map(|plan| Arc::new(PasteSeed::read(plan, run)));
    BlockSheet {
        sheet: read_sheet_file(&read.path),
        seed,
    }
}

/// Read the sheet at `path`. Blocking: run it off the UI thread.
fn read_sheet_file(path: &Path) -> Result<Arc<SchematicSheet>, String> {
    match crate::app::project_sheets::load_sheet_file(path) {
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
        let project = (self.block_numbering_reads_project(epoch))
            .then(|| plan_project_sheets_for(&self.document_state, &target));
        let run = self.run_folders().cloned();
        Task::perform(
            async move {
                let read = BlockSheetRead {
                    path: path.clone(),
                    project,
                    run,
                };
                let sheet = crate::io_ports::worker::run_job(move || read_block_sheet(&read))
                    .await
                    .unwrap_or_else(|error| {
                        BlockSheet::failed(format!("the read failed: {error}"))
                    });
                (path, sheet)
            },
            move |(path, sheet)| {
                extras(PlacementExtrasMsg::DesignBlockRead {
                    path,
                    target: target.clone(),
                    epoch,
                    sheet: sheet.sheet,
                    seed: sheet.seed,
                })
            },
        )
    }

    /// Whether a block read asked for at `epoch` also reads the designators
    /// of every project sheet: the numbering in force counts them, or it is
    /// the Reuse Block's read, which numbers Keep unless taken (#3552).
    fn block_numbering_reads_project(&self, epoch: u64) -> bool {
        let mode = (self.interaction_state.paste_designators_override)
            .unwrap_or(self.ui_state.paste_designators);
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
        if let Some(why) = seed.and_then(|seed| seed.outside.as_deref()) {
            self.refuse_paste_outside_run(why);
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
        let block = DesignBlock::from_sheet(
            &sheet,
            self.fragment_grid_mm(),
            &mut crate::app::engine_ids::app_ids(),
        )
        .map_err(|error| format!("{} could not be placed ({error})", path.display()))?
        .ok_or_else(|| format!("{} holds nothing to place", path.display()))?;
        if block.skipped_sheet_symbols > 0 {
            crate::diagnostics::log_info(format!(
                "{WHAT}: {} sheet symbol(s) in {} are not placed; a design block carries parts, wires, labels, text and drawings.",
                block.skipped_sheet_symbols,
                path.display()
            ));
        }
        Ok(block)
    }
}
