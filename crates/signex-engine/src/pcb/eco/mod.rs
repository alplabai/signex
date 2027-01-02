//! "Update PCB from schematic" as a reviewable change list (#1312).
//!
//! [`diff_board`] compares the schematic's parts and netlist with a board
//! and lists every change as a row ([`EcoRow`]) the user can tick or untick.
//! [`lower`] turns the ticked rows into board commands in a fixed order;
//! [`check`] runs them on a copy (Validate); the caller executes them as one
//! labelled step at the list's revision, so Execute is all or nothing, one
//! undo step, and refused once the board has moved on. [`report_text`]
//! writes the list as plain text.
//!
//! Nothing here reads a file or a library: the caller resolves each part's
//! footprint (`signex_library::resolve_part_footprint`) and builds the
//! netlist, and hands both in through [`EcoInput`].
//!
//! The rules (plan and maintainer decisions on #1312):
//! - A part matches a footprint by its `SymbolLink` (same sheet, a shared
//!   unit). An unlinked footprint with the part's designator gets a Link
//!   row, so its placement survives.
//! - An unlinked footprint (a hole, a fiducial) is never removed.
//! - A part with `on_board == false` is removed, or not added. DNP parts are
//!   placed.
//! - Nothing linked under a sheet that could not be read is removed.
//! - Another library version of the same footprint is listed, unticked.
//! - Remove and change rows of a locked footprint start unticked.
//! - A pad whose net is locked gets no pad net row, except to follow a
//!   rename of its own net.
//! - A pad that keeps its net and only gains its lock is no row: it is
//!   locked along with the rows that apply ([`PadLock`], #3060).
//! - A part that cannot be read back is never removed or changed.
//! - A placed part whose footprint cannot be resolved gets a note, and the
//!   pads of it and of an unread part are left out of net sync.
//!
//! [`compare`] joins this list and Back Annotate's into one report of
//! differences with a direction per row (Compare Board with Schematic,
//! #2462).

mod back;
mod change;
mod compare;
mod diff;
mod lower;
mod nets;
// #2664: the board pours the schematic's Net Blankets ask for.
mod pours;
mod report;
mod take;

pub use back::{
    BackBlock, BackChange, BackChangeList, BackGroup, BackInput, BackKey, BackNote, BackPart,
    BackRow, SheetEdit, diff_schematic, sheet_commands,
};
pub use change::{
    ChangeReason, EcoBlock, EcoChange, EcoChangeList, EcoGroup, EcoKey, EcoNote, EcoRow,
    GroupTicks, PadLock,
};
pub use compare::{
    ChooseRefusal, CompareAction, CompareCounts, CompareJump, CompareKind, CompareObject,
    CompareReport, CompareRow, CompareRowId, CompareValue, Compared, Direction, StagedChange,
    Unavailable, compare, unavailable_text,
};
pub use diff::diff_board;
pub(crate) use diff::remint_pads_and_cutouts;
pub use lower::{EcoRefusal, check, lower};
pub use nets::refresh_nets;
pub use pours::{BlanketPourWant, blanket_pour_wants};
pub use report::{blocked_text, note_text, pad_net_texts, report_text};
pub use take::{
    PinMove, TakeBlock, TakeChange, TakeInput, TakeKey, TakeList, TakeRow, TakeSheet,
    board_part_unit, diff_takes, take_commands,
};

#[cfg(test)]
mod fixture;
#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod keepouts_tests;
#[cfg(test)]
mod label_port_join_tests;
#[cfg(test)]
mod net_tests;
#[cfg(test)]
mod net_tie_tests;
#[cfg(test)]
mod pad_lock_tests;
#[cfg(test)]
mod pads_move_tests;
#[cfg(test)]
mod pour_tests;
#[cfg(test)]
mod reannotate_tests;
#[cfg(test)]
mod relink_tests;
#[cfg(test)]
mod swap_tests;
#[cfg(test)]
mod sync_guard_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_looks_tests;

pub use pcb_geom::Staging;
use signex_net::DesignPart;
use signex_types::net::Netlist;
use signex_types::part::{FootprintResolveError, ResolvedFootprint};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

/// One part of the design, as the change list needs it.
#[derive(Debug, Clone)]
pub struct EcoPart {
    pub part: DesignPart,
    /// The value of the part's first unit.
    pub value: String,
    /// `false` when the part's first unit is marked not on the board: the
    /// part is removed, or not added.
    pub on_board: bool,
    /// Its footprint, resolved by the caller from the part's library row.
    pub footprint: Result<ResolvedFootprint, FootprintResolveError>,
    /// `false` when the part's sheet or first unit could not be read back:
    /// its value and footprint are unknown, so its footprint is left as it
    /// is (never removed) and a part with none gets a blocked add row.
    pub read: bool,
}

impl EcoPart {
    /// Whether the part's pin-to-pad map is known against `placed`, the
    /// board footprint matched to it: read back, and either resolved or
    /// binding no footprint at all. Binding none means 1:1 only for a placed
    /// footprint with no library link; one built from a library footprint
    /// may carry a pin map the part no longer names. Net sync leaves the
    /// pads of a part without a known map alone rather than guess pin n on
    /// pad n.
    pub fn pin_map_known(&self, placed: Option<&signex_types::pcb::Footprint>) -> bool {
        self.read
            && match &self.footprint {
                Ok(_) => true,
                Err(FootprintResolveError::NoFootprint) => {
                    placed.is_none_or(|f| f.library_ref.is_none())
                }
                Err(_) => false,
            }
    }
}

