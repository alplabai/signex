//! New PCB behind the person's tab (#4168): `new_pcb_document behind=true`,
//! the form a command client may send. The board is made as Add PCB makes
//! it (`new_pcb.rs`), its tab added behind the person's tab as a board
//! opened behind is, and the client is answered once the existence check
//! has landed, with the board's path, revision, `unsaved` and `undoable`.
//! A refusal is the answer and at most a Messages line, never a notice card
//! over the person's work. Rules: `docs/AGENT_SOCKET.md`, "Making a board".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::json;
use signex_i18n::{Translatable, ids};
use signex_types::project::{FabTemplate, PcbDefaults};

use super::state::file_name;
use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{DocumentKey, Message, Signex};
use crate::keymap::AppCommandId;

const COMMAND: &str = "new_pcb_document";

/// Where New PCB puts the board's tab once its path is checked.
#[derive(Debug, Clone)]
pub(crate) enum NewPcbTab {
    /// In front, as the person's New PCB.
    Front,
    /// Behind the person's tab (#4168). `Some` is the command client's
    /// request, answered once the board is made or refused.
    Behind(Option<WaitingCommand>),
}

/// The disk check of a board made behind the person's tab landed: what
/// making it, and answering the request that asked for it, needs.
#[derive(Debug, Clone)]
pub struct NewPcbBehindChecked {
    pub(crate) project: ProjectId,
    pub(crate) path: PathBuf,
    pub(crate) exists: Result<bool, String>,
    pub(crate) rules: Option<PcbDefaults>,
    pub(crate) fab: Option<FabTemplate>,
    pub(crate) waiting: Option<WaitingCommand>,
}

impl Signex {
    /// `new_pcb_document behind=true` for `project`, whose board is `path`
    /// (neither open nor opening): refused now for a read-only project or one
    /// an extension holds, else the existence check starts and a command
    /// client's request waits for it.
    pub(crate) fn request_new_pcb_behind(
        &mut self,
        project: ProjectId,
        path: PathBuf,
        rules: (Option<PcbDefaults>, Option<FabTemplate>),
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        request_new_pcb_behind(self, project, path, rules, args)
    }

    /// The existence check of a board made behind landed: make it, or
    /// refuse it, and answer the request that asked for it.
    pub(crate) fn new_pcb_behind_checked(&mut self, checked: NewPcbBehindChecked) -> Task<Message> {
        new_pcb_behind_checked(self, checked)
    }
}

fn request_new_pcb_behind(
    app: &mut Signex,
    project: ProjectId,
    path: PathBuf,
    rules: (Option<PcbDefaults>, Option<FabTemplate>),
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    if let Some(reason) = behind_refusal(app, project, rules.1.is_some()) {
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    // A command client waits for its answer, a headless run by its ticket;
    // anyone else's board is made without one.
    let waiting = AppCommandId::new(COMMAND)
        .ok()
        .map(|command| app.wait_for_command(&command, args))
        .filter(|waiting| waiting.origin.is_agent());
    let outcome = match &waiting {
        Some(waiting) => CommandOutcome::Deferred {
            ticket: waiting.ticket,
        },
        None => CommandOutcome::Ran,
    };
    let tab = NewPcbTab::Behind(waiting);
    let task = app.request_new_pcb_checked(Some(project), Some(path), rules, None, tab);
    if task.units() == 0 {
        return (not_made(), Task::none());
    }
    (outcome, task)
}

/// Nothing was made, for a reason Messages already gives.
fn not_made() -> CommandOutcome {
    CommandOutcome::Disabled {
        reason: ids::NEW_PCB_BEHIND_NOT_MADE.into(),
    }
}

/// Why a board may not be made behind in `project` now: it closed since the
/// request (opened again, it is another project), it opened read-only, or
/// an extension holds its project file and the board would change it
/// (naming the board, or seeding a fab tier's rules).
fn behind_refusal(app: &mut Signex, project: ProjectId, seeds_fab: bool) -> Option<Translatable> {
    if let Some(read_only) = app.read_only_project_save(project) {
        let why = Translatable::new(ids::NEW_PCB_BEHIND_READ_ONLY);
        return Some(why.arg("project", read_only.project));
    }
    let Some(loaded) = app.document_state.project_by_id(project) else {
        return Some(Translatable::new(ids::NEW_PCB_BEHIND_PROJECT_CLOSED));
    };
    let names_board = Signex::project_board(loaded).is_some();
    if names_board && !seeds_fab {
        return None;
    }
    let edit = crate::extension::EditKind::Edit;
    app.refuse_if_project_leased(project, edit)
        .map(crate::app::state::untranslated)
}

fn new_pcb_behind_checked(app: &mut Signex, checked: NewPcbBehindChecked) -> Task<Message> {
    let NewPcbBehindChecked {
        project,
        path,
        exists,
        rules,
        fab,
        waiting,
    } = checked;
    let Some(waiting) = waiting else {
        app.make_new_pcb(project, path, exists, (rules, fab), (false, None));
        return Task::none();
    };
    let target = (app.document_state.project_by_id(project))
        .map_or_else(|| path.clone(), |loaded| loaded.path.clone());
    // The client the request came from, as the request carries it.
    let asked_by = waiting.origin.describe();
    app.finish_waiting_command(waiting, &target, move |app| {
        make_behind(app, (project, path), exists, (rules, fab), asked_by)
    })
}

/// Make the board behind the person's tab and say what was made, or why
/// nothing was: a name taken refuses with its own code, and nothing is
/// replaced or reused. `asked_by` names the client in Messages.
fn make_behind(
    app: &mut Signex,
    (project, path): (ProjectId, PathBuf),
    exists: Result<bool, String>,
    rules: (Option<PcbDefaults>, Option<FabTemplate>),
    asked_by: Option<String>,
) -> CommandOutcome {
    let held = app.document_state.holds_pcb(&path) || app.is_board_opening(&path);
    let taken = match (&exists, held) {
        (Ok(true), _) => Some(ids::NEW_PCB_BEHIND_NAME_ON_DISK),
        (_, true) => Some(ids::NEW_PCB_BEHIND_NAME_OPEN),
        _ => None,
    };
    if let Some(taken) = taken {
        let code = signex_commands::catalog::BOARD_NAME_TAKEN;
        app.document_state.note_refusal_code(code);
        let reason = Translatable::new(taken).arg("board", file_name(&path));
        return CommandOutcome::Disabled { reason };
    }
    if let Err(why) = &exists {
        let reason = Translatable::new(ids::NEW_PCB_CHECK_FAILED)
            .arg("file", file_name(&path))
            .arg("why", why.clone());
        return CommandOutcome::Disabled { reason };
    }
    if let Some(reason) = behind_refusal(app, project, rules.1.is_some()) {
        return CommandOutcome::Disabled { reason };
    }
    if !app.make_new_pcb(project, path.clone(), exists, rules, (false, asked_by)) {
        return not_made();
    }
    made_answer(app, &path)
}

/// The answer for the board just made at `path`: it is unsaved, and making
/// it is no undo step.
fn made_answer(app: &Signex, path: &Path) -> CommandOutcome {
    let key = DocumentKey::Pcb(path.to_path_buf());
    let id = app.held_document_id(&key).map(|id| id.to_string());
    CommandOutcome::Answered(json!({
        "id": id,
        "path": path.display().to_string(),
        "kind": "pcb",
        "revision": app.held_document_revision(&key),
        "unsaved": true,
        "undoable": false,
    }))
}
