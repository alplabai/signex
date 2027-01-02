//! The block diagram tab's document state (mockup row 171): every open
//! diagram by its path, with its undo and redo steps, and the objects a
//! diagram is picked by. Pure data and pure rules; the reads and writes run
//! in `app::block_diagram`, off the update thread. What the tab shows of a
//! diagram is its view state, kept with the GUI side in `app::block_diagram`.
//! Each step carries who made it (#3067, `docs/PROVENANCE.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use signex_engine::{
    AppliedStep, ObjectChanges, RevisionDropped, RevisionPoint, Stamped, StepMark, StepProvenance,
    revision_point_of,
};
use signex_types::block_diagram::{BlockDiagram, BlockPort, ReadBlockDiagram, SNXBLK_VERSION};
use signex_types::document_id::DocumentId;
use uuid::Uuid;

use crate::app::core::save_refusal::SaveRefusal;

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
    /// What a diagram never saved holds before a person edits it: what it
    /// was made with, then what Re-sync made of the sheets. `None` once it
    /// has a file.
    pub as_made: Option<BlockDiagram>,
    /// The file may hold another version than `saved` (a restore whose
    /// answer was lost): the diagram reads unsaved until a save lands.
    pub is_file_unknown: bool,
    /// Earlier states, the newest last, each with the stamp of the step
    /// that left it.
    pub undo: Vec<Stamped<BlockDiagram>>,
    /// States undone, the newest last, with their steps' stamps.
    pub redo: Vec<Stamped<BlockDiagram>>,
    /// The revision the editor was opened at: a diagram opened again has
    /// lost the steps before, so a restore expecting an older revision is
    /// stale (#3931).
    pub opened_at: u64,
}

impl BlockDiagramEditor {
    /// A diagram read from its file. A minted id is not an edit: the
    /// diagram reads clean and the next save writes the id.
    pub fn opened(read: ReadBlockDiagram) -> Self {
        let mut editor = Self::created(read.diagram);
        editor.saved = editor.as_made.take();
        editor.token = read.token;
        editor
    }

    /// A diagram made in memory, never saved.
    pub fn created(diagram: BlockDiagram) -> Self {
        Self {
            as_made: Some(diagram.clone()),
            diagram,
            token: signex_types::block_diagram::SNXBLK_FORMAT_V1.to_string(),
            saved: None,
            is_file_unknown: false,
            undo: Vec::new(),
            redo: Vec::new(),
            opened_at: signex_engine::next_revision(),
        }
    }

    /// From a newer minor of the format: shown, never saved.
    pub fn is_read_only(&self) -> bool {
        SNXBLK_VERSION.is_newer_minor(&self.token)
    }

    /// What refuses every save of the diagram to its file.
    pub(crate) fn save_refusal(&self) -> Option<SaveRefusal> {
        (self.is_read_only()).then(|| SaveRefusal::NewerFormat(self.token.clone()))
    }

    /// Never saved: its file may not exist, and a save must not replace one
    /// that does.
    pub fn is_new(&self) -> bool {
        self.saved.is_none()
    }

    /// Never saved, and no person's edit is in it.
    pub fn is_untouched(&self) -> bool {
        self.is_new() && self.as_made.as_ref() == Some(&self.diagram)
    }

    /// Re-sync made `merged` of the diagram: one undo step kept within
    /// `depth`, and not a person's edit.
    pub fn take_resync(&mut self, merged: BlockDiagram, depth: usize) {
        if self.is_untouched() {
            self.as_made = Some(merged.clone());
        }
        let before = std::mem::replace(&mut self.diagram, merged);
        self.record(before, depth);
    }

    /// A save of `written` landed: the file holds exactly that.
    pub fn note_saved(&mut self, written: BlockDiagram) {
        self.saved = Some(written);
        self.as_made = None;
        self.is_file_unknown = false;
    }

    /// Holds edits the file does not, or may not.
    pub fn is_dirty(&self) -> bool {
        self.is_file_unknown || self.saved.as_ref() != Some(&self.diagram)
    }

    /// Give the diagram the document id `id` (a copied file's repair,
    /// #3053). Not an edit: the saved copy and every undo and redo state
    /// take it too, so the diagram stays clean and no step brings the old
    /// id back. The next save writes it.
    pub fn reassign_id(&mut self, id: DocumentId) {
        let steps = self.undo.iter_mut().chain(self.redo.iter_mut());
        let states = std::iter::once(&mut self.diagram)
            .chain(self.saved.as_mut())
            .chain(self.as_made.as_mut())
            .chain(steps.map(|step| &mut step.state));
        for state in states {
            state.id = id;
        }
    }

