//! Waive / restore one ERC finding with a reason (#1285).
//!
//! Waivers live in the project's rule set (`ProjectRules::erc_waivers`). The
//! reason is typed into an inline editor in the ERC panel and the author is
//! the git identity (mockup row 88), both held as `ui_state.erc_waive_draft`;
//! confirming is one undoable rule-set edit, the same path as net waivers,
//! then ERC re-runs.

use iced::Task;

use super::super::super::*;
use crate::panels::{ErcViolationWaiverEntry, ErcWaiveDraft, ErcWaiverMsg, ErcWaiverStatus};

impl Signex {
    /// The panel rows for the active project's per-finding waivers, with
    /// what the newest run made of each.
    pub(crate) fn erc_violation_waiver_entries(&self) -> Vec<ErcViolationWaiverEntry> {
        let Some(rules) = self
            .document_state
            .active_document_project()
            .and_then(|p| p.data.rules.as_ref())
        else {
            return Vec::new();
        };
        rules
            .erc_waivers
            .iter()
            .map(|w| {
                let hidden: Vec<&signex_erc::Violation> = self
                    .document_state
                    .erc
                    .waived_findings
                    .iter()
                    .filter(|f| f.waiver.same_identity(&w.rule_id, &w.objects))
                    .map(|f| &f.violation)
                    .collect();
                let waived = hidden.len();
                let severity = hidden.first().map(|v| match v.severity {
                    signex_erc::Severity::Error => crate::panels::ErcSeverityLite::Error,
                    signex_erc::Severity::Warning => crate::panels::ErcSeverityLite::Warning,
                    _ => crate::panels::ErcSeverityLite::Info,
                });
                let identity = (w.rule_id.clone(), w.objects.clone());
                let status = if !w.is_complete() {
                    ErcWaiverStatus::Incomplete
                } else if waived > 0 {
                    ErcWaiverStatus::Waiving(waived)
                } else if self.document_state.erc.lapsed_waivers.contains(&identity) {
                    ErcWaiverStatus::Lapsed
                } else {
                    ErcWaiverStatus::Unmatched
                };
                ErcViolationWaiverEntry {
                    rule_id: w.rule_id.clone(),
                    objects: w.objects.clone(),
                    message: w.message.clone(),
                    reason: w.reason.clone(),
                    author: w.author.clone(),
                    date: w.date.clone(),
                    status,
                    severity,
                }
            })
            .collect()
    }

    pub(crate) fn handle_erc_waiver(&mut self, msg: &ErcWaiverMsg) -> Task<Message> {
        let follow = match msg {
            ErcWaiverMsg::Started {
                key,
                message,
                sheet,
            } => {
                let ask = self.ask_user_identity();
                self.start_erc_waiver(key.clone(), message.clone(), sheet.clone());
                ask
            }
            ErcWaiverMsg::ReasonActed(action) => {
                if let Some(draft) = self.ui_state.erc_waive_draft.as_mut() {
                    if action.is_edit() {
                        draft.error = None;
                    }
                    draft.reason.perform(action.clone());
                }
                Task::none()
            }
            ErcWaiverMsg::Cancelled => {
                self.ui_state.erc_waive_draft = None;
                Task::none()
            }
            ErcWaiverMsg::Confirmed => self.confirm_erc_waiver(),
            ErcWaiverMsg::Removed { rule_id, objects } => self.remove_erc_waiver(rule_id, objects),
        };
        self.refresh_panel_ctx();
        follow
    }

    /// Open the editor for the finding keyed `key`. The author is the cached
    /// git identity (mockup row 88); the reason carries over only when it is
    /// the same finding.
    fn start_erc_waiver(
        &mut self,
        key: signex_erc::waivers::violation::WaiverKey,
        message: String,
        sheet: std::path::PathBuf,
    ) {
        let identity = &self.ui_state.validation_panels.identity;
        let author = identity.author();
        let awaits_identity = matches!(identity, crate::panels::UserIdentity::Asking);
        // Re-opening the same finding (after a refused or stale Confirm and a
        // re-run) keeps the reason already typed.
        let reason = self
            .ui_state
            .erc_waive_draft
            .as_ref()
            .filter(|d| d.key.rule_id == key.rule_id && d.key.objects == key.objects)
            .map(|d| d.reason.clone())
            .unwrap_or_default();
        self.ui_state.erc_waive_draft = Some(ErcWaiveDraft {
            key,
            sheet,
            message,
            reason,
            author,
            awaits_identity,
            error: None,
        });
    }

