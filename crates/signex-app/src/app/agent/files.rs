//! The runtime folder of a test run. The user's own folder, and every file in
//! it, is the `ProjectLease` adapter's.

use std::path::PathBuf;

/// A runtime directory of a test run of its own, never the user's, and the
/// temporary folder that holds it: removed when the app that owns it is
/// dropped, so a test run leaves nothing behind. Only if no temporary folder
/// can be made, a fixed name for the process (which is then left behind).
pub(super) fn test_runtime_dir() -> (PathBuf, Option<tempfile::TempDir>) {
    match tempfile::Builder::new()
        .prefix("signex-agent-test-")
        .tempdir()
    {
        Ok(root) => (root.path().join("run"), Some(root)),
        Err(_) => (fallback_test_runtime_dir(), None),
    }
}

fn fallback_test_runtime_dir() -> PathBuf {
    std::env::temp_dir().join(format!("signex-agent-test-{}", std::process::id()))
}
