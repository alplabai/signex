//! The title bar's trailing item an extension adds (#3072). A GUI adapter:
//! it stays out of `app/core/` (ADR-0006).
//!
//! The slot is on the right of the title bar, after the theme toggle and
//! before the window controls. Each extension adds at most one item: one
//! compact control, drawn in a fixed square the title bar owns, and a
//! popover that opens below it when the control is pressed. With no item
//! added the title bar is the built-in one.

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, TitleBarView};

/// The one item an extension adds: its key, its label and its view hooks.
struct ItemEntry {
    key: &'static str,
    label: MessageId,
    view: Box<dyn TitleBarView>,
}

/// The title bar item of one extension, if it added one.
#[non_exhaustive]
pub struct TitleBarItems {
    owner: ExtensionId,
    entry: Option<ItemEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for TitleBarItems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.entry.iter().map(|entry| entry.key))
            .finish()
    }
}

impl TitleBarItems {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entry: None,
            errors: Vec::new(),
        }
    }

    /// Add the item `key` (`ext.<name>.<local>`), named `label` (a catalog
    /// message: the control's tooltip), drawn and updated by `view`.
    /// Refused, and recorded so install refuses the set, when the key is not
    /// under the owner's prefix, or when the extension already added an item
    /// (`RegisterError::SlotTaken`): one item per extension.
    pub fn add(
        &mut self,
        key: &'static str,
        label: MessageId,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        let taken = self.entry.as_ref().is_some_and(|entry| entry.key == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        if let Some(entry) = &self.entry {
            let error = RegisterError::SlotTaken(entry.key.to_owned());
            self.errors.push(error.clone());
            return Err(error);
        }
        self.entry = Some(ItemEntry {
            key,
            label,
            view: Box::new(view),
        });
        Ok(())
    }

    /// Was no item added?
    pub fn is_empty(&self) -> bool {
        self.entry.is_none()
    }

    /// The item's key, if one was added.
    pub fn key(&self) -> Option<&'static str> {
        self.entry.as_ref().map(|entry| entry.key)
    }

    /// The item as (key, label, view hooks).
    pub(crate) fn item(&self) -> Option<(&'static str, MessageId, &(dyn TitleBarView + 'static))> {
        self.entry
            .as_ref()
            .map(|entry| (entry.key, entry.label, &*entry.view))
    }

    /// The view hooks of the item `key`, to update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn TitleBarView + 'static)> {
        self.entry
            .as_mut()
            .filter(|entry| entry.key == key)
            .map(|entry| &mut *entry.view)
    }
}
