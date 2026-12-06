//! The refresh job, run on the worker port: for each library of the plan,
//! the one pricing fetcher (`signex_library::refresh_selected_pricing`) over
//! the plan's rows. Prices are written back by the library as one atomic
//! save, so a failed fetch leaves the old cache and its time as they were.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use signex_library::{ClientResult, PricingRefreshReport, refresh_selected_pricing};

use super::plan::{LibraryTarget, RefreshPlan};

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

/// Refresh every library of `plan`. `resolve` maps a listing's distributor to
/// its client; the app passes the real one, a test a fake.
pub fn run_plan(
    plan: &RefreshPlan,
    resolve: &mut dyn FnMut(&str) -> ClientResult,
    cancel: &AtomicBool,
) -> RefreshOutcome {
    RefreshOutcome {
        libraries: plan
            .libraries
            .iter()
            .map(|target| LibraryRefresh {
                name: target.name.clone(),
                path: target.path.clone(),
                result: refresh_library(target, resolve, cancel),
            })
            .collect(),
    }
}

fn refresh_library(
    target: &LibraryTarget,
    resolve: &mut dyn FnMut(&str) -> ClientResult,
    cancel: &AtomicBool,
) -> Result<PricingRefreshReport, String> {
    let adapter = crate::library::read_open::open_local(&target.path).map_err(|e| e.to_string())?;
    let report = refresh_selected_pricing(
        &adapter,
        &|_, row| target.rows.contains(&row.row_id),
        resolve,
        cancel,
    )
    .map_err(|e| e.to_string());
    crate::library::held_back::report_held_back(&target.name, &adapter);
    report
}
