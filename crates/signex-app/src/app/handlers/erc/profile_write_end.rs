//! What the end of a rule-profile write changes on screen (#4197). The core
//! decides it (`DocumentState::decide_profile_write_end`); this applies the
//! decision to the ERC dialog's machine-rules problem and the Rule Profiles
//! page. A write the queue's worker ran and one New Project or the quit ran
//! end here alike. The shell's side of the writes is here too: the core
//! holds them as plain data, and the gate every runner shares is joined to a
//! write only when one runs.

use signex_i18n::{RenderTranslatable, Translatable, ids};

use crate::app::Signex;
use crate::app::core::checks::machine_rules::MachineRulesOrigin;
use crate::app::core::checks::missing_profile_changes::MissingChanges;
use crate::app::core::checks::profile_writes::{
    OrderedWrite, ProfileWriteDecision, ProfileWriteEnd, ProfileWriteTarget,
};
use crate::app::rule_profile_ui::{Dispatch, EndedWrites, FailedWrites};

impl Signex {
    /// Apply what the end of the write `seq` of `target`, for the profile
    /// `key`, changes.
    pub(crate) fn end_profile_write(
        &mut self,
        target: ProfileWriteTarget,
        key: &str,
        seq: u64,
        end: ProfileWriteEnd<'_>,
    ) {
        end_profile_write(self, target, key, seq, end)
    }

    /// The writes New Project ran itself or found failed by another runner,
    /// in order, each ended as the queue's own worker ends it: a landed one
    /// clears an older "not saved" of its profile, a failure older than a
    /// landed write changes nothing, and a write already ended changes
    /// nothing again.
    pub(crate) fn end_ran_profile_writes(&mut self, ended: &EndedWrites) {
        end_ran_profile_writes(self, ended)
    }

    /// New Project made `project` with the rules of `profile`: when its
    /// drain failed a write of that profile (#4268), or the profile has
    /// changes listed as not saved (#4464), Messages says the project's rules
    /// lack them. Run after the drain's writes are ended.
    pub(crate) fn note_new_project_rules_lack(
        &self,
        project: &std::path::Path,
        profile: &str,
        ended: Option<&EndedWrites>,
    ) {
        note_new_project_rules_lack(self, project, profile, ended)
    }

    /// The writes that failed while the quit ran the queue, each ended as a
    /// failed write of the queue's own worker is.
    pub(crate) fn end_failed_profile_writes(&mut self, failed: &FailedWrites) {
        end_failed_profile_writes(self, failed)
    }

    /// `write` of the core's order, joined to the gate it runs behind.
    pub(crate) fn join_profile_write(&self, write: OrderedWrite) -> Dispatch {
        join_profile_write(self, write)
    }

    /// The write handed to the worker, ready to run, for tests that run it
    /// in the worker's place.
    #[cfg(test)]
    pub(crate) fn running_profile_write(&self) -> Option<Dispatch> {
        let write = self.document_state.running_profile_write()?.clone();
        Some(self.join_profile_write(write))
    }
}

fn end_profile_write(
    app: &mut Signex,
    target: ProfileWriteTarget,
    key: &str,
    seq: u64,
    end: ProfileWriteEnd<'_>,
) {
    let decision = app
        .document_state
        .decide_profile_write_end(target, key, seq, end);
    apply_profile_write_decision(app, decision);
}

fn end_ran_profile_writes(app: &mut Signex, ended: &EndedWrites) {
    for write in &ended.0 {
        let end = match &write.failed {
            Some(why) => ProfileWriteEnd::Failed(why),
            None => ProfileWriteEnd::Landed,
        };
        app.end_profile_write(write.target, &write.key, write.seq, end);
    }
}

fn note_new_project_rules_lack(
    app: &Signex,
    project: &std::path::Path,
    profile: &str,
    ended: Option<&EndedWrites>,
) {
    let drained = ended.and_then(|ended| new_project_rules_lack_line(project, profile, ended));
    let missing = app.document_state.missing_profile_changes();
    let listed = new_project_listed_lines(project, profile, missing, ended);
    for line in drained.into_iter().chain(listed) {
        crate::diagnostics::log_worded_warning(line);
    }
}

