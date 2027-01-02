//! The headless entry (#1933): boot Signex without a window and run commands
//! by id, for the command runner (#1923). The whole public API of this crate
//! for a non-GUI caller is here and in the modules this one names.
//!
//! A headless process, in this order:
//! 1. [`crate::config_root::set_config_root_override`] first thing, so no
//!    config file of the user's is read or written;
//! 2. [`crate::fonts::catalog::install_before_boot`], so text is measured
//!    as in the GUI;
//! 3. [`Signex::boot_headless`], then [`crate::task_driver::TaskDriver`] to
//!    run the returned task;
//! 4. per command, [`crate::io_ports::HeadlessAnswers::replace_all`] on
//!    [`Signex::headless_answers`] with that command's dialog answers (none
//!    when it has none), then [`Signex::run_command_request`] with
//!    [`RequestSurface::Headless`] (or [`Signex::dispatch_command_headless`],
//!    the runner behind it), driving each task;
//! 5. [`Signex::end_headless_session`] to flush and exit, then
//!    [`Signex::unwritten_timing_draft_lines`]: a run that ends with any
//!    fails (#3579).

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::RuleId;
use signex_i18n::{I18n, LanguagePref, t};
use signex_types::project::RuleProfile;

use crate::command::catalog::CatalogTextExt;

pub use crate::app::agent::{
    ChangeSnapshot, changed_between, is_agent_window_command, journal as agent_journal,
    messages_since, names_document_on_channel,
};
use crate::app::command::request::{admission_refusal, headless_answer, with_right};
use crate::app::command::{AppCommands, built_in_commands};
pub use crate::app::command::{
    CommandArgs, CommandOutcome, CommandRequest, OperandError, OperandValue, RefusalCause,
    RequestOutcome, RequestSurface, edit_refusal,
};
use crate::app::core::checks::machine_rules::MachineRulesOrigin;
use crate::app::core::ports::admission::RunRight;
pub use crate::app::document_ids::DocumentTarget;
use crate::app::{Message, Signex};
pub use crate::command::catalog::{CommandMetadata, metadata_for_str};
use crate::extension::{ExtensionHost, InstallError};
use crate::io_ports::{HeadlessAnswers, Picker};
use crate::keymap::AppCommandId;
use crate::library::access::LibraryHandle;

pub use signex_notebook::cell::TrustAnswers as CellTrustAnswers;

/// The commands a binary runs with, as its app registers them. Its
/// configurator makes this once and passes it to what classifies a command
/// before an app is there to ask.
#[derive(Debug)]
pub struct InstalledCommands {
    commands: AppCommands,
    /// The en-US texts the rows of `commands` name.
    en_us: Arc<I18n>,
}

impl InstalledCommands {
    /// The commands Signex itself brings.
    ///
    /// # Errors
    ///
    /// The id registered twice.
    pub fn built_in() -> Result<Self, String> {
        let commands = built_in_commands().map_err(|twice| twice.to_string())?;
        Ok(Self {
            commands,
            en_us: I18n::en_us(),
        })
    }

    /// The commands of a binary that installs `extensions`, without booting
    /// its app: the registry that app would run by, and the extensions' own
    /// en-US messages. A rebranded app's product name is not in these texts.
    ///
    /// # Errors
    ///
    /// The id registered twice.
    pub fn of(extensions: ExtensionHost) -> Result<Self, InstallError> {
        let en_us = extensions.i18n_for(&LanguagePref::Locale("en-US".to_owned()));
        Ok(Self {
            commands: extensions.into_commands()?,
            en_us: Arc::new(en_us),
        })
    }

    /// Every catalog row, the built-in ones first, then each extension's.
    pub fn rows(&self) -> impl Iterator<Item = &'static CommandMetadata> + '_ {
        self.commands.catalog().rows()
    }

