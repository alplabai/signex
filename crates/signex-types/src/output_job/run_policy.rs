//! What a run does when Validate has found something (mockup row 114), and
//! the words of a run that stopped. Shared by the app and the headless
//! runner.

use super::{OnErrors, OnWarnings};

/// Where a stopped Validate stops.
pub const AT_VALIDATE: &str = "validate";

/// Where a run stops when the person (or a caller) stops it.
pub const AT_STOP: &str = "stop";

/// Where a run stops when Package fails.
pub const AT_PACKAGE: &str = "package";

/// The reason of a run stopped by request.
pub const STOPPED_BY_REQUEST: &str = "stopped by request";

/// What the run does once Validate has landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidateDecision {
    /// Nothing in the way: make the outputs.
    Continue,
    /// A person is asked whether to go on.
    Ask,
    /// The run stops and nothing is written.
    Stop,
}

/// The decision the profile's policy gives for what Validate found.
/// `headless`: no person to ask (a trigger, a command, a waiting caller), so
/// a policy that asks stops instead.
pub fn validate_decision(
    on_errors: OnErrors,
    on_warnings: OnWarnings,
    errors: usize,
    warnings: usize,
    headless: bool,
) -> ValidateDecision {
    let ask_or_stop = || match headless {
        true => ValidateDecision::Stop,
        false => ValidateDecision::Ask,
    };
    if errors > 0 {
        return match on_errors {
            OnErrors::Stop => ValidateDecision::Stop,
            OnErrors::Ask => ask_or_stop(),
        };
    }
    if warnings > 0 {
        return match on_warnings {
            OnWarnings::Continue => ValidateDecision::Continue,
            OnWarnings::Stop => ValidateDecision::Stop,
            OnWarnings::Ask => ask_or_stop(),
        };
    }
    ValidateDecision::Continue
}

/// The reason of a run the profile's policy stopped.
pub fn policy_stop_reason(summary: &str) -> String {
    format!("{summary}; this profile stops, so nothing was generated")
}

/// The reason of a run whose question was answered no.
pub fn question_stop_reason(summary: &str) -> String {
    format!("{summary}; stopped at the question")
}

/// The line a stopped run answers with.
pub fn stopped_text(at: &str, reason: &str) -> String {
    format!("stopped at {at}: {reason}")
}

#[cfg(test)]
#[path = "run_policy_tests.rs"]
mod tests;
