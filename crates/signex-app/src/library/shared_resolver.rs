//! Resolving primitives over every open library, for workers.
//!
//! [`SharedResolver`] holds an access to each open library, so it can leave
//! the UI thread. A library that is not mounted, or a primitive it does not
//! hold, is `Ok(None)`; a failed lookup is an `Err` (#859).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use signex_library::{Footprint, LibraryError, PrimitiveRef, SimModel, Symbol, absence_is_none};
use uuid::Uuid;

use super::access::{LibraryAccess, LibraryAsker};
use super::state::LibraryState;

/// The way to every open library, by library id.
pub struct SharedResolver {
    libraries: HashMap<Uuid, LibraryAccess>,
}

impl SharedResolver {
    /// The symbol `r` names.
    pub fn resolve_symbol(&self, r: &PrimitiveRef) -> Result<Option<Symbol>, LibraryError> {
        match self.libraries.get(&r.library_id) {
            Some(lib) => absence_is_none(lib.get_symbol(r.uuid)),
            None => Ok(None),
        }
    }

    /// The footprint `r` names.
    pub fn resolve_footprint(&self, r: &PrimitiveRef) -> Result<Option<Footprint>, LibraryError> {
        match self.libraries.get(&r.library_id) {
            Some(lib) => absence_is_none(lib.get_footprint(r.uuid)),
            None => Ok(None),
        }
    }

    /// The simulation model `r` names.
    pub fn resolve_sim(&self, r: &PrimitiveRef) -> Result<Option<SimModel>, LibraryError> {
        match self.libraries.get(&r.library_id) {
            Some(lib) => absence_is_none(lib.get_sim(r.uuid)),
            None => Ok(None),
        }
    }
}

impl LibraryState {
    /// A resolver over everything mounted now, for the job of `asker`.
    pub fn shared_resolver(&self, asker: &LibraryAsker<'_>) -> SharedResolver {
        let libraries = (self.mounts.ids())
            .filter_map(|id| Some((id, self.mounts.access(id, asker)?)))
            .collect();
        SharedResolver { libraries }
    }
}

/// One-shot carrier for a worker's answer across the `Task::perform`
/// boundary (`LibraryError` is not `Clone`). `take` yields the payload
/// once; the payload is `None` when the worker died.
pub struct OneShotCell<T>(Arc<Mutex<Option<Option<T>>>>);

impl<T> OneShotCell<T> {
    /// Wrap the answer (`None` = the worker died).
    pub fn new(answer: Option<T>) -> Self {
        Self(Arc::new(Mutex::new(Some(answer))))
    }

    /// Take the payload; `None` on a second read.
    pub fn take(&self) -> Option<Option<T>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

impl<T> Clone for OneShotCell<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> std::fmt::Debug for OneShotCell<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OneShotCell(..)")
    }
}
