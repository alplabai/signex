//! What a test learns of, and forces on, the layers its own thread makes.

use std::cell::Cell;

thread_local! {
    static ATTEMPTS: Cell<usize> = const { Cell::new(0) };
    static REFUSE: Cell<bool> = const { Cell::new(false) };
    static UNSHARED: Cell<bool> = const { Cell::new(false) };
}

/// How often this thread has asked the GPU for a layer's textures, got or not.
pub fn attempts() -> usize {
    ATTEMPTS.get()
}

/// `f`, with every such attempt made one the GPU refuses.
pub fn refusing<R>(f: impl FnOnce() -> R) -> R {
    REFUSE.set(true);
    let result = f();
    REFUSE.set(false);
    result
}

/// `f`, in which every new layer gets textures of its own.
pub fn unshared<R>(f: impl FnOnce() -> R) -> R {
    UNSHARED.set(true);
    let result = f();
    UNSHARED.set(false);
    result
}

/// Count an attempt; whether it must be refused.
pub(super) fn attempt() -> bool {
    ATTEMPTS.set(ATTEMPTS.get() + 1);
    REFUSE.get()
}

pub(super) fn is_unshared() -> bool {
    UNSHARED.get()
}
