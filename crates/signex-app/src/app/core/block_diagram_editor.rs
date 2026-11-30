//! The block diagram tab's document state (mockup row 171): every open
//! diagram by its path, with its undo and redo steps, and the objects a
//! diagram is picked by. Pure data and pure rules; the reads and writes run
//! in `app::block_diagram`, off the update thread. What the tab shows of a
//! diagram is its view state, kept with the GUI side in `app::block_diagram`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use signex_types::block_diagram::{BlockDiagram, ReadBlockDiagram, SNXBLK_VERSION};
use signex_types::document_id::DocumentId;
use uuid::Uuid;

/// Every open block diagram, and the paths being read or written.
#[derive(Debug, Default)]
pub struct BlockDiagrams {
    /// The open diagrams by path. A diagram stays here after its tab closes
    /// while it holds unsaved edits, so Save All and the quit prompt see it.
    pub editors: BTreeMap<PathBuf, BlockDiagramEditor>,
    /// Paths a read is running for.
    pub opening: BTreeSet<PathBuf>,
    /// Paths a write is running for.
    pub saving: BTreeSet<PathBuf>,
}

/// One object of a diagram, as the canvas and Properties pick it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagramItem {
    Block(Uuid),
    Port(Uuid),
    Connection(Uuid),
    Group(Uuid),
}

/// One open diagram: the document and its history. What the tab shows of
/// it (selection, tool, camera, pane, popovers, the Re-sync review) is its
/// `BlockDiagramViewState` in `app::block_diagram`, kept with the GUI state
/// (`DocumentViewState::block_diagrams`).
#[derive(Debug, Clone)]
pub struct BlockDiagramEditor {
    pub diagram: BlockDiagram,
    /// The token the file was read with; a newer minor makes the diagram
    /// read-only.
    pub token: String,
    /// The diagram as the file holds it; `None` for a diagram never saved.
    pub saved: Option<BlockDiagram>,
    /// Earlier states, the newest last.
    pub undo: Vec<BlockDiagram>,
    /// States undone, the newest last.
    pub redo: Vec<BlockDiagram>,
}

impl BlockDiagramEditor {
    /// A diagram read from its file. A minted id is not an edit: the
    /// diagram reads clean and the next save writes the id.
    pub fn opened(read: ReadBlockDiagram) -> Self {
        let mut editor = Self::created(read.diagram);
        editor.saved = Some(editor.diagram.clone());
        editor.token = read.token;
        editor
    }

    /// A diagram made in memory, never saved.
    pub fn created(diagram: BlockDiagram) -> Self {
        Self {
            diagram,
            token: signex_types::block_diagram::SNXBLK_FORMAT_V1.to_string(),
            saved: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// From a newer minor of the format: shown, never saved.
    pub fn is_read_only(&self) -> bool {
        SNXBLK_VERSION.is_newer_minor(&self.token)
    }

    /// Never saved: its file may not exist, and a save must not replace one
    /// that does.
    pub fn is_new(&self) -> bool {
        self.saved.is_none()
    }

    /// Holds edits the file does not.
    pub fn is_dirty(&self) -> bool {
        self.saved.as_ref() != Some(&self.diagram)
    }

    /// Give the diagram the document id `id` (a copied file's repair,
    /// #3053). Not an edit: the saved copy and every undo and redo state
    /// take it too, so the diagram stays clean and no step brings the old
    /// id back. The next save writes it.
    pub fn reassign_id(&mut self, id: DocumentId) {
        let states = std::iter::once(&mut self.diagram)
            .chain(self.saved.as_mut())
            .chain(self.undo.iter_mut())
            .chain(self.redo.iter_mut());
        for state in states {
            state.id = id;
        }
    }

    /// Keep `before` as an undo step, at most `depth` of them, and drop the
    /// redo steps.
    pub fn record(&mut self, before: BlockDiagram, depth: usize) {
        self.undo.push(before);
        let extra = self.undo.len().saturating_sub(depth.max(1));
        self.undo.drain(..extra);
        self.redo.clear();
    }

    /// One undo (or redo) step; `false` with none to take. The tab's view
    /// prunes what the step took away (`BlockDiagramViewState::prune`).
    pub fn step(&mut self, undo: bool) -> bool {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(state) = from.pop() else {
            return false;
        };
        to.push(std::mem::replace(&mut self.diagram, state));
        true
    }
}

/// Whether `diagram` still has `item`.
pub fn has_item(diagram: &BlockDiagram, item: DiagramItem) -> bool {
    match item {
        DiagramItem::Block(id) => diagram.block(id).is_some(),
        DiagramItem::Port(id) => diagram.blocks.iter().any(|b| b.port(id).is_some()),
        DiagramItem::Connection(id) => diagram.connection(id).is_some(),
        DiagramItem::Group(id) => diagram.group(id).is_some(),
    }
}
