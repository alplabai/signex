//! Carries out the step the core came to for a save (`state/save_step.rs`):
//! one way for a sheet, a board and a project.

use std::path::Path;

use anyhow::Result;
use iced::Task;

use super::save_port::{StoreSave, no_store, save_queued, save_waits_for_bind, verify_after_lost};
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::state::{LeftFolders, SaveRequest, SaveStep};
use crate::app::{Message, Signex};

/// Run `step` of the save of `target`; `write` begins the write of its kind.
pub(super) fn carry_out<W>(
    app: &mut Signex,
    target: &Path,
    step: SaveStep<W>,
    write: impl FnOnce(&mut Signex, W) -> Result<Task<Message>>,
) -> Result<Task<Message>> {
    match step {
        SaveStep::AsksTheFolder => Ok(app.probe_dir_case_if_unknown(target)),
        SaveStep::NothingToWrite => Ok(Task::none()),
        SaveStep::Queued => Ok(save_queued(target)),
        SaveStep::WaitsForBind => Ok(save_waits_for_bind(target)),
        SaveStep::ReadFirst(save) => {
            let ports = app.effect_ports.clone().ok_or_else(no_store)?;
            verify_after_lost(target, StoreSave::new(ports, *save))
        }
        SaveStep::Write(planned) => write(app, *planned),
    }
}

/// The folders a rename left on the disk, for the files of `request`.
pub(super) fn left_folders(app: &Signex, request: &SaveRequest) -> LeftFolders {
    LeftFolders {
        source: folder_moved_away(app, request.source()).cloned(),
        target: folder_moved_away(app, &request.target).cloned(),
    }
}
