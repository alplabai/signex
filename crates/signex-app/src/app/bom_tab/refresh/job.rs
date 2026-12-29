//! The refresh job, run on the worker port: each library of the plan is one
//! request to the distributor service, over the plan's rows. Prices are
//! written back by the library as one atomic save, so a failed fetch leaves
//! the old cache and its time as they were.

use std::path::PathBuf;

use signex_library::PricingRefreshReport;

use crate::app::distributor_port::ReadyRequest;

/// One library's refresh, admitted and ready to run.
pub(crate) struct ReadyLibrary {
    pub name: String,
    pub path: PathBuf,
    pub refresh: ReadyRequest,
}

/// What one library's refresh came to.
#[derive(Debug, Clone)]
pub struct LibraryRefresh {
    pub name: String,
    pub path: PathBuf,
    /// `Err` is why the library could not be refreshed at all.
    pub result: Result<PricingRefreshReport, String>,
}

/// What the whole plan came to.
#[derive(Debug, Clone, Default)]
pub struct RefreshOutcome {
    pub libraries: Vec<LibraryRefresh>,
}

impl RefreshOutcome {
    /// The libraries whose cache changed on disk.
    pub fn changed_paths(&self) -> Vec<PathBuf> {
        self.libraries
            .iter()
            .filter(|lib| lib.result.as_ref().is_ok_and(|r| r.store.stored > 0))
            .map(|lib| lib.path.clone())
            .collect()
    }
}

/// Refresh `libraries` one after the other.
pub(crate) fn run_plan(libraries: Vec<ReadyLibrary>) -> RefreshOutcome {
    let refreshed = libraries.into_iter().map(|library| LibraryRefresh {
        result: library.refresh.refreshed(&library.name),
        name: library.name,
        path: library.path,
    });
    RefreshOutcome {
        libraries: refreshed.collect(),
    }
}
