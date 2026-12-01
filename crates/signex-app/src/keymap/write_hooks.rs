//! Test-only seams in the checked keymap write (#3033): a test sets one to
//! act at that exact point, on its own thread, once.

use std::cell::RefCell;
use std::thread::LocalKey;

/// A one-shot hook slot.
pub(crate) type Hook = RefCell<Option<Box<dyn FnOnce()>>>;

thread_local! {
    /// Run by `keymap_assign` / `keymap_clear` after the edit, before the
    /// checked write: another writer changing the file in between.
    pub(crate) static BEFORE_WRITE: Hook = const { RefCell::new(None) };
    /// Run inside `save_profile_set_over_at` after the check, under the lock,
    /// before the write: a slow writer another one could overtake.
    pub(crate) static AFTER_CHECK: Hook = const { RefCell::new(None) };
    /// While set, every try of the lock fails with this error kind, as the
    /// operating system answers it (`Unsupported`: a file system without
    /// file locks).
    static LOCK_ERROR: std::cell::Cell<Option<std::io::ErrorKind>> =
        const { std::cell::Cell::new(None) };
}

/// Make the lock call on this thread fail with `kind`, or stop with `None`.
pub(crate) fn set_lock_error(kind: Option<std::io::ErrorKind>) {
    LOCK_ERROR.with(|slot| slot.set(kind));
}

/// The error kind the lock call is made to fail with on this thread.
pub(crate) fn lock_error() -> Option<std::io::ErrorKind> {
    LOCK_ERROR.with(std::cell::Cell::get)
}

/// Set `hook` to run `run` the next time it is reached on this thread.
pub(crate) fn set(hook: &'static LocalKey<Hook>, run: impl FnOnce() + 'static) {
    hook.with(|slot| *slot.borrow_mut() = Some(Box::new(run)));
}

/// Run and clear `hook`, when one is set on this thread.
pub(crate) fn run(hook: &'static LocalKey<Hook>) {
    if let Some(run) = hook.with(|slot| slot.borrow_mut().take()) {
        run();
    }
}
