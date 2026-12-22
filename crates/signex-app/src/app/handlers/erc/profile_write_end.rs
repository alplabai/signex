//! What the end of a rule-profile write changes on screen (#4197). The core
//! decides it (`ProfileWriteTarget::decide`); this applies the decision to
//! the ERC dialog's machine-rules problem and the Rule Profiles page. A
//! write the queue's worker ran and one New Project or the quit ran end
//! here alike.

use crate::app::Signex;
use crate::app::core::checks::machine_rules::MachineRulesOrigin;
use crate::app::core::checks::profile_writes::{
    ProfileWriteDecision, ProfileWriteEnd, ProfileWriteTarget,
};
use crate::app::rule_profile_ui::FailedWrites;

impl Signex {
    /// Apply what the end of a write of `target`, for the profile `key`,
    /// changes.
    pub(crate) fn end_profile_write(
        &mut self,
        target: ProfileWriteTarget,
        key: &str,
        end: ProfileWriteEnd<'_>,
    ) {
        apply_profile_write_decision(self, target.decide(key, end));
    }

    /// The writes that failed while New Project or the quit ran the queue,
    /// each ended as a failed write of the queue's own worker is.
    pub(crate) fn end_failed_profile_writes(&mut self, failed: &FailedWrites) {
        for write in &failed.0 {
            self.end_profile_write(
                write.target,
                &write.key,
                ProfileWriteEnd::Failed(&write.why),
            );
        }
    }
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
