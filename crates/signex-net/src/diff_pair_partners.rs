//! Differential pairs read off the schematic's net names: the halves whose
//! partner net is missing (#2951, the ERC rule `diff_pair_partner_missing`)
//! and the list of every pair a project defines (#2952). A pair is defined by
//! a Differential Pair directive (or a Net Parameters directive naming a
//! diff-pair class, `diff_pair_classes.rs`), or by name alone: two nets
//! `X_P` / `X_N`, `XDP` / `XDN`, `XDP` / `XDM` or `X+` / `X-` on one sheet.
//! Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Differential pairs".

use std::collections::{HashMap, HashSet};

use signex_types::diff_pair_class::DiffPairClass;
use signex_types::net::Netlist;
use signex_types::schematic::{
    DIFF_PAIR_SUFFIX_PAIRS, DiffPairHalves, Point, SchDirective, SchematicSheet,
    diff_pair_candidates, join_key_or_self,
};
use uuid::Uuid;

/// One half of a differential pair whose partner net is not on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct LonePairMember {
    /// The half that is on the sheet.
    pub net: String,
    /// The partner's name, which no net of the sheet has: the first of
    /// `partners`.
    pub partner: String,
    /// Every name the partner may have, none on the sheet: `USB_DN` and
    /// `USB_DM` for `USB_DP`, one name for any other half.
    pub partners: Vec<String>,
    /// The pair's name: the shared base of its nets (`USB_D`).
    pub pair: String,
    /// The directive that marks the pair, and where it sits; `None` when
    /// the net's name alone makes it a member.
    pub directive: Option<(Uuid, Point)>,
    /// The first label that names the net, and where it is.
    pub label: Option<(Uuid, Point)>,
}

/// The pairs `name` is a positive half of, by name: `USB_D_P`, `USB_DP` or
/// `CLK+`; `USB_DP` is the positive of both `USB_DN` and `USB_DM`. A
/// negative half alone (`RESET_N`, `PWRDN`) names an active-low signal far
/// more often than a pair, so it is a member only when a directive says so.
fn positive_halves(name: &str) -> Vec<DiffPairHalves> {
    // Read from the join key (#3682): " USB_P" is the half USB_P.
    let key = join_key_or_self(name);
    let mut out = diff_pair_candidates(key, true);
    out.retain(|halves| halves.positive == key);
    out
}

/// Every name the partner of the half `key` may have, in style order:
/// `USB_DN` and `USB_DM` for `USB_DP`, `USB_DP` for `USB_DM`.
fn partner_names(key: &str) -> Vec<String> {
    (diff_pair_candidates(key, true).iter())
        .map(|halves| halves.partner_of(key).to_string())
        .collect()
}

/// Whether anything on `sheet` can make a pair: a pair directive, or a label
/// or power port whose text carries a positive suffix. The netlist is built
/// only when one does.
fn may_have_pairs(sheet: &SchematicSheet) -> bool {
    let positive = |text: &str| {
        DIFF_PAIR_SUFFIX_PAIRS
            .iter()
            .any(|(pos, _, _)| text.trim().len() > pos.len() && text.trim().ends_with(pos))
    };
    sheet
        .directives
        .iter()
        .any(|d| matches!(d, SchDirective::DiffPair { .. }) || d.diff_pair_class().is_some())
        || sheet.labels.iter().any(|l| positive(&l.text))
}

/// The first label of `sheet` whose text is `net`.
fn naming_label(sheet: &SchematicSheet, net: &str) -> Option<(Uuid, Point)> {
    sheet
        .labels
        .iter()
        .find(|l| l.text == net)
        .map(|l| (l.uuid, l.position))
}

