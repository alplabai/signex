//! Update schematic for the differences Back Annotate does not carry
//! (#2691): a part only on the board is added to the schematic, a part the
//! board lacks is removed from it, and a pin the board has on another net is
//! moved to that net. Compare Board with Schematic pairs each row here with
//! its Update PCB row (`compare/rows.rs`).
//!
//! [`diff_takes`] lists what each of those changes would do, or why it
//! cannot; [`take_commands`] turns the chosen rows of one sheet file into
//! engine commands, which the caller runs with the Back Annotate edits as
//! one undo group. Rules and placement: `docs/UPDATE_PCB.md`, "Compare Board
//! with Schematic", "Update schematic".

mod commands;
mod diff;
mod part_symbol;
mod place;

pub use commands::take_commands;
pub use diff::{TakeInput, TakeSheet, diff_takes};

use super::stable_uuid;
use signex_net::PinDetach;
use signex_types::schematic::{InstancePath, LabelType, Point};
use uuid::Uuid;

/// Hashed with a footprint's uuid for [`board_part_unit`], so the part's
/// uuid differs from the footprint's.
const UNIT_SALT: &[u8] = b"signex-board-prt";

/// The uuid a board-only part is added under when its footprint's link
/// names no free unit of the root sheet: made from the footprint's uuid, so
/// every read of the takes gives the same one and a choice carried over
/// Compare again still means the same change. A root page that already
/// holds it moves the part to the next uuid made from the footprint's
/// (`free_board_part_unit`).
pub fn board_part_unit(footprint: Uuid) -> Uuid {
    made_unit(footprint, 0)
}

/// The first uuid made from `footprint` that `held` (an object id of a root
/// page) does not name: [`board_part_unit`] unless a page holds it. Decided
/// once in the diff; the part is placed under it and the board link names
/// it, so the two never disagree.
pub(super) fn free_board_part_unit(footprint: Uuid, held: impl Fn(Uuid) -> bool) -> Uuid {
    let mut attempt = 0;
    loop {
        let unit = made_unit(footprint, attempt);
        if !held(unit) {
            return unit;
        }
        attempt += 1;
    }
}

/// The `attempt`-th uuid made from `footprint`: derived from existing ids
/// with [`stable_uuid`], as Update PCB derives its footprint and pad uuids,
/// so the engine mints none (ADR-0006). Each attempt hashes to another uuid,
/// and the root pages hold finitely many, so the loop above ends.
fn made_unit(footprint: Uuid, attempt: u32) -> Uuid {
    stable_uuid(&[UNIT_SALT, footprint.as_bytes(), &attempt.to_le_bytes()])
}

/// A row's identity: the board footprint, the part or the pad it is about,
/// keyed as the Update PCB row it pairs with is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TakeKey {
    /// A footprint with no part, by its uuid.
    AddPart(Uuid),
    /// A part with no footprint, by its sheet and anchor (smallest) unit.
    RemovePart { sheet: InstancePath, part: Uuid },
    /// A pad on another net on the board, by its uuid.
    PadNet(Uuid),
}

/// What a row does to the schematic.
#[derive(Debug, Clone, PartialEq)]
pub enum TakeChange {
    /// Place a part for the footprint on the project's root sheet `sheet`,
    /// down the page's right edge (`place.rs`, #3509), under `unit`.
    AddPart {
        footprint: Uuid,
        sheet: InstancePath,
        /// The footprint's linked unit when the link names the root sheet
        /// and no root page holds it, so the link holds again; else
        /// `free_board_part_unit` of the footprint. The one id the part
        /// is placed under and the board link names.
        unit: Uuid,
        /// The footprint's link does not name the part: Apply links it on
        /// the board too, once the part is on the sheet, so the next
        /// Compare finds the pair.
        relink: bool,
        reference: String,
        value: String,
        /// What the part binds, the identity Update PCB compares equal to
        /// the board footprint: its library footprint's key when it has a
        /// library source, else its name.
        binding: String,
        /// The board footprint's name, shown on the staged line.
        footprint_id: String,
        /// The footprint's library source, else its name: names the part's
        /// library entry.
        footprint_name: String,
        /// The footprint's pad numbers, one pin each.
        pads: Vec<String>,
    },
    /// Delete every unit of the part at its placement.
    RemovePart {
        sheet: InstancePath,
        units: Vec<Uuid>,
        designator: String,
    },
    /// Put one pin on the board's net.
    PadNet(Box<PinMove>),
}

