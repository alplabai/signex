//! What the end of a rule-profile write changes on screen (#4197). The core
//! decides it (`DocumentState::decide_profile_write_end`); this applies the
//! decision to the ERC dialog's machine-rules problem and the Rule Profiles
//! page. A write the queue's worker ran and one New Project or the quit ran
//! end here alike. The shell's side of the writes is here too: the core
//! holds them as plain data, and the gate every runner shares is joined to a
//! write only when one runs.

use crate::app::Signex;
use crate::app::core::checks::machine_rules::MachineRulesOrigin;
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
        running_profile_write(self)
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

#[cfg(test)]
fn running_profile_write(app: &Signex) -> Option<Dispatch> {
    let write = app.document_state.running_profile_write()?.clone();
    Some(app.join_profile_write(write))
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
