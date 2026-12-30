//! A command that names a diagram not open yet opens it on demand: the
//! file is read off the update thread, the diagram is held (no tab, so the
//! person's view does not move; File ▸ Open shows it with the edits) and the
//! command runs again when the read lands, as the caller that sent it
//! (`Deferred`). A read that fails answers the command with why. A person's
//! own surfaces never come here: they act on a diagram in view.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{I18n, Translatable, ids};

use super::io::{DiagramFile, read_diagram_file};
use super::{BlockDiagramMsg, FileFailure, file_name};
use crate::app::agent::WaitingCommand;
use crate::app::command::queries::run_core_query;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::state::queries::core_query;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The command that waits for the read, and how it was sent.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandRerun {
    pub(crate) waiting: WaitingCommand,
    /// Whether it came over the agent socket.
    pub(crate) serving: bool,
}

type Ran = (CommandOutcome, Task<Message>);

impl Signex {
    /// The diagram `args` names when it is in a project's folder but not
    /// open, for a caller other than the person's own surfaces.
    fn diagram_to_open(&self, args: &CommandArgs) -> Option<PathBuf> {
        diagram_to_open(self, args)
    }

    /// Read the diagram `args` names first when it is not open: the
    /// command `id` runs when the read lands. `None` when it is open (or
    /// names none), so the command runs now.
    pub(crate) fn open_diagram_first(&mut self, id: &str, args: &CommandArgs) -> Option<Ran> {
        open_diagram_first(self, id, args)
    }

    /// The read a command waited for landed: hold the diagram and run the
    /// command, or answer it with why the file did not read. A diagram
    /// opened meanwhile (a tab, an earlier command) is kept as it is.
    pub(super) fn block_diagram_read_for_command(
        &mut self,
        path: PathBuf,
        result: Result<Box<DiagramFile>, FileFailure>,
        rerun: CommandRerun,
    ) -> Task<Message> {
        block_diagram_read_for_command(self, path, result, rerun)
    }
}

fn diagram_to_open(app: &Signex, args: &CommandArgs) -> Option<PathBuf> {
    if args.context.from_view {
        return None;
    }
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return None;
    };
    let entry = app.resolve_document_target(target).ok()?;
    let path = entry
        .path
        .filter(|_| entry.kind == DocumentKind::BlockDiagram)?;
    let diagrams = &app.document_state.block_diagrams;
    (!diagrams.editors.contains_key(&path)).then_some(path)
}

fn open_diagram_first(app: &mut Signex, id: &str, args: &CommandArgs) -> Option<Ran> {
    let path = app.diagram_to_open(args)?;
    let command = AppCommandId::new(id).ok()?;
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let rerun = CommandRerun {
        waiting,
        serving: app.agent.serving,
    };
    let read_path = path.clone();
    let task = Task::perform(
        on_blocking_pool(move || Ok(read_diagram_file(&read_path))),
        move |result| {
            Message::BlockDiagram(BlockDiagramMsg::ReadForCommand {
                path: path.clone(),
                result: result.unwrap_or_else(|died| Err(FileFailure::Failed(died))),
                rerun: Box::new(rerun.clone()),
            })
        },
    );
    Some((CommandOutcome::Deferred { ticket }, task))
}

fn block_diagram_read_for_command(
    app: &mut Signex,
    path: PathBuf,
    result: Result<Box<DiagramFile>, FileFailure>,
    rerun: CommandRerun,
) -> Task<Message> {
    let CommandRerun { waiting, serving } = rerun;
    let file = match result {
        Ok(file) => file,
        Err(failure) => {
            let reason = unread(&path, &failure, &app.ui_state.i18n);
            return app.finish_completed_command(waiting, &path, move |_| {
                CommandOutcome::Disabled { reason }
            });
        }
    };
    app.hold_read_diagram(&path, *file);
    app.refresh_panel_ctx();
    if let Some(query) = core_query(waiting.command.as_str()) {
        let (command, args) = (waiting.command.clone(), waiting.args.clone());
        return app.finish_completed_command(waiting, &path, move |app| {
            run_core_query(app, &command, query, &args).0
        });
    }
    let WaitingCommand {
        ticket,
        command,
        args,
        origin,
    } = waiting;
    app.rerun_after_read(ticket, &command, &args, &path, origin, serving)
}

/// Why the file named did not open, for the command's answer.
pub(super) fn unread(path: &Path, failure: &FileFailure, i18n: &I18n) -> Translatable {
    Translatable::new(ids::BLOCK_DIAGRAM_READ_FOR_COMMAND_FAILED)
        .arg("file", file_name(path))
        .arg("reason", super::io::failure_text(failure, i18n))
}
