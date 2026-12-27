//! The BOM Studio Refresh prices run in progress (#2793), kept beside
//! `LibraryState::pricing_refresh` so a quit or a library close reaches it
//! the same way: the run is cancelled (it checks the flag between rows and
//! again under the write lock before it saves) and a quit waits for its
//! worker to finish, so no `.git/index.lock` is left behind.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::state::LibraryState;
use crate::persist::SaveClaim;

/// One run: the libraries it may write, its two flags and its claims.
#[derive(Debug, Clone)]
pub struct BomRefreshRun {
    pub libraries: Vec<PathBuf>,
    /// Set to stop the run before its next row and before its save.
    pub cancel: Arc<AtomicBool>,
    /// Set by the worker when it is completely done, saved or not.
    pub finished: Arc<AtomicBool>,
    /// Counts the run as a save of each library inside an open project
    /// (#2326), until its end was handled.
    pub claims: Vec<SaveClaim>,
}

impl LibraryState {
    /// Stop the BOM Studio refresh, if any. Used on app quit.
    pub fn cancel_bom_refresh(&self) {
        if let Some(run) = &self.bom_refresh {
            run.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The `finished` flag of every refresh run still registered, the
    /// pricing walk's and the BOM Studio refresh's, for one quit wait.
    pub fn refresh_finished_flags(&self) -> Vec<Arc<AtomicBool>> {
        let pricing = self.pricing_refresh.iter().map(|run| &run.finished);
        let bom = self.bom_refresh.iter().map(|run| &run.finished);
        pricing.chain(bom).map(Arc::clone).collect()
    }

    /// Stop the BOM Studio refresh if it may write one of `libraries` (a
    /// library unmounting).
    pub fn cancel_bom_refresh_of(&self, libraries: &[PathBuf]) {
        if let Some(run) = &self.bom_refresh
            && run
                .libraries
                .iter()
                .any(|path: &PathBuf| libraries.iter().any(|l| Path::new(l) == path.as_path()))
        {
            run.cancel.store(true, Ordering::Relaxed);
        }
    }
}
