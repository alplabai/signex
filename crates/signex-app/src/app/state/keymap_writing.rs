//! A Preferences save of the keyboard shortcuts, while its write runs
//! (#2969).

/// Set when Save starts the write of the keymap working copy, taken when
/// its result arrives. Until then the Keyboard shortcuts page reads as
/// saving, not as unsaved, and its working copy is not reseeded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeymapWriting {
    /// A close was asked for (OK, X, Esc): close Preferences once the write
    /// lands and nothing is left unsaved.
    pub close_after: bool,
    /// The page was discarded while the write ran: reseed it from the live
    /// set once the result is in, whichever it is.
    pub discard_after: bool,
}
