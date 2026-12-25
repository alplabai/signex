//! Claims of library writes on the save ledger (write-ledger.md, Stage D).
//! A library write runs in its library's own queue
//! (`LibraryWrites`), which a project folder rename does not look at; its
//! claim makes [`DocumentSaves::is_saving`] and
//! [`DocumentSaves::is_any_saving`] see it. A claim takes no in-flight token:
//! quit waits for library writes in its own bounded step. Its worker writes
//! inside [`SaveClaim::hold`], under the order slot a document save of the
//! same file holds, so the two never run at once.

use std::path::Path;
use std::sync::Arc;

use signex_types::path_key::order_key;

use super::{DocumentSaves, Ledger, apply_stale_hashes, order_slot, relock};
use crate::app::core::ports::admission::Admitted;

/// One library write counted as saving, until its last clone drops: the
/// worker's and the completion's, so a write whose task was dropped holds
/// nothing.
#[derive(Clone)]
#[must_use = "dropping the claim says the write is over"]
pub struct SaveClaim(Arc<Claimed>);

struct Claimed {
    ledger: Arc<Ledger>,
    key: String,
    /// What admission stamped for the write, kept until it is over; `None`
    /// where nothing is admitted (no ports, or a file of no open project).
    _stamp: Option<Admitted>,
}

impl SaveClaim {
    /// Run `write` holding the file's order slot. Blocking, for a worker.
    /// `write` must take no second slot and wait for no library turn: a
    /// worker holds one slot at a time, so no two can wait for each other.
    pub fn hold<T>(&self, write: impl FnOnce() -> T) -> T {
        let slot = order_slot(&self.0.ledger, &self.0.key);
        let mut files = relock(&slot);
        apply_stale_hashes(&self.0.ledger, &self.0.key, &mut files);
        write()
    }

    /// The stamp the write was admitted with.
    #[cfg(test)]
    pub(crate) fn stamp(&self) -> Option<&Admitted> {
        self.0._stamp.as_ref()
    }
}

/// [`SaveClaim::hold`] for a write that may have no claim: a library of no
/// open project keeps only its own write order.
pub fn hold_claimed<T>(claim: Option<&SaveClaim>, write: impl FnOnce() -> T) -> T {
    match claim {
        Some(claim) => claim.hold(write),
        None => write(),
    }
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
    /// Count a write of the library or library file at `path`, admitted with
    /// `stamp`, as saving while the returned claim, or a clone of it, lives.
    pub fn claim(&self, path: &Path, stamp: Option<Admitted>) -> SaveClaim {
        let key = order_key(path);
        *relock(&self.ledger.claims).entry(key.clone()).or_default() += 1;
        SaveClaim(Arc::new(Claimed {
            ledger: Arc::clone(&self.ledger),
            key,
            _stamp: stamp,
        }))
    }
}

#[cfg(test)]
mod tests {

    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    use super::super::{DocumentSaveJob, Landing, SaveOutcome};
    use super::*;

    const FILE: &str = "parts/Lib.snxsym";
    /// Long enough for a write that does not wait to be seen.
    const SETTLE: Duration = Duration::from_millis(100);

    /// The two ends of a write that says it started and ends when told to.
    struct Gate {
        started: Sender<()>,
        go: Receiver<()>,
    }

    impl Gate {
        fn run(self, job: DocumentSaveJob) -> Result<SaveOutcome, String> {
            job.run_through(|_| {
                self.started.send(()).expect("the test listens");
                self.go.recv().expect("the test ends the write");
                Landing::Written
            })
        }
    }

    fn gate() -> (Gate, Receiver<()>, Sender<()>) {
        let (started, starts) = channel();
        let (end, go) = channel();
        (Gate { started, go }, starts, end)
    }

    #[test]
    fn a_document_save_waits_for_a_library_write_of_the_same_file() {
        let mut saves = DocumentSaves::default();
        let (gate, starts, end) = gate();
        end.send(()).expect("the sink listens");
        let claim = saves.claim(Path::new(FILE), None);
        let job = saves.begin("parts/lib.snxsym".into(), b"doc".to_vec());
        let save = claim.hold(|| {
            let save = std::thread::spawn(move || gate.run(job));
            assert!(starts.recv_timeout(SETTLE).is_err(), "ran beside it");
            save
        });
        assert_eq!(save.join().expect("no panic"), Ok(SaveOutcome::Written));
    }

    #[test]
    fn a_library_write_waits_for_a_document_save_of_the_same_file() {
        let mut saves = DocumentSaves::default();
        let (gate, starts, end) = gate();
        let claim = saves.claim(Path::new(FILE), None);
        let other = saves.claim(Path::new("parts/Other.snxsym"), None);
        let job = saves.begin(FILE.into(), b"doc".to_vec());
        let save = std::thread::spawn(move || gate.run(job));
        starts.recv().expect("the save started");

        // Another file's write does not wait.
        other.hold(|| ());
        let (wrote, written) = channel();
        let library = std::thread::spawn(move || claim.hold(|| wrote.send(())));
        assert!(written.recv_timeout(SETTLE).is_err(), "ran beside it");

        end.send(()).expect("the sink listens");
        assert_eq!(save.join().expect("no panic"), Ok(SaveOutcome::Written));
        written.recv().expect("the library write ran");
        library.join().expect("no panic").expect("the test listens");
    }

    /// A library write that failed or panicked leaves the file to the next.
    #[test]
    fn a_failed_library_write_gives_the_slot_back() {
        let saves = DocumentSaves::default();
        let path = Path::new(FILE);
        let failed = saves.claim(path, None);
        assert_eq!(failed.hold(|| Err::<(), _>("disk full")), Err("disk full"));
        drop(failed);

        let panics = saves.claim(path, None);
        let stopped = std::thread::spawn(move || panics.hold::<()>(|| panic!("stopped")));
        assert!(stopped.join().is_err());

        assert!(!saves.is_saving(path));
        assert_eq!(saves.claim(path, None).hold(|| 1), 1);
    }

    /// Two writes of one library: it is saving until the last clone of the
    /// last claim drops, and quit's drain never waits for it.
    #[test]
    fn a_claimed_library_is_saving_until_its_last_claim_drops() {
        let saves = DocumentSaves::default();
        let library = Path::new("parts/Lib.snxlib");
        let first = saves.claim(library, None);
        let completion = first.clone();
        let second = saves.claim(library, None);

        drop(first);
        drop(second);
        assert!(saves.is_saving(library) && saves.is_any_saving());
        assert!(!saves.is_saving(Path::new("parts/Other.snxlib")));
        // Would hang if a claim held an in-flight token.
        saves.quit_drain().wait();

        drop(completion);
        assert!(!saves.is_saving(library) && !saves.is_any_saving());
    }
}
