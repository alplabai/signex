//! What the app and a worker say to each other: one [`WorkerRequest`] as
//! JSON on the worker's stdin, one [`WorkerReply`] as JSON on its stdout,
//! then the worker exits. What the cell prints never reaches the pipe: the
//! worker captures it into the reply.

use serde::{Deserialize, Serialize};
use signex_notebook::cell::{InputValue, PolicyRoots, RunOutput};

use crate::CellLimits;

/// The version of the exchange; a worker of another version is not run,
/// and a runtime whose manifest names another does not open. Bumped also
/// whenever the worker's own rules change (its hook policy, Landlock or
/// seccomp), so a runtime holding a worker built before them is refused
/// instead of running cells under the older rules (2: the folder-mode
/// rules of the PR #3276 review).
pub const WORKER_PROTOCOL: u32 = 2;

/// One cell to run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerRequest {
    pub protocol: u32,
    pub label: String,
    /// The Python source, as `signex_notebook::cell::PythonCell` holds it.
    pub source: String,
    /// The values it reads, with their units, for the `signex` module.
    pub inputs: Vec<InputValue>,
    /// The folders the worker makes the sandbox policy from: the project
    /// (links resolved) and the runtime's own folder.
    pub roots: PolicyRoots,
    pub limits: CellLimits,
    /// The CPU seconds the cell has, counted from when the sandbox closes
    /// (the start-up's own CPU time is not the cell's; review 4, minor 5);
    /// 0 leaves the limit the app set.
    #[serde(default)]
    pub cpu_seconds: u32,
}

/// What the cell gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkerReply {
    pub protocol: u32,
    pub output: RunOutput,
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_notebook::cell::{Field, SandboxPolicy};

    #[test]
    fn a_request_round_trips_and_names_the_same_policy() {
        let policy = SandboxPolicy::new("/work/buck-3v3").with_read_only("/opt/rt");
        let request = WorkerRequest {
            protocol: WORKER_PROTOCOL,
            label: "ripple".into(),
            source: "print(1)".into(),
            inputs: vec![InputValue {
                designator: "L1".into(),
                field: Field::Value,
                symbol: Some("L".into()),
                written: Some("4.7uH".into()),
                quantity: None,
            }],
            roots: policy.roots().clone(),
            limits: CellLimits::DEFAULT,
            cpu_seconds: 10,
        };
        let json = serde_json::to_string(&request).unwrap();
        let back: WorkerRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back, request);
        assert_eq!(SandboxPolicy::from_roots(&back.roots), policy);
    }
}
