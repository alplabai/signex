//! The measurement commands (mockup row 199, `docs/COMMANDS.md`). Each
//! names the project with `document` (the project file, or any document
//! of it). The reads (`notebook_measurements`, `notebook_timeline`,
//! `notebook_attachments`) are queries; `export_notebook_timeline`,
//! `mark_notebook_attachment_valid` and `attach_notebook_file` write a
//! file. Every one reads the notebook off the UI thread and is answered
//! when it lands ([`CommandOutcome::Deferred`]). Refusals are catalog
//! lines (`notebook_tab.ftl`, "Commands").

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_notebook::edit::StaleTarget;
use signex_notebook::{BlockId, Reference};

use super::design::DesignInputs;
use super::job::{Ask, ExportFile, Job, NotebookRead, TabEdit, UnwrittenExport, run};
use crate::app::agent::{AgentMsg, WaitingCommand};
use crate::app::command::queries::{Writes, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::command_export::CommandRoute;
use crate::app::handlers::document_files::{PageLanded, PageRefused, begin_command_writes};
use crate::app::notebook_project::{
    because, export_target, needs_operand, overwrite, refusal, target_refusal,
};
use crate::app::project_sheets::open_sheets_snapshot;
use crate::app::state::ProjectId;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.trim()).filter(|t| !t.is_empty()),
        _ => None,
    }
}

fn naming(id: signex_i18n::MessageId, command: &str) -> Translatable {
    Translatable::new(id).arg("command", command.to_string())
}

fn path(args: &CommandArgs, id: &str) -> Result<PathBuf, Translatable> {
    match args.operand("path") {
        Some(OperandValue::Path(path)) => Ok(PathBuf::from(path)),
        _ => Err(needs_operand(id, "path")),
    }
}

/// The one target `net`, `part` or `pin` names (`pin` as `U3.3`).
pub(crate) fn target_of(args: &CommandArgs, id: &str) -> Result<Reference, Translatable> {
    match targets_of(args, id)?.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(naming(ids::NOTEBOOK_TAB_CMD_NEEDS_TARGET, id)),
        _ => Err(naming(ids::NOTEBOOK_TAB_CMD_ONE_TARGET, id)),
    }
}

/// Every target `net`, `part` and `pin` name (each optional).
fn targets_of(args: &CommandArgs, id: &str) -> Result<Vec<Reference>, Translatable> {
    let mut found = Vec::new();
    if let Some(net) = text(args, "net") {
        found.push(Reference::Net(net.to_string()));
    }
    if let Some(part) = text(args, "part") {
        found.push(Reference::Component(part.to_string()));
    }
    if let Some(pin) = text(args, "pin") {
        let pin = Reference::dotted_pin(pin).ok_or_else(|| {
            naming(ids::NOTEBOOK_TAB_CMD_BAD_PIN, id).arg("value", pin.to_string())
        })?;
        found.push(pin);
    }
    Ok(found)
}

fn timeline_of(args: &CommandArgs, id: &str) -> Result<(Reference, Option<String>), Translatable> {
    let quantity = text(args, "quantity").map(str::to_string);
    Ok((target_of(args, id)?, quantity))
}

/// `notebook_measurements`, `notebook_timeline`, `notebook_attachments`.
pub(crate) fn query(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    let id = command.as_str();
    let ask = match id {
        "notebook_measurements" => Ok(Ask::Measurements),
        "notebook_attachments" => Ok(Ask::Attachments),
        _ => timeline_of(args, id).map(|(reference, quantity)| Ask::Timeline {
            reference,
            quantity,
        }),
    };
    start(app, command, args, ask)
}

/// `export_notebook_timeline document=<project> (net=|part=|pin=)
/// [quantity=] path=<file.csv>`.
pub(crate) fn export_notebook_timeline(app: &mut Signex, args: &CommandArgs) -> Ran {
    let reads = (ProjectReads::Sheets, Writes::Later);
    export_settled(app, "export_notebook_timeline", args, reads, start_timeline)
}

