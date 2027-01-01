//! A keepout drawn on the board (#2373): a zone whose `fill_type` is
//! [`KEEPOUT_FILL`]. It keeps out copper of any net on the copper layer it
//! stands for, as a board-sketch keepout forbidding all copper does, so the
//! design rule check reads both the same way.

use crate::format::parse_pcb_layer;
use crate::pcb::Zone;
use crate::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use crate::pcb_sketch::PcbKeepout;
use crate::sketch::attr::KeepoutKinds;

/// The `fill_type` of a keepout zone.
pub const KEEPOUT_FILL: &str = "keepout";

/// The name of each kind a keepout may forbid, as commands take and answer
/// them (#4355), in the order they are listed.
pub const KEEPOUT_KIND_NAMES: [&str; 8] = [
    "routing",
    "vias",
    "copper",
    "pours",
    "smd_pads",
    "th_pads",
    "drilling",
    "components",
];

/// The flag of `kinds` that `name` names, if it names one.
pub fn keepout_kind_flag<'a>(kinds: &'a mut KeepoutKinds, name: &str) -> Option<&'a mut bool> {
    Some(match name {
        "routing" => &mut kinds.no_routing,
        "vias" => &mut kinds.no_vias,
        "copper" => &mut kinds.no_copper,
        "pours" => &mut kinds.no_pours,
        "smd_pads" => &mut kinds.no_smd_pads,
        "th_pads" => &mut kinds.no_th_pads,
        "drilling" => &mut kinds.no_drilling,
        "components" => &mut kinds.no_components,
        _ => return None,
    })
}

/// The kinds `kinds` forbids, by name, in [`KEEPOUT_KIND_NAMES`] order.
pub fn keepout_kind_names(kinds: KeepoutKinds) -> Vec<&'static str> {
    let mut probe = kinds;
    (KEEPOUT_KIND_NAMES.into_iter())
        .filter(|name| keepout_kind_flag(&mut probe, name).is_some_and(|on| *on))
        .collect()
}

/// The set a list of kind names separated by commas or spaces names
/// (#4355). An unknown name and an empty list are refused: a keepout that
/// keeps nothing out is not a keepout.
pub fn parse_keepout_kinds(list: &str) -> Result<KeepoutKinds, String> {
    let mut kinds = KeepoutKinds::default();
    for name in list
        .split([',', ' '])
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        let Some(flag) = keepout_kind_flag(&mut kinds, name) else {
            return Err(format!(
                "`{name}` is not a keepout kind; the kinds are {}",
                KEEPOUT_KIND_NAMES.join(", ")
            ));
        };
        *flag = true;
    }
    if kinds.is_empty() {
        return Err(format!(
            "a keepout must forbid at least one kind: {}",
            KEEPOUT_KIND_NAMES.join(", ")
        ));
    }
    Ok(kinds)
}

/// What several keepouts keep out, kind by kind (#4355): the kinds every
/// one forbids and the kinds some forbid, so a kind they agree on reads as
/// shared while another differs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharedKeepoutKinds {
    pub every: KeepoutKinds,
    pub some: KeepoutKinds,
}

impl SharedKeepoutKinds {
    /// The kinds `sets` share; `None` for no set.
    pub fn of(sets: impl IntoIterator<Item = KeepoutKinds>) -> Option<Self> {
        let mut sets = sets.into_iter();
        let first = sets.next()?;
        let mut shared = Self {
            every: first,
            some: first,
        };
        for set in sets {
            for name in KEEPOUT_KIND_NAMES {
                let mut probe = set;
                let on = keepout_kind_flag(&mut probe, name).is_some_and(|on| *on);
                if let Some(flag) = keepout_kind_flag(&mut shared.every, name) {
                    *flag &= on;
                }
                if let Some(flag) = keepout_kind_flag(&mut shared.some, name) {
                    *flag |= on;
                }
            }
        }
        Some(shared)
    }

    /// Whether every set forbids the kind `name` names: `Some(true)` when
    /// all do, `Some(false)` when none does, `None` when they differ or the
    /// name names no kind.
    pub fn kind(&self, name: &str) -> Option<bool> {
        let (mut every, mut some) = (self.every, self.some);
        let every = *keepout_kind_flag(&mut every, name)?;
        let some = *keepout_kind_flag(&mut some, name)?;
        match (every, some) {
            (true, _) => Some(true),
            (false, false) => Some(false),
            (false, true) => None,
        }
    }
}

/// The copper layer a keepout drawn on `layer` keeps clear: the layer
/// itself for copper, the side's outer copper for a keep-out layer, none for
/// any other layer.
pub fn keepout_copper(layer: PcbLayer) -> Option<CopperLayer> {
    match layer {
        PcbLayer::Copper(copper) => Some(copper),
        PcbLayer::Technical(TechnicalLayer::KeepoutTop) => Some(CopperLayer::Top),
        PcbLayer::Technical(TechnicalLayer::KeepoutBottom) => Some(CopperLayer::Bottom),
        PcbLayer::Technical(_) | PcbLayer::Mechanical(_) => None,
    }
}

impl Zone {
    /// The keepout this zone is, when it is one on a layer that keeps
    /// copper clear: its outline, the copper layer and what it forbids,
    /// all copper when it names nothing (#4355).
    pub fn as_keepout(&self) -> Option<PcbKeepout> {
        if self.fill_type != KEEPOUT_FILL {
            return None;
        }
        let copper = keepout_copper(parse_pcb_layer(&self.layer)?)?;
        Some(PcbKeepout {
            uuid: self.uuid,
            boundary: self.outline.clone(),
            layers: vec![PcbLayer::Copper(copper)],
            forbids: self.keepout_kinds(),
        })
    }

    /// What this zone keeps out as a keepout: its own set, or all copper
    /// when it has none (#4355).
    pub fn keepout_kinds(&self) -> KeepoutKinds {
        self.keepout_forbids.unwrap_or(KeepoutKinds::ALL_COPPER)
    }

    /// Sets what this zone keeps out as a keepout. All copper is what a
    /// keepout with no set keeps out, so it is stored as no set and the
    /// board keeps its token and bytes: the one place the command and
    /// Properties store a set (#4355, #4357).
    pub fn set_keepout_kinds(&mut self, kinds: KeepoutKinds) {
        self.keepout_forbids = (kinds != KeepoutKinds::ALL_COPPER).then_some(kinds);
    }

    /// Whether this keepout zone carries a set of its own, which only
    /// the keepout token (`snxpcb/1.28`) holds (#4355).
    pub fn has_keepout_kinds(&self) -> bool {
        self.fill_type == KEEPOUT_FILL && self.keepout_forbids.is_some()
    }

    /// Whether the zone is a rule area (a keepout or a pour cutout among
    /// them), not copper: its fill type or its layer names a rule, or it is
    /// a keepout or a pour cutout (#2871).
    pub fn is_rule_area(&self) -> bool {
        let fill = self.fill_type.to_ascii_lowercase();
        let layer = self.layer.to_ascii_lowercase();
        fill.contains("rule")
            || fill.contains("keepout")
            || self.is_pour_cutout()
            || layer.contains("rule")
    }
}
