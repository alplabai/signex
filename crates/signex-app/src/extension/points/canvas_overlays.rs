//! Canvas overlays an extension draws on a sheet or a board: free geometry
//! above the content, such as a second pointer or a ghost of an object at
//! another place. A GUI adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The twin of [`canvas marks`](super::CanvasMarks): an extension adds an
//! overlay layer once, at install, and sets the shapes of each document from
//! its `update`, by returning the message [`CanvasOverlayLayer::set`] makes.
//! Overlays are view state only: they live in the layer, never in the
//! document, the history or a file. The canvas draws them above the marks
//! and below the selection. They follow their document through a rename or
//! a Save As, go when its last tab closes, and go when the host stops the
//! extension. Rules: `docs/EXTENSION_API.md`, "Canvas overlays".

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n_ids::Translatable;
use uuid::Uuid;

use super::{DocumentKey, MarkTone, RegisterError, claim};
use crate::app::Message;
use crate::extension::{ExtensionId, ExtensionMsg};

/// A point of a document, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayPoint {
    pub x_mm: f64,
    pub y_mm: f64,
}

impl OverlayPoint {
    pub fn new(x_mm: f64, y_mm: f64) -> Self {
        Self { x_mm, y_mm }
    }
}

/// The geometry of one overlay, in document mm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum OverlayShape {
    /// A pointer with its tip at `at` and an optional label beside it.
    Pointer {
        at: OverlayPoint,
        label: Option<Translatable>,
    },
    /// An open line through `points`, `width_mm` wide (never thinner than
    /// the canvas's hairline).
    Polyline {
        points: Vec<OverlayPoint>,
        width_mm: f64,
    },
    /// A closed outline through `points`.
    Polygon { points: Vec<OverlayPoint> },
    /// A box from `min` to `max`.
    Rect {
        min: OverlayPoint,
        max: OverlayPoint,
    },
    /// The box of the object with this id, moved by `offset_mm`. An id the
    /// document does not hold draws nothing.
    ObjectGhost {
        object: Uuid,
        offset_mm: OverlayPoint,
    },
}

/// How an overlay's line is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OverlayStroke {
    #[default]
    Solid,
    /// The dash the canvas marks draw a stand-in font's outline with.
    Dashed,
}

/// One overlay: a shape, how its line is drawn and its colour.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasOverlay {
    pub shape: OverlayShape,
    pub stroke: OverlayStroke,
    pub tone: MarkTone,
}

impl CanvasOverlay {
    pub fn new(shape: OverlayShape, stroke: OverlayStroke, tone: MarkTone) -> Self {
        Self {
            shape,
            stroke,
            tone,
        }
    }
}

/// A change to a layer's overlays, carried by the message a
/// [`CanvasOverlayLayer`] makes; the host applies it, the extension never
/// receives it.
#[derive(Debug, Clone)]
pub(crate) enum OverlaysChanged {
    Set(PathBuf, Arc<Vec<CanvasOverlay>>),
    Cleared(PathBuf),
    AllCleared,
}

/// A registered overlay layer: what an extension keeps to change its
/// overlays.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CanvasOverlayLayer {
    owner: ExtensionId,
    key: &'static str,
}

impl CanvasOverlayLayer {
    /// The layer's key (`ext.<name>.<local>`).
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// The message that makes `overlays` the layer's overlays on the
    /// document at `document` (a sheet or a board file), replacing what it
    /// drew there. An extension returns it from its `update` as a
    /// `Task::done`.
    pub fn set(&self, document: impl Into<PathBuf>, overlays: Vec<CanvasOverlay>) -> Message {
        self.message(OverlaysChanged::Set(document.into(), Arc::new(overlays)))
    }

    /// The message that removes the layer's overlays from `document`.
    pub fn clear(&self, document: impl Into<PathBuf>) -> Message {
        self.message(OverlaysChanged::Cleared(document.into()))
    }

    /// The message that removes the layer's overlays from every document.
    pub fn clear_all(&self) -> Message {
        self.message(OverlaysChanged::AllCleared)
    }

