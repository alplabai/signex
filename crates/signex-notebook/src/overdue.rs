//! A compile left running past its limit (#3080). Typst cannot be
//! interrupted, so a compile stopped at its limit keeps its thread until
//! the loop ends. The preview starts no other compile for its notebook
//! while that thread runs; [`OverdueCompile`] says when it ended.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

#[derive(Debug, Default)]
struct Ended {
    ended: Mutex<bool>,
    changed: Condvar,
}

/// The thread of a compile stopped at its limit. Cloned freely; every
/// clone tells of the same thread.
#[derive(Debug, Clone)]
pub struct OverdueCompile {
    ended: Arc<Ended>,
}

/// Held by the compile's thread: dropped when the thread ends, by a
/// panic too, or when the thread never starts.
#[derive(Debug)]
pub struct CompileThreadEnd {
    ended: Arc<Ended>,
}

impl OverdueCompile {
    /// A marker and the guard whose drop ends it.
    pub fn watch() -> (Self, CompileThreadEnd) {
        let ended = Arc::new(Ended::default());
        (
            Self {
                ended: ended.clone(),
            },
            CompileThreadEnd { ended },
        )
    }

    /// True while the compile's thread still runs.
    pub fn is_running(&self) -> bool {
        !*self
            .ended
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Blocking: wait until the compile's thread ends.
    pub fn wait(&self) {
        let ended = self
            .ended
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let _ended = self
            .ended
            .changed
            .wait_while(ended, |ended| !*ended)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

impl Drop for CompileThreadEnd {
    fn drop(&mut self) {
        *self
            .ended
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = true;
        self.ended.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_runs_until_its_guard_drops_and_a_wait_returns_then() {
        let (overdue, end) = OverdueCompile::watch();
        assert!(overdue.is_running());
        let waiting = overdue.clone();
        let waiter = std::thread::spawn(move || waiting.wait());
        drop(end);
        waiter.join().expect("the wait returns");
        assert!(!overdue.is_running());
        overdue.wait();
    }
}
