//! `DistributorService`: the distributors' web services. Sessions, stored
//! keys and rate limits stay inside the adapter.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_io::{EffectScope, Reply, StoreKey};
use uuid::Uuid;

use super::Secret;
use crate::adapter::HeldBackFile;
use crate::distributor::DistributorSource;
use crate::pricing_refresh::PricingRefreshReport;

/// The distributors one host can ask.
pub trait DistributorService: Send + Sync {
    fn run(
        &self,
        scope: &EffectScope,
        request: DistributorRequest,
        reply: Reply<DistributorOutcome>,
    );
}

/// `Err` is why the request as a whole failed, in words for the person. It
/// never holds a key or a token.
pub type DistributorOutcome = Result<DistributorAnswer, String>;

#[derive(Debug)]
pub enum DistributorRequest {
    /// Fetch the prices of a library's rows and store them in it, in one save
    /// and one commit. The library need not be open.
    Refresh {
        library: StoreKey,
        rows: RowsToRefresh,
        /// The distributors the person turned on.
        enabled: Vec<DistributorSource>,
        /// Set by the caller to stop before the next row and before the save.
        cancel: Arc<AtomicBool>,
    },
    /// Ask `source` one thing with a key that is not stored yet.
    TestKey {
        source: DistributorSource,
        key: Secret,
    },
    /// Sign the person in to `source` in their browser and keep the sign-in.
    SignIn {
        source: DistributorSource,
        /// Set by the caller to give up. One that comes too late still
        /// answers `SignedIn`: the sign-in is then kept and must be forgotten.
        cancel: Arc<AtomicBool>,
    },
}

impl DistributorRequest {
    /// The library whose prices it writes; `None` for the person's account
    /// with a distributor.
    pub fn library(&self) -> Option<&StoreKey> {
        match self {
            Self::Refresh { library, .. } => Some(library),
            Self::TestKey { .. } | Self::SignIn { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowsToRefresh {
    All,
    /// The rows with these ids, in any table.
    Only(BTreeSet<Uuid>),
}

#[non_exhaustive]
#[derive(Debug)]
pub enum DistributorAnswer {
    /// `held_back`: files the commit had to leave out.
    Refreshed {
        report: Box<PricingRefreshReport>,
        held_back: Vec<HeldBackFile>,
    },
    KeyWorks,
    SignedIn {
        account: String,
    },
    /// Given up before anything was kept.
    Cancelled,
}
