//! Differential pairs from the schematic's directives (#1282): a
//! Differential Pair directive (or a Net Parameters directive naming a
//! diff-pair class) on one half of a pair names the pair and, when set, its
//! diff-pair class. The partner is found by name: with the class's
//! `pair_by_suffix` (and with no class) by `_P`/`_N`, `DP`/`DN`, `DP`/`DM`
//! or `+`/`-`;
//! with it off by `_P`/`_N` only. A Differential Pair directive on a Net
//! Blanket's edge pairs every complete pair the blanket catches (#3397).
//! Design note: `docs/SCHEMATIC_DIRECTIVES.md`, "Differential pairs".

use std::collections::HashMap;

use signex_types::diff_pair_class::DiffPairClass;
use signex_types::net::Netlist;
use signex_types::schematic::{
    Aabb, DirectiveDisplay, Point, SchDirective, SchematicSheet, diff_pair_halves_present,
    join_key_or_self, same_net_name,
};
use uuid::Uuid;

/// One Differential Pair directive resolved against the netlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffPair {
    /// The directive that marks the pair.
    pub directive: Uuid,
    /// The pair's name: the shared base of its nets (`USB_D`).
    pub name: String,
    /// The positive net (`USB_D_P`, `USB_DP`, `CLK+`), when the sheet has one.
    pub positive: Option<String>,
    /// The negative net, when the sheet has one.
    pub negative: Option<String>,
    /// The diff-pair class the directive names, trimmed.
    pub class: Option<String>,
}

impl DiffPair {
    /// Whether both halves were found.
    pub fn is_complete(&self) -> bool {
        self.positive.is_some() && self.negative.is_some()
    }
}

/// Whether a pair of class `class` is matched by every suffix style: with
/// no class, an unknown class, or a class that pairs by suffix.
pub fn pairs_by_every_suffix(class: Option<&str>, classes: &[DiffPairClass]) -> bool {
    class
        .and_then(|name| classes.iter().find(|c| c.name == name))
        .is_none_or(|c| c.pair_by_suffix)
}

/// Every Differential Pair directive of `sheet`, and every Net Parameters
/// directive naming a diff-pair class, that sits on a wire whose net (in
/// `netlist`, built from `sheet`) carries a pair suffix, with both halves
/// looked up by name. A directive on no wire, or on a net without a suffix,
/// pairs nothing and is left out.
pub fn diff_pairs_with_classes(
    sheet: &SchematicSheet,
    netlist: &Netlist,
    classes: &[DiffPairClass],
) -> Vec<DiffPair> {
    let mut out = Vec::new();
    for directive in &sheet.directives {
        let position = match directive {
            SchDirective::DiffPair { position, .. } => position,
            SchDirective::NetParameters { position, .. }
                if directive.diff_pair_class().is_some() =>
            {
                position
            }
            _ => continue,
        };
        let Some(net) = crate::directives::net_at(sheet, netlist, position) else {
            continue;
        };
        let class = directive.diff_pair_class();
        let every = pairs_by_every_suffix(class, classes);
        // Halves of the join key, found by it (#3682): " USB_P" pairs with
        // USB_N, each named as the netlist shows it.
        // USB_DP pairs with whichever of USB_DN / USB_DM is on the sheet.
        let on_sheet = |half: &str| (netlist.nets.iter()).any(|n| same_net_name(&n.name, half));
        let Some(halves) = diff_pair_halves_present(join_key_or_self(&net.name), every, on_sheet)
        else {
            continue;
        };
        let named = |want: String| {
            (netlist.nets.iter())
                .find(|n| same_net_name(&n.name, &want))
                .map(|n| n.name.clone())
        };
        out.push(DiffPair {
            directive: directive.uuid(),
            name: halves.name,
            positive: named(halves.positive),
            negative: named(halves.negative),
            class: class.map(str::to_string),
        });
    }
    let on_edges = blanket_edge_pairs(sheet, netlist, classes, &out);
    out.extend(on_edges);
    out
}

/// How near a Net Blanket's outline a Differential Pair directive must sit
/// to be on its edge, in mm.
const EDGE_MM: f64 = 0.01;

/// Whether `p` lies on the outline of `r`.
fn on_edge(r: &Aabb, p: Point) -> bool {
    r.expand(EDGE_MM).contains(p.x, p.y) && !r.expand(-EDGE_MM).contains(p.x, p.y)
}

