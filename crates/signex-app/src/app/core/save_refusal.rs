//! Why a save of a held document to the place it is at will be refused, when
//! the reason lasts. The save and the document queries (`save_refused`) take
//! it from the same functions. A passing reason (a rename, a restore, another
//! write still running) is not one, nor is what only the disk can tell.

use signex_i18n_ids::{Translatable, ids};

/// One lasting reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaveRefusal {
    /// Written by a newer format, with its token.
    NewerFormat(String),
    /// Repaired as it was read: only a person's own Save writes the repair.
    Repaired,
    /// Its file changed and was not read again, so what is held is out of
    /// date until the document is closed and opened again.
    StaleContent,
    Library(LibraryRefusal),
}

/// The library of a document takes no write of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LibraryRefusal {
    ReadOnly(ReadOnlyMount),
    /// On the library server it names, which keeps no symbol or footprint
    /// files.
    OnServer(String),
}

/// A library that is open read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadOnlyMount {
    /// The library's name.
    pub(crate) library: String,
    /// Read-only because its Git history is missing.
    pub(crate) is_history_missing: bool,
}

impl SaveRefusal {
    /// The word a client tells the reasons apart by. Never renamed.
    pub(crate) const fn cause(&self) -> &'static str {
        match self {
            Self::NewerFormat(_) => "newer_format",
            Self::Repaired => "repaired",
            Self::StaleContent => "stale_content",
            Self::Library(LibraryRefusal::ReadOnly(mount)) if mount.is_history_missing => {
                "library_history_missing"
            }
            Self::Library(LibraryRefusal::ReadOnly(_)) => "library_read_only",
            Self::Library(LibraryRefusal::OnServer(_)) => "library_on_server",
        }
    }

    /// The reason in words, for the document called `name`. It names no path.
    pub(crate) fn reason(&self, name: &str) -> Translatable {
        match self {
            Self::NewerFormat(token) => Translatable::new(ids::NOTICE_SAVE_REFUSED_NEWER_FORMAT)
                .arg("name", name)
                .arg("format", token.as_str()),
            Self::Repaired => {
                Translatable::new(ids::NOTICE_SAVE_REFUSED_REPAIRED).arg("name", name)
            }
            Self::StaleContent => {
                Translatable::new(ids::NOTICE_SAVE_REFUSED_STALE).arg("name", name)
            }
            Self::Library(LibraryRefusal::ReadOnly(mount)) => mount.reason(),
            Self::Library(LibraryRefusal::OnServer(library)) => {
                Translatable::new(ids::LIBRARY_SERVER_NO_PRIMITIVE_FILES)
                    .arg("library", library.as_str())
            }
        }
    }
}

impl ReadOnlyMount {
    fn reason(&self) -> Translatable {
        let id = if self.is_history_missing {
            ids::NOTICE_LIBRARY_HISTORY_MISSING_DETAIL
        } else {
            ids::NOTICE_SAVE_REFUSED_LIBRARY_READ_ONLY
        };
        Translatable::new(id).arg("library", self.library.as_str())
    }
}
