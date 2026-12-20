//! The admission vocabulary (ADR-0008 D3, D6, D7, D13): who a request comes
//! from, what the shell's policy source hands in, what admission decides, and
//! the ids of the rules that decide. The rules themselves sit in the core
//! (`app/core/ports/admission`, ADR-0006 "The core's module map").

mod ceiling;
mod confine_rule;
#[cfg(test)]
mod confine_rule_tests;
mod confine_scope;
#[cfg(test)]
mod confine_scope_tests;
mod decision;
mod rule;
mod service_row;
mod session_wide;
mod subject;
#[cfg(test)]
mod tests;

pub use ceiling::{Ceiling, Membership, MembershipError, unrestricted};
pub use confine_rule::{ConfineReach, ConfineRule};
pub use confine_scope::{ConfineRoots, RootRole, ScopeRefusal, ScopeTarget};
pub use decision::Decision;
pub use rule::RuleId;
pub use service_row::ServiceRow;
pub use session_wide::{SESSION_WIDE, is_session_wide};
pub use subject::{ServiceCheck, ServiceHandle, Subject};
