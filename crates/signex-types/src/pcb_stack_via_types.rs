//! The via types a board's layer stack stores (#2576, mockup rows 96 and
//! 105): span, kind, size and IPC-4761 protection, kept with the stack in
//! `[[stackup.via_types]]` under `snxpcb/1.15`. The Via panel picks one per
//! via; the Layer Stack Manager's Via Types sub-tab lists, stores and
//! removes them. Changed only through the board engine's `SetViaTypes`.

use serde::{Deserialize, Serialize};

use crate::format::parse_pcb_layer;
use crate::pcb::ViaType;
use crate::pcb_layer::{CopperLayer, PcbLayer};
use crate::pcb_via_protection::ViaProtection;

/// One via type of the layer stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackViaType {
    pub kind: ViaType,
    /// The copper layer token of the type's top end (`TopCopper`).
    pub from: String,
    /// The copper layer token of the type's bottom end.
    pub to: String,
    pub diameter_mm: f64,
    pub drill_mm: f64,
    /// Fill, plug side, cap and tenting its vias take.
    #[serde(default, skip_serializing_if = "is_open")]
    pub protection: ViaProtection,
}

fn is_open(protection: &ViaProtection) -> bool {
    *protection == ViaProtection::default()
}

impl StackViaType {
    /// The copper layers the type runs between, top first; `None` when an
    /// end names no copper layer.
    pub fn ends(&self) -> Option<(CopperLayer, CopperLayer)> {
        let copper = |token: &str| parse_pcb_layer(token).and_then(PcbLayer::copper);
        let (a, b) = (copper(&self.from)?, copper(&self.to)?);
        Some((a.min(b), a.max(b)))
    }

    /// The sizes are finite and positive, and the drill fits the pad.
    pub fn numbers_valid(&self) -> bool {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        positive(self.diameter_mm) && positive(self.drill_mm) && self.drill_mm <= self.diameter_mm
    }

    /// Whether the stored type carries fill, plug side or cap: data a
    /// build before `snxpcb/1.15` would not keep.
    pub fn has_hole_protection(&self) -> bool {
        self.protection.has_hole_protection()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcb_via_protection::ViaFill;

    fn through() -> StackViaType {
        StackViaType {
            kind: ViaType::Through,
            from: "TopCopper".into(),
            to: "BottomCopper".into(),
            diameter_mm: 0.6,
            drill_mm: 0.3,
            protection: ViaProtection::default(),
        }
    }

    #[test]
    fn ends_read_top_first_whatever_order_they_are_stored_in() {
        let mut t = through();
        assert_eq!(t.ends(), Some((CopperLayer::Top, CopperLayer::Bottom)));
        std::mem::swap(&mut t.from, &mut t.to);
        assert_eq!(t.ends(), Some((CopperLayer::Top, CopperLayer::Bottom)));
        t.to = "TopOverlay".into();
        assert_eq!(t.ends(), None, "an end that is not copper");
    }

    #[test]
    fn sizes_must_be_positive_with_the_drill_inside_the_pad() {
        assert!(through().numbers_valid());
        for (diameter_mm, drill_mm) in [(0.3, 0.6), (0.0, 0.0), (f64::NAN, 0.3), (0.6, -0.1)] {
            let t = StackViaType {
                diameter_mm,
                drill_mm,
                ..through()
            };
            assert!(!t.numbers_valid(), "{diameter_mm} / {drill_mm}");
        }
    }

    #[test]
    fn hole_protection_is_fill_plug_or_cap_not_tenting() {
        let mut t = through();
        t.protection.tented_top = true;
        assert!(!t.has_hole_protection());
        t.protection.fill = ViaFill::Resin;
        assert!(t.has_hole_protection());
    }
}
