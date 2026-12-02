//! Steps an extension adds to the New Project dialog (#3073). A GUI
//! adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The dialog's own page comes first; the extensions' steps follow it, in
//! install order, then in the order each extension added them. Each step
//! can be skipped. A step edits its extension's project data (the
//! `extensions.<name>` value of the `.snxprj`, #3074), which Create writes
//! into the new project. With no step added the dialog is the built-in one.

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, ProjectDataView};

/// One registered step: its key, its title and its view.
struct StepEntry {
    key: &'static str,
    title: MessageId,
    view: Box<dyn ProjectDataView>,
}

/// The New Project steps one extension adds, in the order it added them.
#[non_exhaustive]
pub struct NewProjectSteps {
    owner: ExtensionId,
    entries: Vec<StepEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for NewProjectSteps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl NewProjectSteps {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the step `key` (`ext.<name>.<local>`) under the heading `title`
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
        self.entries.push(StepEntry {
            key,
            title,
            view: Box::new(view),
        });
        Ok(())
    }

    /// Were no steps added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The step keys, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().map(|entry| entry.key)
    }

    /// The steps as (key, title, view), in order.
    pub(crate) fn iter(
        &self,
    ) -> impl Iterator<Item = (&'static str, MessageId, &(dyn ProjectDataView + 'static))> + '_
    {
        self.entries
            .iter()
            .map(|entry| (entry.key, entry.title, &*entry.view))
    }
}
