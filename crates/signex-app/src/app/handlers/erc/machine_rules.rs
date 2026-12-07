//! The machine's ERC rules (#1608): what a project that stores no rules of its
//! own runs with, and what the ERC dialog edits when no project is open.
//!
//! They live in the `User Default` rule profile, the same store as every other
//! profile, not in `prefs.json`. `DocumentState::machine_rules` is the
//! in-memory copy the ERC run and the dialog read; every edit updates it and
//! queues a write of the profile. File IO
//! runs in a `Task`, one write at a time (see `ProfileWriteQueue`), and the
//! quit path waits for the queue (`wait_for_profile_writes_then`).

use std::sync::Arc;

use iced::Task;
use signex_erc::project_rules::profile::adopt_profile;
use signex_types::project::RuleProfile;

use super::super::super::state::rule_profile_ui::{
    Dispatch, MachineRulesIssue, QueuedWrite, WriteOutcome, run_all,
};
use super::super::super::*;
use super::rule_profiles::blocking;
use crate::app::core::checks::machine_rules::MachineRulesOrigin;
use crate::rule_profiles::{self, ProfileKind, USER_DEFAULT_PROFILE_NAME};

impl Signex {
    /// Whether the machine's rules may be edited now. They may not while the
    /// boot task is still reading them: a write would store defaults over the
    /// user's file. The ERC dialog says so (`machine_rules_issue`).
    fn machine_rules_editable(&self) -> bool {
        if let Some(why) = &self.document_state.machine_rules.locked {
            crate::diagnostics::log_warning(format!(
                "The machine's ERC rules are read-only this session: {why}"
            ));
            return false;
        }
        if self.document_state.machine_rules.loading {
            crate::diagnostics::log_warning(
                "The machine's ERC rules are still loading from the User Default profile; \
                 try the change again in a moment.",
            );
            return false;
        }
        true
    }

