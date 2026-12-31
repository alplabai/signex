//! One headless run (#1923): the booted app, the policy, and one result line
//! per command. Everything reaches the app through `signex_app::headless`
//! and the app's own task driver.

use signex_i18n::RenderTranslatable;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_app::app::Signex;
use signex_app::configure::PortSet;
use signex_app::diagnostics;
use signex_app::headless::{
    ChangeSnapshot as Snapshot, CommandArgs, CommandRequest, LibraryWriteTarget, RequestSurface,
    RunRuleProfile, changed_between, messages_since,
};
use signex_app::io_ports::HeadlessAnswers;
use signex_app::task_driver::TaskDriver;

use crate::edits::{authorize_edits, named_document_paths, scrub_sheets};
use crate::policy::{Approved, Policy};
use crate::protocol::{Mode, Request, ResultLine, Status};
use crate::roots::folder_and_roots;
use signex_commands::AppCommandId;
use signex_commands::capability::{Capability, capability_of};
use signex_commands::catalog::CommandMetadata;

/// How much of a command line the audit log keeps.
const AUDIT_LINE_CHARS: usize = 400;

pub struct Session {
    /// Boxed: the app is too big to move through stack frames (#2325).
    app: Box<Signex>,
    driver: TaskDriver,
    policy: Policy,
    run_id: String,
    project_dir: PathBuf,
    /// The project's folder, fixed at the start: nothing the project file
    /// lists later widens it.
    roots: Vec<PathBuf>,
}

impl Session {
    /// Boot the app with `project` open (a `.snxprj`, or a loose sheet),
    /// checking a project that stores no rules with `rules`, the profile the
    /// run named with `--rules`, else the built-in defaults (#3625: hermetic,
    /// no other profile of the person's is read), and wait until it is
    /// loaded. `ports` are the configurator's; the run's folder and its
    /// `--allow-path` roots are bound through them before anything opens, and
    /// a folder that cannot be bound refuses the run.
    pub fn start(
        project: PathBuf,
        policy: Policy,
        run_id: String,
        rules: Option<&RunRuleProfile>,
        ports: PortSet,
    ) -> Result<Self, String> {
        let (project_dir, roots) = folder_and_roots(&project)?;
        let paths = vec![project.clone()];
        let (mut app, boot) = match rules {
            Some(rules) => Signex::boot_headless_with_rules(paths, rules),
            None => Signex::boot_headless_hermetic(paths),
        }
        .map_err(|error| error.to_string())?;
        // Relative library paths are read against this project alone (#4048).
        app.scope_libraries_to_run(project.clone());
        app.configure_ports(ports)
            .map_err(|missing| missing.to_string())?;
        app.bind_run_roots(&project_dir, &policy.allow_paths)?;
        let mut driver = TaskDriver::new();
        driver
            .settle(&mut app, boot)
            .map_err(|error| format!("opening {}: {error}", project.display()))?;
        if app.document_state.projects.is_empty() && app.document_state.engines.is_empty() {
            let detail = app
                .document_view
                .error_notice
                .take()
                // CLI output stays en-US whatever the UI language.
                .map_or_else(
                    || "nothing was loaded".to_string(),
                    |n| n.detail_line_en_us(),
                );
            return Err(format!("could not open {}: {detail}", project.display()));
        }
        diagnostics::log_info(format!(
            "[run {run_id}] opened {}; rules of a project that stores none: {}",
            project.display(),
            app.machine_rule_source()
        ));
        // A run that may not write leaves the project folder as it found it:
        // no `.signex/`, no journals. One that may save journals what it does.
        if policy.may_save() {
            let started = app.start_agent_journals("signex-cli", policy.grants());
            driver
                .settle(&mut app, started)
                .map_err(|error| format!("journaling the start of the run: {error}"))?;
        }
        Ok(Self {
            app,
            driver,
            policy,
            run_id,
            project_dir,
            roots,
        })
    }

    /// Let the notebook export run Python cells by the person's kept
    /// `answers`: for a run that holds `run-cells` only.
    pub fn allow_cells(&mut self, answers: signex_app::headless::CellTrustAnswers) {
        self.app.allow_headless_cells(answers);
    }

    /// Read, once and read-only, the person's own record of the project's
    /// notebook results, so an export prints the saved ones their Signex
    /// made (#4205). The run itself keeps no record.
    pub fn start_with_the_persons_result_record(&mut self) {
        self.app.seed_result_record();
    }

