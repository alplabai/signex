//! The window's side of the `ProjectLease` port (ADR-0006): what holds the
//! projects it has open and lists them for `signex-cli`. The window calls the
//! port itself, outside `perform`, because an open waits for its claim.

#[cfg(test)]
use std::path::PathBuf;
use std::sync::Arc;

use signex_io::ProjectLease;

use super::state::AgentState;
use crate::configure::native::{native_project_lease, native_project_lease_in};

/// A lease of a test run's own, never in the user's folder, and the temporary
/// folder that holds it: removed when the app that owns it is dropped, so a
/// test run leaves nothing behind. Only if no temporary folder can be made, a
/// fixed name for the process (which is then left behind).
pub(super) fn test_lease() -> (Arc<dyn ProjectLease>, Option<tempfile::TempDir>) {
    let root = tempfile::Builder::new()
        .prefix("signex-agent-test-")
        .tempdir()
        .ok();
    let dir = root.as_ref().map_or_else(
        || std::env::temp_dir().join(format!("signex-agent-test-{}", std::process::id())),
        |root| root.path().join(TEST_RUN_DIR),
    );
    (native_project_lease_in(dir, Vec::new()), root)
}

/// The runtime folder in a test run's temporary one.
const TEST_RUN_DIR: &str = "run";

impl AgentState {
    /// Hold and list this window's projects where the user's other windows
    /// and runs do. A user with no such folder has nothing to hold them in.
    ///
    /// An integration test that boots the real window gets a folder of its
    /// own, as its config files go to a redirect (see `config_root`); a unit
    /// test's app keeps the one it was made with. Neither ever looks into the
    /// user's.
    pub(crate) fn use_window_lease(&mut self) {
        if crate::config_root::is_test_redirect_active() {
            let (lease, root) = test_lease();
            self.lease = Some(lease);
            self._test_dir = root;
        } else if !cfg!(test) {
            self.lease = native_project_lease().ok();
        }
    }

    /// Hold and list them in `dir`, with `others` as the user's other folders.
    #[cfg(test)]
    pub(crate) fn use_lease_in(&mut self, dir: PathBuf, others: Vec<PathBuf>) {
        self.lease = Some(native_project_lease_in(dir, others));
    }

    /// The runtime folder of [`test_lease`].
    #[cfg(test)]
    pub(crate) fn runtime_dir_for_tests(&self) -> PathBuf {
        let root = self._test_dir.as_ref().expect("a test app's own folder");
        root.path().join(TEST_RUN_DIR)
    }
}
