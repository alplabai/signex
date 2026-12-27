//! The machine's ERC rules (#1608): what a project that stores no rules of its
//! own runs with, and what the ERC dialog edits when no project is open.
//!
//! They live in the `User Default` rule profile, the same store as every other
//! profile, not in `prefs.json`. `DocumentState::machine_rules` is the
//! in-memory copy the ERC run and the dialog read; every edit updates it and
//! queues a write of the profile. File IO
//! runs in a `Task`, one write at a time (`DocumentState::profile_writes`
//! holds their order), and the
//! quit path waits for the queue (`wait_for_profile_writes_then`).

use std::sync::Arc;

use iced::Task;
use signex_erc::project_rules::profile::adopt_profile;
use signex_i18n::RenderTranslatable;
use signex_types::project::RuleProfile;

use super::super::super::state::rule_profile_ui::{
    Dispatch, FailedWrites, MachineRulesIssue, QueuedWrite, WriteOutcome, drain,
};
use super::super::super::*;
use super::rule_profiles::blocking;
use crate::app::core::checks::machine_rules::{MachineRulesOrigin, MachineRulesRefused};
use crate::rule_profiles::{self, ProfileKind, USER_DEFAULT_PROFILE_NAME};

impl Signex {
    /// Why edits of the machine's rules are not being saved, for the ERC
    /// dialog and the Rule Profiles page.
    pub(crate) fn machine_rules_issue(&self) -> Option<MachineRulesIssue<'_>> {
        machine_rules_issue(self)
    }

    /// [`Self::machine_rules_issue`] as the plain sentence the user reads.
    #[cfg(test)]
    pub(crate) fn machine_rules_notice(&self) -> Option<String> {
        let notice = self.machine_rules_issue()?.localized(&self.ui_state.i18n);
        Some(notice.into_string().replace(['\u{2068}', '\u{2069}'], ""))
    }

    /// Set one rule's severity in the machine's rules and queue the write.
    pub(crate) fn set_machine_severity(
        &mut self,
        rule: signex_erc::RuleKind,
        severity: signex_erc::Severity,
    ) -> Task<Message> {
        set_machine_severity(self, rule, severity)
    }

    /// Cycle one pin-matrix cell (and its mirror, so the dialog never shows
    /// two verdicts for one pair) in the machine's rules and queue the write.
    pub(crate) fn cycle_machine_pin_cell(&mut self, row: u8, col: u8) -> Task<Message> {
        cycle_machine_pin_cell(self, row, col)
    }

    /// Put the machine's rules back to the shipped ones.
    pub(crate) fn reset_machine_rules(&mut self) -> Task<Message> {
        reset_machine_rules(self)
    }

    /// Queue a write of the in-memory machine rules to the `User Default`
    /// profile, and show them in an open Preferences profile list.
    fn persist_machine_rules(&mut self) -> Task<Message> {
        persist_machine_rules(self)
    }

    /// Put `erc` on the `User Default` row of the profile listing.
    fn show_machine_rules(&mut self, erc: &signex_types::project::ErcRules) {
        show_machine_rules(self, erc)
    }

    /// After a read of the library: while the machine's rules are not saving,
    /// ERC runs with the in-memory rules, so the page shows those and not the
    /// older file.
    pub(crate) fn keep_unsaved_machine_rules_shown(&mut self) {
        keep_unsaved_machine_rules_shown(self)
    }

    /// Hand `write` to the queue; the returned Task is the worker when the
    /// queue was idle, else nothing (the write waits its turn).
    pub(crate) fn submit_profile_write(&mut self, key: &str, write: QueuedWrite) -> Task<Message> {
        submit_profile_write(self, key, write)
    }

    /// A queued write ended. A failure is logged and shown on the Rule Profiles
    /// page (and in the ERC dialog for the machine's rules). The page reads
    /// the files again: a library profile goes back to what its file holds,
    /// while the machine's rules stay as ERC runs them, marked as not saved.
    pub(crate) fn handle_profile_write_finished(
        &mut self,
        result: &Result<WriteOutcome, String>,
    ) -> Task<Message> {
        handle_profile_write_finished(self, result)
    }

    /// Run every queued profile write, in order, before `next`. The quit path
    /// calls this: a snapshot still waiting behind the running write must not
    /// be lost when the process exits.
    pub(crate) fn wait_for_profile_writes_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_profile_writes_then(self, next)
    }

    /// The writes still queued, for a worker that must read the profile
    /// library after them (`drain` first, then read).
    pub(crate) fn pending_profile_writes(&self) -> Vec<Dispatch> {
        pending_profile_writes(self)
    }

    /// The quit ran the queued writes: each failure ends as a failed write
    /// of the queue's worker does, and is logged as lost at quit. A failure
    /// the worker logged before the quit met it is in Messages already, so
    /// the quit adds no line.
    pub(crate) fn handle_profile_writes_flushed(
        &mut self,
        result: &Result<(), FailedWrites>,
    ) -> Task<Message> {
        if let Err(failed) = result {
            for write in &failed.0 {
                // Logged once, by whichever runner met the failure first. The
                // reason comes first, so the 160-byte cut keeps it.
                if self.profile_write_gate.claim_log(write.seq) {
                    crate::diagnostics::log_warning(format!(
                        "{} (profile {:?}, at quit)",
                        write.why, write.key
                    ));
                }
            }
            self.end_failed_profile_writes(failed);
        }
        Task::none()
    }

    /// Put where a check's rules came from in its report's `rule_set` (#3600):
    /// `rule_source`, and `rule_source_note` when the built-in defaults or
    /// unsaved edits stand in for the machine's rules. Returns the warning the report carries
    /// when the `User Default` profile could not be read.
    pub(crate) fn insert_rule_source(
        &self,
        project_stores_rules: bool,
        rule_set: &mut serde_json::Map<String, serde_json::Value>,
    ) -> Option<String> {
        insert_rule_source(self, project_stores_rules, rule_set)
    }

    /// What a check says of a project whose stored rule set this build cannot
    /// read: which rules ran instead, by where the machine's rules came from
    /// (#3625): `User Default`, the profile a run named with `--rules`, or
    /// the built-in defaults.
    pub(crate) fn unreadable_rules_note(&self) -> String {
        unreadable_rules_note(self)
    }

    /// Why a check that uses the machine's rules runs with the built-in
    /// defaults or with unsaved edits, or why a profile the run named did
    /// not run, in en-US (the check report's language); `None` otherwise.
    pub(crate) fn rule_source_note(&self, project_stores_rules: bool) -> Option<String> {
        rule_source_note(self, project_stores_rules)
    }

    /// Boot task, after the migration: read the `User Default` profile into
    /// the in-memory machine rules.
    pub(crate) fn load_user_default_task() -> Task<Message> {
        Self::load_user_default_task_from(rule_profiles::profiles_dir())
    }

    /// [`Self::load_user_default_task`] from the profile library `dir`. A
    /// headless run reads none (#3625).
    pub(crate) fn load_user_default_task_from(dir: Option<std::path::PathBuf>) -> Task<Message> {
        let Some(dir) = dir else {
            return Task::done(Message::Erc(ErcMsg::UserDefaultLoaded(Arc::new(Ok(None)))));
        };
        blocking(
            move || rule_profiles::load_user_default(&dir),
            |joined| Message::Erc(ErcMsg::UserDefaultLoaded(Arc::new(joined.and_then(|r| r)))),
        )
    }

    pub(crate) fn handle_user_default_loaded(
        &mut self,
        result: &Result<Option<RuleProfile>, String>,
    ) -> Task<Message> {
        handle_user_default_loaded(self, result)
    }
}