    /// The row of `command` in the catalog the run's app was built with.
    pub fn row(&self, command: &AppCommandId) -> Option<&'static CommandMetadata> {
        self.app.command_metadata(command)
    }

    /// Is `command` a query of the run's app?
    pub fn is_query(&self, command: &AppCommandId) -> bool {
        self.app.is_query_command(command)
    }

    /// A line that is not a command (too long, not UTF-8, malformed, over the
    /// command limit): refused without the app being asked.
    pub fn reject(&self, seq: u64, raw: &str, reason: String) -> ResultLine {
        self.audit(seq, raw, Status::Refused, Some(&reason));
        ResultLine {
            reason: Some(reason),
            ..self.blank(seq, Status::Refused)
        }
    }

    /// Run one command and report what happened.
    pub fn execute(&mut self, seq: u64, request: &Request, raw: &str) -> ResultLine {
        let log_mark = diagnostics::newest_entry_id();
        let before = self.snapshot();
        let windows_before = self.driver.dropped_window_actions();
        let dialogs_before = self.dialog_refusals();
        self.app.begin_request_events();
        let (status, reason, data) = self.run(request);
        let code = self.app.take_refusal_code();
        let windows_dropped = self.driver.dropped_window_actions() > windows_before;
        let dialog_refused = self.dialog_refusals() > dialogs_before;
        let messages = messages_since(log_mark);
        let (status, reason) =
            honest_status(status, reason, &request.id, windows_dropped, dialog_refused);
        let changed = changed_between(&before, &self.snapshot());
        let events = self.app.take_request_events(status, &changed);
        self.audit(seq, raw, status, reason.as_deref());
        ResultLine {
            id: Some(request.id.clone()),
            reason,
            code: code
                .filter(|_| status == Status::Refused)
                .map(str::to_string),
            data,
            messages,
            changed,
            events,
            ..self.blank(seq, status)
        }
    }

    /// End the session: flush, exit, and name the documents with changes
    /// that were not saved (nothing is saved at exit), and the line said for
    /// each typed timing source left unwritten (#3579).
    pub fn finish(mut self) -> Result<(Vec<PathBuf>, Vec<String>), String> {
        let mut unsaved: Vec<PathBuf> = self
            .app
            .document_state
            .dirty_document_paths()
            .into_iter()
            .collect();
        unsaved.sort();
        if self.policy.may_save() {
            let ended = self.app.end_agent_journals();
            self.driver
                .settle(&mut self.app, ended)
                .map_err(|error| format!("journaling the end of the run: {error}"))?;
        }
        let end = self.app.end_headless_session();
        self.driver
            .settle(&mut self.app, end)
            .map_err(|error| format!("ending the session: {error}"))?;
        Ok((unsaved, self.app.unwritten_timing_draft_lines()))
    }

    fn run(&mut self, request: &Request) -> (Status, Option<String>, Option<Value>) {
        let mut approved = match self.policy.authorize_by(
            request,
            |id| self.row(id),
            &self.project_dir,
            &self.roots,
        ) {
            Ok(approved) => approved,
            Err(reason) => return (Status::Refused, Some(reason), None),
        };
        // The files the call names, each confined: an answer lists no other.
        let mut named_by_call = match self.authorize_edits(&mut approved) {
            Ok(paths) => paths,
            Err(reason) => return (Status::Refused, Some(reason), None),
        };
        if let Err(reason) = self.pin_library_write(&mut approved) {
            return (Status::Refused, Some(reason), None);
        }
        let args = match operands_for(&self.app, &approved) {
            Ok(args) => args,
            Err(reason) => return (Status::Refused, Some(reason), None),
        };
        // The last check before the app gets the paths.
        if let Err(reason) = self.policy.recheck(&approved, &self.roots) {
            return (Status::Refused, Some(reason), None);
        }
        // An id names its file only through the app, so every `document`
        // operand, id or path, is resolved and checked as the file it names.
        let named = match self.named_document_paths(&approved) {
            Ok(named) => named,
            Err(reason) => return (Status::Refused, Some(reason), None),
        };
        named_by_call.extend(named.iter().cloned());
        // A command that writes also writes files no operand names. One that
        // names its document writes that document (not whatever is active)
        // and what saving it writes besides: its project file, the sheets a
        // Save As rewrites, the libraries a project save creates.
        if capability_of(approved.meta).is_some_and(|capability| capability.writes_files()) {
            let targets = if named.is_empty() {
                self.implicit_write_targets()
            } else {
                if let Err(reason) = self.check_side_writes(approved.command.as_str(), &named) {
                    return (Status::Refused, Some(reason), None);
                }
                named
            };
            if let Err(reason) = self.policy.check_write_targets(&targets, &self.roots) {
                return (Status::Refused, Some(reason), None);
            }
        }
        let Some(dialogs) = self.app.headless_answers() else {
            return (Status::Failed, Some("the app is not headless".into()), None);
        };
        // No command is answered through a dialog: drop what an earlier one left.
        dialogs.replace_all([]);
        let request = CommandRequest::new(approved.command.clone(), args);
        // A headless run is an agent acting for the app's one person
        // (ADR-0008 D3).
        let subject = self.app.agent_subject();
        let (outcome, task) =
            self.app
                .run_command_request(RequestSurface::Headless, subject, request);
        let settled = self.driver.settle(&mut self.app, task);
        let notice = self
            .app
            .document_view
            .error_notice
            .take()
            .map(|n| format!("{}: {}", n.title.render_en_us(), n.detail_line_en_us()));
        if let Err(error) = settled {
            return (
                Status::Failed,
                Some(driver_failure_reason(error, notice)),
                None,
            );
        }
        let (status, reason, mut data) = outcome.after_notice(notice).into_verdict();
        if let Some(data) = data.as_mut() {
            // A project's sheet list is judged by the run's folders (#4186).
            let (policy, roots) = (&self.policy, &self.roots);
            let inside = |path: &str| policy.check_resolved(Path::new(path), roots, false).is_ok();
            scrub_sheets(approved.command.as_str(), data, &named_by_call, &inside);
        }
        (status, reason, data)
    }

    /// The edits of an `apply_edits` call, each authorized as a command of its
    /// own (not `gui_only`, the `edit` capability held, every path operand
    /// confined, every `document` resolved and checked), then written back
    /// with the checked paths. Any other command has no edits.
    fn authorize_edits(&mut self, approved: &mut Approved) -> Result<Vec<PathBuf>, String> {
        let Self {
            app,
            policy,
            project_dir,
            roots,
            ..
        } = self;
        let mut named = Vec::new();
        authorize_edits(policy, project_dir, roots, approved, |checked| {
            named.extend(named_document_paths(
                policy,
                roots,
                checked,
                false,
                |text| app.document_path(text),
            )?);
            Ok(())
        })?;
        Ok(named)
    }

    /// The files the `document` operands of `approved` name, resolved by the
    /// app and each checked like a path operand (inside the allowed folders,
    /// no link out, within the size cap). An operand that names no document
    /// is refused with the app's reason.
    fn named_document_paths(&mut self, approved: &Approved) -> Result<Vec<PathBuf>, String> {
        named_document_paths(&self.policy, &self.roots, approved, false, |text| {
            self.app.document_path(text)
        })
    }

    /// The files saving the `named` documents writes besides them, each
    /// checked as a write target; a refusal names the file and its part.
    fn check_side_writes(&self, command: &str, named: &[PathBuf]) -> Result<(), String> {
        let as_copy = command == "save_document_as";
        for side in named
            .iter()
            .flat_map(|path| self.app.save_side_writes(path, as_copy))
        {
            let part = match side.extension().and_then(|e| e.to_str()) {
                Some("snxprj") => "project file",
                Some("snxsch") => "project sheet",
                _ => "library file",
            };
            self.policy
                .check_write_targets(std::slice::from_ref(&side), &self.roots)
                .map_err(|why| {
                    format!("{command} also writes the {part} {}: {why}", side.display())
                })?;
        }
        Ok(())
    }

    /// A library write lands in the library file the `library` operand names,
    /// a file the project lists (#2944). It fails closed: a library write
    /// that names no library is refused, the file the operand resolves to is
    /// checked as a write target (inside the allowed folders, not a link),
    /// and the operand is replaced by that very path, so the app writes the
    /// library checked here and never resolves the name again.
    fn pin_library_write(&self, approved: &mut Approved) -> Result<(), String> {
        if capability_of(approved.meta) != Some(Capability::LibraryWrite) {
            return Ok(());
        }
        let command = approved.command.as_str().to_string();
        let Some((_, named)) = approved
            .operands
            .iter_mut()
            .find(|(name, _)| name == "library")
        else {
            return Err(format!("{command}: a library write must name its library"));
        };
        let target = self.app.library_write_target(named)?;
        let file = confine_library_target(&self.policy, &self.roots, &command, target)?;
        *named = file
            .to_str()
            .ok_or_else(|| format!("{} is not valid UTF-8", file.display()))?
            .to_string();
        Ok(())
    }

    /// File dialogs refused so far in this session.
    fn dialog_refusals(&self) -> u64 {
        self.app
            .headless_answers()
            .map_or(0, HeadlessAnswers::refusals)
    }

    /// Where a save can land without an operand: the active document, every
    /// document with unsaved changes, and each open project's file.
    fn implicit_write_targets(&self) -> Vec<PathBuf> {
        let state = &self.app.document_state;
        let targets: BTreeSet<PathBuf> = state
            .active_path
            .iter()
            .cloned()
            .chain(state.dirty_document_paths())
            .chain(state.projects.iter().map(|project| project.path.clone()))
            .collect();
        targets.into_iter().collect()
    }

    fn snapshot(&self) -> Snapshot {
        self.app.change_snapshot()
    }

    fn audit(&self, seq: u64, raw: &str, status: Status, reason: Option<&str>) {
        let line: String = raw.chars().take(AUDIT_LINE_CHARS).collect();
        let why = reason.map(|r| format!(": {r}")).unwrap_or_default();
        diagnostics::log_info(format!(
            "[run {}] #{seq} {line} -> {status:?}{why}",
            self.run_id
        ));
    }

    /// A result line with nothing in it but its place in the run.
    fn blank(&self, seq: u64, status: Status) -> ResultLine {
        ResultLine {
            run: self.run_id.clone(),
            seq,
            mode: Mode::Headless,
            id: None,
            status,
            reason: None,
            code: None,
            data: None,
            messages: Vec::new(),
            changed: Vec::new(),
            events: Vec::new(),
        }
    }
}