    /// Keep `before` as an undo step, at most `depth` of them, and drop the
    /// redo steps.
    pub fn record(&mut self, before: BlockDiagram, depth: usize) {
        self.undo.push(Stamped::recorded_now(before));
        let extra = self.undo.len().saturating_sub(depth.max(1));
        self.undo.drain(..extra);
        self.redo.clear();
    }

    /// Put the diagram back to the state it held at `revision` (#3894), as
    /// one undo step kept within `depth`. `Ok(false)` when it still holds
    /// it. A full undo stack may have dropped older steps, so a revision
    /// older than all of it is refused then (`docs/PROVENANCE.md`,
    /// "Restoring a revision").
    pub fn restore_revision(
        &mut self,
        revision: u64,
        depth: usize,
    ) -> Result<bool, RevisionDropped> {
        let trimmed = self.undo.len() >= depth.max(1);
        let target = match revision_point_of(&self.undo, trimmed, revision)? {
            RevisionPoint::Now => return Ok(false),
            RevisionPoint::Before(at) => self.undo[at].state.clone(),
        };
        let before = std::mem::replace(&mut self.diagram, target);
        self.record(before, depth);
        Ok(true)
    }

    /// Hold a recovery copy in the place of the diagram, as one undo step
    /// kept within `depth`. The copy's token counts: one a newer Signex wrote
    /// is read-only here, never saved in an older format.
    pub fn take_copy(&mut self, copy: ReadBlockDiagram, depth: usize) {
        self.token = copy.token;
        let before = std::mem::replace(&mut self.diagram, copy.diagram);
        self.record(before, depth);
    }

    /// Whether there is an undo (or redo) step to take.
    pub fn can_step(&self, undo: bool) -> bool {
        if undo {
            !self.undo.is_empty()
        } else {
            !self.redo.is_empty()
        }
    }

    /// One undo (or redo) step; `false` with none to take. The step's stamp
    /// moves with it (a redo re-dates it). The tab's view prunes what the
    /// step took away (`BlockDiagramViewState::prune`).
    pub fn step(&mut self, undo: bool) -> bool {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(target) = from.pop() else {
            return false;
        };
        let stamp = target.stamp.carried_now(undo);
        let current = std::mem::replace(&mut self.diagram, target.state);
        to.push(Stamped::new(current, stamp));
        true
    }

    /// Give `provenance` to every step, on either stack, recorded after
    /// `mark` that has none yet. Returns how many took it.
    pub fn stamp_steps_after(&mut self, mark: StepMark, provenance: &Arc<StepProvenance>) -> usize {
        (self.undo.iter_mut().chain(self.redo.iter_mut()))
            .map(|step| step.stamp.stamp_after(mark, provenance))
            .filter(|took| *took)
            .count()
    }

    /// The applied steps whose last application left a revision after
    /// `since`, oldest first, each with the groups, blocks, ports and
    /// connections it added, changed and removed (by id).
    pub fn applied_steps_since(&self, since: u64) -> Vec<AppliedStep> {
        signex_engine::applied_steps_in(&self.undo, since, |step, next| {
            let after = next.map_or(&self.diagram, |next| &next.state);
            diagram_changes(&step.state, after)
        })
    }
}

/// What differs between two states of a diagram. A port added or removed
/// also changes its block, whose port list it is in.
fn diagram_changes(before: &BlockDiagram, after: &BlockDiagram) -> ObjectChanges {
    use signex_engine::diff_by_key;
    let mut changes = ObjectChanges::default();
    diff_by_key(
        "group",
        &before.groups,
        &after.groups,
        |g| g.id,
        &mut changes,
    );
    diff_by_key(
        "block",
        &before.blocks,
        &after.blocks,
        |b| b.id,
        &mut changes,
    );
    let (ports_before, ports_after) = (ports(before), ports(after));
    diff_by_key("port", &ports_before, &ports_after, |p| p.id, &mut changes);
    let links = (&before.connections, &after.connections);
    diff_by_key("connection", links.0, links.1, |c| c.id, &mut changes);
    changes
}

/// Every port of `diagram`, block by block.
fn ports(diagram: &BlockDiagram) -> Vec<&BlockPort> {
    diagram
        .blocks
        .iter()
        .flat_map(|block| &block.ports)
        .collect()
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