    fn confirm_erc_waiver(&mut self) -> Task<Message> {
        let Some(draft) = self.ui_state.erc_waive_draft.clone() else {
            return Task::none();
        };
        if draft.awaits_identity {
            return Task::none();
        }
        // A held project file keeps the draft and the reason typed (#3076).
        if let Some(line) = self.refuse_if_active_project_leased() {
            if let Some(d) = self.ui_state.erc_waive_draft.as_mut() {
                d.error = Some(line);
            }
            return Task::none();
        }
        // The fingerprint is taken from the sheet as it is now, not as it was
        // when the row was drawn, so an edit in between cannot make the new
        // waiver lapse on arrival.
        let key = match self.current_waiver_key(&draft.sheet, &draft.key) {
            Ok(key) => key,
            Err(why) => {
                crate::diagnostics::log_warning(format!("ERC: not waived: {why}"));
                if let Some(d) = self.ui_state.erc_waive_draft.as_mut() {
                    d.error = Some(why);
                }
                return Task::none();
            }
        };
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let reason = draft.reason.text();
        let waiver = match signex_erc::waivers::violation::new_waiver(
            &key,
            &draft.message,
            &reason,
            &draft.author,
            &date,
        ) {
            Ok(waiver) => waiver,
            Err(why) => {
                if let Some(d) = self.ui_state.erc_waive_draft.as_mut() {
                    d.error = Some(why.to_string());
                }
                return Task::none();
            }
        };
        let Some(mut rules) = self.rules_for_waiver_edit() else {
            return Task::none();
        };
        rules.erc_waivers = signex_erc::waivers::violation::with_waiver(&rules.erc_waivers, waiver);
        if let Err(line) = self.replace_project_rules(Some(rules), true) {
            if let Some(d) = self.ui_state.erc_waive_draft.as_mut() {
                d.error = Some(line);
            }
            return Task::none();
        }
        self.ui_state.erc_waive_draft = None;
        let line = format!(
            "ERC: waived {} ({}): {}",
            draft.key.rule_id,
            draft.message,
            reason.trim()
        );
        let object = self.waived_object(&draft.sheet, &draft.key);
        crate::diagnostics::log_info_at(module_path!(), line, draft.sheet.clone(), object);
        self.handle_run_erc()
    }

    /// `key` checked against the open sheet `path` the
    /// finding is filed under (only that sheet: another sheet's finding may
    /// share nothing but a rule). `Err` (user-facing) when the newest run no
    /// longer reports the finding there, or an object it names is gone. A
    /// sheet that is not open cannot have changed since the run, so its key
    /// stands.
    fn current_waiver_key(
        &self,
        path: &std::path::Path,
        key: &signex_erc::waivers::violation::WaiverKey,
    ) -> Result<signex_erc::waivers::violation::WaiverKey, String> {
        let same = |k: &signex_erc::waivers::violation::WaiverKey| {
            k.rule_id == key.rule_id && k.objects == key.objects
        };
        let Some(violation) = self.reported_finding(path, key) else {
            return Err("the finding is no longer reported; run ERC again".to_string());
        };
        let Some(engine) = self.document_state.engines.get(path) else {
            return Ok(key.clone());
        };
        let fresh = signex_erc::waivers::violation::waiver_key(violation, engine.document())
            .filter(same)
            .ok_or_else(|| "an object the finding names is no longer on its sheet".to_string())?;
        // The row was drawn from the last run. Waiving what the user has not
        // seen (an edit since that run) is refused rather than accepted
        // unseen.
        if fresh.fingerprint != key.fingerprint {
            return Err("the sheet changed since the last ERC run; re-run ERC".to_string());
        }
        Ok(fresh)
    }

    /// The finding the newest run filed under `path` with `key`'s rule and
    /// objects.
    fn reported_finding(
        &self,
        path: &std::path::Path,
        key: &signex_erc::waivers::violation::WaiverKey,
    ) -> Option<&signex_erc::Violation> {
        self.document_state
            .erc
            .violations_by_path
            .get(path)?
            .iter()
            .find(|v| {
                v.waiver_key
                    .as_ref()
                    .is_some_and(|k| k.rule_id == key.rule_id && k.objects == key.objects)
            })
    }

    /// What the waived finding's Messages row selects with Show: the object
    /// it names on its own sheet (#2897).
    fn waived_object(
        &self,
        path: &std::path::Path,
        key: &signex_erc::waivers::violation::WaiverKey,
    ) -> Option<signex_types::schematic::SelectedItem> {
        self.reported_finding(path, key)
            .filter(|v| v.location_space == signex_erc::LocationSpace::ThisSheet)
            .and_then(|v| v.primary)
    }

    fn remove_erc_waiver(&mut self, rule_id: &str, objects: &[String]) -> Task<Message> {
        let Some(mut rules) = self
            .document_state
            .active_document_project()
            .and_then(|p| p.data.rules.clone())
        else {
            return Task::none();
        };
        let kept =
            signex_erc::waivers::violation::without_waiver(&rules.erc_waivers, rule_id, objects);
        if kept.len() == rules.erc_waivers.len() {
            return Task::none();
        }
        rules.erc_waivers = kept;
        if self.replace_project_rules(Some(rules), true).is_err() {
            return Task::none();
        }
        self.handle_run_erc()
    }
}
