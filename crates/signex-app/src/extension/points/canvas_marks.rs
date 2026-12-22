//! Canvas marks an extension draws on a sheet or a board (#3068). A GUI
//! adapter: it stays out of `app/core/` (ADR-0006).
//!
//! An extension adds a mark layer once, at install, and then sets the marks
//! of each document it marks from its `update`, by returning the message
//! [`CanvasMarkLayer::set`] makes. Marks are view state only: they live in
//! the layer, never in the document, the history or a file, and the canvas
//! draws them above the content and below the selection. Marks follow their
//! document through a rename or a Save As and go when its last tab closes.
//! A ghost mark ([`MarkAnchor::Ghost`]) is one of the layer's marks, so it is
//! set and cleared with them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n_ids::Translatable;
use uuid::Uuid;

use super::{RegisterError, claim};
use crate::app::Message;
use crate::extension::{ExtensionId, ExtensionMsg};

/// Where a mark sits.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum MarkAnchor {
    /// The object with this id: a sheet object, or any object a board can
    /// select (a footprint, pad, track, via, zone, text, arc, dimension,
    /// drawing or room). A mark on an id the document does
    /// not hold is not drawn.
    Object(Uuid),
    /// A point of the document, in mm.
    Point { x_mm: f64, y_mm: f64 },
    /// Where a removed object was: its last outline, a box in document mm
    /// (#3896). An `Outline` or `Tint` on it draws a ghost (a dashed,
    /// crossed box over a faint wash), unlike any mark on a live object; a
    /// `Badge` or `Note` sits at the box's top right. A box with a
    /// non-finite corner is not drawn.
    Ghost {
        min_x_mm: f64,
        min_y_mm: f64,
        max_x_mm: f64,
        max_y_mm: f64,
    },
    /// The objects with these ids, framed together: one box around every
    /// one the document holds, as `Object` frames one (a `Group` takes in
    /// each part's shown texts). Ids the document does not hold are left
    /// out; with none held the mark is not drawn.
    Objects(Vec<Uuid>),
}

/// What a mark draws at its anchor.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum MarkStyle {
    /// A line around the object, or a ring around the point.
    Outline,
    /// A wash of the tone over the object, or a dot on the point.
    Tint,
    /// A small pill at the top right of the object with a short text.
    Badge(Translatable),
    /// A pinned note: a pin at the anchor and the text in a box beside it.
    Note(Translatable),
    /// A faint wash of the tone inside a dashed 1 px box, padded past the
    /// object's bounds: a group of objects, such as edits not kept yet
    /// (#4150). A ring on a point, as an outline.
    Group,
}

/// The colour of a mark: one of the Graphite theme's status tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MarkTone {
    #[default]
    Accent,
    Info,
    Warning,
    Error,
    /// The theme's success colour (#4039).
    Success,
}

/// One mark.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasMark {
    pub anchor: MarkAnchor,
    pub style: MarkStyle,
    pub tone: MarkTone,
}

impl CanvasMark {
    pub fn new(anchor: MarkAnchor, style: MarkStyle, tone: MarkTone) -> Self {
        Self {
            anchor,
            style,
            tone,
        }
    }
}

/// A change to a layer's marks, carried by the message a
/// [`CanvasMarkLayer`] makes; the host applies it, the extension never
/// receives it.
#[derive(Debug, Clone)]
pub(crate) enum MarksChanged {
    Set(PathBuf, Arc<Vec<CanvasMark>>),
    Cleared(PathBuf),
    AllCleared,
}

/// A registered mark layer: what an extension keeps to change its marks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CanvasMarkLayer {
    owner: ExtensionId,
    key: &'static str,
}

impl CanvasMarkLayer {
    /// The layer's key (`ext.<name>.<local>`).
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// The message that makes `marks` the layer's marks on the document at
    /// `document` (a sheet or a board file), replacing what it marked there.
    /// An extension returns it from its `update` as a `Task::done`.
    pub fn set(&self, document: impl Into<PathBuf>, marks: Vec<CanvasMark>) -> Message {
        self.message(MarksChanged::Set(document.into(), Arc::new(marks)))
    }

    /// The message that removes the layer's marks from `document`.
    pub fn clear(&self, document: impl Into<PathBuf>) -> Message {
        self.message(MarksChanged::Cleared(document.into()))
    }

