//! A Preferences save of the keyboard shortcuts, while its write runs
//! (#2969).

/// Set when Save starts the write of the keymap working copy, taken when
/// its result arrives. The page stays dirty until then.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeymapWriting {
    /// Save and Close was pressed: close Preferences once the write lands
    /// and nothing is left unsaved.
    pub close_after: bool,
}
