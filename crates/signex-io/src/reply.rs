//! Completion-style replies (ADR-0006, "The effect contract (N10)"). Every
//! driven-port method takes a `Reply<T>` and returns nothing; the effect gets
//! at most one completion, its value or `Lost`: exactly one unless the reply
//! is leaked (`mem::forget`, or kept and never dropped) or its post breaks
//! the contract (a post that panics while a panic unwinds is swallowed and
//! may have enqueued nothing). A write carries a deadline
//! (`DocumentWrite::deadline`), so once the Stage C runner posts `Overdue`,
//! a leaked reply will surface as an `Overdue` notice instead of a save that
//! queues forever.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

/// The effect's reply was dropped unsent: the work never answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lost;

/// The effect names an optional port the shell did not install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported;

type Post<T> = Box<dyn FnOnce(Result<T, Lost>) + Send>;

/// The one answer to one port call. `send` posts the value. A reply dropped
/// unsent posts `Lost`: the reply is its own drop ticket, so it travels with
/// the work and posts wherever the work is dropped (never sent, a closure
/// that never ran, a panic that unwound through it). The post runs at most
/// once, and exactly once unless the reply is leaked; the effect gets its
/// completion unless the reply is leaked or its post breaks the contract.
#[must_use = "a reply dropped unsent completes its effect as `Lost`"]
pub struct Reply<T> {
    post: Option<Post<T>>,
}

/// A reply moves to whichever thread does the work, whatever its `T`.
const fn assert_send<S: Send>() {}
const _: () = assert_send::<Reply<std::rc::Rc<()>>>();

impl<T> Reply<T> {
    /// `post` receives the completion; the runner hands it on to `complete`.
    ///
    /// The post only enqueues the completion for the runner, which drains its
    /// queue in a loop. It never blocks, never calls into the core, never
    /// panics, and ignores a receiver that is already closed. A post that
    /// calls into the core deadlocks a runner that holds the core, and
    /// follow-up work started from inside a post grows the stack.
    pub fn new(post: impl FnOnce(Result<T, Lost>) + Send + 'static) -> Self {
        Self {
            post: Some(Box::new(post)),
        }
    }

    pub fn send(mut self, value: T) {
        if let Some(post) = self.post.take() {
            post(Ok(value));
        }
    }

    /// A reply for a port that answers `U`: its value goes through `f` into
    /// this reply, and dropping it unsent posts `Lost` here.
    pub fn map<U>(self, f: impl FnOnce(U) -> T + Send + 'static) -> Reply<U>
    where
        T: 'static,
    {
        Reply::new(move |answer| {
            // On `Lost`, `self` drops unsent and posts `Lost` itself.
            if let Ok(value) = answer {
                self.send(f(value));
            }
        })
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        let Some(post) = self.post.take() else {
            return;
        };
        if std::thread::panicking() {
            // A second panic during an unwind aborts the process and loses
            // unsaved work, so a post that breaks its contract here is
            // swallowed and the first panic keeps unwinding. Native targets
            // only: wasm32-unknown-unknown aborts on any panic.
            drop(catch_unwind(AssertUnwindSafe(move || post(Err(Lost)))));
        } else {
            post(Err(Lost));
        }
    }
}

/// Make one port call and take its answer at once, for a caller outside the
/// core that needs it before it goes on (a [`ProjectLease`] claim inside the
/// update that opens the project). Never waits: an adapter that has not
/// answered when `call` returns is `Lost` here, and its late answer is
/// dropped.
///
/// [`ProjectLease`]: crate::ProjectLease
pub fn answer_inline<T: Send + 'static>(call: impl FnOnce(Reply<T>)) -> Result<T, Lost> {
    let slot = Arc::new(Mutex::new(None));
    let post = Arc::clone(&slot);
    call(Reply::new(move |answer| {
        *post.lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
    }));
    let answer = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    answer.unwrap_or(Err(Lost))
}

impl<T> fmt::Debug for Reply<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reply")
            .field("pending", &self.post.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