/// One Messages line per change of `profile` listed as not saved, each in
/// words as the Rule Profiles page lists it (#4464). A change the drain
/// itself failed has its own line ([`new_project_rules_lack_line`]). One a
/// newer saved change came after carries the page's note, as the project
/// holds that newer one.
pub(crate) fn new_project_listed_lines(
    project: &std::path::Path,
    profile: &str,
    missing: &MissingChanges,
    ended: Option<&EndedWrites>,
) -> Vec<String> {
    let drained = |seq: u64| ended.is_some_and(|ended| ended.0.iter().any(|w| w.seq == seq));
    let key = profile.to_lowercase();
    let name = project.file_stem().unwrap_or(project.as_os_str());
    (missing.of(&key))
        .filter(|change| !drained(change.seq))
        .map(|change| {
            let id = if change.overtaken {
                ids::DIALOG_NEW_PROJECT_RULES_LACK_LISTED_CHANGE_OVERTAKEN
            } else {
                ids::DIALOG_NEW_PROJECT_RULES_LACK_LISTED_CHANGE
            };
            Translatable::new(id)
                .arg("project", name.to_string_lossy().into_owned())
                .arg("profile", profile.to_string())
                .arg(
                    "change",
                    crate::preferences::profile_missing_change_words(change.edit),
                )
                .render_en_us()
        })
        .collect()
}

/// The Messages line for a new project whose copied profile lost a change in
/// New Project's drain, key words first so a cut line still says it. A
/// failed machine-rules write that a newer landed one replaced is not a
/// loss (`EndedWrites::failures`), nor is a failure of another profile.
pub(crate) fn new_project_rules_lack_line(
    project: &std::path::Path,
    profile: &str,
    ended: &EndedWrites,
) -> Option<String> {
    let failures = ended.failures().err()?;
    let failed = failures.of_profile(profile)?;
    let name = project.file_stem().unwrap_or(project.as_os_str());
    Some(
        Translatable::new(ids::DIALOG_NEW_PROJECT_RULES_LACK_CHANGE)
            .arg("project", name.to_string_lossy().into_owned())
            .arg("profile", profile.to_string())
            .arg("why", failed.why.clone())
            .render_en_us(),
    )
}

fn end_failed_profile_writes(app: &mut Signex, failed: &FailedWrites) {
    for write in &failed.0 {
        app.end_profile_write(
            write.target,
            &write.key,
            write.seq,
            ProfileWriteEnd::Failed(&write.why),
        );
    }
}

fn join_profile_write(app: &Signex, write: OrderedWrite) -> Dispatch {
    Dispatch::join(write, &app.profile_write_gate)
}

fn apply_profile_write_decision(app: &mut Signex, decision: ProfileWriteDecision) {
    let manager = &mut app.ui_state.profile_manager;
    match decision {
        ProfileWriteDecision::MachineRulesNotSaving(why) => {
            app.ui_state.machine_rules_problem = Some(why);
            // The edited rules run unsaved (#3818).
            app.document_state.note_machine_rules_write_failed();
            // Kept until the queue drains: a later write must not lose it.
            manager.relist_pending |= manager.loaded;
        }
        ProfileWriteDecision::ProfileNotSaved { key, why } => {
            manager.status = Some((true, why));
            manager.failed_write = Some(key);
            manager.relist_pending |= manager.loaded;
        }
        ProfileWriteDecision::MachineRulesSaved => {
            app.ui_state.machine_rules_problem = None;
            // Stored in the profile, they are the user's rules now.
            app.document_state
                .set_machine_rules_origin(MachineRulesOrigin::UserDefault);
        }
        ProfileWriteDecision::ProfileSaved { key } => {
            if manager.failed_write.as_deref() == Some(key.as_str()) {
                manager.failed_write = None;
            }
        }
        ProfileWriteDecision::Unchanged => {}
    }
}
