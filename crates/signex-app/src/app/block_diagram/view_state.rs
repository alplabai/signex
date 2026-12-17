//! What the block diagram tab shows of one open diagram (mockup row 171):
//! the selection, the armed tool, the camera, the pane, the Properties text
//! being typed, the export popover, the Re-sync review sheet and the sync
//! check's status (#3179). View state, kept with the GUI side
//! (`DocumentViewState::block_diagrams`, ADR-0006 slice 4a) and outside the
//! application core (ADR-0006 H7); the diagram and its history stay in
//! `DocumentState`. Pure data and pure rules.

use std::collections::BTreeMap;

use signex_types::block_diagram::{BlockDiagram, Endpoint};
use uuid::Uuid;

use super::panes::{DiagramView, ExportDraft, PowerTreeView, ResyncReview};
use super::sync_status::SyncStatus;
use crate::app::core::block_diagram_editor::{DiagramItem, has_item};

/// What a click on the canvas does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagramTool {
    /// Pick, and drag a block to move it.
    #[default]
    Select,
    /// Pick a block or port, then another, to connect them.
    Connect,
}

/// Where the canvas looks: `zoom` 1 fits `home`, `pan` moves the view
/// centre from the centre of `home`, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub zoom: f64,
    pub pan: (f64, f64),
    /// The box the view is fitted to, mm: x, y, width, height. `None`
    /// follows the diagram's extent (a fresh view, or Fit); the first pan,
    /// zoom or edit holds it, so an edit never moves the view.
    pub home: Option<[f64; 4]>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: (0.0, 0.0),
            home: None,
        }
    }
}

/// The box an empty diagram is fitted as, mm.
const EMPTY_HOME_MM: [f64; 4] = [0.0, 0.0, 120.0, 80.0];

impl Camera {
    /// The box the view fits for `diagram`: the held one, else the
    /// diagram's extent (a box at the origin while it is empty).
    pub fn home_for(&self, diagram: &BlockDiagram) -> [f64; 4] {
        self.home.unwrap_or_else(|| {
            diagram.extent().map_or(EMPTY_HOME_MM, |b| {
                [b.x, b.y, b.width.max(1.0), b.height.max(1.0)]
            })
        })
    }

    /// Hold the box the view fits now, so an edit that grows the diagram
    /// leaves the view where it is.
    pub fn hold(&mut self, diagram: &BlockDiagram) {
        self.home = Some(self.home_for(diagram));
    }

    /// [`Self::hold`] before a Re-sync merges into `before`. A diagram with
    /// nothing in it had nothing in view to keep, so the view fits what the
    /// merge brings in: a new diagram opens fitted (#3466).
    pub fn hold_for_merge(&mut self, before: &BlockDiagram) {
        if before.extent().is_some() {
            self.hold(before);
        } else {
            *self = Self::default();
        }
    }
}

/// A Properties field typed as text, committed on Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PropertyField {
    BlockName,
    BlockFunction,
    BlockNote,
    BlockRails,
    BlockSpecs,
    BlockX,
    BlockY,
    BlockWidth,
    BlockHeight,
    ConnectionLabel,
    ConnectionInterface,
    GroupName,
}

/// The tab's view of one diagram.
#[derive(Debug, Clone, Default)]
pub struct BlockDiagramViewState {
    pub selection: Vec<DiagramItem>,
    pub tool: DiagramTool,
    /// The first end picked with the Connect tool.
    pub connect_from: Option<Endpoint>,
    pub camera: Camera,
    /// Properties text typed and not committed yet.
    pub drafts: BTreeMap<PropertyField, String>,
    /// What the tab shows.
    pub view: DiagramView,
    pub power: PowerTreeView,
    /// The export popover while it is open.
    pub export: Option<ExportDraft>,
    /// Show GND (mockup row 171): ground connections are hidden until on.
    pub show_ground: bool,
    /// The Re-sync review while it is open (mockup row 210).
    pub review: Option<ResyncReview>,
    /// Whether the diagram matches its sheet hierarchy (#3179), and what the
    /// hierarchy holds (`sync.derived`) as the last check read it.
    pub sync: SyncStatus,
}

impl BlockDiagramViewState {
    /// Drop the selected objects and the connect start `diagram` no longer
    /// has, and the drafts typed for them.
    pub fn prune(&mut self, diagram: &BlockDiagram) {
        let before = self.selection.clone();
        self.selection.retain(|item| has_item(diagram, *item));
        if self.selection != before {
            self.drafts.clear();
        }
        let start_gone = self.connect_from.is_some_and(|end| {
            diagram
                .block(end.block)
                .is_none_or(|b| end.port.is_some_and(|p| b.port(p).is_none()))
        });
        if start_gone {
            self.connect_from = None;
        }
    }

    /// What the person has under way, worded to follow "has", or `None`
    /// when nothing is: text typed and not committed, which `prune` drops
    /// when the selection loses an item, or a Connect tool's first end
    /// (#3933).
    pub fn unfinished_work(&self) -> Option<&'static str> {
        if !self.drafts.is_empty() {
            return Some("text typed and not entered");
        }
        if self.connect_from.is_some() {
            return Some("a connection half made");
        }
        None
    }

    /// The one selected object, when exactly one is.
    pub fn single_selection(&self) -> Option<DiagramItem> {
        match self.selection.as_slice() {
            [item] => Some(*item),
            _ => None,
        }
    }

    /// The selected blocks, in selection order.
    pub fn selected_blocks(&self) -> Vec<Uuid> {
        self.selection
            .iter()
            .filter_map(|item| match item {
                DiagramItem::Block(id) => Some(*id),
                _ => None,
            })
            .collect()
    }

    /// Pick `item`, or with `add` add it to the selection or take it out.
    pub fn pick(&mut self, item: Option<DiagramItem>, add: bool) {
        self.drafts.clear();
        match (item, add) {
            (None, false) => self.selection.clear(),
            (None, true) => {}
            (Some(item), false) => self.selection = vec![item],
            (Some(item), true) => {
                if let Some(at) = self.selection.iter().position(|i| *i == item) {
                    self.selection.remove(at);
                } else {
                    self.selection.push(item);
                }
            }
        }
    }
}
