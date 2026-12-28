//! `NativeDistributors`: the `DistributorService` port over the distributor
//! clients of `signex-library`. The HTTP client, the browser and the stored
//! keys are the host's, handed in by the configurator.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_io::{EffectScope, Reply, StoreKey};
use signex_library::ports::{
    DistributorAnswer, DistributorOutcome, DistributorRequest, DistributorService, RowsToRefresh,
    Secret,
};
use signex_library::{
    ClientResult, ComponentRow, DistributorSource, LibraryAdapter, LibraryError, LocalGitAdapter,
    refresh_selected_pricing,
};

use crate::library_store::{file_of, reaches};

/// What the host brings to the distributors' services.
pub trait DistributorHost: Send + Sync {
    /// Open the library whose `.snxlib` file is at `path`, for one refresh.
    ///
    /// # Errors
    ///
    /// Why it did not open, such as a library on a server.
    fn open(&self, path: &Path) -> Result<LocalGitAdapter, LibraryError>;

    /// The client for the distributor a listing names, or why there is none.
    fn client(&self, listing: &str, enabled: &[DistributorSource]) -> ClientResult;

    /// Ask `source` one thing with `key`.
    ///
    /// # Errors
    ///
    /// Why the key is not known to work, without the key.
    fn test_key(&self, source: DistributorSource, key: &Secret) -> Result<(), String>;

    /// Sign in to `source` in the browser and keep the sign-in: `Some` the
    /// account, `None` when `cancel` was set before anything was kept.
    ///
    /// # Errors
    ///
    /// Why nobody is signed in.
    fn sign_in(
        &self,
        source: DistributorSource,
        cancel: Arc<AtomicBool>,
    ) -> Result<Option<String>, String>;
}

pub struct NativeDistributors {
    host: Box<dyn DistributorHost>,
}

impl NativeDistributors {
    pub fn new(host: Box<dyn DistributorHost>) -> Self {
        Self { host }
    }

    fn answer(&self, scope: &EffectScope, request: DistributorRequest) -> DistributorOutcome {
        match request {
            DistributorRequest::Refresh {
                library,
                rows,
                enabled,
                cancel,
            } => {
                if !reaches(scope, &library, true) {
                    return Err(format!(
                        "{library} lies outside what this request may reach"
                    ));
                }
                (self.refresh(&library, &rows, &enabled, &cancel))
                    .map_err(|error| error.to_string())
            }
            DistributorRequest::TestKey { source, key } => self
                .host
                .test_key(source, &key)
                .map(|()| DistributorAnswer::KeyWorks),
            DistributorRequest::SignIn { source, cancel } => {
                let account = self.host.sign_in(source, cancel)?;
                Ok(account.map_or(DistributorAnswer::Cancelled, |account| {
                    DistributorAnswer::SignedIn { account }
                }))
            }
        }
    }

    /// The library is opened for this one walk: its write lock and its reload
    /// of a changed file make that safe beside one that is open.
    fn refresh(
        &self,
        library: &StoreKey,
        rows: &RowsToRefresh,
        enabled: &[DistributorSource],
        cancel: &AtomicBool,
    ) -> Result<DistributorAnswer, LibraryError> {
        let library = self.host.open(&file_of(library)?)?;
        let wanted = |_: &str, row: &ComponentRow| match rows {
            RowsToRefresh::All => true,
            RowsToRefresh::Only(ids) => ids.contains(&row.row_id),
        };
        let mut client = |listing: &str| self.host.client(listing, enabled);
        let report = refresh_selected_pricing(&library, &wanted, &mut client, cancel)?;
        Ok(DistributorAnswer::Refreshed {
            report: Box::new(report),
            held_back: library.take_held_back_files(),
        })
    }
}

impl DistributorService for NativeDistributors {
    fn run(
        &self,
        scope: &EffectScope,
        request: DistributorRequest,
        reply: Reply<DistributorOutcome>,
    ) {
        reply.send(self.answer(scope, request));
    }
}
