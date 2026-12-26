//! The copper zones the board's scene holds no copper of: a pour whose fill
//! could not be computed (#4012), a pour not filled until the next Repour
//! (#2506), a solid zone whose outline the geometry cannot hold (#4211),
//! and one whose outline encloses no area (#4272). The scene draws none of
//! them; an export names each, as the
//! fabrication outputs do. Rules: `docs/BOARD_OUTPUT.md`, "GLB export".

use pcb_geom::{Unfilled, ZoneFills, normalised, zone_area};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

/// Why a copper zone holds no copper in the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperLeftOut {
    /// A pour whose fill could not be computed, and why
    /// ([`Unfilled::is_failure`]).
    FillFailed(Unfilled),
    /// A pour unfilled until the next Repour.
    NotFilled,
    /// A solid zone whose outline the geometry cannot hold.
    OutlineNotHeld,
    /// A solid zone whose outline encloses no area (for example, every
    /// corner on one line), so it holds no copper (#4272). The fabrication
    /// outputs and the design rule check drop such a zone without a word;
    /// the glTF export names it.
    NoArea,
}

/// A copper zone the scene holds no copper of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingCopper {
    pub zone: Uuid,
    pub copper: CopperLayer,
    /// The stack number of `copper` on the board (#2569).
    pub number: u32,
    pub why: CopperLeftOut,
}

/// The copper zones of `board` with no copper in the scene, in board order,
/// their pours' fills `fills`, on the copper layers the scene draws
/// (`drawn`). A shelved pour holds none on purpose and is not listed;
/// neither is a rule area or keepout, nor a zone on a layer not drawn.
pub(super) fn missing_copper(
    board: &PcbBoard,
    fills: &ZoneFills,
    drawn: &[CopperLayer],
) -> Vec<MissingCopper> {
    let order = board.copper_order();
    (board.zones.iter().enumerate())
        .filter_map(|(index, zone)| {
            let copper = zone.pcb_layer()?.copper()?;
            if zone.is_rule_area() || !drawn.contains(&copper) {
                return None;
            }
            let why = if zone.is_pour() {
                match fills.unfilled(index)? {
                    Unfilled::UntilRepour => CopperLeftOut::NotFilled,
                    why if why.is_failure() => CopperLeftOut::FillFailed(why),
                    _ => return None,
                }
            } else {
                // Normalised as the scene and the Gerber join it (#4155):
                // an outline that encloses nothing holds no copper. A ring
                // whose signed area, less its holes, is above zero holds some;
                // only a ring at or below zero is normalised to find out.
                match zone_area(zone) {
                    None => CopperLeftOut::OutlineNotHeld,
                    Some(area) => {
                        if area.twice_area() > 0 || !normalised(vec![area]).is_empty() {
                            return None;
                        }
                        CopperLeftOut::NoArea
                    }
                }
            };
            Some(MissingCopper {
                zone: zone.uuid,
                copper,
                number: order.number(copper),
                why,
            })
        })
        .collect()
}
