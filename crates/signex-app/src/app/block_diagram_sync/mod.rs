//! Generate a block diagram from the sheet hierarchy and regenerate it
//! (#2968, mockup row 171): `generate_block_diagram` and
//! `regenerate_block_diagram`. Both read the project's hierarchy off the UI
//! thread (`job`) and write a `.snxblk`, never an open document. Run with
//! operands (an agent, the CLI) the command is answered with its JSON result
//! once the run lands; run by a person (the palette) it goes through the
//! same handler (`command::translator`) and Messages says what it did. A
//! regenerate a person runs lists its changes and applies nothing; the
//! block diagram tab's Re-sync applies them (`Requested { apply: true }`)
//! into the open diagram, as an undo step (`tab_merge`). A run that writes
//! the file holds it as a project write until it lands. The sync check
//! (`check`, #3179) runs the listing regenerate on a copy of an open
//! diagram and only tells its tab what it found.
//! Rules: `docs/architecture/snxblk-format.md`, "Generate and regenerate".

mod check;
#[cfg(test)]
mod check_tests;
mod job;
#[cfg(test)]
mod no_id_tests;
mod operands;
#[cfg(test)]
mod review_tests;
mod settled;
#[cfg(test)]
mod store_tests;
mod tab_merge;
#[cfg(test)]
mod tab_merge_tests;
#[cfg(test)]
pub(crate) mod tests;

pub use check::SyncChecked;
pub(crate) use operands::{generate_block_diagram, regenerate_block_diagram};
pub use tab_merge::TabMerge;

use std::path::PathBuf;

use iced::Task;
use serde_json::Value;
use signex_commands::admission::Subject;
use signex_i18n::{Translatable, ids, t};

use self::job::SyncWrite;
use self::operands::open_in_tab;
use self::settled::WindowRun;
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::command::queries::ReadHold;
use crate::app::handlers::document_files::{FileContent, FileWrite};
use crate::app::{Message, ProjectMsg, Signex};

/// Messages of the generate and regenerate commands.
#[derive(Debug, Clone)]
pub enum BlockDiagramSyncMsg {
    /// A person asked for a generate or a regenerate of the project in view.
    Requested { regenerate: bool, apply: bool },
    /// A run gave a diagram to write: it lands once the file is written.
    Derived(Box<SyncDerived>),
    /// A run landed.
    Synced(Box<SyncLanded>),
    /// A sync check of an open diagram landed (#3179).
    Checked(Box<SyncChecked>),
}

/// A run whose diagram is still to be written, for the subject that asked.
#[derive(Debug, Clone)]
pub struct SyncDerived {
    /// Told once the write landed; with why, when it did not.
    landed: Box<SyncLanded>,
    write: SyncWrite,
    asked_by: Subject,
}

/// A finished run and whom to answer.
#[derive(Debug, Clone)]
pub struct SyncLanded {
    /// The agent or headless caller waiting for the answer; `None` for a
    /// person's run, which Messages answers.
    pub(crate) waiting: Option<WaitingCommand>,
    /// The project file the run read.
    pub(crate) project: PathBuf,
    pub(crate) result: Result<Value, Translatable>,
    /// The `.snxblk` the run held as a project write, released on landing.
    pub(crate) written_to: Option<PathBuf>,
    /// The tab's Re-sync: what it merges into the open diagram.
    pub(crate) merge: Option<TabMerge>,
    /// A person's run and the state it read its project in, until its file is
    /// written: what was written is not made again (#4445).
    pub(crate) window: Option<Box<(WindowRun, ReadHold)>>,
}

/// Write what the run gave through the document store; the run lands with
/// the write's end. One whose project changed since it read starts again. A
/// diagram opened in a tab since the run started is not written under (#4508).
fn write_derived(app: &mut Signex, derived: SyncDerived) -> Task<Message> {
    let SyncDerived {
        mut landed,
        write,
        asked_by,
    } = derived;
    if let Some(again) = settled::made_again(app, &landed) {
        return again;
    }
    landed.window = None;
    let SyncWrite {
        target,
        fold,
        bytes,
        expect,
        overwrites,
    } = write;
    app.begin_file_write(FileWrite {
        path: target.clone(),
        asked_by,
        content: FileContent::Derived {
            bytes,
            expect,
            fold,
        },
        done: Box::new(move |end| {
            if end.is_open_in_tab {
                landed.result = Err(open_in_tab(&target));
            } else if end.landed().is_err() {
                landed.result = Err(SyncWrite::refusal(&target, expect, overwrites, &end));
            }
            Message::Project(ProjectMsg::BlockDiagramSync(BlockDiagramSyncMsg::Synced(
                landed,
            )))
        }),
    })
}

impl Signex {
    pub(crate) fn dispatch_block_diagram_sync_message(
        &mut self,
        msg: BlockDiagramSyncMsg,
    ) -> Task<Message> {
        match msg {
            BlockDiagramSyncMsg::Requested { regenerate, apply } => {
                let diagram = self.block_diagram_tab_in_window(true);
                self.request_block_diagram_sync(diagram, regenerate, apply)
            }
            BlockDiagramSyncMsg::Derived(derived) => write_derived(self, *derived),
            BlockDiagramSyncMsg::Synced(landed) => settled::made_again(self, &landed)
                .unwrap_or_else(|| self.land_block_diagram_sync(*landed)),
            BlockDiagramSyncMsg::Checked(checked) => self.land_sync_check(*checked),
        }
    }