/// The pairs a Differential Pair directive on a Net Blanket's edge gives
/// (#3397): every pair whose two halves the blanket catches, never a power
/// net, each once and none `found` already names.
fn blanket_edge_pairs(
    sheet: &SchematicSheet,
    netlist: &Netlist,
    classes: &[DiffPairClass],
    found: &[DiffPair],
) -> Vec<DiffPair> {
    let mut out: Vec<DiffPair> = Vec::new();
    let pairs = (sheet.directives.iter()).filter(|d| matches!(d, SchDirective::DiffPair { .. }));
    let blankets: Vec<&SchDirective> = (sheet.directives.iter())
        .filter(|d| matches!(d, SchDirective::Blanket { .. }))
        .collect();
    if blankets.is_empty() {
        return out;
    }
    let power = crate::directives::power_names(sheet);
    let items = crate::directives::SheetItems::of(sheet);
    for pair in pairs {
        let at = pair.anchor();
        let class = pair.diff_pair_class();
        let every = pairs_by_every_suffix(class, classes);
        for blanket in (blankets.iter()).filter(|b| b.region().is_some_and(|r| on_edge(&r, at))) {
            let caught: Vec<&str> = (netlist.nets.iter())
                .filter(|net| !power.contains(net.name.as_str()))
                .filter(|net| {
                    crate::directives::catch_of(&items, blanket, &net.wires, &net.junctions)
                        .is_some_and(|c| c.is_caught())
                })
                .map(|net| net.name.as_str())
                .collect();
            for name in &caught {
                let caught_net = |half: &str| caught.iter().any(|n| same_net_name(n, half));
                let Some(halves) =
                    diff_pair_halves_present(join_key_or_self(name), every, caught_net)
                else {
                    continue;
                };
                let shown = |half: &str| {
                    (caught.iter())
                        .find(|n| same_net_name(n, half))
                        .map(|n| n.to_string())
                };
                let (Some(positive), Some(negative)) =
                    (shown(&halves.positive), shown(&halves.negative))
                else {
                    continue;
                };
                let seen = (found.iter().chain(&out)).any(|p| p.name == halves.name);
                if seen {
                    continue;
                }
                out.push(DiffPair {
                    directive: pair.uuid(),
                    name: halves.name,
                    positive: Some(positive),
                    negative: Some(negative),
                    class: class.map(str::to_string),
                });
            }
        }
    }
    out
}

/// The net each Differential Pair directive of `sheet` drawn as a Tag sits
/// on, by directive uuid, so its Tag names its pair and half (`USB +`,
/// #3397). The netlist is built only when such a directive exists.
pub fn pair_tag_nets(sheet: &SchematicSheet) -> HashMap<Uuid, String> {
    let tagged = |d: &&SchDirective| {
        matches!(d, SchDirective::DiffPair { .. }) && d.display() == DirectiveDisplay::Tag
    };
    if !sheet.directives.iter().any(|d| tagged(&d)) {
        return HashMap::new();
    }
    let netlist = crate::build_netlist(sheet);
    (sheet.directives.iter())
        .filter(tagged)
        .filter_map(|d| {
            let net = crate::directives::net_at(sheet, &netlist, &d.anchor())?;
            Some((d.uuid(), net.name.clone()))
        })
        .collect()
}

/// One pair of the project as the Differential Pair Classes dialog lists
/// it: the pair and the sheet its directive is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassMember {
    pub pair: DiffPair,
    /// The file name of the sheet the directive sits on.
    pub sheet: String,
}

/// Every classed pair of `sheets` (file name, sheet), sheet by sheet in the
/// order given. Each sheet's netlist is built here.
pub fn class_members(
    sheets: &[(String, &SchematicSheet)],
    classes: &[DiffPairClass],
) -> Vec<ClassMember> {
    let mut out = Vec::new();
    for (name, sheet) in sheets {
        if !sheet
            .directives
            .iter()
            .any(|d| d.diff_pair_class().is_some())
        {
            continue;
        }
        let netlist = crate::build_netlist(sheet);
        for pair in diff_pairs_with_classes(sheet, &netlist, classes) {
            if pair.class.is_some() {
                out.push(ClassMember {
                    pair,
                    sheet: name.clone(),
                });
            }
        }
    }
    out
}

/// How many of `members` belong to class `name`.
pub fn pair_count(members: &[ClassMember], name: &str) -> usize {
    members
        .iter()
        .filter(|m| m.pair.class.as_deref() == Some(name))
        .count()
}
