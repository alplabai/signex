use uuid::Uuid;

use super::items::BoardItemId;

/// Why a board command was refused. A refused command leaves the board as it
/// was: every check runs before the first write.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BoardCommandError {
    #[error("no footprint {0} on the board")]
    FootprintNotFound(Uuid),
    #[error("no {0:?} on the board")]
    ItemNotFound(BoardItemId),
    #[error("{0:?} is named more than once")]
    DuplicateItem(BoardItemId),
    #[error("{0:?} is already on the board")]
    ItemAlreadyPresent(BoardItemId),
    #[error("no pad {pad} on footprint {footprint}")]
    PadNotFound { footprint: Uuid, pad: Uuid },
    #[error("pad {pad} of footprint {footprint} is named more than once")]
    DuplicatePadChange { footprint: Uuid, pad: Uuid },
    #[error(
        "pad {pad} of footprint {footprint} would still be on net {name} ({number}), \
         which the edit removes from the net table"
    )]
    PadOnRemovedNet {
        footprint: Uuid,
        pad: Uuid,
        number: u32,
        name: String,
    },
    #[error("uuid {0} of a new pad is already used on the board")]
    PadAlreadyPresent(Uuid),
    #[error("{0:?} takes a uuid the board or another item already uses")]
    UuidAlreadyUsed(BoardItemId),
    #[error("footprint template {0} is not on a top-side layer this build reads")]
    TemplateNotTopSide(Uuid),
    #[error(
        "footprint {footprint} has {old} pads numbered {number:?} and the new footprint {new}; \
         a net or lock on a pad past the new count would be lost"
    )]
    PadCountMismatch {
        footprint: Uuid,
        number: String,
        old: usize,
        new: usize,
    },
    #[error("{id:?} cannot be restored at index {index}: the list holds {len} items")]
    RestoreIndexOutOfRange {
        id: BoardItemId,
        index: usize,
        len: usize,
    },
    #[error("two restored items claim index {index} of the same list")]
    DuplicateRestoreIndex { index: usize },
    #[error(
        "footprint {0} no longer has the pads, graphics and properties the face was taken from"
    )]
    FaceMismatch(Uuid),
    #[error("footprint {0} no longer has the properties the text was taken from")]
    TextMismatch(Uuid),
    #[error("footprint {footprint} has no property at index {index}")]
    PropertyNotFound { footprint: Uuid, index: usize },
    #[error("footprint {footprint} has no text drawing at index {index}")]
    FreeTextNotFound { footprint: Uuid, index: usize },
    #[error("property {index} of footprint {footprint} would change its key")]
    PropertyKeyChanged { footprint: Uuid, index: usize },
    #[error(
        "the {key} text of footprint {footprint} shows its designator or value; \
         set those with a text edit"
    )]
    PropertyTextOwned { footprint: Uuid, key: String },
    #[error("footprint {footprint} already has a parameter {key}")]
    PropertyKeyTaken { footprint: Uuid, key: String },
    #[error("a parameter needs a name")]
    PropertyKeyEmpty,
    #[error("the texts of footprint {0} are locked")]
    StringsLocked(Uuid),
    #[error("the component {field} of footprint {footprint} is out of range")]
    ComponentFieldInvalid {
        footprint: Uuid,
        field: &'static str,
    },
    #[error("{0:?} cannot be replaced in place; footprints have their own edits")]
    NotReplaceable(BoardItemId),
    #[error("{field} must be greater than zero")]
    NotPositive { field: &'static str },
    #[error("{0} is not a copper layer")]
    NotCopperLayer(String),
    /// A string moved to a layer that takes no text (#2373).
    #[error("{0} takes no board text")]
    NotTextLayer(String),
    /// An arc or dimension moved to a layer this build does not know (#2373).
    #[error("{0} is not a board layer")]
    UnknownLayer(String),
    /// A paste of an item on a copper layer the board lacks (#3508).
    #[error("the copy holds an item on {0}, which this board does not have")]
    LayerNotOnBoard(String),
    #[error("{field} must not be below zero")]
    Negative { field: &'static str },
    #[error("{0} cannot hold a board drawing: drawings go on any layer but a keep-out")]
    NotGraphicLayer(String),
    #[error("net {0} is not in the board's net table")]
    UnknownNet(u32),
    #[error("the hole ({hole} mm) must fit inside the copper around it ({diameter} mm)")]
    HoleTooLarge { hole: f64, diameter: f64 },
    #[error("the hole ({hole} mm) must be no wider than its slot ({length} mm) is long")]
    HoleWiderThanSlot { hole: f64, length: f64 },
    #[error("{field} must be a finite number")]
    NonFinite { field: &'static str },
    #[error("{field} holds a number the board file cannot store")]
    NotStorable { field: &'static str },
    #[error("the board sketch holds a number that is not finite at {0}")]
    NonFiniteSketch(String),
    #[error("the grid step must not be negative, not {0} mm")]
    NegativeGridStep(f64),
    #[error("guide or grid {0} is named more than once")]
    DuplicateOption(Uuid),
    #[error("the board has no setup to hold a grid step")]
    NoSetup,
    #[error("the board outline belongs to the board sketch; edit the sketch instead")]
    OutlineOwnedBySketch,
    /// A panel that breaks a rule or cannot be laid out on the board (#2410).
    #[error("the panel cannot be set: {0}")]
    Panel(signex_types::pcb_panel::PanelError),
    /// A teardrop rule whose shares cannot shape a teardrop.
    #[error("the teardrop rule cannot be set: {0}")]
    TeardropRule(signex_types::pcb_teardrop_rule::TeardropRuleError),
    #[error(
        "the board changed since revision {expected} (it is at {current}); read it again and retry"
    )]
    StaleRevision { expected: u64, current: u64 },
    #[error("row {} of the layer stack has a number that is negative or not finite", .row + 1)]
    StackRowInvalid { row: usize },
    #[error(
        "via type {} needs a positive diameter and drill, the drill no wider than the pad, and two different copper layers of the board",
        .index + 1
    )]
    ViaTypeInvalid { index: usize },
    #[error("a layer stack needs 2 to 32 copper layers, not {0}")]
    CopperLayerCount(usize),
    #[error("{0} is named by two rows of the layer stack")]
    DuplicateStackLayer(String),
    #[error("{0} is an outer copper layer; it stays on the outside of the stack")]
    OuterCopperMoved(String),
    #[error("{items} items are still on {layer}; move or delete them before removing it")]
    LayerInUse { layer: String, items: usize },
    #[error("{owner} covers {layer}{}", .owner.remedy())]
    KeepoutOnLayer { layer: String, owner: KeepoutOwner },
    #[error("{0:?} has no lock of its own; footprints are locked as a whole")]
    NotLockable(BoardItemId),
    #[error("{0:?} is locked; unlock it first")]
    ItemLocked(BoardItemId),
    #[error("a via spans two different copper layers of the board, not {0}")]
    BadViaSpan(String),
    #[error("per-layer sizes need at least one copper layer")]
    NoSizeLayers,
    #[error("{0} is named by two per-layer sizes")]
    DuplicateSizeLayer(String),
    #[error("{field} must be at least 1 nm")]
    SizeTooSmall { field: &'static str },
    #[error("the board no longer ends with the drawings the import added")]
    GraphicsMismatch,
    #[error("a failed command could not be rolled back: {0}")]
    RollbackFailed(String),
    /// Rooms (#2457).
    #[error("no room {0} on the board")]
    RoomNotFound(Uuid),
    #[error("room {0} is already on the board")]
    RoomAlreadyPresent(Uuid),
    #[error("room {0} is locked; unlock it first")]
    RoomLocked(Uuid),
    #[error("room {0} holds no parts to fit")]
    RoomHasNoParts(Uuid),
    #[error("the room's {field} is not valid")]
    RoomInvalid { field: &'static str },
    /// #2693: a removal would leave a polygon room under three corners.
    #[error("room {0} keeps at least three corners")]
    RoomTooFewCorners(Uuid),
    /// A removed-ring list the board file could not store (#3499).
    #[error("the removed pad shapes cannot be set: {0}")]
    RemovedRings(signex_types::pcb_pad_rings::RemovedRingsFault),
    /// A dimension of a kind this build does not know (#2906): on this
    /// board it would make every save fail.
    #[error("dimension {dimension} is of a kind this build does not know ({kind:?})")]
    UnknownDimensionKind { dimension: Uuid, kind: String },
    /// An edit would leave a stored point past the board coordinate limit
    /// (#4227); a board read from a file is never refused.
    #[error(
        "{label} would end outside the board coordinate limit of {limit_mm} mm from the board \
         file's zero point on each axis"
    )]
    OutsideCoordinateLimit {
        part: super::coordinate_limit::LimitedPart,
        /// How the part is named, as `part_label` gives it.
        label: super::coordinate_limit::PartLabel,
        limit_mm: f64,
    },
}

/// Whose keepout holds a copper layer a stack edit would take off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeepoutOwner {
    /// A keepout of the board sketch.
    Sketch,
    /// A keepout a placed part owns (#4355), by the part's designator.
    Part(String),
}

impl KeepoutOwner {
    /// What the user edits to free the layer. A part's own keepouts cannot
    /// be edited in the app yet, so its refusal states only the reason.
    fn remedy(&self) -> &'static str {
        match self {
            Self::Sketch => "; edit the sketch first",
            Self::Part(_) => "",
        }
    }
}

impl std::fmt::Display for KeepoutOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sketch => f.write_str("a keepout of the board sketch"),
            Self::Part(designator) if designator.is_empty() => f.write_str("a keepout of a part"),
            Self::Part(designator) => write!(f, "a keepout of part {designator}"),
        }
    }
}
