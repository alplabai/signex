//! The window's side of the `ProjectLease` port (ADR-0006): what holds the
//! projects it has open and lists them for `signex-cli`. The window calls the
//! port itself, outside `perform`, because an open waits for its claim.

use std::path::PathBuf;
use std::sync::Arc;

use signex_io::ProjectLease;

use super::state::AgentState;
use crate::configure::native::{native_project_lease, native_project_lease_in};

/// A lease in the [`test_runtime_dir`] of a test run, and the temporary folder
/// that holds it.
pub(super) fn test_lease() -> (Arc<dyn ProjectLease>, Option<tempfile::TempDir>) {
    let (dir, root) = test_runtime_dir();
    (native_project_lease_in(dir, Vec::new()), root)
}

/// A runtime directory of a test run of its own, never the user's, and the
/// temporary folder that holds it: removed when the app that owns it is
/// dropped, so a test run leaves nothing behind. Only if no temporary folder
/// can be made, a fixed name for the process (which is then left behind).
fn test_runtime_dir() -> (PathBuf, Option<tempfile::TempDir>) {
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

impl AgentState {
    /// Hold and list this window's projects where the user's other windows
    /// and runs do. A user with no such folder has nothing to hold them in.
    ///
    /// A unit or integration test that boots the real window gets a new folder
    /// of its own, as its config files go to a redirect (see `config_root`),
    /// and never looks into the user's.
    pub(crate) fn use_window_lease(&mut self) {
        if crate::config_root::is_test_redirect_active() {
            let (lease, root) = test_lease();
            self.lease = Some(lease);
            self._test_dir = root;
        } else {
            self.lease = native_project_lease().ok();
        }
    }

    /// Hold and list them in `dir`, with `others` as the user's other folders.
    #[cfg(all(test, unix))]
    pub(crate) fn use_lease_in(&mut self, dir: PathBuf, others: Vec<PathBuf>) {
        self.lease = Some(native_project_lease_in(dir, others));
    }

    /// The runtime folder [`test_runtime_dir`] gave this app.
    #[cfg(test)]
    pub(crate) fn runtime_dir_for_tests(&self) -> PathBuf {
        let root = self._test_dir.as_ref().expect("a test app's own folder");
        root.path().join("run")
    }
}
