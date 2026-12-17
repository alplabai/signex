//! Reload from disk on the Keyboard shortcuts page (#3325): read
//! `keyboard_shortcuts.toml` into the live set and reset the page to it,
//! discarding the page's edits. With unsaved edits on the page it asks
//! first; without, it reads at once.

use crate::keymap::{KeymapEditorModel, ShortcutProfileSet};

/// Events of Reload from disk.
#[derive(Debug, Clone)]
pub enum KeymapReloadMsg {
    /// "Reload from disk" was pressed.
    Requested,
    /// The person chose Reload in the discard question.
    Confirmed,
    /// The person chose Cancel in the discard question: the page keeps its
    /// edits.
    Cancelled,
    /// The read of the file finished: the set it holds, or why it could not
    /// be read. Boxed: a profile set is large.
    FileRead(Box<Result<ShortcutProfileSet, String>>),
}

/// Where a Reload from disk stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum KeymapReloadState {
    /// No reload is asked for.
    #[default]
    Idle,
    /// The page has unsaved edits: the discard question is open.
    Confirming,
    /// The file is being read. `page` is the page the reload was decided
    /// on and `live` the live set then: the result replaces them only while
    /// both are unchanged. A save that landed meanwhile may postdate the
    /// read, so the file is read again.
    Reading {
        page: Box<KeymapEditorModel>,
        live: Box<ShortcutProfileSet>,
    },
}

/// What a Reload from disk asked for now does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapReloadStart {
    /// A save's write runs: refused, so the read cannot race the write.
    Refuse,
    /// The page has unsaved edits: ask before discarding them.
    Ask,
    /// Nothing would be lost: read the file now.
    Read,
}

/// Decide what a Reload from disk does: refused while a save's write runs,
/// asked first while the page has unsaved edits, read at once otherwise.
pub fn keymap_reload_start(writing: bool, has_unsaved_edits: bool) -> KeymapReloadStart {
    if writing {
        KeymapReloadStart::Refuse
    } else if has_unsaved_edits {
        KeymapReloadStart::Ask
    } else {
        KeymapReloadStart::Read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_edits_reloads_at_once() {
        assert_eq!(keymap_reload_start(false, false), KeymapReloadStart::Read);
    }

    #[test]
    fn a_page_with_edits_asks_first() {
        assert_eq!(keymap_reload_start(false, true), KeymapReloadStart::Ask);
    }

    #[test]
    fn a_running_write_refuses_the_reload() {
        assert_eq!(keymap_reload_start(true, false), KeymapReloadStart::Refuse);
        assert_eq!(keymap_reload_start(true, true), KeymapReloadStart::Refuse);
    }
}
