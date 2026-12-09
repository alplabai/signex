//! The admission vocabulary (ADR-0008 D3, D6, D7): who a request comes from,
//! what the shell's policy source hands in, and the ids of the rules that
//! decide. The rules themselves sit in the core (`app/core/ports/admission`,
//! ADR-0006 "The core's module map").

mod ceiling;
mod rule;
mod subject;
#[cfg(test)]
mod tests;

pub use ceiling::{Ceiling, Membership, MembershipError, unrestricted};
pub use rule::RuleId;
pub use subject::{ServiceCheck, ServiceHandle, Subject};