    /// The message that removes the layer's marks from every document.
    pub fn clear_all(&self) -> Message {
        self.message(MarksChanged::AllCleared)
    }

    fn message(&self, change: MarksChanged) -> Message {
        Message::Extension(ExtensionMsg::for_view(self.owner.clone(), self.key, change))
    }
}

/// The key every spelling of one document's file shares
/// (`DocumentState::document_path_key`). It is asked each time, never
/// stored: a case probe that lands later can change it.
pub(crate) type DocumentKey<'a> = &'a dyn Fn(&Path) -> String;

/// One layer and the marks it holds, by the path the extension named.
struct LayerEntry {
    key: &'static str,
    marks: BTreeMap<PathBuf, Arc<Vec<CanvasMark>>>,
}

impl LayerEntry {
    /// Remove every entry for the document keyed `wanted`; the last one.
    fn take(
        &mut self,
        wanted: &str,
        document_key: DocumentKey<'_>,
    ) -> Option<Arc<Vec<CanvasMark>>> {
        let mut taken = None;
        self.marks.retain(|path, marks| {
            let keep = document_key(path) != wanted;
            if !keep {
                taken = Some(Arc::clone(marks));
            }
            keep
        });
        taken
    }
}

/// The mark layers one extension adds, in the order it added them.
#[non_exhaustive]
pub struct CanvasMarks {
    owner: ExtensionId,
    layers: Vec<LayerEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for CanvasMarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl CanvasMarks {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            layers: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the mark layer `key` (`ext.<name>.<local>`). Refused, and
    /// recorded so install refuses the set, when the key is not under the
    /// owner's prefix or was added already.
    pub fn add(&mut self, key: &'static str) -> Result<CanvasMarkLayer, RegisterError> {
        let taken = self.keys().any(|taken| taken == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.layers.push(LayerEntry {
            key,
            marks: BTreeMap::new(),
        });
        Ok(CanvasMarkLayer {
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

    /// Apply `change` to the layer `key`. A document is held by the path
    /// the extension named and found by `document_key`, so two spellings of
    /// one file set and clear the same marks, under the rule known now.
    /// `false` when this extension added no such layer.
    pub(crate) fn apply(
        &mut self,
        key: &str,
        change: &MarksChanged,
        document_key: DocumentKey<'_>,
    ) -> bool {
        let Some(layer) = self.layers.iter_mut().find(|layer| layer.key == key) else {
            return false;
        };
        match change {
            MarksChanged::Set(document, marks) => {
                layer.take(&document_key(document), document_key);
                if !marks.is_empty() {
                    layer.marks.insert(document.clone(), Arc::clone(marks));
                }
            }
            MarksChanged::Cleared(document) => {
                layer.take(&document_key(document), document_key);
            }
            MarksChanged::AllCleared => layer.marks.clear(),
        }
        true
    }

    /// Every mark the layers hold on the document at `document`, layer by
    /// layer in the order they were added.
    pub(crate) fn on<'a>(
        &'a self,
        document: &Path,
        document_key: DocumentKey<'a>,
    ) -> impl Iterator<Item = &'a CanvasMark> + 'a {
        let wanted = document_key(document);
        self.layers
            .iter()
            .flat_map(|layer| layer.marks.iter())
            .filter(move |(path, _)| document_key(path) == wanted)
            .flat_map(|(_, marks)| marks.iter())
    }

    /// The document at `from` is now at `to` (a rename or a Save As): its
    /// marks follow it, over any `to` held.
    pub(crate) fn move_document(&mut self, from: &Path, to: &Path, document_key: DocumentKey<'_>) {
        let (from_key, to_key) = (document_key(from), document_key(to));
        for layer in &mut self.layers {
            if let Some(marks) = layer.take(&from_key, document_key) {
                layer.take(&to_key, document_key);
                layer.marks.insert(to.to_path_buf(), marks);
            }
        }
    }

    /// The document at `document` closed: its marks go with it.
    pub(crate) fn drop_document(&mut self, document: &Path, document_key: DocumentKey<'_>) {
        let wanted = document_key(document);
        for layer in &mut self.layers {
            layer.take(&wanted, document_key);
        }
    }
}