/// Log why the core refused an edit of the machine's rules (#3603). The ERC
/// dialog says so too (`machine_rules_issue`).
fn log_machine_rules_refused(refused: &MachineRulesRefused) {
    match refused {
        MachineRulesRefused::ReadOnly(why) => {
            crate::diagnostics::log_warning(format!(
                "The machine's ERC rules are read-only this session: {why}"
            ));
        }
        MachineRulesRefused::Loading => {
            crate::diagnostics::log_warning(
                "The machine's ERC rules are still loading from the User Default profile; \
                 try the change again in a moment.",
            );
        }
    }
}

fn machine_rules_issue(app: &Signex) -> Option<MachineRulesIssue<'_>> {
    let machine = &app.document_state.machine_rules;
    if let Some(why) = machine.locked.as_deref() {
        return Some(MachineRulesIssue::ReadOnly(why));
    }
    if machine.loading {
        return Some(MachineRulesIssue::Loading);
    }
    app.ui_state
        .machine_rules_problem
        .as_deref()
        .map(MachineRulesIssue::NotSaving)
}

fn set_machine_severity(
    app: &mut Signex,
    rule: signex_erc::RuleKind,
    severity: signex_erc::Severity,
) -> Task<Message> {
    let edited = app.document_state.set_machine_rule_severity(rule, severity);
    persist_machine_rules_edit(app, edited)
}