    /// The label of `row` in en-US. A row whose message no installed file
    /// has reads as a row without a label does, never as the message's key.
    #[must_use]
    pub fn label_en_us(&self, row: &CommandMetadata) -> String {
        let is_known = self.en_us.has_message(row.label);
        let label = if is_known {
            row.label
        } else {
            CommandMetadata::DEFAULT.label
        };
        t!(self.en_us, label).to_string()
    }

    /// Is `command` a query: does it answer with data and change nothing?
    #[must_use]
    pub fn is_query(&self, command: &AppCommandId) -> bool {
        self.commands.is_query(command.as_str())
    }

    /// Is `command` a query that runs a check?
    #[must_use]
    pub fn is_check(&self, command: &AppCommandId) -> bool {
        self.commands.is_check(command.as_str())
    }
}

/// `signex-cli agent-log`: the edit journal of the project `project` (its
/// folder, or its `.snxprj` for the folder it is named in), read with no
/// app booted, under a bind of that folder alone and an agent's read stamp
/// of that journal alone; nothing is written. With the folder read.
///
/// # Errors
///
/// A path that does not exist, naming it (never its parent), or why the
/// journal could not be read, naming its path.
pub fn read_agent_edits(
    project: &std::path::Path,
) -> Result<AgentJournalRead<agent_journal::EditEntry>, String> {
    let folder = crate::configure::native::named_project_folder(project)?;
    crate::app::read_edit_journal(&folder).map(|report| (folder, report))
}

/// [`read_agent_edits`] for the access journal.
///
/// # Errors
///
/// As [`read_agent_edits`].
pub fn read_agent_access(
    project: &std::path::Path,
) -> Result<AgentJournalRead<agent_journal::AccessEntry>, String> {
    let folder = crate::configure::native::named_project_folder(project)?;
    crate::app::read_access_journal(&folder).map(|report| (folder, report))
}

/// The project folder an `agent-log` read, and what it read there.
pub type AgentJournalRead<E> = (std::path::PathBuf, agent_journal::Report<E>);

