//! Per-net waivers (#1581): a designer-accepted net-level finding, keyed by
//! rule id and net *name*.
//!
//! A net-level finding is deliberately not hidden by a No-ERC marker on one of
//! its pins, so this is the only way to dismiss one. The key is the net name,
//! not a pin or a position, so moving pins keeps the waiver. Renaming the net
//! ends it: the finding is then about a name no waiver mentions and shows
//! again, while the old entry stays stored (and listed) until it is restored.
//! A finding on an unnamed net can never be waived.

use std::collections::{BTreeMap, BTreeSet};

use signex_types::schematic::same_net_name;

use crate::Violation;

pub mod violation;

/// Rule id -> names of the nets waived for that rule. The shape the project
/// file stores (`ProjectRules::erc_net_waivers`).
pub type NetWaivers = BTreeMap<String, BTreeSet<String>>;

/// The (rule id, net name) a finding would be waived by, or `None` for a
/// finding that is not net-level or sits on an unnamed net.
pub fn waiver_key(v: &Violation) -> Option<(String, String)> {
    let net = v.net.as_ref().filter(|n| !n.name.is_empty())?;
    Some((v.rule_id.to_string(), net.name.clone()))
}

/// Add (`waived`) or remove one waiver. Returns whether `waivers` changed. A
/// rule left with no nets is dropped so the file carries no empty entries.
pub fn set_waived(waivers: &mut NetWaivers, rule_id: &str, net: &str, waived: bool) -> bool {
    if waived {
        return waivers
            .entry(rule_id.to_string())
            .or_default()
            .insert(net.to_string());
    }
    let Some(nets) = waivers.get_mut(rule_id) else {
        return false;
    };
    let removed = nets.remove(net);
    if nets.is_empty() {
        waivers.remove(rule_id);
    }
    removed
}

/// Split `violations` into the ones that stay and a count of the findings
/// each waived (rule id, net) pair hid, so the app can show them as waived
/// instead of dropping them silently.
pub fn split_waived(
    violations: Vec<Violation>,
    waivers: &NetWaivers,
) -> (Vec<Violation>, BTreeMap<(String, String), usize>) {
    let (kept, waived) = partition_waived(violations, waivers);
    let mut hidden: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (_, key) in waived {
        *hidden.entry(key).or_default() += 1;
    }
    (kept, hidden)
}

/// Findings a net waiver hid, each with that (rule id, net) waiver.
pub type HiddenByNet = Vec<(Violation, (String, String))>;

/// [`split_waived`] keeping the hidden findings, in their order, each with
/// the (rule id, net) waiver that hid it.
pub fn partition_waived(
    violations: Vec<Violation>,
    waivers: &NetWaivers,
) -> (Vec<Violation>, HiddenByNet) {
    partition_waived_on(violations, waivers, &BTreeSet::new())
}

/// [`partition_waived`] for the findings of one sheet whose nets have the
/// exact names `nets`, with a finding or not (#4010): a waiver saved as the
/// name of a net of that sheet belongs to that net and never hides another
/// net's finding by join key.
pub fn partition_waived_on(
    violations: Vec<Violation>,
    waivers: &NetWaivers,
    nets: &BTreeSet<String>,
) -> (Vec<Violation>, HiddenByNet) {
    if waivers.is_empty() {
        return (violations, Vec::new());
    }
    // Net names some finding shows exactly, and the sheet's own nets: a
    // waiver saved as one of them belongs to that net and never matches
    // another by join key.
    let mut shown = nets.clone();
    shown.extend((violations.iter()).filter_map(|v| Some(v.net.as_ref()?.name.clone())));
    let mut kept = Vec::new();
    let mut waived = Vec::new();
    for v in violations {
        match waiver_key(&v).and_then(|(rule, net)| {
            let saved = waived_as(waivers.get(&rule)?, &net, &shown)?;
            Some((rule, saved))
        }) {
            Some(key) => waived.push((v, key)),
            None => kept.push(v),
        }
    }
    (kept, waived)
}