/// Every half of a differential pair on `sheet` whose partner net is not on
/// it: the present half of an incomplete directive pair (either half), and
/// every net named as a positive half (`_P`, `DP`, `+`) with no negative
/// partner. A net named by a power port or a Power label is never a member
/// by name. Each net is reported once, the directive's finding first.
pub fn lone_pair_members(sheet: &SchematicSheet) -> Vec<LonePairMember> {
    if !may_have_pairs(sheet) {
        return Vec::new();
    }
    let netlist = crate::build_netlist(sheet);
    let mut out: Vec<LonePairMember> = Vec::new();
    for pair in crate::diff_pairs(sheet, &netlist) {
        let present = match (pair.positive, pair.negative) {
            (Some(net), None) | (None, Some(net)) => net,
            _ => continue,
        };
        let partners = partner_names(join_key_or_self(&present));
        let Some(partner) = partners.first().cloned() else {
            continue;
        };
        if out.iter().any(|m| m.net == present) {
            continue;
        }
        let directive = sheet
            .directives
            .iter()
            .find(|d| d.uuid() == pair.directive)
            .map(|d| (d.uuid(), d.anchor()));
        let label = naming_label(sheet, &present);
        out.push(LonePairMember {
            net: present,
            partner,
            partners,
            pair: pair.name,
            directive,
            label,
        });
    }
    let names: HashSet<&str> = (netlist.nets.iter())
        .map(|n| join_key_or_self(&n.name))
        .collect();
    let powers = crate::directives::power_names(sheet);
    for net in &netlist.nets {
        let halves = positive_halves(&net.name);
        let Some(first) = halves.first() else {
            continue;
        };
        // Any present candidate is its partner: USB_DP with USB_DM is a pair.
        let skipped = out.iter().any(|m| m.net == net.name)
            || halves.iter().any(|h| names.contains(h.negative.as_str()))
            || powers.contains(net.name.as_str());
        if skipped {
            continue;
        }
        out.push(LonePairMember {
            net: net.name.clone(),
            partner: first.negative.clone(),
            partners: halves.iter().map(|h| h.negative.clone()).collect(),
            pair: first.name.clone(),
            directive: None,
            label: naming_label(sheet, &net.name),
        });
    }
    out
}

/// How a listed pair was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairFoundBy {
    /// A Differential Pair directive, or a Net Parameters directive naming a
    /// diff-pair class.
    Directive(Uuid),
    /// Two nets named as the halves of one pair, with no directive.
    Suffix,
}

/// One differential pair of a project, as the pair list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedPair {
    /// The pair's name: the shared base of its nets (`USB_D`).
    pub name: String,
    pub positive: Option<String>,
    pub negative: Option<String>,
    /// The diff-pair class a directive names; `None` for a pair found by
    /// name or a directive naming none.
    pub class: Option<String>,
    pub found_by: PairFoundBy,
    /// The file name of the sheet it was found on.
    pub sheet: String,
}

/// Every differential pair of `sheets` (file name, sheet), sheet by sheet in
/// the order given: each sheet's directive pairs in sheet order (an
/// incomplete one included, with its missing half `None`), then its pairs
/// found by name, by positive net. A pair found by name is listed once in the
/// project, on the first sheet that has both nets, and not at all when a
/// directive lists the same two nets.
pub fn listed_pairs(
    sheets: &[(String, &SchematicSheet)],
    classes: &[DiffPairClass],
) -> Vec<ListedPair> {
    let mut directed: Vec<ListedPair> = Vec::new();
    let mut by_name: Vec<ListedPair> = Vec::new();
    for (file, sheet) in sheets {
        if !may_have_pairs(sheet) {
            continue;
        }
        let netlist = crate::build_netlist(sheet);
        for pair in crate::diff_pairs_with_classes(sheet, &netlist, classes) {
            directed.push(ListedPair {
                name: pair.name,
                positive: pair.positive,
                negative: pair.negative,
                class: pair.class,
                found_by: PairFoundBy::Directive(pair.directive),
                sheet: file.clone(),
            });
        }
        by_name.extend(named_pairs(&netlist, file));
    }
    let same_nets =
        |a: &ListedPair, b: &ListedPair| a.positive == b.positive && a.negative == b.negative;
    let mut out = directed;
    for pair in by_name {
        if !out.iter().any(|seen| same_nets(seen, &pair)) {
            out.push(pair);
        }
    }
    // By sheet; the sort is stable, so on each sheet the directive pairs
    // stay ahead of the pairs found by name.
    out.sort_by_key(|p| sheets.iter().position(|(file, _)| *file == p.sheet));
    out
}

/// The pairs of `netlist` found by name: a positive net whose negative
/// partner is on the sheet too, by positive net name.
fn named_pairs(netlist: &Netlist, file: &str) -> Vec<ListedPair> {
    // Halves by join key, each listed as the netlist shows it (#3682).
    let shown: HashMap<&str, &str> = (netlist.nets.iter())
        .map(|n| (join_key_or_self(&n.name), n.name.as_str()))
        .collect();
    let mut out: Vec<ListedPair> = netlist
        .nets
        .iter()
        .filter_map(|net| {
            // The first candidate whose negative is on the sheet.
            positive_halves(&net.name).into_iter().find_map(|halves| {
                let negative = shown.get(halves.negative.as_str())?;
                Some((net.name.clone(), negative.to_string(), halves.name))
            })
        })
        .map(|(positive, negative, name)| ListedPair {
            name,
            positive: Some(positive),
            negative: Some(negative),
            class: None,
            found_by: PairFoundBy::Suffix,
            sheet: file.to_string(),
        })
        .collect();
    out.sort_by(|a, b| a.positive.cmp(&b.positive));
    out.dedup();
    out
}

#[cfg(test)]
#[path = "diff_pair_partners_tests.rs"]
mod tests;
