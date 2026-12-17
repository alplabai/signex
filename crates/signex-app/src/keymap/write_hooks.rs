//! Test-only seam in the checked keymap write (#3033): a test makes the
//! lock call fail, on its own thread.

thread_local! {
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