    fn message(&self, change: OverlaysChanged) -> Message {
        Message::Extension(ExtensionMsg::for_view(self.owner.clone(), self.key, change))
    }
}

/// One layer and the overlays it holds, by the path the extension named.
struct LayerEntry {
    key: &'static str,
    overlays: BTreeMap<PathBuf, Arc<Vec<CanvasOverlay>>>,
}

impl LayerEntry {
    /// Remove every entry for the document keyed `wanted`; the last one.
    fn take(
        &mut self,
        wanted: &str,
        document_key: DocumentKey<'_>,
    ) -> Option<Arc<Vec<CanvasOverlay>>> {
        let mut taken = None;
        self.overlays.retain(|path, overlays| {
            let keep = document_key(path) != wanted;
            if !keep {
                taken = Some(Arc::clone(overlays));
            }
            keep
        });
        taken
    }
}

/// The overlay layers one extension adds, in the order it added them.
#[non_exhaustive]
pub struct CanvasOverlays {
    owner: ExtensionId,
    layers: Vec<LayerEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for CanvasOverlays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl CanvasOverlays {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            layers: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the overlay layer `key` (`ext.<name>.<local>`). Refused, and
    /// recorded so install refuses the set, when the key is not under the
    /// owner's prefix or was added already.
    pub fn add(&mut self, key: &'static str) -> Result<CanvasOverlayLayer, RegisterError> {
        let taken = self.keys().any(|taken| taken == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.layers.push(LayerEntry {
            key,
            overlays: BTreeMap::new(),
        });
        Ok(CanvasOverlayLayer {
            owner: self.owner.clone(),
            key,
        })
    }

    /// Were no layers added?
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// The layer keys, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.layers.iter().map(|layer| layer.key)
    }

    /// Apply `change` to the layer `key`; two spellings of one file set and
    /// clear the same overlays, under the rule `document_key` knows now.
    /// `false` when this extension added no such layer.
    pub(crate) fn apply(
        &mut self,
        key: &str,
        change: &OverlaysChanged,
        document_key: DocumentKey<'_>,
    ) -> bool {
        let Some(layer) = self.layers.iter_mut().find(|layer| layer.key == key) else {
            return false;
        };
        match change {
            OverlaysChanged::Set(document, overlays) => {
                layer.take(&document_key(document), document_key);
                if !overlays.is_empty() {
                    layer
                        .overlays
                        .insert(document.clone(), Arc::clone(overlays));
                }
            }
            OverlaysChanged::Cleared(document) => {
                layer.take(&document_key(document), document_key);
            }
            OverlaysChanged::AllCleared => layer.overlays.clear(),
        }
        true
    }

    /// Every overlay the layers hold on the document at `document`, layer
    /// by layer in the order they were added.
    pub(crate) fn on<'a>(
        &'a self,
        document: &Path,
        document_key: DocumentKey<'a>,
    ) -> impl Iterator<Item = &'a CanvasOverlay> + 'a {
        let wanted = document_key(document);
        self.layers
            .iter()
            .flat_map(|layer| layer.overlays.iter())
            .filter(move |(path, _)| document_key(path) == wanted)
            .flat_map(|(_, overlays)| overlays.iter())
    }

    /// The document at `from` is now at `to` (a rename or a Save As): its
    /// overlays follow it, over any `to` held.
    pub(crate) fn move_document(&mut self, from: &Path, to: &Path, document_key: DocumentKey<'_>) {
        let (from_key, to_key) = (document_key(from), document_key(to));
        for layer in &mut self.layers {
            if let Some(overlays) = layer.take(&from_key, document_key) {
                layer.take(&to_key, document_key);
                layer.overlays.insert(to.to_path_buf(), overlays);
            }
        }
    }

    /// The document at `document` closed: its overlays go with it.
    pub(crate) fn drop_document(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        let wanted = document_key(document);
        for layer in &mut self.layers {
            layer.take(&wanted, document_key);
        }
    }

    /// The extension stopped, turned off or faulted: every layer is emptied
    /// on every document. The layers stay added.
    pub(crate) fn clear_every_layer(&mut self) {
        for layer in &mut self.layers {
            layer.overlays.clear();
        }
    }
}
