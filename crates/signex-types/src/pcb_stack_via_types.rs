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
    /// Fill, plug side, cap and tenting its vias take. Read as a via's
    /// cells are (#4469): a missing table or tenting key is covered, so a
    /// type stored before matches the vias with no settings it was made
    /// from. No table is written for [`ViaProtection::COVERED`].
    #[serde(
        default = "covered",
        skip_serializing_if = "is_covered",
        with = "stored_protection"
    )]
    pub protection: ViaProtection,
}

fn covered() -> ViaProtection {
    ViaProtection::COVERED
}

fn is_covered(protection: &ViaProtection) -> bool {
    *protection == ViaProtection::COVERED
}

/// The `protection` table of a stored type. Fill, plug side and cap are
/// written only when set; both tenting keys are written whenever the table
/// is, so a build before #4469, which reads a missing key as open, reads
/// the sides as this build does.
mod stored_protection {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::pcb_via_protection::{PlugSide, ViaFill, ViaProtection};

    #[derive(Serialize, Deserialize)]
    struct Stored {
        #[serde(default, skip_serializing_if = "is_no_fill")]
        fill: ViaFill,
        #[serde(default, skip_serializing_if = "is_top")]
        plug_from: PlugSide,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        capped: bool,
        #[serde(default = "yes")]
        tented_top: bool,
        #[serde(default = "yes")]
        tented_bottom: bool,
    }

    fn yes() -> bool {
        true
    }

    fn is_no_fill(fill: &ViaFill) -> bool {
        *fill == ViaFill::None
    }

    fn is_top(side: &PlugSide) -> bool {
        *side == PlugSide::Top
    }

    pub(super) fn serialize<S: Serializer>(p: &ViaProtection, s: S) -> Result<S::Ok, S::Error> {
        Stored {
            fill: p.fill,
            plug_from: p.plug_from,
            capped: p.capped,
            tented_top: p.tented_top,
            tented_bottom: p.tented_bottom,
        }
        .serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ViaProtection, D::Error> {
        let t = Stored::deserialize(d)?;
        Ok(ViaProtection {
            fill: t.fill,
            plug_from: t.plug_from,
            capped: t.capped,
            tented_top: t.tented_top,
            tented_bottom: t.tented_bottom,
        })
    }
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

    const OLD_TYPE: &str = "kind = \"through\"\nfrom = \"TopCopper\"\nto = \"BottomCopper\"\n\
                            diameter_mm = 0.6\ndrill_mm = 0.3\n";

    /// #4469: a type stored with no `protection` table, or with one that
    /// names no tenting, is covered on both sides, as a via with no cells.
    #[test]
    fn a_stored_type_without_tenting_reads_as_covered() {
        let old: StackViaType = toml::from_str(OLD_TYPE).expect("an old type");
        assert_eq!(old.protection, ViaProtection::COVERED);
        assert_eq!(
            toml::to_string(&old).expect("written"),
            OLD_TYPE,
            "no table"
        );
        let filled = format!("{OLD_TYPE}\n[protection]\nfill = \"resin\"\n");
        let filled: StackViaType = toml::from_str(&filled).expect("a filled type");
        assert!(filled.protection.tented_top && filled.protection.tented_bottom);
        assert_eq!(filled.protection.fill, ViaFill::Resin);
    }

    /// An open side writes `false`; once the table is written both keys
    /// are, so an older build reads the sides as this one does.
    #[test]
    fn a_stored_types_tenting_is_written_whenever_its_table_is() {
        let mut t = through();
        t.protection = ViaProtection {
            tented_bottom: false,
            ..ViaProtection::COVERED
        };
        let text = toml::to_string(&t).expect("written");
        assert!(text.contains("tented_top = true"), "{text}");
        assert!(text.contains("tented_bottom = false"), "{text}");
        let back: StackViaType = toml::from_str(&text).expect("read back");
        assert_eq!(back, t);
        t.protection = ViaProtection::default();
        let open: StackViaType =
            toml::from_str(&toml::to_string(&t).expect("written")).expect("read back");
        assert_eq!(open.protection, ViaProtection::default(), "open stays open");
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