    /// Why edits of the machine's rules are not being saved, for the ERC
    /// dialog and the Rule Profiles page.
    pub(crate) fn machine_rules_issue(&self) -> Option<MachineRulesIssue<'_>> {
        let machine = &self.document_state.machine_rules;
        if let Some(why) = machine.locked.as_deref() {
            return Some(MachineRulesIssue::ReadOnly(why));
        }
        if machine.loading {
            return Some(MachineRulesIssue::Loading);
        }
        self.ui_state
            .machine_rules_problem
            .as_deref()
            .map(MachineRulesIssue::NotSaving)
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
        if !self.machine_rules_editable() {
            return Task::none();
        }
        self.document_state
            .set_machine_rule_severity(rule, severity);
        self.persist_machine_rules()
    }

    /// Cycle one pin-matrix cell (and its mirror, so the dialog never shows
    /// two verdicts for one pair) in the machine's rules and queue the write.
    pub(crate) fn cycle_machine_pin_cell(&mut self, row: u8, col: u8) -> Task<Message> {
        if !self.machine_rules_editable() {
            return Task::none();
        }
        self.document_state.cycle_machine_pin_pair(row, col);
        self.persist_machine_rules()
    }

    /// Put the machine's rules back to the shipped ones.
    pub(crate) fn reset_machine_rules(&mut self) -> Task<Message> {
        if !self.machine_rules_editable() {
            return Task::none();
        }
        self.document_state.reset_machine_erc_rules();
        self.persist_machine_rules()
    }

    /// Queue a write of the in-memory machine rules to the `User Default`
    /// profile, and show them in an open Preferences profile list.
    fn persist_machine_rules(&mut self) -> Task<Message> {
        let erc = signex_erc::project_rules::seed_from_overrides(
            &self.document_state.machine_rules.severity,
            &self.document_state.machine_rules.pin_matrix,
        );
        self.show_machine_rules(&erc);
        self.submit_profile_write(USER_DEFAULT_PROFILE_NAME, QueuedWrite::UserDefault(erc))
    }

    /// Put `erc` on the `User Default` row of the profile listing.
    fn show_machine_rules(&mut self, erc: &signex_types::project::ErcRules) {
        if let Some(entry) = self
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

    /// After a read of the library: while the machine's rules are not saving,
    /// ERC runs with the in-memory rules, so the page shows those and not the
    /// older file.
    pub(crate) fn keep_unsaved_machine_rules_shown(&mut self) {
        if self.ui_state.machine_rules_problem.is_none() {
            return;
        }
        let erc = signex_erc::project_rules::seed_from_overrides(
            &self.document_state.machine_rules.severity,
            &self.document_state.machine_rules.pin_matrix,
        );
        self.show_machine_rules(&erc);
    }

    /// Hand `write` to the queue; the returned Task is the worker when the
    /// queue was idle, else nothing (the write waits its turn).
    pub(crate) fn submit_profile_write(&mut self, key: &str, write: QueuedWrite) -> Task<Message> {
        if rule_profiles::profiles_dir().is_none() {
            let why = "This platform has no config folder for rule profiles, so the change is \
                       kept for this session only.";
            crate::diagnostics::log_warning(why);
            // The page's Saved pill reads these: the change reached no file.
            if matches!(write, QueuedWrite::UserDefault(_)) {
                self.ui_state.machine_rules_problem = Some(why.into());
            } else {
                let manager = &mut self.ui_state.profile_manager;
                manager.status = Some((true, why.into()));
                manager.failed_write = Some(key.to_lowercase());
            }
            return Task::none();
        }
        match self.ui_state.profile_writes.submit(key, write) {
            Some(dispatch) => run_profile_write(dispatch),
            None => Task::none(),
        }
    }

    /// A queued write ended. A failure is logged and shown on the Rule Profiles
    /// page (and in the ERC dialog for the machine's rules). The page reads
    /// the files again: a library profile goes back to what its file holds,
    /// while the machine's rules stay as ERC runs them, marked as not saved.
    pub(crate) fn handle_profile_write_finished(
        &mut self,
        result: &Result<WriteOutcome, String>,
    ) -> Task<Message> {
        let running = self.ui_state.profile_writes.running();
        let machine = matches!(running.map(|d| &d.write), Some(QueuedWrite::UserDefault(_)));
        let key = running.map(|d| d.key.clone());
        match result {
            Err(why) => {
                crate::diagnostics::log_warning(why);
                let manager = &mut self.ui_state.profile_manager;
                if machine {
                    self.ui_state.machine_rules_problem = Some(why.clone());
                } else {
                    manager.status = Some((true, why.clone()));
                    manager.failed_write = key;
                }
                // Kept until the queue drains: a later write must not lose it.
                manager.relist_pending |= manager.loaded;
            }
            // Another runner already ran this write; that says nothing about
            // the file, so the problem state stays as it was.
            Ok(WriteOutcome::Skipped) => {}
            Ok(WriteOutcome::Done(done)) => {
                if machine {
                    self.ui_state.machine_rules_problem = None;
                    // Stored in the profile, they are the user's rules now.
                    self.document_state
                        .set_machine_rules_origin(MachineRulesOrigin::UserDefault);
                } else if self.ui_state.profile_manager.failed_write == key {
                    self.ui_state.profile_manager.failed_write = None;
                }
                if let Some(profile) = done {
                    self.ui_state
                        .profile_manager
                        .replace_profile(profile.as_ref().clone());
                }
            }
        }
        match self.ui_state.profile_writes.finished() {
            Some(next) => run_profile_write(next),
            None => {
                let manager = &mut self.ui_state.profile_manager;
                // A listing held back (even the first one, before the pane
                // counted as loaded) or owed by a failed write is read now.
                if std::mem::take(&mut manager.relist_pending) {
                    return Self::list_profiles_task();
                }
                Task::none()
            }
        }
    }

    /// Run every queued profile write, in order, before `next`. The quit path
    /// calls this: a snapshot still waiting behind the running write must not
    /// be lost when the process exits.
    pub(crate) fn wait_for_profile_writes_then(&mut self, next: Task<Message>) -> Task<Message> {
        let pending = self.ui_state.profile_writes.pending();
        let Some(dir) = rule_profiles::profiles_dir().filter(|_| !pending.is_empty()) else {
            return next;
        };
        blocking(
            move || run_all(&dir, &pending),
            |joined| {
                Message::Erc(ErcMsg::ProfileWritesFlushed(Arc::new(
                    joined.and_then(|r| r),
                )))
            },
        )
        .chain(next)
    }

    /// The writes still queued, for a worker that must read the profile
    /// library after them (`run_all` first, then read).
    pub(crate) fn pending_profile_writes(&self) -> Vec<Dispatch> {
        self.ui_state.profile_writes.pending()
    }

    pub(crate) fn handle_profile_writes_flushed(result: &Result<(), String>) -> Task<Message> {
        if let Err(why) = result {
            crate::diagnostics::log_warning(why);
        }
        Task::none()
    }

    /// Put where a check's rules came from in its report's `rule_set` (#3600):
    /// `rule_source`, and `rule_source_note` when the built-in defaults stand
    /// in for the machine's rules. Returns the warning the report carries
    /// when the `User Default` profile could not be read.
    pub(crate) fn insert_rule_source(
        &self,
        project_stores_rules: bool,
        rule_set: &mut serde_json::Map<String, serde_json::Value>,
    ) -> Option<String> {
        let machine = &self.document_state.machine_rules;
        rule_set.insert(
            "rule_source".into(),
            machine.rule_source(project_stores_rules).into(),
        );
        // A profile the run named (#3625) is the rule set's profile too.
        if let Some(name) = machine.named_profile().filter(|_| !project_stores_rules) {
            rule_set.insert("rule_profile".into(), name.into());
            rule_set.insert("profile".into(), name.into());
        }
        let note = self.rule_source_note(project_stores_rules)?;
        rule_set.insert("rule_source_note".into(), note.clone().into());
        matches!(machine.origin, MachineRulesOrigin::Unreadable(_)).then_some(note)
    }

    /// What a check says of a project whose stored rule set this build cannot
    /// read: which rules ran instead, by where the machine's rules came from
    /// (#3625): `User Default`, the profile a run named with `--rules`, or
    /// the built-in defaults.
    pub(crate) fn unreadable_rules_note(&self) -> String {
        const KEPT: &str = "This project's rule set cannot be read by this version of Signex; \
                            it is kept unchanged";
        match &self.document_state.machine_rules.origin {
            MachineRulesOrigin::UserDefault => super::erc_run::UNREADABLE_RULES_NOTE.to_string(),
            MachineRulesOrigin::Named { name, .. } => {
                format!("{KEPT}, and the rule profile \"{name}\" that --rules names is used.")
            }
            MachineRulesOrigin::Hermetic => format!(
                "{KEPT}, and the built-in defaults are used (no rule profile was named with \
                 --rules)."
            ),
            MachineRulesOrigin::NotRead
            | MachineRulesOrigin::NoProfile
            | MachineRulesOrigin::NoConfigFolder
            | MachineRulesOrigin::Unreadable(_) => {
                format!("{KEPT}, and the built-in defaults are used.")
            }
        }
    }

    /// Why a check that uses the machine's rules runs with the built-in
    /// defaults, or why a profile the run named did not run, in en-US (the
    /// check report's language); `None` otherwise.
    pub(crate) fn rule_source_note(&self, project_stores_rules: bool) -> Option<String> {
        let origin = &self.document_state.machine_rules.origin;
        if project_stores_rules {
            let name = self.document_state.machine_rules.named_profile()?;
            return Some(format!(
                "the project stores its own rules, so the rule profile \"{name}\" was not used"
            ));
        }
        match origin {
            MachineRulesOrigin::UserDefault | MachineRulesOrigin::Named { .. } => None,
            MachineRulesOrigin::NotRead => Some(
                "the User Default rule profile has not been read yet; built-in defaults used"
                    .into(),
            ),
            // A hermetic headless run (#3625) reads a profile only when the
            // run names one with `--rules`.
            MachineRulesOrigin::Hermetic => Some(
                "no rule profile was named (--rules user_default or --rules <name>), so none \
                 was read; built-in defaults used"
                    .into(),
            ),
            MachineRulesOrigin::NoProfile => Some(
                "the User Default rule profile does not exist on this machine; built-in \
                 defaults used"
                    .into(),
            ),
            MachineRulesOrigin::NoConfigFolder => Some(
                "this machine has no config folder for rule profiles, so no User Default \
                 rule profile is read; built-in defaults used"
                    .into(),
            ),
            MachineRulesOrigin::Unreadable(why) => Some(format!(
                "the User Default rule profile could not be read, so built-in defaults were \
                 used: {why}"
            )),
        }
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
        self.document_state.end_machine_rules_load();
        match result {
            Ok(Some(profile)) => {
                self.ui_state.machine_rules_problem = None;
                let resolved = signex_erc::project_rules::resolve(&profile.erc);
                self.document_state.adopt_machine_rules(
                    resolved.severity,
                    resolved.pin_matrix,
                    profile.drc.clone(),
                );
                self.document_state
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
                self.ui_state.machine_rules_problem = None;
                // With no config folder there was no file to look for.
                if self.document_state.machine_rules.origin != MachineRulesOrigin::NoConfigFolder {
                    self.document_state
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
                self.ui_state.machine_rules_problem = Some(why.clone());
                self.document_state
                    .set_machine_rules_origin(MachineRulesOrigin::Unreadable(why.clone()));
            }
        }
        Task::none()
    }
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