fn start_timeline(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = "export_notebook_timeline";
    let ask = timeline_of(args, id).and_then(|(reference, quantity)| {
        Ok(Ask::ExportTimeline {
            reference,
            quantity,
            path: path(args, id)?,
            replace: overwrite(args),
        })
    });
    start_by_id(app, id, args, ask)
}

/// `notebook_timing_svg document=<project> label=<block> [path=<file.svg>]`
/// (#3522): the timing block's SVG in the answer, or written to `path`.
pub(crate) fn notebook_timing_svg(app: &mut Signex, args: &CommandArgs) -> Ran {
    if args.operand("path").is_none() {
        return start_timing_svg(app, args);
    }
    let reads = (ProjectReads::Sheets, Writes::Later);
    export_settled(app, "notebook_timing_svg", args, reads, start_timing_svg)
}

fn start_timing_svg(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = "notebook_timing_svg";
    let ask = match text(args, "label") {
        Some(label) => Ok(Ask::TimingSvg {
            label: label.to_string(),
            path: path(args, id).ok(),
        }),
        None => Err(needs_operand(id, "label")),
    };
    start_by_id(app, id, args, ask)
}

/// `mark_notebook_attachment_valid document=<project> (file=<attachment> |
/// id=<MEAS-..>)`: Mark still valid.
pub(crate) fn mark_notebook_attachment_valid(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = "mark_notebook_attachment_valid";
    let ask = match (text(args, "file"), text(args, "id")) {
        (Some(file), None) => Ok(Ask::MarkValid(StaleTarget::Attachment(file.to_string()))),
        (None, Some(reading)) => BlockId::parse(reading)
            .map(|block| Ask::MarkValid(StaleTarget::Reading(block)))
            .ok_or_else(|| {
                naming(ids::NOTEBOOK_TAB_CMD_BAD_READING, id).arg("value", reading.to_string())
            }),
        _ => Err(naming(ids::NOTEBOOK_TAB_CMD_NEEDS_FILE_OR_ID, id)),
    };
    start_by_id(app, id, args, ask)
}

/// `attach_notebook_file document=<project> path=<file> [kind=<folder>]
/// [text=<caption>] [net=] [part=] [pin=]`: the file copied into
/// `notebook/attachments/` and its figure added to the notebook.
pub(crate) fn attach_notebook_file(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = "attach_notebook_file";
    let ask = path(args, id).and_then(|from| {
        Ok(Ask::Attach {
            from,
            folder: text(args, "kind").map(str::to_string),
            caption: text(args, "text").unwrap_or_default().to_string(),
            targets: targets_of(args, id)?,
        })
    });
    start_by_id(app, id, args, ask)
}

fn start_by_id(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    ask: Result<Ask, Translatable>,
) -> Ran {
    match AppCommandId::new(id) {
        Ok(command) => start(app, &command, args, ask),
        Err(reason) => refusal(because(reason)),
    }
}

/// Run `ask` for the project `args` names off the UI thread; the caller is
/// answered when it lands.
fn start(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    ask: Result<Ask, Translatable>,
) -> Ran {
    let ask = match ask {
        Ok(ask) => ask,
        Err(reason) => return refusal(reason),
    };
    let waiting = app.wait_for_command(command, args);
    let (project, project_id, job, route) = match app.notebook_job(&waiting, args, ask) {
        Ok(found) => found,
        Err(reason) => return refusal(target_refusal(args, reason)),
    };
    let ticket = waiting.ticket;
    let task = Task::perform(
        async move {
            let read = async {
                // ast-grep-ignore: no-raw-blocking-spawn (job::run does file IO itself; census edit rule)
                tokio::task::spawn_blocking(move || run(job))
                    .await
                    .map_err(|e| {
                        Translatable::new(ids::NOTEBOOK_TAB_CMD_READ_STOPPED)
                            .arg("why", e.to_string())
                    })
                    .and_then(|done| done)
            };
            match read.await {
                Ok((done, export)) => (Ok(done), export.zip(route)),
                Err(reason) => (Err(reason), None),
            }
        },
        move |(answer, export)| {
            Message::Agent(AgentMsg::NotebookRead(Box::new(NotebookRead {
                waiting,
                project,
                project_id,
                answer: Arc::new(answer),
                unwritten: UnwrittenExport::new(export),
                is_exported: false,
            })))
        },
    );
    (CommandOutcome::Deferred { ticket }, task)
}

