//! Turning what the app knows at an agent command into journal lines (#2253):
//! who, which document at which revision, what ran and how it came out. The
//! time is taken when the event happens, here in `update`, so the order of the
//! lines is the order of the events. Nothing here touches the disk; lines go on
//! the [`JournalQueue`](super::queue::JournalQueue). See
//! `docs/AGENT_JOURNALS.md`.

use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use iced::Task;
use signex_types::agent_journal::AgentJournalSettings;

use super::append::Journal;
use super::entry::{AccessEntry, EditEntry, JOURNAL_VERSION};
use super::queue::Queued;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, parse_edit_list};
use crate::app::document_ids::{DocumentEntry, DocumentTarget};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

/// What replaces a secret in a line before it is queued.
const REDACTED: &str = "[redacted]";

/// What is known about the command before it runs.
pub(crate) struct Started {
    ts: String,
    document: Option<String>,
    path: Option<PathBuf>,
    /// The project's `.snxprj`; its folder holds the journals.
    project: Option<PathBuf>,
    revision_before: Option<u64>,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Commands that write or close a document without being `mutates_doc`; the
/// catalog has no flag for them, so they are named (as in `signex-cli`'s
/// capability groups, which a test there keeps in step with the catalog).
const ALSO_JOURNALED: [&str; 5] = [
    "save_document",
    "save_document_as",
    "new_document",
    "new_project_with_profile",
    "close_active_document",
];

/// Does `command` change a document, or what is on disk or open? Only those
/// are journaled; a selection step or a copy is not.
pub(super) fn changes_documents(command: &AppCommandId) -> bool {
    ALSO_JOURNALED.contains(&command.as_str())
        || crate::command::catalog::metadata_for(command).is_some_and(|meta| meta.flags.mutates_doc)
}

/// The rights of a client as one project may see them: every capability, and
/// the `allow-path:` roots that lie inside the project's folder. The roots
/// outside it are not recorded (they would name another project's place); how
/// many there were is.
pub(crate) fn rights_within(rights: &[String], project_dir: &Path) -> Vec<String> {
    let mut kept = Vec::new();
    let mut dropped = 0_usize;
    for right in rights {
        match right.strip_prefix("allow-path:") {
            Some(root)
                if !signex_types::lexical_path::lexically_normalize(Path::new(root))
                    .starts_with(project_dir) =>
            {
                dropped += 1;
            }
            _ => kept.push(right.clone()),
        }
    }
    if dropped > 0 {
        kept.push(format!(
            "allow-path:({dropped} outside this project not recorded)"
        ));
    }
    kept
}

/// `text` without the folder of any other open project: each is replaced, so
/// one project's journal never names another's place.
pub(crate) fn without_other_projects(text: &str, own_dir: &Path, all: &[PathBuf]) -> String {
    let mut others: Vec<String> = all
        .iter()
        .filter_map(|file| file.parent())
        .filter(|dir| *dir != own_dir && !own_dir.starts_with(dir))
        .map(|dir| dir.display().to_string())
        .collect();
    // Longest first, so `/w/P2` is handled before `/w/P`.
    others.sort_by_key(|dir| std::cmp::Reverse(dir.len()));
    others.dedup();
    let mut out = text.to_string();
    for dir in &others {
        out = replace_whole_path(&out, dir, "[another project]");
    }
    out
}

/// Does `after` (the text following a folder path) continue the folder's name?
/// A letter or digit does (`/w/P2`); `.`, `-` and `_` do only when a further
/// name character follows (`/w/P-old`), so a trailing `.`, `,`, `)` or quote
/// ends the path. When in doubt the path is taken to end there (over-redact).
fn continues_the_name(after: &str) -> bool {
    let mut chars = after.chars();
    match chars.next() {
        Some(next) if next.is_alphanumeric() => true,
        Some('.' | '-' | '_') => chars.next().is_some_and(char::is_alphanumeric),
        _ => false,
    }
}

/// `text` with each occurrence of `path` replaced by `with`, unless it is the
/// start of a longer name: `/w/P` is replaced in `/w/P/a`, `/w/P.` and `/w/P"`,
/// not in `/w/P2/a` or `/w/P-old/a`.
fn replace_whole_path(text: &str, path: &str, with: &str) -> String {
    if path.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(path) {
        let after = &rest[at + path.len()..];
        out.push_str(&rest[..at]);
        out.push_str(if continues_the_name(after) {
            path
        } else {
            with
        });
        rest = after;
    }
    out.push_str(rest);
    out
}

impl Signex {
    /// Run an agent command and journal it: the command runs and answers as it
    /// would without a journal, whatever the journal comes to.
    pub(crate) fn journaled(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        run: impl FnOnce(&mut Self) -> Ran,
    ) -> Ran {
        journaled(self, command, args, run)
    }

