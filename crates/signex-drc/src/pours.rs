//! Pour fills against other copper (#3616). Not checked yet: no finding.

use pcb_geom::{CopperItem, ZoneFill};
use signex_types::pcb::PcbBoard;

use crate::Violation;

/// The shorts and clearance violations of the pours' `fills` against the
/// netted copper `items`, the copper of no net `no_net`, and each other.
pub(crate) fn pour_violations<'a>(
    _board: &PcbBoard,
    _fills: impl IntoIterator<Item = &'a ZoneFill>,
    _items: &[CopperItem],
    _no_net: &[CopperItem],
) -> Vec<Violation> {
    Vec::new()
}
