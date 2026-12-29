//! One edit of a block diagram, as data. The canvas, Properties, the toolbar
//! and the `block_*` commands all build it; `app::block_diagram::edit` is the
//! one place that runs it.

use signex_types::block_diagram::{
    BlockFields, BlockPatch, Endpoint, Interface, PortDirection, PortSide,
};
use signex_types::theme::Color;
use uuid::Uuid;

use super::block_diagram_editor::DiagramItem;

/// One edit of a block diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DiagramEdit {
    AddBlock(BlockFields),
    SetBlock(Uuid, BlockPatch),
    RemoveBlock(Uuid),
    AddPort {
        block: Uuid,
        name: String,
        side: PortSide,
        offset_mm: f64,
        direction: PortDirection,
    },
    RemovePort(Uuid),
    Connect {
        from: Endpoint,
        to: Endpoint,
        interface: Interface,
        label: String,
    },
    SetConnection {
        id: Uuid,
        interface: Option<Interface>,
        label: Option<String>,
    },
    Disconnect(Uuid),
    AddGroup {
        name: String,
        color: Option<Color>,
        blocks: Vec<Uuid>,
    },
    SetGroup {
        id: Uuid,
        name: Option<String>,
        color: Option<Option<Color>>,
    },
    RemoveGroup(Uuid),
    /// The selection deleted as one step. A block takes its ports and
    /// connections with it; an object already gone with an earlier one is
    /// passed over.
    RemoveItems(Vec<DiagramItem>),
}