fn cycle_machine_pin_cell(app: &mut Signex, row: u8, col: u8) -> Task<Message> {
    let edited = app.document_state.cycle_machine_pin_pair(row, col);
    persist_machine_rules_edit(app, edited)
}

fn reset_machine_rules(app: &mut Signex) -> Task<Message> {
    let edited = app.document_state.reset_machine_erc_rules();
    persist_machine_rules_edit(app, edited)
}

/// Queue the write of an edit the core made, or log why it refused one.
fn persist_machine_rules_edit(
    app: &mut Signex,
    edited: Result<(), MachineRulesRefused>,
) -> Task<Message> {
    match edited {
        Ok(()) => app.persist_machine_rules(),
        Err(refused) => {
            log_machine_rules_refused(&refused);
            Task::none()
        }
    }
}

fn persist_machine_rules(app: &mut Signex) -> Task<Message> {
    let erc = signex_erc::project_rules::seed_from_overrides(
        &app.document_state.machine_rules.severity,
        &app.document_state.machine_rules.pin_matrix,
    );
    app.show_machine_rules(&erc);
    app.submit_profile_write(USER_DEFAULT_PROFILE_NAME, QueuedWrite::UserDefault(erc))
}

fn show_machine_rules(app: &mut Signex, erc: &signex_types::project::ErcRules) {
    if let Some(entry) = app
        .ui_state
        .profile_manager
        .listing
        .profiles
        .iter_mut()
        .find(|l| l.kind == ProfileKind::UserDefault)
    {
        entry.profile.erc = adopt_profile(&entry.profile.erc, erc);
    }
}

fn keep_unsaved_machine_rules_shown(app: &mut Signex) {
    if app.ui_state.machine_rules_problem.is_none() {
        return;
    }
    let erc = signex_erc::project_rules::seed_from_overrides(
        &app.document_state.machine_rules.severity,
        &app.document_state.machine_rules.pin_matrix,
    );
    app.show_machine_rules(&erc);
}

fn submit_profile_write(app: &mut Signex, key: &str, write: QueuedWrite) -> Task<Message> {
    if rule_profiles::profiles_dir().is_none() {
        let why = "This platform has no config folder for rule profiles, so the change is \
                       kept for this session only.";
        crate::diagnostics::log_warning(why);
        // The page's Saved pill reads these: the change reached no file.
        if matches!(write, QueuedWrite::UserDefault(_)) {
            app.ui_state.machine_rules_problem = Some(why.into());
        } else {
            let manager = &mut app.ui_state.profile_manager;
            manager.status = Some((true, why.into()));
            manager.failed_write = Some(key.to_lowercase());
        }
        return Task::none();
    }
    match app.document_state.order_profile_write(key, write) {
        Some(write) => run_profile_write(app.join_profile_write(write)),
        None => Task::none(),
    }
}

