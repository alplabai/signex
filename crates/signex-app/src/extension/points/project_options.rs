//! Sections an extension adds to Project Options, the Project tab (#3073).
//! A GUI adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The sections are listed under an Extensions group after the built-in
//! groups, in install order, then in the order each extension added them.
//! A section reads and writes its extension's project data (the
//! `extensions.<name>` value of the `.snxprj`, #3074); a write is one undo
//! step of the tab and dirties the project like any other section edit.
//! With no section added the tab is the built-in one.

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, ProjectDataView};

/// One registered section: its key, its title and its view.
struct SectionEntry {
    key: &'static str,
    title: MessageId,
    view: Box<dyn ProjectDataView>,
}

/// The Project Options sections one extension adds, in the order it added
/// them.
#[non_exhaustive]
pub struct ProjectOptionsSections {
    owner: ExtensionId,
    entries: Vec<SectionEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for ProjectOptionsSections {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl ProjectOptionsSections {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the section `key` (`ext.<name>.<local>`) under the name `title`
    /// (a catalog message), drawn by `view`. Refused, and recorded so
    /// install refuses the set, when the key is not under the owner's
    /// prefix or was added already.
    pub fn add(
        &mut self,
        key: &'static str,
        title: MessageId,
        view: impl ProjectDataView,
    ) -> Result<(), RegisterError> {
        let taken = self.keys().any(|taken| taken == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.entries.push(SectionEntry {
            key,
            title,
            view: Box::new(view),
        });
        Ok(())
    }

    /// Were no sections added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The section keys, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().map(|entry| entry.key)
    }

    /// The sections as (key, title, view), in order.
    pub(crate) fn iter(
        &self,
    ) -> impl Iterator<Item = (&'static str, MessageId, &(dyn ProjectDataView + 'static))> + '_
    {
        self.entries
            .iter()
            .map(|entry| (entry.key, entry.title, &*entry.view))
    }
}