/// The waived net name of `nets` that is `net` by join key (#3682), as
/// saved: a net shown as `" VCC "` stays waived by a waiver saved for VCC.
/// The key fallback skips names in `shown`, the exact names of other nets.
fn waived_as(nets: &BTreeSet<String>, net: &str, shown: &BTreeSet<String>) -> Option<String> {
    if nets.contains(net) {
        return Some(net.to_string());
    }
    (nets.iter())
        .find(|n| !shown.contains(*n) && same_net_name(n, net))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NetFinding, RuleId, RuleKind, Severity};
    use signex_types::schematic::Point;

    fn net_violation(rule: &str, net: &str) -> Violation {
        let mut v = Violation::new(
            RuleId::user(rule),
            RuleKind::UnusedPin,
            Severity::Error,
            "m",
            Point::new(0.0, 0.0),
        );
        v.net = Some(NetFinding {
            name: net.into(),
            pins: Vec::new(),
        });
        v
    }

    #[test]
    fn a_waiver_hides_only_its_rule_and_net() {
        let mut w = NetWaivers::new();
        assert!(set_waived(&mut w, "user::r", "A", true));
        let all = vec![
            net_violation("r", "A"),
            net_violation("r", "B"),
            net_violation("other", "A"),
        ];
        let (kept, hidden) = split_waived(all, &w);
        assert_eq!(kept.len(), 2);
        assert_eq!(hidden[&("user::r".into(), "A".into())], 1);
    }

    #[test]
    fn a_partition_keeps_each_hidden_finding_with_its_waiver_in_order() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", "A", true);
        set_waived(&mut w, "user::r", "C", true);
        let all = vec![
            net_violation("r", "C"),
            net_violation("r", "B"),
            net_violation("r", "A"),
        ];
        let (kept, waived) = partition_waived(all, &w);
        assert_eq!(kept.len(), 1);
        let hidden: Vec<_> = waived
            .iter()
            .map(|(v, (rule, net))| {
                (
                    v.net.as_ref().unwrap().name.as_str(),
                    rule.as_str(),
                    net.as_str(),
                )
            })
            .collect();
        assert_eq!(hidden, [("C", "user::r", "C"), ("A", "user::r", "A")]);
    }

    #[test]
    fn unwaiving_restores_and_drops_empty_rules() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", "A", true);
        assert!(!set_waived(&mut w, "user::r", "A", true), "idempotent");
        assert!(set_waived(&mut w, "user::r", "A", false));
        assert!(w.is_empty());
        let (kept, hidden) = split_waived(vec![net_violation("r", "A")], &w);
        assert_eq!((kept.len(), hidden.len()), (1, 0));
    }

    #[test]
    fn a_renamed_net_no_longer_matches() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", "OLD", true);
        let (kept, hidden) = split_waived(vec![net_violation("r", "NEW")], &w);
        assert_eq!(kept.len(), 1);
        assert!(hidden.is_empty());
    }

    /// #3682: a net whose labels are all padded shows as " VCC "; the waiver
    /// saved for VCC still hides its finding and is counted under VCC.
    #[test]
    fn a_waiver_matches_by_join_key_and_reports_its_saved_name() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", "VCC", true);
        set_waived(&mut w, "user::r", "TX_CH1", true);
        let all = vec![net_violation("r", " VCC "), net_violation("r", "TX _CH1")];
        let (kept, hidden) = split_waived(all, &w);
        assert_eq!(kept.len(), 1, "inner spaces still tell names apart");
        assert_eq!(hidden[&("user::r".into(), "VCC".into())], 1);
    }

    /// #3682: a waiver saved for the net shown as `" X"` stays with it and
    /// never hides the same rule on the net named X.
    #[test]
    fn a_waiver_never_matches_by_key_when_its_exact_net_is_shown() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", " X", true);
        let all = vec![net_violation("r", "X"), net_violation("r", " X")];
        let (kept, waived) = partition_waived(all, &w);
        let kept: Vec<_> = kept
            .iter()
            .map(|v| v.net.as_ref().unwrap().name.as_str())
            .collect();
        assert_eq!(kept, ["X"]);
        let hidden: Vec<_> = (waived.iter())
            .map(|(v, (_, saved))| (v.net.as_ref().unwrap().name.as_str(), saved.as_str()))
            .collect();
        assert_eq!(hidden, [(" X", " X")]);
        // With only X in the run, the waiver saved as " X" still hides it.
        let (kept, hidden) = split_waived(vec![net_violation("r", "X")], &w);
        assert!(kept.is_empty());
        assert_eq!(hidden[&("user::r".into(), " X".into())], 1);
    }

    /// #4010: the net `" X"` is on the sheet but has no finding of its own;
    /// a waiver saved as `" X"` still never hides the finding on X. A name
    /// no net of the sheet has keeps the join-key fallback.
    #[test]
    fn a_waiver_for_a_net_of_the_sheet_without_findings_never_hides_another() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", " X", true);
        let nets: BTreeSet<String> = [" X".to_string(), "X".to_string()].into();
        let (kept, waived) = partition_waived_on(vec![net_violation("r", "X")], &w, &nets);
        assert!(waived.is_empty(), "{waived:?}");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].net.as_ref().unwrap().name, "X");
        // The old padded spelling names no net of this sheet: still waived.
        let only_x: BTreeSet<String> = ["X".to_string()].into();
        let (kept, waived) = partition_waived_on(vec![net_violation("r", "X")], &w, &only_x);
        assert!(kept.is_empty());
        assert_eq!(waived[0].1, ("user::r".to_string(), " X".to_string()));
    }

    #[test]
    fn unnamed_and_non_net_findings_are_never_waived() {
        let mut w = NetWaivers::new();
        set_waived(&mut w, "user::r", "", true);
        let mut plain = net_violation("r", "A");
        plain.net = None;
        let (kept, _) = split_waived(vec![net_violation("r", ""), plain], &w);
        assert_eq!(kept.len(), 2);
    }
}
