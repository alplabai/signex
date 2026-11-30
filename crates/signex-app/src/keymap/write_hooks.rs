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
    /// While set, the lock step answers as a file system without file locks
    /// (`ErrorKind::Unsupported`) does.
    static LOCK_UNSUPPORTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Make the lock step on this thread answer "unsupported", or stop.
pub(crate) fn set_lock_unsupported(unsupported: bool) {
    LOCK_UNSUPPORTED.with(|flag| flag.set(unsupported));
}

/// Whether the lock step answers "unsupported" on this thread.
pub(crate) fn lock_unsupported() -> bool {
    LOCK_UNSUPPORTED.with(std::cell::Cell::get)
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
