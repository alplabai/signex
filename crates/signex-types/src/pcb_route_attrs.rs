//! The mask settings of a board track or via (#2378; its lock is the item's
//! own `locked` field, #2407), a track's end cap (#2575) and its tenting
//! per side (#2581): what the
//! Track and Via panels edit beyond geometry and net. Saved in optional
//! `[tracks]` / `[vias]` columns (`format::pcb_row_columns`), written only
//! when a setting differs from the default, so a board that never sets one
//! re-saves byte-identical. A via's hole protection (fill, plug side, cap;
//! #2576) rides here too. A via is covered on a side unless that side is
//! marked open (#4469); a track is open unless tented (#2581).

use serde::{Deserialize, Serialize};

use crate::pcb::Segment;
use crate::pcb_end_cap::EndCap;
use crate::pcb_layer::BoardSide;
use crate::pcb_via_protection::{PlugSide, ViaFill};

/// How far a mask opening reaches past the copper of one item.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskExpansion {
    /// The board's design rule decides.
    #[default]
    Rule,
    /// This item's own expansion in mm; may be negative (a smaller opening).
    Manual { mm: f64 },
}

impl MaskExpansion {
    /// The manual expansion in mm, `None` for the rule.
    pub fn manual_mm(self) -> Option<f64> {
        match self {
            Self::Rule => None,
            Self::Manual { mm } => Some(mm),
        }
    }

    /// Whether the value can be stored: a manual expansion is finite.
    pub fn is_finite(self) -> bool {
        self.manual_mm().is_none_or(f64::is_finite)
    }
}

/// The settings of a track beyond its geometry and net.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TrackAttributes {
    #[serde(default)]
    pub paste_mask: MaskExpansion,
    #[serde(default)]
    pub solder_mask: MaskExpansion,
    /// How the track ends (#2575); Round unless set.
    #[serde(default, skip_serializing_if = "EndCap::is_round")]
    pub end_cap: EndCap,
    /// Mask covers the track on the top side: no opening there (#2581).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tented_top: bool,
    /// Mask covers the track on the bottom side (#2581).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tented_bottom: bool,
}

impl TrackAttributes {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the mask covers the track on `side`.
    pub fn is_tented(&self, side: BoardSide) -> bool {
        match side {
            BoardSide::Top => self.tented_top,
            BoardSide::Bottom => self.tented_bottom,
        }
    }

    /// Whether either side is tented: data a board file before
    /// `snxpcb/1.17` does not carry.
    pub fn has_tenting(&self) -> bool {
        self.tented_top || self.tented_bottom
    }

    /// Every manual expansion is a finite number.
    pub fn is_finite(&self) -> bool {
        self.paste_mask.is_finite() && self.solder_mask.is_finite()
    }
}

/// One side of a via's solder mask.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViaMaskSide {
    #[serde(default)]
    pub expansion: MaskExpansion,
    /// Mask covers the via on this side: no opening at all. True unless
    /// the side is marked open (#4469): a via with no mask settings is
    /// covered on both sides, unlike a track (#2581).
    #[serde(default = "covered")]
    pub tented: bool,
}

fn covered() -> bool {
    true
}

impl Default for ViaMaskSide {
    /// The rule's expansion, covered (#4469).
    fn default() -> Self {
        Self {
            expansion: MaskExpansion::Rule,
            tented: covered(),
        }
    }
}

impl ViaMaskSide {
    /// Whether the mask is open over the via on this side.
    pub fn is_open(self) -> bool {
        !self.tented
    }
}

/// The settings of a via beyond its geometry, span and net.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ViaAttributes {
    #[serde(default)]
    pub top: ViaMaskSide,
    #[serde(default)]
    pub bottom: ViaMaskSide,
    /// The expansion is measured from the hole edge, not the via's pad.
    #[serde(default)]
    pub from_hole_edge: bool,
    /// What fills the hole (IPC-4761, #2576).
    #[serde(default, skip_serializing_if = "is_no_fill")]
    pub fill: ViaFill,
    /// The side a plug goes in from; read while `fill` is plugged.
    #[serde(default, skip_serializing_if = "is_top")]
    pub plug_from: PlugSide,
    /// Copper plated over the filled hole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
}

fn is_no_fill(fill: &ViaFill) -> bool {
    *fill == ViaFill::None
}

fn is_top(side: &PlugSide) -> bool {
    *side == PlugSide::Top
}

