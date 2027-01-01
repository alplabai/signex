//! The kinds a keepout may forbid as the panels name them (#4355, #4357):
//! one table for a keepout zone's Keeps Out boxes and a footprint's own
//! keepouts in its Properties.

use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::sketch::attr::KeepoutKinds;
use signex_types::zone_keepout::keepout_kind_flag;

/// Each kind by its command name and its label: the footprint editor's six,
/// then the two pad kinds.
pub(crate) const KEEPOUT_KIND_LABELS: [(&str, MessageId); 8] = [
    ("copper", ids::EDITORS_ROLE_KEEPOUT_NO_COPPER),
    ("routing", ids::EDITORS_ROLE_KEEPOUT_NO_ROUTING),
    ("vias", ids::EDITORS_ROLE_KEEPOUT_NO_VIAS),
    ("pours", ids::EDITORS_ROLE_KEEPOUT_NO_POURS),
    ("smd_pads", ids::PCB_PRIM_KEEPOUT_NO_SMD_PADS),
    ("th_pads", ids::PCB_PRIM_KEEPOUT_NO_TH_PADS),
    ("drilling", ids::EDITORS_ROLE_KEEPOUT_NO_DRILLING),
    ("components", ids::EDITORS_ROLE_KEEPOUT_NO_COMPONENTS),
];

/// The labels of the kinds `kinds` forbids, in table order, joined by a
/// comma.
pub(crate) fn keepout_kinds_text(i18n: &I18n, kinds: KeepoutKinds) -> String {
    let mut probe = kinds;
    let labels: Vec<String> = (KEEPOUT_KIND_LABELS.iter())
        .filter(|(name, _)| keepout_kind_flag(&mut probe, name).is_some_and(|on| *on))
        .map(|&(_, label)| t!(i18n, label).into_string())
        .collect();
    labels.join(", ")
}
