//! What admission gives for a command it lets run: a [`RunRight`], which names
//! the command, the subject it runs for and the rule that allowed it, and
//! carries the mark of the admission that gave it. Only
//! [`Admission::admit_run`] makes one, and only on an Allow.
//!
//! The mark proves who decided, not what the decision was told: the caller
//! answers for the subject and the row it passes.

use std::sync::Arc;

use signex_commands::AppCommandId;
use signex_commands::admission::{Decision, RuleId, Subject};
use signex_commands::catalog::CommandMetadata;
use signex_commands::permission::PermissionVerdict;

use super::{Action, Admission, ModeFacts};

/// Tells one [`Admission`] from every other, as `ServiceCheck` does.
#[derive(Debug, Clone, Default)]
pub(super) struct IssuerMark(Arc<()>);

impl IssuerMark {
    fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Admission let one command run for one subject.
#[derive(Debug)]
#[must_use = "a command runs on the right it was given"]
pub(crate) struct RunRight {
    command: &'static str,
    subject: Subject,
    rule: RuleId,
    issuer: IssuerMark,
}

impl RunRight {
    /// Whom the command runs for.
    pub(crate) fn subject(&self) -> &Subject {
        &self.subject
    }

    /// The rule that allowed it, for its undo step.
    pub(crate) fn rule(&self) -> RuleId {
        self.rule
    }
}

/// The decision behind what [`Admission::admit_run`] answered, to journal it.
pub(crate) fn decision_of(asked: &Result<RunRight, Decision>) -> Decision {
    match asked {
        Ok(right) => Decision::allow(right.rule),
        Err(decision) => *decision,
    }
}

impl Admission {
    /// The right of `subject` to run the command of the catalog row `row`, or
    /// the decision that gives none: a denial, or an Ask. The command and the
    /// action decided on both come from the row, so they cannot differ.
    /// `mode` is that of [`Self::decide`].
    pub(crate) fn admit_run(
        &self,
        subject: &Subject,
        row: Option<&CommandMetadata>,
        mode: Option<&ModeFacts>,
    ) -> Result<RunRight, Decision> {
        let decision = self.decide(subject, &Action::of(row), mode);
        match row {
            Some(row) if decision.verdict == PermissionVerdict::Allow => Ok(RunRight {
                command: row.id,
                subject: subject.clone(),
                rule: decision.rule,
                issuer: self.issuer.clone(),
            }),
            _ => Err(decision),
        }
    }

    /// Whether `right` lets `command` run here: this admission gave it, and
    /// for that command.
    pub(crate) fn accept_run(
        &self,
        right: &RunRight,
        command: &AppCommandId,
    ) -> Result<(), RuleId> {
        if right.issuer.is(&self.issuer) && right.command == command.as_str() {
            Ok(())
        } else {
            Err(RuleId::DefaultDeny)
        }
    }
}