/// Write the `export` that `read` made, or make it again when the project
/// changed since (#4445); `read` lands once more when it is written.
fn write_export(
    app: &mut Signex,
    read: NotebookRead,
    (export, route): (ExportFile, CommandRoute),
) -> Task<Message> {
    if let Some(goes_on) = app.read_again_if_changed(read.waiting.ticket) {
        return goes_on;
    }
    // The mode may have changed while the file was made (#3703).
    if let Some(turned_away) = app.turn_away_owed_change(&read.waiting, &read.project) {
        return turned_away;
    }
    Task::perform(export.write(route), move |written| {
        let read = match written {
            Ok(()) => NotebookRead {
                is_exported: true,
                ..read
            },
            Err(reason) => NotebookRead {
                answer: Arc::new(Err(reason)),
                ..read
            },
        };
        Message::Agent(AgentMsg::NotebookRead(Box::new(read)))
    })
}

impl Signex {
    /// The project file `args` names and the job for it, captured here: the
    /// project folder, the open sheets and the notebook file as its tab
    /// holds it; and how the file an export writes lands, `None` when `ask`
    /// writes none. Refused when `document` names no open project, or an
    /// export path is not one it writes.
    fn notebook_job(
        &self,
        waiting: &WaitingCommand,
        args: &CommandArgs,
        ask: Ask,
    ) -> Result<(PathBuf, ProjectId, Job, Option<CommandRoute>), Translatable> {
        let project = self.notebook_project_named(waiting.command.as_str(), args)?;
        let project_id = project.id;
        let confine = self.read_confinement(project.dir());
        let design = DesignInputs::of(project, open_sheets_snapshot(&self.document_state))
            .map(|design| design.confined(confine.clone()));
        let mut ask = ask;
        let route = match &mut ask {
            Ask::ExportTimeline { path, .. } => {
                *path = export_target(project.dir(), path, "csv", overwrite(args))?;
                Some(self.admit_command_file(waiting, path, None))
            }
            // #3522: a timing block's SVG replaces the file `path` names; it
            // is still an `.svg`, never a Signex document or a reserved
            // place.
            Ask::TimingSvg {
                path: Some(path), ..
            } => {
                *path = crate::app::notebook_project::export_path(project.dir(), path, "svg")?;
                Some(self.admit_command_file(waiting, path, confine.as_deref()))
            }
            _ => None,
        };
        let job = Job {
            ask,
            project_dir: project.dir().to_path_buf(),
            design,
            held: self.notebook_tab_file_text(project_id),
            confine,
            plans_writes: self.effect_ports.is_some(),
        };
        Ok((project.path.clone(), project_id, job, route))
    }

    /// Make `edit` on the notebook file text the tab holds now, through the
    /// editor's history (#3019).
    fn apply_notebook_tab_edit(
        &mut self,
        id: ProjectId,
        edit: &TabEdit,
    ) -> Result<Task<Message>, Translatable> {
        let doc = self
            .document_state
            .notebooks
            .get(&id)
            .ok_or_else(|| Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN))?;
        let text = edit.apply(doc)?;
        self.replace_notebook_tab_file_text(id, &text)
    }

    /// A measurement command's work landed: the files it leaves are written
    /// through the document store ([`notebook_files_written`] goes on from
    /// there), an edit of the notebook file the tab holds goes into the tab
    /// (written on Save); then the caller is answered.
    pub(crate) fn handle_notebook_read(&mut self, read: NotebookRead) -> Task<Message> {
        handle_notebook_read(self, read)
    }
}

