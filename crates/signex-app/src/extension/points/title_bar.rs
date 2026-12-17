//! The title bar's trailing items an extension adds (#3072, #3892). A GUI
//! adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The slot is on the right of the title bar, after the theme toggle and
//! before the window controls. Each item is one compact control, drawn in a
//! fixed square the title bar owns, and a popover that opens below it when
//! the control is pressed. `add` adds an extension's first item; `add_next`
//! adds a further one after it, drawn in the order they were added. With no
//! item added the title bar is the built-in one.

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, TitleBarView};

/// One item an extension adds: its key, its label and its view hooks.
struct ItemEntry {
    key: &'static str,
    label: MessageId,
    view: Box<dyn TitleBarView>,
}

/// The title bar items of one extension, in the order it added them.
#[non_exhaustive]
pub struct TitleBarItems {
    owner: ExtensionId,
    entries: Vec<ItemEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for TitleBarItems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl TitleBarItems {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the item `key` (`ext.<name>.<local>`), named `label` (a catalog
    /// message: the control's tooltip), drawn and updated by `view`.
    /// Refused, and recorded so install refuses the set, when the key is not
    /// under the owner's prefix, or when the extension already added an item
    /// (`RegisterError::SlotTaken`): `add` adds the first item, and
    /// [`Self::add_next`] each further one.
    pub fn add(
        &mut self,
        key: &'static str,
        label: MessageId,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        let taken = self.has(key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        if let Some(first) = self.entries.first() {
            let error = RegisterError::SlotTaken(first.key.to_owned());
            self.errors.push(error.clone());
            return Err(error);
        }
        self.push(key, label, view);
        Ok(())
    }

    /// Add the item `key` after the items already added, as [`Self::add`]
    /// adds the first; the items are drawn left to right in the order they
    /// were added. Refused, and recorded, when the key is not under the
    /// owner's prefix or was added already.
    pub fn add_next(
        &mut self,
        key: &'static str,
        label: MessageId,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        let taken = self.has(key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.push(key, label, view);
        Ok(())
    }

    fn has(&self, key: &str) -> bool {
        self.keys().any(|taken| taken == key)
    }

    fn push(&mut self, key: &'static str, label: MessageId, view: impl TitleBarView) {
        self.entries.push(ItemEntry {
            key,
            label,
            view: Box::new(view),
        });
    }

    /// Was no item added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The first item's key, if one was added.
    pub fn key(&self) -> Option<&'static str> {
        self.keys().next()
    }

    /// Every item's key, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().map(|entry| entry.key)
    }

    /// The items as (key, label, view hooks), in the order they were added.
    pub(crate) fn items(
        &self,
    ) -> impl Iterator<Item = (&'static str, MessageId, &(dyn TitleBarView + 'static))> + '_ {
        self.entries
            .iter()
            .map(|entry| (entry.key, entry.label, &*entry.view))
    }

    /// The view hooks of the item `key`, to update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn TitleBarView + 'static)> {
        self.entries
            .iter_mut()
            .find(|entry| entry.key == key)
            .map(|entry| &mut *entry.view)
    }
}