    /// Of the sheets a call might touch, those that got the step it made. A
    /// call that made none (refused, or nothing changed) keeps the first, the
    /// document it names, as one line has always been written for it.
    fn sheets_with_a_step(&self, started: Vec<Started>) -> Vec<Started> {
        sheets_with_a_step(self, started)
    }

    /// What is known before the command runs, for each sheet it may touch: the
    /// document it names, and for `apply_edits` the other sheets its edits name
    /// (#2178).
    fn journal_started(&self, command: &AppCommandId, args: &CommandArgs) -> Vec<Started> {
        journal_started(self, command, args)
    }

    /// The documents the edits of an `apply_edits` call name in their own
    /// `document` operands; a list that does not parse names none.
    fn documents_named_by_edits(&self, args: &CommandArgs) -> Vec<DocumentEntry> {
        documents_named_by_edits(self, args)
    }

    fn started_for(&self, entry: Option<DocumentEntry>) -> Started {
        started_for(self, entry)
    }

    fn engine_revision(&self, path: &Path) -> Option<u64> {
        engine_revision(self, path)
    }

    /// The project's `.snxprj` when exactly one is open: where a command that
    /// names no document is journaled.
    fn only_open_project(&self) -> Option<PathBuf> {
        only_open_project(self)
    }

    /// The project files of every open project.
    pub(crate) fn open_project_files(&self) -> Vec<PathBuf> {
        open_project_files(self)
    }

    /// The `.snxprj` of the project the `document` operand of a request names,
    /// if there is one and it is open.
    pub(crate) fn project_named_by(&self, operands: &[(String, String)]) -> Option<PathBuf> {
        project_named_by(self, operands)
    }

    fn journal_edit(
        &mut self,
        started: Started,
        command: &AppCommandId,
        args: &CommandArgs,
        outcome: &CommandOutcome,
    ) -> Task<Message> {
        journal_edit(self, started, command, args, outcome)
    }

    /// Say that an edit line has no project to go to: it names no document
    /// and more than one project is open (or none).
    fn warn_unplaced_journal_line(&self, command: &AppCommandId) {
        warn_unplaced_journal_line(self, command)
    }

    /// Record an access event in the access journal of each project in
    /// `projects`. `build` makes the line from the time and the project's
    /// folder; what it says about other projects is removed.
    pub(crate) fn journal_access_to(
        &mut self,
        projects: &[PathBuf],
        build: impl Fn(String, &Path) -> AccessEntry,
    ) -> Task<Message> {
        journal_access_to(self, projects, build)
    }

    /// The quit path (#2253): wait for the journal writes in flight and write
    /// the lines that had not started, then run `next`. A line queued at quit
    /// is on disk before the process goes.
    pub(crate) fn wait_for_journal_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_journal_then(self, next)
    }

    /// A `closed` line (reason: app quit) for each connection still open, to
    /// the projects that saw it open and are still open.
    fn journal_connections_closed_at_quit(&mut self) -> Task<Message> {
        journal_connections_closed_at_quit(self)
    }

    /// Put `line` on the queue of the project whose file is `project_file`,
    /// with that project's line cap.
    fn queue_journal_line(
        &mut self,
        project_file: &Path,
        journal: Journal,
        line: String,
    ) -> Task<Message> {
        queue_journal_line(self, project_file, journal, line)
    }

    /// `line` as the queue of the project whose file is `project_file` takes
    /// it: with that project's line cap, and the session token replaced
    /// wherever it stands in the encoded line, so no field of any journal can
    /// carry it. Its folder, the queue's key.
    pub(super) fn queued_line(
        &self,
        project_file: &Path,
        journal: Journal,
        line: String,
    ) -> Option<(PathBuf, Queued)> {
        queued_line(self, project_file, journal, line)
    }
}

fn journaled(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    run: impl FnOnce(&mut Signex) -> Ran,
) -> Ran {
    if !app.agent.journals_on || !app.agent.origin.is_agent() || !changes_documents(command) {
        return run(app);
    }
    let started = app.journal_started(command, args);
    app.document_state.agent_edits.last_group = None;
    let (ran, task) = run(app);
    // An edit waiting for its reads is journaled when it runs (#2199). One
    // that landed and waits only for its DRC check is journaled now, as run
    // (#4114).
    let deferred = match ran {
        CommandOutcome::Deferred { ticket } => Some(ticket),
        _ => None,
    };
    if deferred.is_some_and(|ticket| !app.owes_copper_check(ticket)) {
        return (ran, task);
    }
    let outcome = match deferred {
        Some(_) => CommandOutcome::Ran,
        None => ran.clone(),
    };
    let started = app.sheets_with_a_step(started);
    // One line per sheet that got a step, each with its own revisions.
    let writes: Vec<Task<Message>> = started
        .into_iter()
        .map(|started| app.journal_edit(started, command, args, &outcome))
        .collect();
    (ran, Task::batch(std::iter::once(task).chain(writes)))
}