/// What [`diff_board`] compares.
#[derive(Debug, Clone, Copy)]
pub struct EcoInput<'a> {
    pub board: &'a PcbBoard,
    /// The board revision the list is computed at.
    pub revision: u64,
    /// The design's parts, in sheet then placement order.
    pub parts: &'a [EcoPart],
    pub netlist: &'a Netlist,
    /// Sheets that could not be read; nothing linked under one is removed.
    pub unreadable: &'a [InstancePath],
    /// The board pours the design's Net Blankets ask for
    /// ([`blanket_pour_wants`], #2664).
    pub pours: &'a [BlanketPourWant],
    pub staging: Staging,
}

/// The design's parts from its placed sheets, with each part's footprint
/// resolved by `resolve` (given the part and its first unit's symbol). A
/// part whose sheet or first unit is not found is kept with `read: false`,
/// never dropped: dropping it would list its footprint for removal.
pub fn design_eco_parts(
    sheets: &[(InstancePath, &SchematicSheet)],
    resolve: impl FnMut(&DesignPart, &Symbol) -> Result<ResolvedFootprint, FootprintResolveError>,
) -> Vec<EcoPart> {
    eco_parts_of(signex_net::design_parts(sheets), sheets, resolve)
}

/// [`design_eco_parts`] with a part in a channel of a repeated sheet under
/// its channel designator, so it matches the netlist's terminals.
pub fn design_eco_parts_named(
    sheets: &[(InstancePath, &SchematicSheet)],
    channels: &signex_net::ChannelDesignators,
    resolve: impl FnMut(&DesignPart, &Symbol) -> Result<ResolvedFootprint, FootprintResolveError>,
) -> Vec<EcoPart> {
    eco_parts_of(
        signex_net::design_parts_named(sheets, channels),
        sheets,
        resolve,
    )
}

fn eco_parts_of(
    parts: Vec<DesignPart>,
    sheets: &[(InstancePath, &SchematicSheet)],
    mut resolve: impl FnMut(&DesignPart, &Symbol) -> Result<ResolvedFootprint, FootprintResolveError>,
) -> Vec<EcoPart> {
    parts
        .into_iter()
        .map(|part| {
            // Root pages share the empty path: look on every sheet placed
            // at the part's path, not only the first.
            let first = sheets
                .iter()
                .filter(|(path, _)| *path == part.sheet)
                .find_map(|(_, sheet)| {
                    sheet
                        .symbols
                        .iter()
                        .find(|s| part.units.first() == Some(&s.uuid))
                });
            match first {
                Some(first) => EcoPart {
                    value: first.value.clone(),
                    on_board: first.on_board,
                    footprint: resolve(&part, first).map(|r| tie_footprint(r, first)),
                    read: true,
                    part,
                },
                None => EcoPart {
                    value: String::new(),
                    on_board: true,
                    footprint: Err(FootprintResolveError::NoFootprint),
                    read: false,
                    part,
                },
            }
        })
        .collect()
}

/// The board footprint of a net-tie part (#1277; Caner, 2026-11-25) is a
/// net tie, so DRC allows its copper bridge: Net Tie (in BOM) when the part
/// is listed in the BOM, else Net Tie. A footprint the library already types
/// as a tie keeps its type; a part that is not a tie keeps the library's.
fn tie_footprint(mut resolved: ResolvedFootprint, first: &Symbol) -> ResolvedFootprint {
    let kind = &mut resolved.footprint.component.component_type;
    if first.net_tie && !kind.is_net_tie() {
        *kind = if first.in_bom {
            signex_types::pcb::ComponentType::NetTieInBom
        } else {
            signex_types::pcb::ComponentType::NetTie
        };
    }
    resolved
}

/// A uuid that depends only on `parts`, so a recomputed list mints the same
/// footprint and pad uuids and the rows keep their keys. 128-bit FNV-1a,
/// stamped as a version 8 (custom) uuid. Not for security.
pub(crate) fn stable_uuid(parts: &[&[u8]]) -> Uuid {
    const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
    const PRIME: u128 = 0x0000000001000000000000000000013b;
    let mut hash = OFFSET;
    for part in parts {
        for &byte in part.iter().chain(&[0xff]) {
            hash ^= u128::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    let mut bytes = hash.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

/// Whether `path` is `sheet` or a sheet below it.
pub(crate) fn is_under(path: &InstancePath, sheet: &InstancePath) -> bool {
    path.chain().starts_with(sheet.chain())
}

/// Designators carried by more than one annotated part: Update PCB and Back
/// Annotate block a row on one of these alike.
pub(crate) fn duplicate_designators<'a>(
    parts: impl IntoIterator<Item = &'a EcoPart>,
) -> std::collections::HashSet<String> {
    let mut count: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for p in parts.into_iter().filter(|p| !p.part.needs_annotation) {
        *count.entry(p.part.designator.as_str()).or_default() += 1;
    }
    count
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(d, _)| d.to_string())
        .collect()
}