/// The operands of an approved command, read against the descriptor in its
/// catalog row of `app`. Every command that declares operands runs them
/// through its operand handler (open and new included), so none is turned into
/// a dialog answer.
fn operands_for(app: &Signex, approved: &Approved) -> Result<CommandArgs, String> {
    let texts: Vec<String> = approved
        .operands
        .iter()
        .map(|(name, text)| format!("{name}={text}"))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    app.parse_operands(&approved.command, &refs)
        .map_err(|e| e.render_en_us())
}

/// Why a command failed when the task driver did: its error, then the detail
/// the app reported for the same command, when it reported one.
fn driver_failure_reason(error: impl std::fmt::Display, notice: Option<String>) -> String {
    match notice {
        Some(notice) => format!("{error} ({notice})"),
        None => error.to_string(),
    }
}

/// A command whose only effect was a window the task driver dropped, or a
/// file dialog the answers could not satisfy, still reports `Ran`. Both are
/// counted by the app (`TaskDriver::dropped_window_actions`,
/// `HeadlessAnswers::refusals`), so the decision never reads log text.
fn honest_status(
    status: Status,
    reason: Option<String>,
    id: &str,
    windows_dropped: bool,
    dialog_refused: bool,
) -> (Status, Option<String>) {
    match (status, windows_dropped, dialog_refused) {
        (Status::Ran, true, _) => (
            Status::Refused,
            Some(format!(
                "`{id}` needs a window, which a headless run does not have"
            )),
        ),
        (Status::Ran, false, true) => (
            Status::Refused,
            Some(
                "a file dialog was refused: it had no usable answer, or would replace a file \
                 without overwrite=true (see messages)"
                    .into(),
            ),
        ),
        (status, _, _) => (status, reason),
    }
}