fn sheets_with_a_step(app: &Signex, mut started: Vec<Started>) -> Vec<Started> {
    if started.len() < 2 {
        return started;
    }
    let Some(group) = app.document_state.agent_edits.last_group else {
        started.truncate(1);
        return started;
    };
    started.retain(|sheet| {
        sheet
            .path
            .as_deref()
            .and_then(|path| app.document_state.engines.get(path))
            .is_some_and(|engine| engine.has_undo_group(group))
    });
    started
}

fn journal_started(app: &Signex, command: &AppCommandId, args: &CommandArgs) -> Vec<Started> {
    let entry = match args.operand("document") {
        Some(OperandValue::Document(target)) => app.resolve_document_target(target).ok(),
        _ => None,
    };
    let mut seen: Vec<PathBuf> = entry.iter().filter_map(|e| e.path.clone()).collect();
    let mut started = vec![app.started_for(entry)];
    if command.as_str() == "apply_edits" {
        for other in app.documents_named_by_edits(args) {
            let Some(path) = other.path.clone() else {
                continue;
            };
            if !seen.contains(&path) {
                seen.push(path);
                started.push(app.started_for(Some(other)));
            }
        }
    }
    started
}

fn documents_named_by_edits(app: &Signex, args: &CommandArgs) -> Vec<DocumentEntry> {
    let Some(OperandValue::Text(list)) = args.operand("edits") else {
        return Vec::new();
    };
    let Ok(specs) = parse_edit_list(list) else {
        return Vec::new();
    };
    specs
        .iter()
        .flat_map(|spec| &spec.operands)
        .filter(|(name, _)| name == "document")
        .filter_map(|(_, value)| DocumentTarget::parse(value).ok())
        .filter_map(|target| app.resolve_document_target(&target).ok())
        .collect()
}

fn started_for(app: &Signex, entry: Option<DocumentEntry>) -> Started {
    let path = entry.as_ref().and_then(|entry| entry.path.clone());
    let project = entry
        .as_ref()
        .and_then(|entry| entry.project.as_ref())
        .map(|project| project.path.clone())
        .or_else(|| app.only_open_project());
    Started {
        ts: now(),
        document: entry
            .as_ref()
            .and_then(|entry| entry.id)
            .map(|id| id.to_string()),
        revision_before: path.as_deref().and_then(|path| app.engine_revision(path)),
        path,
        project,
    }
}

fn engine_revision(app: &Signex, path: &Path) -> Option<u64> {
    app.document_state
        .engines
        .get(path)
        .map(signex_engine::Engine::revision)
}

fn only_open_project(app: &Signex) -> Option<PathBuf> {
    match app.document_state.projects.as_slice() {
        [only] => Some(only.path.clone()),
        _ => None,
    }
}

fn open_project_files(app: &Signex) -> Vec<PathBuf> {
    app.document_state
        .projects
        .iter()
        .map(|project| project.path.clone())
        .collect()
}

fn project_named_by(app: &Signex, operands: &[(String, String)]) -> Option<PathBuf> {
    let (_, text) = operands.iter().find(|(name, _)| name == "document")?;
    let target = DocumentTarget::parse(text).ok()?;
    let entry = app.resolve_document_target(&target).ok()?;
    entry.project.map(|project| project.path)
}

fn journal_edit(
    app: &mut Signex,
    started: Started,
    command: &AppCommandId,
    args: &CommandArgs,
    outcome: &CommandOutcome,
) -> Task<Message> {
    let (pid, client) = match &app.agent.origin {
        super::super::Origin::Agent { pid, client } => (
            *pid,
            client.clone().or_else(|| app.agent.run_client.clone()),
        ),
        super::super::Origin::Person => (None, None),
    };
    let (outcome, reason) = match outcome {
        CommandOutcome::Ran | CommandOutcome::Answered(_) => ("ran", None),
        CommandOutcome::Disabled { reason } => (
            "refused",
            Some(signex_i18n::RenderTranslatable::render_en_us(reason)),
        ),
        other => ("failed", Some(format!("{other:?}"))),
    };
    // A Save As moves the sheet: its revision now is under the new path.
    let after_path = match (command.as_str(), args.operand("path")) {
        ("save_document_as", Some(OperandValue::Path(new))) => Some(PathBuf::from(new)),
        _ => None,
    };
    let revision_after = after_path
        .as_deref()
        .and_then(|path| app.engine_revision(path))
        .or_else(|| {
            started
                .path
                .as_deref()
                .and_then(|path| app.engine_revision(path))
        });
    let sub_steps = super::sub_steps::sub_steps_on(app, started.path.as_deref());
    let entry = EditEntry {
        v: JOURNAL_VERSION,
        ts: started.ts,
        session: app.agent.session.clone(),
        pid,
        client,
        document: started.document,
        revision_after,
        path: started.path.map(|path| path.display().to_string()),
        command: command.as_str().to_string(),
        operands: args.operand_texts().clone(),
        revision_before: started.revision_before,
        group: app
            .document_state
            .agent_edits
            .last_group
            .map(|group| group.get()),
        outcome: outcome.to_string(),
        reason,
        truncated: false,
        replayable: false,
        sub_steps,
    };
    let Some(project) = started.project else {
        app.warn_unplaced_journal_line(command);
        return Task::none();
    };
    let mut entry = entry;
    if let Some(token) = app.agent.token_text() {
        // Before the free fields are cut to length (see `scrub`).
        entry.scrub(token);
    }
    let line = entry.to_line();
    app.queue_journal_line(&project, Journal::Edits, line)
}