fn handle_profile_write_finished(
    app: &mut Signex,
    result: &Result<WriteOutcome, String>,
) -> Task<Message> {
    use crate::app::core::checks::profile_writes::ProfileWriteEnd;
    let ended = app
        .document_state
        .running_profile_write()
        .map(|w| (w.write.target(), w.key.clone(), w.seq));
    // A failure another runner met and logged is not logged again.
    let gate = &app.profile_write_gate;
    if let Err(why) = result
        && ended
            .as_ref()
            .is_none_or(|(_, _, seq)| gate.claim_log(*seq))
    {
        crate::diagnostics::log_warning(why);
    }
    if let Some((target, key, seq)) = ended {
        let end = match result {
            Err(why) => ProfileWriteEnd::Failed(why),
            // Another runner landed this write and reports it.
            Ok(WriteOutcome::Skipped) => ProfileWriteEnd::RanElsewhere,
            Ok(WriteOutcome::Done(_)) => ProfileWriteEnd::Landed,
        };
        app.end_profile_write(target, &key, seq, end);
        // Ended in the core: the gate lets go of its end. A New Project or
        // quit snapshot joined to the write keeps it, so its late run still
        // gets this failure.
        app.profile_write_gate.forget(seq);
    }
    if let Ok(WriteOutcome::Done(Some(profile))) = result {
        app.ui_state
            .profile_manager
            .replace_profile(profile.as_ref().clone());
    }
    match app.document_state.finish_profile_write() {
        Some(next) => run_profile_write(app.join_profile_write(next)),
        None => {
            let manager = &mut app.ui_state.profile_manager;
            // A listing held back (even the first one, before the pane
            // counted as loaded) or owed by a failed write is read now.
            if std::mem::take(&mut manager.relist_pending) {
                return Signex::list_profiles_task();
            }
            Task::none()
        }
    }
}

fn wait_for_profile_writes_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let pending = pending_profile_writes(app);
    let Some(dir) = rule_profiles::profiles_dir().filter(|_| !pending.is_empty()) else {
        return next;
    };
    let ran = pending.clone();
    blocking(
        move || drain(&dir, &pending),
        move |joined| {
            let flushed = quit_flush_result(joined, &ran);
            Message::Erc(ErcMsg::ProfileWritesFlushed(Arc::new(flushed)))
        },
    )
    .chain(next)
}

/// What the quit's flush reports: the worker's own result, or every write it
/// held as failed when the worker died, since each write's end is unknown and
/// so each counts as not saved.
fn quit_flush_result(
    joined: Result<Result<(), FailedWrites>, String>,
    ran: &[Dispatch],
) -> Result<(), FailedWrites> {
    joined.unwrap_or_else(|why| Err(FailedWrites::all(ran, &why)))
}

fn pending_profile_writes(app: &Signex) -> Vec<Dispatch> {
    let writes = app.document_state.queued_profile_writes().into_iter();
    writes.map(|write| app.join_profile_write(write)).collect()
}

fn insert_rule_source(
    app: &Signex,
    project_stores_rules: bool,
    rule_set: &mut serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
    let machine = &app.document_state.machine_rules;
    rule_set.insert(
        "rule_source".into(),
        machine.rule_source(project_stores_rules).into(),
    );
    // A profile the run named (#3625) is the rule set's profile too.
    if let Some(name) = machine.named_profile().filter(|_| !project_stores_rules) {
        rule_set.insert("rule_profile".into(), name.into());
        rule_set.insert("profile".into(), name.into());
    }
    let note = app.rule_source_note(project_stores_rules)?;
    rule_set.insert("rule_source_note".into(), note.clone().into());
    matches!(machine.origin, MachineRulesOrigin::Unreadable(_)).then_some(note)
}

fn unreadable_rules_note(app: &Signex) -> String {
    use signex_erc::rule_source as note;
    let said = match &app.document_state.machine_rules.origin {
        MachineRulesOrigin::UserDefault => note::unreadable_rules_user_default(),
        MachineRulesOrigin::Named { name, .. } => note::unreadable_rules_named(name),
        MachineRulesOrigin::Hermetic => note::unreadable_rules_hermetic(),
        MachineRulesOrigin::EditedUnsaved => note::unreadable_rules_edited_unsaved(),
        MachineRulesOrigin::NotRead
        | MachineRulesOrigin::NoProfile
        | MachineRulesOrigin::NoConfigFolder
        | MachineRulesOrigin::Unreadable(_) => note::unreadable_rules_built_in(),
    };
    said.render_en_us()
}

