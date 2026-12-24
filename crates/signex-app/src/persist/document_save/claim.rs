//! Claims of library writes on the save ledger (write-ledger.md, shared
//! piece S7). A library write runs in its library's own queue
//! (`LibraryWrites`), which a project folder rename does not look at; its
//! claim makes [`DocumentSaves::is_saving`] and
//! [`DocumentSaves::is_any_saving`] see it. A claim writes nothing and takes
//! no barrier token: quit waits for library writes in its own bounded step.

use std::path::Path;
use std::sync::Arc;

use signex_types::path_key::order_key;

use super::{DocumentSaves, Ledger, relock};

/// One library write counted as saving, until its last clone drops: the
/// worker's and the completion's, so a write whose task was dropped holds
/// nothing.
#[derive(Clone)]
#[must_use = "dropping the claim says the write is over"]
pub struct SaveClaim(Arc<Claimed>);

struct Claimed {
    ledger: Arc<Ledger>,
    key: String,
}

impl std::fmt::Debug for SaveClaim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SaveClaim").field(&self.0.key).finish()
    }
}

impl Drop for Claimed {
    fn drop(&mut self) {
        let mut claims = relock(&self.ledger.claims);
        if let Some(count) = claims.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                claims.remove(&self.key);
            }
        }
    }
}

impl DocumentSaves {
    /// Count a write of the library at `path` as saving while the returned
    /// claim, or a clone of it, lives.
    pub fn claim(&self, path: &Path) -> SaveClaim {
        let key = order_key(path);
        *relock(&self.ledger.claims).entry(key.clone()).or_default() += 1;
        SaveClaim(Arc::new(Claimed {
            ledger: Arc::clone(&self.ledger),
            key,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::AtomicFileSink;
    use super::*;

    /// Two writes of one library: it is saving until the last clone of the
    /// last claim drops, and the quit barrier never waits for it.
    #[test]
    fn a_claimed_library_is_saving_until_its_last_claim_drops() {
        let saves = DocumentSaves::new(Arc::new(AtomicFileSink));
        let library = Path::new("parts/Lib.snxlib");
        let first = saves.claim(library);
        let completion = first.clone();
        let second = saves.claim(library);

        drop(first);
        drop(second);
        assert!(saves.is_saving(library) && saves.is_any_saving());
        assert!(!saves.is_saving(Path::new("parts/Other.snxlib")));
        // Would hang if a claim held a barrier token.
        saves.barrier().wait();

        drop(completion);
        assert!(!saves.is_saving(library) && !saves.is_any_saving());
    }
}