fn warn_unplaced_journal_line(app: &Signex, command: &AppCommandId) {
    let names: Vec<String> = app
        .document_state
        .projects
        .iter()
        .map(|project| {
            project.path.file_name().map_or_else(
                || project.path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let open = match names.as_slice() {
        [] => "no project is open".to_string(),
        _ => format!("{} projects are open: {}", names.len(), names.join(", ")),
    };
    crate::diagnostics::log_warning(format!(
        "Agent journal: `{}` was not recorded: it names no document, and {open}",
        command.as_str()
    ));
}

fn journal_access_to(
    app: &mut Signex,
    projects: &[PathBuf],
    build: impl Fn(String, &Path) -> AccessEntry,
) -> Task<Message> {
    if !app.agent.journals_on {
        return Task::none();
    }
    let ts = now();
    let all = app.open_project_files();
    let token = app.agent.token_text().map(str::to_string);
    let tasks: Vec<_> = projects
        .iter()
        .filter_map(|project| {
            let folder = project.parent()?;
            let mut entry = build(ts.clone(), folder);
            if let Some(token) = &token {
                entry.scrub(token);
            }
            entry.reason = entry
                .reason
                .map(|why| without_other_projects(&why, folder, &all));
            Some((project, entry.to_line()))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(project, line)| app.queue_journal_line(project, Journal::Access, line))
        .collect();
    Task::batch(tasks)
}

fn wait_for_journal_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    // Every connection still open ends with the app: its `closed` line is
    // queued first, so the flush below writes it.
    let closed = app.journal_connections_closed_at_quit();
    // The admission queue shares the journal's gate: one wait, both queues.
    let admission = app.agent.admission_journal.take_for_quit();
    let flush = app.agent.journal.take_for_quit().and(admission);
    if flush.is_idle() {
        return next;
    }
    let flushed = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || flush.run())
                .await
                .unwrap_or_else(|error| {
                    vec![format!("the journal flush at quit did not finish: {error}")]
                })
        },
        |failures| {
            Message::Agent(super::super::AgentMsg::JournalDrained {
                project: PathBuf::new(),
                lane: super::Lane::Records,
                failures,
            })
        },
    )
    .chain(next);
    Task::batch([closed, flushed])
}

fn journal_connections_closed_at_quit(app: &mut Signex) -> Task<Message> {
    let open = app.open_project_files();
    let live = std::mem::take(&mut app.agent.connections);
    app.agent.grants_seen.clear();
    let mut tasks = Vec::new();
    for (pid, opened) in live {
        for seen_by in opened {
            let still: Vec<PathBuf> = open
                .iter()
                .filter(|project| seen_by.contains(project))
                .cloned()
                .collect();
            tasks.push(app.journal_access_to(&still, |ts, _| {
                AccessEntry::new(ts, "closed", "socket")
                    .with_peer(pid, None)
                    .with_reason("app quit")
            }));
        }
    }
    Task::batch(tasks)
}

fn queue_journal_line(
    app: &mut Signex,
    project_file: &Path,
    journal: Journal,
    line: String,
) -> Task<Message> {
    let Some((folder, item)) = app.queued_line(project_file, journal, line) else {
        return Task::none();
    };
    app.agent.journal.push(&folder, item)
}

fn queued_line(
    app: &Signex,
    project_file: &Path,
    journal: Journal,
    line: String,
) -> Option<(PathBuf, Queued)> {
    let folder = project_file.parent()?;
    let line = match app.agent.token_text() {
        Some(token) if !token.is_empty() => line.replace(token, REDACTED),
        _ => line,
    };
    let settings = app
        .document_state
        .projects
        .iter()
        .find(|project| project.path == project_file)
        .map_or_else(AgentJournalSettings::default, |project| {
            project.data.agent_journal
        });
    let item = Queued {
        journal,
        line,
        max_lines: settings.clamped().max_lines,
    };
    Some((folder.to_path_buf(), item))
}