/// The person's kept answers for running Python cells (Preferences ▸
/// Notebook), read from their own `prefs.json` past the throwaway config
/// root (the read-only carve-out of [`crate::config_root::user_config_root`]).
/// None kept, or a file that does not read, is no answer. Only a run
/// holding `run-cells` reads it ([`Signex::allow_headless_cells`]).
pub fn user_cell_trust_answers() -> CellTrustAnswers {
    let prefs = crate::config_root::user_config_root()
        .and_then(|root| std::fs::read(root.join("prefs.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    crate::app::notebook_cells::prefs_from_json(prefs.as_ref()).trust
}

/// The `--rules` text that names the person's `User Default` profile.
const USER_DEFAULT_RULES: &str = "user_default";

/// The rule profile a headless run boots with (#3625): one the run named
/// with `--rules`, read once before the run starts.
#[derive(Debug, Clone)]
pub struct RunRuleProfile {
    profile: RuleProfile,
    is_user_default: bool,
}

impl RunRuleProfile {
    /// The profile's name.
    pub fn name(&self) -> &str {
        &self.profile.name
    }
}

/// The profile `--rules <text>` names, read-only, from the person's own
/// rule-profile library (the carve-out of
/// [`crate::rule_profiles::user_profiles_dir`]): `user_default` (or `User
/// Default`) for their `User Default` profile, else the profile of that name
/// as written. A name no profile has, a path, the shipped name in another
/// case or a profile that cannot be read is refused, with the names there
/// are.
pub fn read_run_rule_profile(text: &str) -> Result<RunRuleProfile, String> {
    use crate::rule_profiles::{self, USER_DEFAULT_PROFILE_NAME};
    let is_user_default = text == USER_DEFAULT_RULES || text == USER_DEFAULT_PROFILE_NAME;
    let name = if is_user_default {
        USER_DEFAULT_PROFILE_NAME
    } else {
        text
    };
    let dir = rule_profiles::user_profiles_dir();
    match rule_profiles::profile_named(dir.as_deref(), name) {
        Ok(profile) => Ok(RunRuleProfile {
            profile,
            is_user_default,
        }),
        Err(why) => {
            let listing = rule_profiles::list_library(dir.as_deref());
            let names: Vec<String> = listing
                .profiles
                .iter()
                .map(|listed| match listed.kind {
                    rule_profiles::ProfileKind::UserDefault => USER_DEFAULT_RULES.to_string(),
                    _ => format!("\"{}\"", listed.profile.name),
                })
                .collect();
            Err(format!(
                "--rules: {why}; the rule profiles here are {}",
                names.join(", ")
            ))
        }
    }
}

/// The largest file a headless run reads for a query without being named it:
/// the runner's default file size cap.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Where a library write lands (#3425).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryWriteTarget {
    /// A library file on this machine: the write confinement applies to it.
    LocalFile(PathBuf),
    /// A library on a library server. `file` is the `.snxlib` that names it
    /// (its identity here, not a write target), `origin` the server, and
    /// `keychain_entry` the keychain entry its token is read from, if any.
    Server {
        file: PathBuf,
        origin: String,
        keychain_entry: Option<String>,
    },
}

/// The library-server origin a `--trust-origin` value names, spelled as the
/// keychain account binds it (default ports folded away), or why it is not an
/// origin. A path, query, fragment or user info is refused: the flag trusts a
/// server, not an address on it.
pub fn trusted_origin_of(text: &str) -> Result<String, String> {
    let text = text.trim();
    let not_origin = || format!("--trust-origin `{text}` must be scheme://host[:port]");
    let (_, rest) = text.split_once("://").ok_or_else(not_origin)?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return Err(not_origin());
    }
    crate::library::database_mounts::origin_of(text)
        .map_err(|_| format!("--trust-origin `{text}` is not a server origin"))
}

/// Trust exactly `origins` for library servers in this headless run, and no
/// other: they become the confirmed origins of the run's throwaway config
/// root, which nothing else has written. Call it after
/// [`crate::config_root::set_config_root_override`] and before
/// [`Signex::boot_headless`] mounts a project's libraries.
pub fn trust_library_origins(origins: &[String]) -> Result<(), String> {
    if !crate::config_root::is_override_active() {
        return Err("origins are trusted only under a config root override".into());
    }
    for origin in origins {
        if !crate::fonts::confirm_library_origin(origin) {
            return Err(format!("could not record the trusted origin {origin}"));
        }
    }
    // Also the switch that makes this a run that may read a token from the
    // environment (for a trusted origin); the window never turns it on.
    crate::library::database_mounts::enable_headless_origin_trust();
    Ok(())
}

/// Why [`Signex::boot_headless`] refused.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeadlessBootError {
    /// No [`crate::config_root::set_config_root_override`]: a headless run
    /// would read and write the user's real config.
    NoConfigRootOverride,
    /// A path to open is relative, so it would depend on the process's
    /// working folder (the dialog answers follow the same rule).
    NotAbsolute(PathBuf),
}

impl std::fmt::Display for HeadlessBootError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoConfigRootOverride => {
                f.write_str("a headless run needs a config root override set first")
            }
            Self::NotAbsolute(path) => {
                write!(f, "{} is not an absolute path", path.display())
            }
        }
    }
}

impl std::error::Error for HeadlessBootError {}

#[cfg(any(test, feature = "__internal_tests"))]
fn answer_window_dialogs(app: &mut Signex, answers: crate::io_ports::HeadlessAnswers) {
    app.ui_state.io = crate::io_ports::IoPorts::headless(answers);
}

impl Signex {
    /// Boot for a headless run, opening `paths` like a command-line launch
    /// and checking a project that stores no rules with `rules`, standing in
    /// for the machine's User Default profile, which is not read. A check
    /// report names `rules` as `rule_source: "user_default"`, since they take
    /// that profile's place.
    ///
    /// Unlike [`Signex::boot`] it does not sweep or move recovery copies,
    /// scan fonts (see [`crate::fonts::catalog::install_before_boot`]),
    /// migrate or load rule profiles, or probe the desktop. Dialogs are
    /// answered from [`crate::io_ports::HeadlessAnswers`] and launches are
    /// refused ([`crate::io_ports::IoPorts::headless`]).
    pub fn boot_headless(
        paths: Vec<PathBuf>,
        rules: &RuleProfile,
    ) -> Result<(Box<Self>, Task<Message>), HeadlessBootError> {
        Self::boot_headless_inner(paths, Some(rules), None)
    }

