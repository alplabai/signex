//! Via protection after IPC-4761 (mockup row 96): how a via's hole is filled or
//! plugged, whether copper caps it, and which sides the mask tents. The
//! settings combine; [`ViaProtection::class`] names the IPC-4761 type they
//! make together. A via stores all of them in its attributes (#2576):
//! tenting per side, fill, plug side and cap (`ViaAttributes`), and a via
//! type of the layer stack stores the set its vias take
//! (`pcb_stack_via_types::StackViaType`).

use serde::{Deserialize, Serialize};

use crate::pcb::Via;
use crate::pcb_route_attrs::ViaAttributes;

/// What fills a via's hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViaFill {
    /// An open hole.
    #[default]
    None,
    /// Plugged from one side or both (part of the hole's depth).
    Plugged,
    /// Filled through with non-conductive resin.
    Resin,
    /// Filled through with conductive paste.
    Conductive,
}

impl ViaFill {
    /// Whether the hole is filled through, which a copper cap needs.
    pub fn is_filled(self) -> bool {
        matches!(self, Self::Resin | Self::Conductive)
    }

    /// Every fill, in the order the Fill row shows them.
    pub const ALL: [Self; 4] = [Self::None, Self::Plugged, Self::Resin, Self::Conductive];

    /// The fill's word in a board file cell; `None` for no fill, which
    /// writes no cell.
    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Plugged => Some("plugged"),
            Self::Resin => Some("resin"),
            Self::Conductive => Some("conductive"),
        }
    }

    /// The fill a board file cell names; `None` for a word this build does
    /// not know.
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.token() == Some(token))
    }
}

/// The side a plug goes in from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlugSide {
    #[default]
    Top,
    Bottom,
    Both,
}

impl PlugSide {
    /// Every side, in the order the Plug From row shows them.
    pub const ALL: [Self; 3] = [Self::Top, Self::Bottom, Self::Both];

    /// The side's word in a board file cell; `None` for the top, the
    /// default, which writes no cell.
    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::Top => None,
            Self::Bottom => Some("bottom"),
            Self::Both => Some("both"),
        }
    }

    /// The side a board file cell names; `None` for a word this build does
    /// not know.
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.token() == Some(token))
    }
}

/// The protection of one via: fill, plug side, cap and tenting per side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ViaProtection {
    #[serde(skip_serializing_if = "is_no_fill")]
    pub fill: ViaFill,
    /// Where a plug goes in; read only while `fill` is
    /// [`ViaFill::Plugged`].
    #[serde(skip_serializing_if = "is_top")]
    pub plug_from: PlugSide,
    /// Copper plated over the filled hole.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub capped: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tented_top: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tented_bottom: bool,
}

fn is_no_fill(fill: &ViaFill) -> bool {
    *fill == ViaFill::None
}

fn is_top(side: &PlugSide) -> bool {
    *side == PlugSide::Top
}

/// The IPC-4761 via protection types, plus open and custom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ipc4761 {
    /// No protection.
    Open,
    /// Tented one side.
    IA,
    /// Tented both sides.
    IB,
    /// Tented and covered: a second cover coat the board does not store.
    II,
    /// Plugged one side.
    IIIA,
    /// Plugged both sides.
    IIIB,
    /// Plugged and covered one side.
    IVA,
    /// Plugged and covered both sides.
    IVB,
    /// Filled.
    V,
    /// Filled and covered one side.
    VIA,
    /// Filled and covered both sides.
    VIB,
    /// Filled and capped.
    VII,
    /// Settings that make no type: a cap without a filled hole, or a plug
    /// on one side and the cover on the other.
    Custom,
}

impl Ipc4761 {
    /// Every type, in the order a type list shows them.
    pub const ALL: [Self; 13] = [
        Self::Open,
        Self::IA,
        Self::IB,
        Self::II,
        Self::IIIA,
        Self::IIIB,
        Self::IVA,
        Self::IVB,
        Self::V,
        Self::VIA,
        Self::VIB,
        Self::VII,
        Self::Custom,
    ];

