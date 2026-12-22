//! The canvas legend an extension shows in the bottom-left corner of a sheet
//! or board canvas (#4150): an icon and a short text, anchored to the screen,
//! not to the document, so it stays put through zoom and pan. A GUI adapter:
//! it stays out of `app/core/` (ADR-0006).
//!
//! One slot per extension, added once at install; the extension sets the
//! legend of each document from its `update`, by returning the message
//! [`CanvasLegendSlot::set`] makes. A legend is view state only, like canvas
//! marks and overlays: it follows its document through a rename or a Save As,
//! goes when its last tab closes, and goes when the host stops the
//! extension. Rules: `docs/EXTENSION_API.md`, "Canvas legend".

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n_ids::Translatable;

use super::{DocumentKey, MarkTone, RegisterError, claim};
use crate::app::Message;
use crate::extension::{ExtensionId, ExtensionMsg};

/// The icon before a legend's text.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LegendIcon {
    /// A small square in the look of a group mark: the tone's soft fill
    /// inside a line of the tone, so the legend names what the marks show.
    Swatch,
    /// A monochrome SVG glyph, drawn in the tone's ink.
    Svg(&'static [u8]),
}

/// One legend: an icon, a short text and the tone both are drawn in.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasLegend {
    pub icon: LegendIcon,
    /// A short text, rendered in the window's language.
    pub text: Translatable,
    pub tone: MarkTone,
}

impl CanvasLegend {
    pub fn new(icon: LegendIcon, text: Translatable, tone: MarkTone) -> Self {
        Self { icon, text, tone }
    }
}

/// A change to a slot's legends, carried by the message a
/// [`CanvasLegendSlot`] makes; the host applies it, the extension never
/// receives it.
#[derive(Debug, Clone)]
pub(crate) enum LegendChanged {
    Set(PathBuf, Arc<CanvasLegend>),
    Cleared(PathBuf),
    AllCleared,
}

/// A registered legend slot: what an extension keeps to change its legend.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CanvasLegendSlot {
    owner: ExtensionId,
    key: &'static str,
}

impl CanvasLegendSlot {
    /// The slot's key (`ext.<name>.<local>`).
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// The message that makes `legend` the extension's legend on the
    /// canvas of the document at `document` (a sheet or a board file),
    /// replacing the one it showed there. An extension returns it from its
    /// `update` as a `Task::done`.
    pub fn set(&self, document: impl Into<PathBuf>, legend: CanvasLegend) -> Message {
        self.message(LegendChanged::Set(document.into(), Arc::new(legend)))
    }

    /// The message that removes the extension's legend from `document`.
    pub fn clear(&self, document: impl Into<PathBuf>) -> Message {
        self.message(LegendChanged::Cleared(document.into()))
    }

    /// The message that removes the extension's legend from every document.
    pub fn clear_all(&self) -> Message {
        self.message(LegendChanged::AllCleared)
    }

    fn message(&self, change: LegendChanged) -> Message {
        Message::Extension(ExtensionMsg::for_view(self.owner.clone(), self.key, change))
    }
}

/// The slot an extension added and the legend it shows on each document,
/// by the path the extension named.
struct SlotEntry {
    key: &'static str,
    legends: BTreeMap<PathBuf, Arc<CanvasLegend>>,
}

impl SlotEntry {
    /// Remove every entry for the document keyed `wanted`; the last one.
    fn take(&mut self, wanted: &str, document_key: DocumentKey<'_>) -> Option<Arc<CanvasLegend>> {
        let mut taken = None;
        self.legends.retain(|path, legend| {
            let keep = document_key(path) != wanted;
            if !keep {
                taken = Some(Arc::clone(legend));
            }
            keep
        });
        taken
    }
}

/// The one legend slot an extension may add.
#[non_exhaustive]
pub struct CanvasLegends {
    owner: ExtensionId,
    slot: Option<SlotEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for CanvasLegends {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl CanvasLegends {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            slot: None,
            errors: Vec::new(),
        }
    }

    /// Add the legend slot `key` (`ext.<name>.<local>`). Refused, and
    /// recorded so install refuses the set, when the key is not under the
    /// owner's prefix, or when the extension already added its slot
    /// (`RegisterError::SlotTaken`): one legend per extension.
    pub fn add(&mut self, key: &'static str) -> Result<CanvasLegendSlot, RegisterError> {
        let taken = self.keys().any(|taken| taken == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        if let Some(first) = &self.slot {
            let error = RegisterError::SlotTaken(first.key.to_owned());
            self.errors.push(error.clone());
            return Err(error);
        }
        self.slot = Some(SlotEntry {
            key,
            legends: BTreeMap::new(),
        });
        Ok(CanvasLegendSlot {
            owner: self.owner.clone(),
            key,
        })
    }

    /// Was no slot added?
    pub fn is_empty(&self) -> bool {
        self.slot.is_none()
    }

    /// The slot's key, if one was added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.slot.iter().map(|slot| slot.key)
    }

    /// Apply `change` to the slot `key`; two spellings of one file set and
    /// clear the same legend, under the rule `document_key` knows now.
    /// `false` when this extension added no such slot.
    pub(crate) fn apply(
        &mut self,
        key: &str,
        change: &LegendChanged,
        document_key: DocumentKey<'_>,
    ) -> bool {
        let Some(slot) = self.slot.as_mut().filter(|slot| slot.key == key) else {
            return false;
        };
        match change {
            LegendChanged::Set(document, legend) => {
                slot.take(&document_key(document), document_key);
                slot.legends.insert(document.clone(), Arc::clone(legend));
            }
            LegendChanged::Cleared(document) => {
                slot.take(&document_key(document), document_key);
            }
            LegendChanged::AllCleared => slot.legends.clear(),
        }
        true
    }

    /// The legend on the document at `document`, if the slot shows one.
    pub(crate) fn on(
        &self,
        document: &Path,
        document_key: DocumentKey<'_>,
    ) -> Option<&CanvasLegend> {
        let wanted = document_key(document);
        let slot = self.slot.as_ref()?;
        slot.legends
            .iter()
            .find(|(path, _)| document_key(path) == wanted)
            .map(|(_, legend)| legend.as_ref())
    }

    /// The document at `from` is now at `to` (a rename or a Save As): its
    /// legend follows it, over any `to` held.
    pub(crate) fn move_document(&mut self, from: &Path, to: &Path, document_key: DocumentKey<'_>) {
        let (from_key, to_key) = (document_key(from), document_key(to));
        if let Some(slot) = &mut self.slot
            && let Some(legend) = slot.take(&from_key, document_key)
        {
            slot.take(&to_key, document_key);
            slot.legends.insert(to.to_path_buf(), legend);
        }
    }

    /// The document at `document` closed: its legend goes with it.
    pub(crate) fn drop_document(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        let wanted = document_key(document);
        if let Some(slot) = &mut self.slot {
            slot.take(&wanted, document_key);
        }
    }

    /// The extension stopped, turned off or faulted: its legend goes from
    /// every document. The slot stays added.
    pub(crate) fn clear_every_document(&mut self) {
        if let Some(slot) = &mut self.slot {
            slot.legends.clear();
        }
    }
}