    /// The headless configurator's one step for the IO ports and the
    /// confine rule together: dialogs answered from `answers`, launches
    /// refused ([`crate::io_ports::IoPorts::headless`]), the confine rule
    /// narrowed so a person reaches only the project folder, as an agent does
    /// (ADR-0006 N12), and no version recorder: one installed before is
    /// dropped here, one installed after by [`Self::configure_ports`].
    pub fn configure_headless(&mut self, answers: crate::io_ports::HeadlessAnswers) {
        self.ui_state.io = crate::io_ports::IoPorts::headless(answers);
        self.document_state.confine_to_project();
        if let Some(ports) = &self.effect_ports {
            ports.drop_version_recorder();
        }
    }

    /// The window's app for a test: its dialogs answered from `answers`, its
    /// person confined as in the window, so a file picked anywhere may be
    /// written. [`Self::configure_headless`] narrows that person too.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub fn answer_window_dialogs(&mut self, answers: crate::io_ports::HeadlessAnswers) {
        answer_window_dialogs(self, answers)
    }

    /// The configurator's step for the host clock: a test pins it here
    /// (`Clock::Fixed`) instead of writing the port's field (ADR-0006 N12).
    #[cfg(test)]
    pub(crate) fn configure_clock(&mut self, clock: crate::io_ports::Clock) {
        configure_clock(self, clock)
    }

    /// Whether the confine rule keeps every person and agent inside the
    /// project folder, as [`Self::configure_headless`] leaves it.
    pub fn confines_every_subject_to_project(&self) -> bool {
        self.document_state
            .admission
            .confine()
            .confines_every_subject_to_project()
    }

    /// [`Self::boot_headless`] checking a project that stores no rules with
    /// the built-in defaults: no profile of the person's is read, so the same
    /// command gives the same result on every machine (#3625, reverting the
    /// #3600 default; ADR-0006 N11). A run that wants one names it with
    /// `--rules` ([`Self::boot_headless_with_rules`]). A check report names
    /// the source (`rule_set.rule_source`).
    pub fn boot_headless_hermetic(
        paths: Vec<PathBuf>,
    ) -> Result<(Box<Self>, Task<Message>), HeadlessBootError> {
        Self::boot_headless_inner(paths, None, None)
    }

    /// [`Self::boot_headless`] checking a project that stores no rules with
    /// the profile the run named ([`read_run_rule_profile`], #3625). A check
    /// report names it (`rule_source` `user_default` or `named_profile`,
    /// `rule_profile`).
    pub fn boot_headless_with_rules(
        paths: Vec<PathBuf>,
        rules: &RunRuleProfile,
    ) -> Result<(Box<Self>, Task<Message>), HeadlessBootError> {
        let (mut app, task) = Self::boot_headless_inner(paths, Some(&rules.profile), None)?;
        app.document_state
            .set_machine_rules_origin(MachineRulesOrigin::Named {
                name: rules.profile.name.clone(),
                is_user_default: rules.is_user_default,
            });
        Ok((app, task))
    }

    /// [`Self::boot_headless`] keeping `undo_depth` undo steps in every
    /// history, over the `undo_depth` of the config root's `prefs.json`.
    /// `undo_depth` is the option as typed: one above
    /// [`signex_history::MAX_UNDO_DEPTH`] is clamped to it, zero or text
    /// that is not a whole number gives the default, and either is logged
    /// as a warning (stderr under a headless run) naming the value.
    pub fn boot_headless_with_undo_depth(
        paths: Vec<PathBuf>,
        rules: &RuleProfile,
        undo_depth: &str,
    ) -> Result<(Box<Self>, Task<Message>), HeadlessBootError> {
        Self::boot_headless_inner(paths, Some(rules), Some(undo_depth))
    }

    fn boot_headless_inner(
        paths: Vec<PathBuf>,
        rules: Option<&RuleProfile>,
        undo_depth: Option<&str>,
    ) -> Result<(Box<Self>, Task<Message>), HeadlessBootError> {
        if !crate::config_root::is_override_active() {
            return Err(HeadlessBootError::NoConfigRootOverride);
        }
        if let Some(path) = paths.iter().find(|path| !path.is_absolute()) {
            return Err(HeadlessBootError::NotAbsolute(path.clone()));
        }
        let (mut app, boot) = Self::new_boxed();
        if let Some(text) = undo_depth {
            let read = crate::undo_depth::parse_undo_depth_text(text);
            if let Some(problem) = &read.problem {
                crate::diagnostics::log_warning(problem.clone());
            }
            app.set_undo_depth(read.depth);
        }
        app.configure_headless(Default::default());
        // No window to keep answering: the board work runs inline, so an
        // edit's answer holds its fills and no settle budget drops a job.
        app.interaction_state.pcb_ratsnest.run_inline();
        // A headless run never listens, whatever the config root says.
        app.ui_state.agent_connections_enabled = false;
        app.ui_state.preferences_draft_agent_connections_enabled = false;
        // No window to mark: `check_erc` is a headless run's check (#1288).
        app.ui_state.live_erc.runs_here = false;
        // And lists no project: the run holds its own (`ProjectLease::hold`).
        app.agent.lists_projects = false;
        // Without `rules` nothing is read: the built-in defaults stand, and a
        // check report says no profile was named.
        let rules_applied = match rules {
            Some(rules) => app.handle_user_default_loaded(&Ok(Some(rules.clone()))),
            None => {
                app.document_state
                    .set_machine_rules_origin(MachineRulesOrigin::Hermetic);
                Task::none()
            }
        };
        let opens = Self::startup_open_messages(paths)
            .into_iter()
            .map(Task::done);
        Ok((
            app,
            Task::batch([boot, rules_applied].into_iter().chain(opens)),
        ))
    }

    /// Which rules a project that stores none is checked with, as a check
    /// report names them (`built_in_defaults` in a hermetic run, with why),
    /// for a runner's log.
    pub fn machine_rule_source(&self) -> String {
        let source = self.document_state.machine_rules.rule_source(false);
        match self.rule_source_note(false) {
            Some(note) => format!("{source} ({note})"),
            None => source.to_string(),
        }
    }

    /// Journal this run's agent commands in the project's `.signex/` (#2253):
    /// call it only for a run that may write files, since a run that may not
    /// leaves the project folder as it found it. `capabilities` is what the
    /// run was given (`read`, `save`, `allow-path:..`). Returns the task that
    /// writes the start of the run, to be driven like any other.
    pub fn start_agent_journals(
        &mut self,
        client: &str,
        capabilities: Vec<String>,
    ) -> Task<Message> {
        self.agent.journals_on = true;
        self.agent.run_client = Some(client.to_string());
        let pid = Some(std::process::id());
        let open = self.open_project_files();
        self.journal_access_to(&open, |ts, folder| {
            crate::app::agent::journal::AccessEntry::new(ts, "started", "headless")
                .with_peer(pid, Some(client.to_string()))
                .with_capabilities(crate::app::agent::journal::record::rights_within(
                    &capabilities,
                    folder,
                ))
        })
    }

    /// The task that journals the end of a run begun with
    /// [`Self::start_agent_journals`]; nothing for a run that did not.
    pub fn end_agent_journals(&mut self) -> Task<Message> {
        let pid = Some(std::process::id());
        let client = self.agent.run_client.clone();
        let open = self.open_project_files();
        self.journal_access_to(&open, |ts, _| {
            crate::app::agent::journal::AccessEntry::new(ts, "ended", "headless")
                .with_peer(pid, client.clone())
        })
    }

    /// The file the document `text` names (an id or an absolute path) is
    /// held as, for a runner that checks the file before it lets a command
    /// act on it (#2172). Never the active document: an id or path that names
    /// none, or a document with no file, is an `Err` with the reason.
    pub fn document_path(&mut self, text: &str) -> Result<PathBuf, String> {
        let target = DocumentTarget::parse(text)
            .map_err(|expected| format!("`{text}` must be {expected}"))?;
        self.reconcile_document_ids();
        let entry = self.resolve_document_target(&target)?;
        entry
            .path
            .ok_or_else(|| format!("{} has no file", entry.name))
    }

    /// The `.snxlib` the open library `text` names (its id, or its path), for
    /// a runner that checks the file before it lets a library write run
    /// (#2944). A relative path is read as a row command reads it: in a run
    /// scoped by [`Self::scope_libraries_to_run`] against the run's own
    /// project, whichever sheet is edited; else against the edited sheet's
    /// project, else the only open one (#4048). An `Err` carries the reason
    /// when no open library is named.
    pub fn library_path(&self, text: &str) -> Result<PathBuf, String> {
        self.open_library_for_runner(text)
            .map(|library| library.root.clone())
    }

    /// The headless run started on `project` (a project file or a loose
    /// sheet) reads relative library paths against that project, or the loose
    /// sheet's folder, whichever sheet is edited. A command's `document` may
    /// move that only to a loose sheet inside the run file's folder: another
    /// project is out of scope for a relative path, never read against, and
    /// the refusal tells nothing of it (#4048). An id or an absolute path
    /// still names any open library.
    pub fn scope_libraries_to_run(&mut self, project: PathBuf) {
        scope_libraries_to_run(self, project)
    }

    /// Where a write to the open library `text` names lands: a local library
    /// file, or the library server a Database library lives on. For a runner
    /// that confines library writes (#3425); `text` is read as in
    /// [`Self::library_path`]. An `Err` carries the reason when no open
    /// library is named or its server does not resolve.
    pub fn library_write_target(&self, text: &str) -> Result<LibraryWriteTarget, String> {
        let library = self.open_library_for_runner(text)?;
        let handle = self.library.mounts.get(library.library_id);
        let Some((url, auth)) = handle.and_then(LibraryHandle::server) else {
            return Ok(LibraryWriteTarget::LocalFile(library.root.clone()));
        };
        let origin = crate::library::database_mounts::origin_of(url)
            .map_err(|why| format!("library `{}`: {why}", library.display_name))?;
        let keychain_entry = auth.strip_prefix("@signex-keychain:").map(str::to_owned);
        Ok(LibraryWriteTarget::Server {
            file: library.root.clone(),
            origin,
            keychain_entry,
        })
    }

    /// The files, besides `path` itself, that saving the document at `path`
    /// can write (#2172), for a runner that checks them before it lets the
    /// command run. A project file also creates its pending libraries; a
    /// sheet saved `as_copy` re-points its project file and rewrites the
    /// project's sheets that may reference it. A plain sheet save writes
    /// nothing else.
    pub fn save_side_writes(&self, path: &std::path::Path, as_copy: bool) -> Vec<PathBuf> {
        let docs = &self.document_state;
        if let Some(project) = docs.projects.iter().find(|p| p.path == path) {
            return project
                .pending_libraries
                .values()
                .map(|spec| spec.lib_path.clone())
                .collect();
        }
        // A board's Save As does not re-point its project (#2331).
        let sheet_copy = as_copy && !crate::app::is_pcb_path(path);
        let Some(project) = docs.document_project(path).filter(|_| sheet_copy) else {
            return Vec::new();
        };
        let Some(idx) = docs.projects.iter().position(|p| p.id == project.id) else {
            return Vec::new();
        };
        let plan = self.plan_reference_rewrites(idx, path, "");
        let mut writes = self.disk_parent_candidates(Some(project.id), &plan, path);
        writes.push(project.path.clone());
        writes
    }

    /// Let this headless run's notebook export run Python cells, for a run
    /// that holds the `run-cells` capability: by the person's own kept
    /// `answers` ([`user_cell_trust_answers`]), so a project folder whose
    /// cells the person never allowed in Signex runs none (Q66, Q67; the
    /// 2026-11-27 security review, M4). Without it no headless run runs a
    /// cell and the export prints the cached results.
    pub fn allow_headless_cells(&mut self, answers: CellTrustAnswers) {
        self.ui_state.notebook_tabs.cells.headless_answers = Some(answers);
    }

    /// The dialog answers of an app from [`Self::boot_headless`]; `None`
    /// for an app with native dialogs.
    pub fn headless_answers(&self) -> Option<&HeadlessAnswers> {
        match &self.ui_state.io.picker {
            Picker::Headless(answers) => Some(answers),
            Picker::Native => None,
        }
    }

    /// The name of the refusal the last request answered with, taken: the
    /// result line carries it as `code` (#4132). `None` for a refusal
    /// without a name, and for anything but a refusal.
    pub fn take_refusal_code(&mut self) -> Option<&'static str> {
        take_refusal_code(self)
    }

    /// Is `command` a query of this app, a built-in one or one it was built
    /// with: does it answer with data and change nothing?
    #[must_use]
    pub fn is_query_command(&self, command: &AppCommandId) -> bool {
        is_query_command(self, command)
    }

    /// Run the command `command` with `args` as every GUI surface runs it,
    /// and say what happened. On an app that was not booted headless (no
    /// config root override, native dialogs, launches not refused, a version
    /// recorder installed, or a confine rule that lets a person past the
    /// project folder) nothing runs: [`CommandOutcome::NotHeadless`].
    pub fn dispatch_command_headless(
        &mut self,
        command: &AppCommandId,
        args: CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        if !booted_headless(self) {
            return (CommandOutcome::NotHeadless, Task::none());
        }
        ask_and_run_headless(self, command, args)
    }

    /// [`Self::dispatch_command_headless`] on the `right` a headless request
    /// was given (`run_command_request`); `None` for a command without a
    /// catalog row, which runs nothing.
    pub(crate) fn run_headless_request(
        &mut self,
        command: &AppCommandId,
        args: CommandArgs,
        right: Option<RunRight>,
    ) -> (CommandOutcome, Task<Message>) {
        run_headless_request(self, command, args, right)
    }

    /// A test's way past the headless check, for an app made by `Signex::new`
    /// (and the test adapter's agent calls, `crate::test_adapter`).
    #[cfg(any(test, feature = "__internal_tests"))]
    pub(crate) fn run_headless_command_in_test(
        &mut self,
        command: &AppCommandId,
        args: CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        ask_and_run_headless(self, command, args)
    }

    /// [`Self::dispatch_command_headless`] past its check that the app was
    /// booted headless, on the `right` its caller was given: `None` for a
    /// command without a catalog row.
    fn run_headless_command(
        &mut self,
        command: &AppCommandId,
        args: CommandArgs,
        right: Option<RunRight>,
    ) -> (CommandOutcome, Task<Message>) {
        self.extensions.fix();
        // A command whose whole effect is window UI is refused, never `Ran`
        // (#2170), an installed extension's as well (#2495). The GUI dispatch
        // never reads this.
        if let Some(reason) = self
            .command_metadata(command)
            .and_then(|meta| meta.headless_refusal())
        {
            return (CommandOutcome::disabled(reason), Task::none());
        }
        // No `update` runs here, so a footprint's owner reads the open
        // libraries as they are now (#3803).
        self.sync_open_library_files();
        // Operands run only through the command's own operand handler; one
        // without a handler is refused, never run as if it had none (#2155).
        let missing = (!args.has_operands())
            .then(|| {
                crate::app::command::missing_headless_operand(self.commands.catalog(), command)
            })
            .flatten();
        let opening = crate::app::command::answers_with_the_new_document(command)
            .then(|| self.open_snapshot(&args));
        // A command client's open of a library is refused before it opens
        // anything (#4062).
        if let Some(refused) = opening
            .as_ref()
            .and_then(|snapshot| snapshot.refused_up_front(command))
        {
            self.clear_command_refusal();
            return (refused, Task::none());
        }
        // A headless run is an agent's: this process is its pid.
        let origin = crate::app::agent::Origin::agent(Some(std::process::id()));
        let result = self.with_origin(origin, |app| {
            let Some(right) = right else {
                return headless_answer(app, command, args);
            };
            if let Some(answered) = app.run_query_headless(command, &args) {
                answered
            } else if let Some(name) = missing {
                (
                    CommandOutcome::disabled(format!(
                        "`{}` needs the operand `{name}`",
                        command.as_str()
                    )),
                    Task::none(),
                )
            } else if args.has_operands()
                || crate::app::command::runs_headless_without_operands(command)
            {
                app.run_headless_operands(command, &args, right)
            } else {
                let by_id = args.clone();
                app.journaled(command, &by_id, |app| {
                    with_right(app, right, |app| {
                        app.dispatch_command_reporting(command, args, None)
                    })
                })
            }
        });
        // Open and New answer with the document they made, once it exists;
        // an edit that waits for its reads answers once it ran on them.
        let result = match (opening, result) {
            (Some(snapshot), (CommandOutcome::Ran, task)) => {
                self.settle_and_answer_new_document(command, snapshot, task)
            }
            (_, (CommandOutcome::Deferred { ticket }, task)) => self.settle_deferred(ticket, task),
            (_, result) => result,
        };
        // A refusal slot the snapshot armed never outlives the request (#4064).
        self.clear_command_refusal();
        // No `update` runs here, so a history the command created gets its
        // depth now.
        self.sync_undo_depth();
        result
    }
}