fn rule_source_note(app: &Signex, project_stores_rules: bool) -> Option<String> {
    use signex_erc::rule_source as note;
    let origin = &app.document_state.machine_rules.origin;
    if project_stores_rules {
        let name = app.document_state.machine_rules.named_profile()?;
        return Some(note::profile_not_used(name).render_en_us());
    }
    let said = match origin {
        MachineRulesOrigin::UserDefault | MachineRulesOrigin::Named { .. } => return None,
        MachineRulesOrigin::NotRead => note::profile_not_read_yet(),
        // A hermetic headless run (#3625) reads a profile only when the
        // run names one with `--rules`.
        MachineRulesOrigin::Hermetic => note::no_profile_named(),
        MachineRulesOrigin::NoProfile => note::no_user_default(),
        MachineRulesOrigin::NoConfigFolder => note::no_config_folder(),
        MachineRulesOrigin::Unreadable(why) => note::profile_unreadable(why),
        // Edits no profile file holds yet ran (#3640).
        MachineRulesOrigin::EditedUnsaved => note::edited_unsaved(),
    };
    Some(said.render_en_us())
}

fn handle_user_default_loaded(
    app: &mut Signex,
    result: &Result<Option<RuleProfile>, String>,
) -> Task<Message> {
    app.document_state.end_machine_rules_load();
    match result {
        Ok(Some(profile)) => {
            app.ui_state.machine_rules_problem = None;
            let resolved = signex_erc::project_rules::resolve(&profile.erc);
            app.document_state.adopt_machine_rules(
                resolved.severity,
                resolved.pin_matrix,
                profile.drc.clone(),
            );
            app.document_state
                .set_machine_rules_origin(MachineRulesOrigin::UserDefault);
            // The profile read: `User Default`, or the one a headless run
            // named with `--rules` (#3625).
            if !resolved.unrecognised.is_empty() {
                crate::diagnostics::log_info(format!(
                    "The {} rule profile holds {} entries from a newer Signex; \
                         they are kept in the file and ignored here.",
                    profile.name,
                    resolved.unrecognised.len()
                ));
            }
        }
        Ok(None) => {
            app.ui_state.machine_rules_problem = None;
            // With no config folder there was no file to look for.
            if app.document_state.machine_rules.origin != MachineRulesOrigin::NoConfigFolder {
                app.document_state
                    .set_machine_rules_origin(MachineRulesOrigin::NoProfile);
            }
        }
        // The file stays as it is: a later edit refuses to replace an
        // unreadable profile, so the user's file is never overwritten.
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "The machine's rules ({}) could not be read, so this session uses the \
                     built-in defaults and the file is left untouched: {why}",
                rule_profiles::file_name_for(USER_DEFAULT_PROFILE_NAME)
            ));
            app.ui_state.machine_rules_problem = Some(why.clone());
            app.document_state
                .set_machine_rules_origin(MachineRulesOrigin::Unreadable(why.clone()));
        }
    }
    Task::none()
}

fn run_profile_write(dispatch: Dispatch) -> Task<Message> {
    let Some(dir) = rule_profiles::profiles_dir() else {
        return Task::done(Message::Erc(ErcMsg::ProfileWriteFinished(Arc::new(Ok(
            WriteOutcome::Skipped,
        )))));
    };
    blocking(
        move || dispatch.run(&dir),
        |joined| {
            Message::Erc(ErcMsg::ProfileWriteFinished(Arc::new(
                joined.and_then(|r| r),
            )))
        },
    )
}

#[cfg(test)]
#[path = "machine_rules_quit_flush_tests.rs"]
mod quit_flush_tests;
