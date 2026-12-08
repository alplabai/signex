//! A compile left running past its limit (#3080). Typst cannot be
//! interrupted, so a compile stopped at its limit keeps its thread until
//! the loop ends. The preview starts no other compile for its notebook
//! while that thread runs; [`OverdueCompile`] says when it ended.
//!
//! The end is awaited as a plain future, not on a blocking thread: a
//! runtime that drops waits for its blocking threads, so a thread that
//! never ends would hang quitting. A pending future is simply dropped.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

#[derive(Debug, Default)]
struct EndState {
    ended: bool,
    wakers: Vec<Waker>,
}

#[derive(Debug, Default)]
struct Ended {
    state: Mutex<EndState>,
}

impl Ended {
    fn lock(&self) -> MutexGuard<'_, EndState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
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

/// Ready once the compile's thread ended.
#[derive(Debug)]
pub struct ThreadEnded {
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
        !self.ended.lock().ended
    }

    /// A future ready once the compile's thread ended.
    pub fn ended(&self) -> ThreadEnded {
        ThreadEnded {
            ended: self.ended.clone(),
        }
    }
}

impl Future for ThreadEnded {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.ended.lock();
        if state.ended {
            return Poll::Ready(());
        }
        if !state.wakers.iter().any(|held| held.will_wake(cx.waker())) {
            state.wakers.push(cx.waker().clone());
        }
        Poll::Pending
    }
}

impl Drop for CompileThreadEnd {
    fn drop(&mut self) {
        let wakers = {
            let mut state = self.ended.lock();
            state.ended = true;
            std::mem::take(&mut state.wakers)
        };
        wakers.into_iter().for_each(Waker::wake);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::Wake;

    use super::*;

    struct Woken(AtomicBool);

    impl Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_end_is_pending_until_the_guard_drops_and_wakes_the_waiter() {
        let (overdue, end) = OverdueCompile::watch();
        assert!(overdue.is_running());
        let woken = Arc::new(Woken(AtomicBool::new(false)));
        let waker = Waker::from(woken.clone());
        let mut cx = Context::from_waker(&waker);
        let mut ended = std::pin::pin!(overdue.ended());
        assert!(ended.as_mut().poll(&mut cx).is_pending());
        assert!(!woken.0.load(Ordering::SeqCst));
        drop(end);
        assert!(woken.0.load(Ordering::SeqCst), "the waiter is woken");
        assert!(ended.as_mut().poll(&mut cx).is_ready());
        assert!(!overdue.is_running());
        let mut late = std::pin::pin!(overdue.ended());
        assert!(
            late.as_mut().poll(&mut cx).is_ready(),
            "ready at once after"
        );
    }
}