impl ViaAttributes {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the via stores a fill, a plug side or a cap: data a board
    /// file before `snxpcb/1.15` does not carry.
    pub fn has_hole_protection(&self) -> bool {
        crate::pcb_via_protection::ViaProtection::of_attributes(self).has_hole_protection()
    }

    /// Every manual expansion is a finite number.
    pub fn is_finite(&self) -> bool {
        self.top.expansion.is_finite() && self.bottom.expansion.is_finite()
    }
}

impl Segment {
    /// The board side a track's copper faces; `None` on an inner or
    /// unknown layer, which has no mask over it.
    pub fn mask_side(&self) -> Option<BoardSide> {
        crate::format::parse_pcb_layer(&self.layer)?
            .copper()?
            .side()
    }

    /// Whether the mask covers the track on the side its copper faces
    /// (#2581); an inner track never is.
    pub fn is_tented_on_its_side(&self) -> bool {
        self.mask_side()
            .is_some_and(|side| self.attributes.is_tented(side))
    }

    /// The side and manual expansion (mm) of a track's solder mask
    /// opening. A track bares copper only on an outer layer, with a manual
    /// expansion of its own (#2378), and not tented on that side (#2581).
    /// The one rule DRC, the 3D board and the fixes read.
    pub fn mask_opening_mm(&self) -> Option<(BoardSide, f64)> {
        let side = self.mask_side()?;
        let grow = self.attributes.solder_mask.manual_mm()?;
        (!self.attributes.is_tented(side)).then_some((side, grow))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_on(layer: &str, attributes: TrackAttributes) -> Segment {
        Segment {
            uuid: uuid::Uuid::nil(),
            start: crate::schematic::Point::new(0.0, 0.0),
            end: crate::schematic::Point::new(1.0, 0.0),
            width: 0.2,
            layer: layer.to_string(),
            net: 0,
            locked: false,
            attributes,
            unknown_columns: Default::default(),
        }
    }

    #[test]
    fn a_track_opens_the_mask_only_on_its_own_untented_outer_side() {
        let manual = TrackAttributes {
            solder_mask: MaskExpansion::Manual { mm: 0.05 },
            ..TrackAttributes::default()
        };
        let top = track_on("TopCopper", manual);
        assert_eq!(top.mask_opening_mm(), Some((BoardSide::Top, 0.05)));
        let tented_top = TrackAttributes {
            tented_top: true,
            ..manual
        };
        assert_eq!(track_on("TopCopper", tented_top).mask_opening_mm(), None);
        // Tenting the side the track does not face changes nothing.
        let tented_bottom = TrackAttributes {
            tented_bottom: true,
            ..manual
        };
        assert_eq!(
            track_on("TopCopper", tented_bottom).mask_opening_mm(),
            Some((BoardSide::Top, 0.05))
        );
        assert_eq!(
            track_on("BottomCopper", tented_bottom).mask_opening_mm(),
            None
        );
        assert_eq!(
            track_on("TopCopper", TrackAttributes::default()).mask_opening_mm(),
            None,
            "the rule bares no copper"
        );
        assert_eq!(track_on("Inner1Copper", manual).mask_opening_mm(), None);
    }

    #[test]
    fn defaults_are_rule_masks_open_tracks_and_covered_vias() {
        let track = TrackAttributes::default();
        assert!(track.is_default());
        assert_eq!(track.solder_mask, MaskExpansion::Rule);
        assert!(!track.tented_top && !track.tented_bottom);
        let via = ViaAttributes::default();
        assert!(via.is_default() && via.top.tented && via.bottom.tented);
        assert!(!via.top.is_open() && !via.bottom.is_open());
    }

    #[test]
    fn a_serialized_via_side_without_tenting_reads_as_covered() {
        let side: ViaMaskSide = serde_json::from_str("{}").expect("an empty side");
        assert_eq!(side, ViaMaskSide::default());
        assert!(side.tented);
        let via: ViaAttributes = serde_json::from_str("{}").expect("empty attributes");
        assert!(via.is_default());
    }

    #[test]
    fn a_manual_expansion_must_be_finite() {
        assert!(MaskExpansion::Manual { mm: -0.05 }.is_finite());
        assert!(!MaskExpansion::Manual { mm: f64::NAN }.is_finite());
        let bad = TrackAttributes {
            paste_mask: MaskExpansion::Manual { mm: f64::INFINITY },
            ..TrackAttributes::default()
        };
        assert!(!bad.is_finite());
    }
}