fn handle_notebook_read(app: &mut Signex, read: NotebookRead) -> Task<Message> {
    if let Some(export) = read.unwritten.take() {
        return write_export(app, read, export);
    }
    // What is changed before the answer meets the mode again (#3703).
    let edits = read.answer.as_ref().as_ref().ok().map(|done| &done.edits);
    let changes = edits.is_some_and(|edits| edits.tab.is_some() || !edits.writes.is_empty());
    if changes && let Some(turned_away) = app.turn_away_owed_change(&read.waiting, &read.project) {
        return turned_away;
    }
    let files = edits.map_or_else(Vec::new, |edits| edits.writes.clone());
    if files.is_empty() {
        let is_written = read.is_exported;
        return answer_notebook_read(app, read, is_written);
    }
    let asked_by = app.subject_of(&read.waiting.origin);
    let landed = PageLanded::Command(Box::new(read.clone()));
    begin_command_writes(app, files, &asked_by, landed)
        .unwrap_or_else(|error| notebook_files_refused(app, read, format!("{error:#}")))
}

/// The document store answered the files `read` left, or lost one: its
/// caller gets the answer once every file is written, else why not.
pub(crate) fn notebook_files_written(
    app: &mut Signex,
    read: NotebookRead,
    result: Result<(), PageRefused>,
) -> Task<Message> {
    if let Err(refused) = result {
        let why = naming_written(refused.why, &refused.written);
        return notebook_files_refused(app, read, why);
    }
    let edits_tab = matches!(read.answer.as_ref(), Ok(done) if done.edits.tab.is_some());
    if edits_tab && let Some(turned_away) = app.turn_away_owed_change(&read.waiting, &read.project)
    {
        return turned_away;
    }
    answer_notebook_read(app, read, true)
}

/// `why` a command was refused, naming the files it had `written`, which
/// stay: the attachment's copy when its figure was not added.
fn naming_written(why: String, written: &[PathBuf]) -> String {
    written.iter().fold(why, |why, path| {
        format!("{why}; {} was already written and stays", path.display())
    })
}

fn notebook_files_refused(app: &mut Signex, read: NotebookRead, why: String) -> Task<Message> {
    let outcome = CommandOutcome::Disabled {
        reason: because(why),
    };
    app.finish_completed_command(read.waiting, &read.project, |_| outcome)
}

/// Make the tab edit `read` holds, then answer its caller; `is_written`: its
/// files were written, which is reported also after the session ended.
fn answer_notebook_read(app: &mut Signex, read: NotebookRead, is_written: bool) -> Task<Message> {
    let NotebookRead {
        waiting,
        project,
        project_id,
        answer,
        ..
    } = read;
    let mut edited = Task::none();
    let outcome = match answer.as_ref() {
        Ok(done) => match &done.edits.tab {
            None => CommandOutcome::Answered(done.answer.clone()),
            Some(edit) => match app.apply_notebook_tab_edit(project_id, edit) {
                Ok(task) => {
                    edited = task;
                    CommandOutcome::Answered(done.answer.clone())
                }
                Err(reason) if is_written => {
                    let writes = done.edits.writes.iter();
                    let written: Vec<_> = writes.map(|file| file.path.clone()).collect();
                    let why = naming_written(reason.render_en_us(), &written);
                    CommandOutcome::Disabled {
                        reason: because(why),
                    }
                }
                Err(reason) => CommandOutcome::Disabled { reason },
            },
        },
        Err(reason) => CommandOutcome::Disabled {
            reason: reason.clone(),
        },
    };
    let answered = if is_written {
        app.finish_written_command(waiting, &project, |_| outcome)
    } else {
        app.finish_completed_command(waiting, &project, |_| outcome)
    };
    Task::batch([edited, answered])
}
