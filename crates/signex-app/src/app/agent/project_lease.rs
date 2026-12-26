//! The window's side of the `ProjectLease` port (ADR-0006): what holds the
//! projects it has open and lists them for `signex-cli`. The window calls the
//! port itself, outside `perform`, because an open waits for its claim.

#[cfg(test)]
use std::path::PathBuf;
use std::sync::Arc;

use signex_io::ProjectLease;

use super::files;
use super::state::AgentState;
use crate::configure::native::{native_project_lease, native_project_lease_in};

/// A lease in the [`files::test_runtime_dir`] of a test run, and the temporary
/// folder that holds it.
pub(super) fn test_lease() -> (Arc<dyn ProjectLease>, Option<tempfile::TempDir>) {
    let (dir, root) = files::test_runtime_dir();
    (native_project_lease_in(dir, Vec::new()), root)
}

impl AgentState {
    /// Hold and list this window's projects where the user's other windows
    /// and runs do. A user with no such folder has nothing to hold them in.
    ///
    /// A test that boots the real window keeps the [`test_lease`] its app was
    /// made with, as its config files go to a redirect (see `config_root`),
    /// and never looks into the user's.
    pub(crate) fn use_window_lease(&mut self) {
        if !crate::config_root::is_test_redirect_active() {
            self.lease = native_project_lease().ok();
        }
    }

    /// Hold and list them in `dir`, with `others` as the user's other folders.
    #[cfg(all(test, unix))]
    pub(crate) fn use_lease_in(&mut self, dir: PathBuf, others: Vec<PathBuf>) {
        self.lease = Some(native_project_lease_in(dir, others));
    }

    /// The runtime folder [`files::test_runtime_dir`] gave this app.
    #[cfg(test)]
    pub(crate) fn runtime_dir_for_tests(&self) -> PathBuf {
        let root = self._test_dir.as_ref().expect("a test app's own folder");
        root.path().join("run")
    }
}
