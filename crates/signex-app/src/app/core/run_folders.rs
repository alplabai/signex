//! The folders a headless run was given, as the runner judges a path: core
//! state held in `DocumentState` (the run's open sheets) and passed to the
//! walks that keep to them. The walks themselves live in `app/agent/`.
//! Rules: `docs/CLI.md`, "Only this run's folders are shown".

use std::path::Path;
use std::sync::Arc;

/// Whether a path resolves inside the run's folders, by the runner's own
/// judgement (the one every answer of an attached run is scrubbed with).
#[derive(Clone)]
pub(crate) struct RunFolders(Arc<dyn Fn(&Path) -> bool + Send + Sync>);

impl RunFolders {
    pub(crate) fn new(holds: impl Fn(&Path) -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(holds))
    }

    /// Whether `path` resolves inside the run's folders. Reads the disk.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        (self.0)(path)
    }
}

impl std::fmt::Debug for RunFolders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RunFolders")
    }
}