    /// A person's run on the project of `diagram` (the diagram in view, or
    /// the one whose tab asked), else the project in view, through the same
    /// handler an agent runs.
    pub(crate) fn request_block_diagram_sync(
        &mut self,
        diagram: Option<PathBuf>,
        regenerate: bool,
        apply: bool,
    ) -> Task<Message> {
        let project = match &diagram {
            Some(path) => crate::app::block_diagram::project_holding(&self.document_state, path),
            None => self
                .compile_target()
                .and_then(|id| self.document_state.project_by_id(id)),
        }
        .map(|project| project.path.clone());
        let Some(project) = project else {
            let why = Translatable::new(ids::PROJECT_BLOCK_DIAGRAM_NO_PROJECT);
            self.say_block_diagram_refused(&why.render(&self.ui_state.i18n));
            return Task::none();
        };
        let tab = (diagram.as_deref()).and_then(|path| self.open_diagram_view(path));
        let tab = tab.filter(|_| regenerate && apply);
        let listed_from = (tab.filter(|tab| !tab.sync.changes.is_empty()))
            .and_then(|tab| tab.sync.listed_from.clone());
        let run = WindowRun {
            is_merge: tab.is_some(),
            listed_from,
            diagram,
            project,
            regenerate,
            apply,
        };
        settled::start_window_run(self, run)
    }

    fn land_block_diagram_sync(&mut self, landed: SyncLanded) -> Task<Message> {
        let SyncLanded {
            waiting,
            project,
            result,
            written_to,
            merge,
            window: _,
        } = landed;
        if let Some(target) = &written_to {
            self.end_project_write(target);
        }
        // The tab's Re-sync is checked again once it lands (#3179).
        let resynced = merge.as_ref().map(|merge| merge.path.clone());
        if let Some(tab) = (resynced.as_ref()).and_then(|path| self.open_diagram_view_mut(path)) {
            tab.sync.resyncing = false;
        }
        // A merge into the open tab is made before the answer, as it always
        // was, so the mode is met again before it (#3703). A run with no tab
        // wrote the file on its worker and only reports it.
        let turned_away = match (&waiting, &merge, &result) {
            (Some(waiting), Some(_), Ok(_)) => self.turn_away_owed_change(waiting, &project),
            _ => None,
        };
        let merge = merge.filter(|_| turned_away.is_none());
        let result = match (merge, result) {
            (Some(merge), Ok(answer)) => self.merge_into_tab(merge).map(|()| answer),
            (_, result) => result,
        };
        let check = match &resynced {
            Some(path) => self.check_block_diagram_sync(path),
            None => Task::none(),
        };
        let answered = match (turned_away, waiting) {
            (Some(turned_away), _) => turned_away,
            (None, Some(waiting)) => {
                self.finish_completed_command(waiting, &project, move |_| match result {
                    Ok(answer) => CommandOutcome::Answered(answer),
                    Err(reason) => CommandOutcome::Disabled { reason },
                })
            }
            (None, None) => {
                self.say_block_diagram_result(&result);
                Task::none()
            }
        };
        Task::batch([answered, check])
    }

    /// What a person's run did, in Messages.
    fn say_block_diagram_result(&self, result: &Result<Value, Translatable>) {
        let answer = match result {
            Ok(answer) => answer,
            Err(reason) => {
                return self.say_block_diagram_refused(&reason.render(&self.ui_state.i18n));
            }
        };
        let i18n = &self.ui_state.i18n;
        let path = answer["path"].as_str().unwrap_or_default();
        let count = |v: &Value| v.as_u64().unwrap_or(0) as i64;
        let line = match answer["changes"].as_array() {
            None => t!(
                i18n,
                ids::PROJECT_BLOCK_DIAGRAM_GENERATED,
                "path" => path,
                "blocks" => count(&answer["summary"]["blocks"]),
                "connections" => count(&answer["summary"]["connections"])
            ),
            Some(changes) if changes.is_empty() => {
                t!(i18n, ids::PROJECT_BLOCK_DIAGRAM_IN_SYNC, "path" => path)
            }
            Some(changes) => {
                let id = if answer["into_tab"].as_bool() == Some(true) {
                    ids::PROJECT_BLOCK_DIAGRAM_APPLIED_IN_TAB
                } else if answer["written"].as_bool() == Some(true) {
                    ids::PROJECT_BLOCK_DIAGRAM_APPLIED
                } else {
                    ids::PROJECT_BLOCK_DIAGRAM_CHANGES
                };
                t!(i18n, id, "path" => path, "changes" => changes.len() as i64)
            }
        };
        crate::diagnostics::log_info(line.into_string());
        let skipped = answer["skipped"].as_array().map_or(0, Vec::len);
        if skipped > 0 {
            let line = t!(i18n, ids::PROJECT_BLOCK_DIAGRAM_SKIPPED,
                "path" => path, "blocks" => skipped as i64);
            crate::diagnostics::log_info(line.into_string());
        }
    }

    fn say_block_diagram_refused(&self, reason: &str) {
        let line = t!(
            self.ui_state.i18n,
            ids::PROJECT_BLOCK_DIAGRAM_REFUSED,
            "reason" => reason
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}
