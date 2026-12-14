//! How a requirement report names the warnings of the ERC and DRC runs it
//! made (`ERC: <warning>`): one place for the writer (`signex-req`) and the
//! readers (the Design Checklist's links, #3937). The JSON keeps the plain
//! text, so a script reads the same `warnings` as before.

/// The name of a requirement report's ERC run in its warnings.
pub const ERC_RUN: &str = "ERC";
/// The name of a requirement report's DRC run in its warnings.
pub const DRC_RUN: &str = "DRC";
/// The name of the BOM a requirement report built, in its `made_runs` and
/// a requirement's reads; its warnings carry no name.
pub const BOM_RUN: &str = "BOM";

/// `warning` of run `run` ([`ERC_RUN`], [`DRC_RUN`]) as a requirement
/// report lists it; [`warning_run`] reads the name back.
pub fn run_warning(run: &str, warning: &str) -> String {
    format!("{run}: {warning}")
}

/// The run a requirement report's `warning` names ([`run_warning`]);
/// `None` for a warning of no one run (a sheet the project lists that could
/// not be read, a turned-off requirement).
pub fn warning_run(warning: &str) -> Option<&'static str> {
    [ERC_RUN, DRC_RUN].into_iter().find(|run| {
        warning
            .strip_prefix(run)
            .is_some_and(|rest| rest.starts_with(": "))
    })
}