    /// The standard's designation, "I-b"; `None` for open and custom,
    /// which the standard does not number.
    pub fn code(self) -> Option<&'static str> {
        Some(match self {
            Self::IA => "I-a",
            Self::IB => "I-b",
            Self::II => "II",
            Self::IIIA => "III-a",
            Self::IIIB => "III-b",
            Self::IVA => "IV-a",
            Self::IVB => "IV-b",
            Self::V => "V",
            Self::VIA => "VI-a",
            Self::VIB => "VI-b",
            Self::VII => "VII",
            Self::Open | Self::Custom => return None,
        })
    }

    /// The settings picking this type sets. `None` for [`Self::II`] (its
    /// second cover coat is not stored) and [`Self::Custom`] (no one set of
    /// settings). A one-sided type covers the top.
    pub fn preset(self) -> Option<ViaProtection> {
        let open = ViaProtection::default();
        let plugged = |plug_from| ViaProtection {
            fill: ViaFill::Plugged,
            plug_from,
            ..open
        };
        let filled = ViaProtection {
            fill: ViaFill::Resin,
            ..open
        };
        let top = |p: ViaProtection| ViaProtection {
            tented_top: true,
            ..p
        };
        let both = |p: ViaProtection| ViaProtection {
            tented_top: true,
            tented_bottom: true,
            ..p
        };
        Some(match self {
            Self::Open => open,
            Self::IA => top(open),
            Self::IB => both(open),
            Self::IIIA => plugged(PlugSide::Top),
            Self::IIIB => plugged(PlugSide::Both),
            Self::IVA => top(plugged(PlugSide::Top)),
            Self::IVB => both(plugged(PlugSide::Both)),
            Self::V => filled,
            Self::VIA => top(filled),
            Self::VIB => both(filled),
            Self::VII => ViaProtection {
                fill: ViaFill::Conductive,
                capped: true,
                ..open
            },
            Self::II | Self::Custom => return None,
        })
    }
}

impl ViaProtection {
    /// The protection of a via with no settings (#4469): no fill, plug or
    /// cap, the mask covering both sides. `Default` is the open preset.
    pub const COVERED: Self = Self {
        fill: ViaFill::None,
        plug_from: PlugSide::Top,
        capped: false,
        tented_top: true,
        tented_bottom: true,
    };

    /// The protection `via` stores: tenting per side, fill, plug side and
    /// cap.
    pub fn of_via(via: &Via) -> Self {
        Self::of_attributes(&via.attributes)
    }

    /// The protection a via's attributes hold.
    pub fn of_attributes(attributes: &ViaAttributes) -> Self {
        Self {
            fill: attributes.fill,
            plug_from: attributes.plug_from,
            capped: attributes.capped,
            tented_top: attributes.top.tented,
            tented_bottom: attributes.bottom.tented,
        }
    }

    /// `attributes` with this protection: tenting, fill, plug side and cap
    /// replaced, the mask expansions kept.
    #[must_use]
    pub fn applied_to(&self, attributes: ViaAttributes) -> ViaAttributes {
        let mut out = attributes;
        out.top.tented = self.tented_top;
        out.bottom.tented = self.tented_bottom;
        out.fill = self.fill;
        out.plug_from = self.plug_from;
        out.capped = self.capped;
        out
    }

    /// Whether fill, plug side or cap differ from none: what a build before
    /// `snxpcb/1.15` would not act on. Tenting has been stored since #2378.
    pub fn has_hole_protection(&self) -> bool {
        self.fill != ViaFill::None || self.plug_from != PlugSide::Top || self.capped
    }

    /// How many sides the mask tents: 0, 1 or 2.
    pub fn tented_sides(&self) -> u8 {
        u8::from(self.tented_top) + u8::from(self.tented_bottom)
    }

    /// The IPC-4761 type these settings make.
    pub fn class(&self) -> Ipc4761 {
        let tents = self.tented_sides();
        if self.capped && !self.fill.is_filled() {
            return Ipc4761::Custom;
        }
        match self.fill {
            ViaFill::None => match tents {
                0 => Ipc4761::Open,
                1 => Ipc4761::IA,
                _ => Ipc4761::IB,
            },
            ViaFill::Plugged => {
                if tents == 0 {
                    return if self.plug_from == PlugSide::Both {
                        Ipc4761::IIIB
                    } else {
                        Ipc4761::IIIA
                    };
                }
                // IV-a covers its one plugged side; a plug from both sides
                // is covered only when both sides are.
                let plug_covered = match self.plug_from {
                    PlugSide::Both => tents == 2,
                    PlugSide::Top => self.tented_top,
                    PlugSide::Bottom => self.tented_bottom,
                };
                match (plug_covered, tents) {
                    (false, _) => Ipc4761::Custom,
                    (true, 1) => Ipc4761::IVA,
                    (true, _) => Ipc4761::IVB,
                }
            }
            ViaFill::Resin | ViaFill::Conductive if self.capped => Ipc4761::VII,
            ViaFill::Resin | ViaFill::Conductive => match tents {
                0 => Ipc4761::V,
                1 => Ipc4761::VIA,
                _ => Ipc4761::VIB,
            },
        }
    }
}

#[cfg(test)]
#[path = "pcb_via_protection_tests.rs"]
mod tests;