/// Whether `app` was booted headless, with everything that keeps its commands
/// off the person's machine.
fn booted_headless(app: &Signex) -> bool {
    crate::config_root::is_override_active()
        && app.headless_answers().is_some()
        && app.ui_state.io.opener == crate::io_ports::Opener::Refuse
        && !(app.effect_ports.as_ref()).is_some_and(|ports| ports.records_versions())
        && app.confines_every_subject_to_project()
}

fn run_headless_request(
    app: &mut Signex,
    command: &AppCommandId,
    args: CommandArgs,
    right: Option<RunRight>,
) -> (CommandOutcome, Task<Message>) {
    if !booted_headless(app) {
        return (CommandOutcome::NotHeadless, Task::none());
    }
    app.run_headless_command(command, args, right)
}

/// Run `command` without a request around it: admission is asked here, for
/// the agent a headless run is, on this process's connection.
fn ask_and_run_headless(
    app: &mut Signex,
    command: &AppCommandId,
    args: CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let (peer, _) = app.request_source(RequestSurface::Headless);
    match app.row_right((command, &args), &app.agent_subject(), &peer) {
        Ok(right) => app.run_headless_command(command, args, Some(right)),
        Err(RuleId::NoCatalogRow) => app.run_headless_command(command, args, None),
        Err(rule) => {
            let reason = admission_refusal(command, rule);
            (CommandOutcome::Disabled { reason }, Task::none())
        }
    }
}

#[cfg(test)]
fn configure_clock(app: &mut Signex, clock: crate::io_ports::Clock) {
    app.ui_state.io.clock = clock;
}

fn scope_libraries_to_run(app: &mut Signex, project: PathBuf) {
    app.agent.run_project = Some(project);
}

fn take_refusal_code(app: &mut Signex) -> Option<&'static str> {
    app.document_state.take_refusal_code()
}

fn is_query_command(app: &Signex, command: &AppCommandId) -> bool {
    app.commands.is_query(command.as_str())
}
