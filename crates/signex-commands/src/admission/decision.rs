//! What admission decides (ADR-0008 D7): Allow, Ask or Deny, each with the
//! rule that gave it. Deny is `PermissionVerdict::Refuse`.

use super::RuleId;
use crate::permission::PermissionVerdict;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub verdict: PermissionVerdict,
    pub rule: RuleId,
}

impl Decision {
    pub const fn allow(rule: RuleId) -> Self {
        Self {
            verdict: PermissionVerdict::Allow,
            rule,
        }
    }

    pub const fn ask(rule: RuleId) -> Self {
        Self {
            verdict: PermissionVerdict::Ask,
            rule,
        }
    }

    pub const fn deny(rule: RuleId) -> Self {
        Self {
            verdict: PermissionVerdict::Refuse,
            rule,
        }
    }
}