/// The `.snxlib` a library write is pinned to. Its file is checked as a write
/// target whichever kind of library it names, so a file outside the allowed
/// folders, or a link, is refused (fail closed). A library on a server has
/// its rows written over the network, so the run must hold `network-read`
/// (#3065), and its origin is confined by `--trust-origin` at open.
fn confine_library_target(
    policy: &Policy,
    roots: &[PathBuf],
    command: &str,
    target: LibraryWriteTarget,
) -> Result<PathBuf, String> {
    let (file, what) = match target {
        LibraryWriteTarget::LocalFile(file) => (file, "the library file"),
        LibraryWriteTarget::Server { .. }
            if !policy.capabilities.contains(&Capability::NetworkRead) =>
        {
            return Err(crate::policy::needs_capability(
                command,
                Capability::NetworkRead,
                policy.mode,
            ));
        }
        LibraryWriteTarget::Server { file, .. } => (file, "the library file of a server library"),
    };
    policy
        .check_write_targets(std::slice::from_ref(&file), roots)
        .map_err(|why| format!("{command} writes {what}: {why}"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Limits;
    use signex_commands::permission::AgentPermissionMode;

    fn policy() -> Policy {
        Policy {
            mode: AgentPermissionMode::AutoEdit,
            capabilities: BTreeSet::new(),
            allow_paths: Vec::new(),
            limits: Limits::default(),
        }
    }

    #[test]
    fn a_driver_failure_names_the_apps_notice() {
        assert_eq!(
            driver_failure_reason("the task timed out", Some("Save failed: disk full".into())),
            "the task timed out (Save failed: disk full)"
        );
        assert_eq!(
            driver_failure_reason("the task timed out", None),
            "the task timed out"
        );
    }

    fn server(file: PathBuf) -> LibraryWriteTarget {
        LibraryWriteTarget::Server {
            file,
            origin: "https://lib.example".into(),
            keychain_entry: Some("team".into()),
        }
    }

    fn online() -> Policy {
        Policy {
            capabilities: BTreeSet::from([Capability::NetworkRead]),
            ..policy()
        }
    }

    #[test]
    fn a_server_library_file_outside_the_allowed_roots_is_refused() {
        let inside = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let roots = vec![crate::confine::canonical(inside.path()).unwrap()];
        let elsewhere = crate::confine::canonical(outside.path())
            .unwrap()
            .join("Shared.snxlib");
        std::fs::write(&elsewhere, "x").unwrap();
        let why = confine_library_target(&online(), &roots, "library_set_row", server(elsewhere))
            .expect_err("outside the roots");
        assert!(why.contains("library_set_row"), "{why}");

        let here = roots[0].join("Shared.snxlib");
        std::fs::write(&here, "x").unwrap();
        assert_eq!(
            confine_library_target(&online(), &roots, "library_set_row", server(here.clone()))
                .unwrap(),
            here
        );
    }

    /// #3065: a server library's rows are written over the network, so a
    /// run without `network-read` is refused; a local library needs no grant.
    #[test]
    fn a_server_library_write_needs_network_read() {
        let dir = tempfile::tempdir().unwrap();
        let roots = vec![crate::confine::canonical(dir.path()).unwrap()];
        let file = roots[0].join("Shared.snxlib");
        std::fs::write(&file, "x").unwrap();
        let why =
            confine_library_target(&policy(), &roots, "library_set_row", server(file.clone()))
                .expect_err("offline");
        assert!(why.contains("network-read"), "{why}");
        assert!(why.contains("library_set_row"), "{why}");
        let local = LibraryWriteTarget::LocalFile(file.clone());
        assert_eq!(
            confine_library_target(&policy(), &roots, "library_set_row", local).unwrap(),
            file
        );
    }

    #[test]
    fn a_ran_command_with_a_dropped_window_or_a_refused_dialog_is_refused_and_nothing_else_changes()
    {
        let honest = |status, windows, dialogs| {
            honest_status(status, Some("why".into()), "x", windows, dialogs)
        };
        let (status, reason) = honest(Status::Ran, true, false);
        assert_eq!(status, Status::Refused);
        assert_eq!(
            reason.as_deref(),
            Some("`x` needs a window, which a headless run does not have")
        );
        let (status, reason) = honest(Status::Ran, false, true);
        assert_eq!(status, Status::Refused);
        assert!(reason.unwrap().contains("a file dialog was refused"));
        // A window wins over a dialog; neither signal leaves `ran` alone.
        assert!(
            honest(Status::Ran, true, true)
                .1
                .unwrap()
                .contains("needs a window")
        );
        assert_eq!(
            honest(Status::Ran, false, false),
            (Status::Ran, Some("why".into()))
        );
        // A command that was already refused or failed keeps its own reason.
        for status in [Status::Refused, Status::Failed] {
            assert_eq!(honest(status, true, true), (status, Some("why".into())));
        }
    }

    /// #2325: a session holds the app on the heap. Held by value, each frame
    /// of the run copied ~44 KB and the 1 MB Windows main stack overflowed.
    #[test]
    fn a_session_holds_the_app_on_the_heap() {
        let size = std::mem::size_of::<Session>();
        assert!(size < 1024, "Session is {size} bytes; box the app");
    }
}