/// Moving one pin to the board's net: take off what ties it alone, then put
/// a label on its tip (none: the board has the pad on no net).
#[derive(Debug, Clone, PartialEq)]
pub struct PinMove {
    pub footprint: Uuid,
    pub sheet: InstancePath,
    pub unit: Uuid,
    pub pin: String,
    pub tip: Point,
    /// Unit vector from the pin's body end to its tip, in sheet space.
    pub outward: (f64, f64),
    pub detach: PinDetach,
    /// The label's kind and text, copied from a label of the board's net on
    /// the same sheet, or new when the schematic has no such net.
    pub label: Option<(LabelType, String)>,
}

/// Why a row cannot be taken into the schematic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakeBlock {
    /// The board's designator is empty or holds `?`.
    BoardNotAnnotated,
    /// A part of the schematic already carries the board's designator.
    DuplicateDesignator(String),
    /// The project's root sheet could not be read.
    NoRootSheet,
    /// The sheet is placed more than once (or reached by another open
    /// project), so the change would reach every placement.
    SharedSheet,
    /// The part or its sheet could not be read back.
    PartNotRead,
    /// A part, wire or label the change would delete is locked.
    Locked,
    /// No pin of the part lands on the pad.
    PinNotFound,
    /// Several pins of the part land on the pad.
    SeveralPins,
    /// The pin lists several pads (`2, 4`) and the board puts them on
    /// different nets; a pin is on one net (#4424).
    PadsOnSeveralNets,
    /// The pin is hidden, so nothing can be drawn on it.
    PinHidden,
    /// The pin's wire or label is shared with other connections: rewire it
    /// on its sheet.
    PinWired,
    /// The schematic has the board's net, but no label of it on the pin's
    /// sheet to copy.
    NetNotOnSheet(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TakeRow {
    pub key: TakeKey,
    pub change: TakeChange,
    pub blocked: Option<TakeBlock>,
}

impl TakeRow {
    /// The row deletes a part from the schematic: the confirmation before
    /// Apply lists it.
    pub fn removes_part(&self) -> bool {
        matches!(self.change, TakeChange::RemovePart { .. })
    }

    /// The sheet placement the row writes to.
    pub fn placement(&self) -> &InstancePath {
        match &self.change {
            TakeChange::AddPart { sheet, .. } | TakeChange::RemovePart { sheet, .. } => sheet,
            TakeChange::PadNet(pin) => &pin.sheet,
        }
    }

    /// A unit of the sheet the row writes to, which tells two files at one
    /// placement path (root pages) apart; `None` for a part added.
    pub fn unit(&self) -> Option<Uuid> {
        match &self.change {
            TakeChange::AddPart { .. } => None,
            TakeChange::RemovePart { units, .. } => units.first().copied(),
            TakeChange::PadNet(pin) => Some(pin.unit),
        }
    }
}

/// Every row [`diff_takes`] found, whether or not Update PCB lists it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TakeList {
    pub rows: Vec<TakeRow>,
}

impl TakeList {
    pub fn row(&self, key: &TakeKey) -> Option<&TakeRow> {
        self.rows.iter().find(|r| &r.key == key)
    }

    /// Block the open rows `shared` names (their sheet file is reached by
    /// another open project too) as [`TakeBlock::SharedSheet`].
    pub fn block_shared(&mut self, shared: impl Fn(&TakeRow) -> bool) {
        for row in &mut self.rows {
            if row.blocked.is_none() && shared(row) {
                row.blocked = Some(TakeBlock::SharedSheet);
            }
        }
    }
}

#[cfg(test)]
mod tests;
