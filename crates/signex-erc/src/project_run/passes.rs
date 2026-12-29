//! The steps of [`run_project`](super::run_project) after the per-sheet runs:
//! the project-wide passes, the re-filing of child-space findings, the
//! waivers and the checked counts.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::{AssembledGraph, ChildReferenceRefusal, sheet_key_with};
use signex_types::path_key::CaseFold;
use signex_types::project::{ChannelNaming, ErcWaiver};
use signex_types::schematic::SchematicSheet;

use super::{NetWaived, ViolationsByPath, WaivedFinding};
use crate::{LocationSpace, RuleKind, Severity, Violation};

/// What a run checked, for the ERC panel's clean-run line (#85): its sheets,
/// their symbols, and the nets of the project netlist (of each sheet on its
/// own when the run has no project root).
pub(super) fn checked_counts(
    snapshots: &HashMap<PathBuf, SchematicSheet>,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    naming: &ChannelNaming,
) -> [usize; 3] {
    let nets = if roots.is_empty() {
        snapshots
            .values()
            .map(|sheet| signex_net::build_netlist(sheet).nets.len())
            .sum()
    } else {
        let project = signex_net::ProjectGraph {
            sheets: &graph.sheets,
            resolved: &graph.resolved,
            roots,
        };
        signex_net::build_project_netlist_named(&project, naming)
            .netlist
            .nets
            .len()
    };
    let symbols = snapshots.values().map(|sheet| sheet.symbols.len()).sum();
    [snapshots.len(), symbols, nets]
}

/// Take out of each sheet's list, in sheet path order, the findings a net
/// waiver (#1581) hides. The sheet's own net names guard the join-key
/// fallback, so a waiver of a net with no finding never hides another
/// net of its key (#4010).
pub(super) fn split_net_waived(
    by_path: &mut ViolationsByPath,
    snapshots: &HashMap<PathBuf, SchematicSheet>,
    waivers: &crate::waivers::NetWaivers,
) -> NetWaived {
    let mut paths: Vec<PathBuf> = by_path.keys().cloned().collect();
    paths.sort();
    let mut hidden = Vec::new();
    for path in paths {
        let Some(list) = by_path.get_mut(&path) else {
            continue;
        };
        let nets: BTreeSet<String> = if waivers.is_empty() {
            BTreeSet::new()
        } else {
            (snapshots.get(&path).into_iter())
                .flat_map(|sheet| signex_net::build_netlist(sheet).nets)
                .map(|net| net.name)
                .collect()
        };
        let (kept, waived) =
            crate::waivers::partition_waived_on(std::mem::take(list), waivers, &nets);
        *list = kept;
        hidden.extend(waived.into_iter().map(|(v, key)| (path.clone(), v, key)));
    }
    hidden
}

/// Key every finding against the sheet it is filed under, then take out the
/// ones a per-finding waiver hides (#1285). Returns those, and the identities
/// of waivers that lapsed because an involved object changed.
pub(super) fn apply_violation_waivers(
    by_path: &mut ViolationsByPath,
    snapshots: &HashMap<PathBuf, SchematicSheet>,
    waivers: &[ErcWaiver],
) -> (Vec<WaivedFinding>, BTreeSet<(String, Vec<String>)>) {
    let mut waived = Vec::new();
    let mut lapsed = BTreeSet::new();
    let mut paths: Vec<PathBuf> = by_path.keys().cloned().collect();
    paths.sort();
    for path in paths {
        let (Some(list), Some(sheet)) = (by_path.get_mut(&path), snapshots.get(&path)) else {
            continue;
        };
        crate::waivers::violation::stamp_keys(list, sheet);
        let split = crate::waivers::violation::split_waived(std::mem::take(list), waivers);
        *list = split.kept;
        for (violation, i) in split.waived {
            waived.push(WaivedFinding {
                path: path.clone(),
                violation,
                waiver: waivers[i].clone(),
            });
        }
        lapsed.extend(
            split
                .lapsed
                .into_iter()
                .map(|i| (waivers[i].rule_id.clone(), waivers[i].objects.clone())),
        );
    }
    (waived, lapsed)
}

/// The project-wide `NetMultipleNames` pass (#1061): names a net gets on other
/// sheets are only visible in the stitched netlist. A sheet's own per-sheet
/// finding is dropped only where an emitted project finding covers it (a
/// sheet the roots never reach, or a part of a net the project finding leaves
/// out, keeps its own); each project finding is filed under the path the
/// graph read its sheet from, and the lists are re-sorted.
pub(super) fn add_project_net_names(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    base_dir: Option<&Path>,
    fold: CaseFold,
    overrides: &HashMap<RuleKind, Severity>,
    naming: &ChannelNaming,
) {
    if roots.is_empty() {
        return;
    }
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots,
    };
    let found = crate::project_net_multiple_names_named(&project, naming);
    for (path, list) in by_path.iter_mut() {
        let key = sheet_key_with(path, base_dir, fold);
        // A path that lost a key collision is not the sheet the graph holds.
        if graph.paths.get(&key) != Some(path) {
            continue;
        }
        list.retain(|v| {
            v.builtin_kind() != Some(RuleKind::NetMultipleNames)
                || !found
                    .covered
                    .contains(&(key.clone(), signex_net::pt_key(&v.location)))
        });
    }
    file_project_findings(by_path, graph, found.findings, overrides);
}

/// The project-wide `NetClassConflict` pass (#2656): a class a directive on
/// another sheet gives a net is only visible in the stitched netlist. A
/// sheet's own finding on a directive and net the project netlist classes is
/// dropped for the project's answer (ranked as the netlist ranks it); a net
/// the project netlist does not carry and a sheet the roots never reach keep
/// their own.
pub(super) fn add_project_class_conflicts(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    base_dir: Option<&Path>,
    fold: CaseFold,
    overrides: &HashMap<RuleKind, Severity>,
    naming: &ChannelNaming,
) {
    if roots.is_empty() {
        return;
    }
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots,
    };
    let found = crate::project_net_class_conflicts_named(&project, naming);
    for (path, list) in by_path.iter_mut() {
        let key = sheet_key_with(path, base_dir, fold);
        // A path that lost a key collision is not the sheet the graph holds.
        if graph.paths.get(&key) != Some(path) {
            continue;
        }
        list.retain(|v| !found.replaces(&key, v));
    }
    file_project_findings(by_path, graph, found.findings, overrides);
}

/// The net drawing policies (#3666): judged on the stitched project nets
/// (`crate::project_net_policies`), so only the project pass reports them;
/// none without layout rules or a project root.
pub(super) fn add_project_net_policies(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    overrides: &HashMap<RuleKind, Severity>,
    naming: &ChannelNaming,
    config: &crate::ErcConfig,
) {
    let Some(rules) = config.layout_rules.as_ref() else {
        return;
    };
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots,
    };
    let found =
        crate::project_net_policies(&project, naming, &rules.net_policies, &config.net_classes);
    file_project_findings(by_path, graph, found, overrides);
}

/// The project-wide `LocalLabelMissesGlobalNet` pass (#4051): whether a
/// local label reaches its name's global net is only known from the stitched
/// netlist, so only this pass reports the rule; none without a project root
/// or with the rule turned off.
pub(super) fn add_project_local_labels(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    overrides: &HashMap<RuleKind, Severity>,
) {
    let off = overrides.get(&RuleKind::LocalLabelMissesGlobalNet) == Some(&Severity::Off);
    if roots.is_empty() || off {
        return;
    }
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots,
    };
    let found = crate::project_local_labels_off_global_nets(&project);
    file_project_findings(by_path, graph, found, overrides);
}

/// The Global harness port pass (#4374): same-named Global ports join across
/// sheets and placements, so what they carry and what they join is judged
/// over the project, never on a sheet checked alone. None without a project
/// root.
pub(super) fn add_project_global_harness_ports(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    roots: &[signex_net::ProjectRoot],
    overrides: &HashMap<RuleKind, Severity>,
) {
    if roots.is_empty() {
        return;
    }
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots,
    };
    let found = crate::project_global_harness_ports(&project);
    file_project_findings(by_path, graph, found, overrides);
}

/// File each project-pass finding under the path the graph read its sheet
/// from, and re-sort the lists it lands in.
fn file_project_findings(
    by_path: &mut ViolationsByPath,
    graph: &AssembledGraph,
    findings: Vec<(signex_net::SheetKey, Violation)>,
    overrides: &HashMap<RuleKind, Severity>,
) {
    let filed = (findings.into_iter())
        .filter_map(|(key, violation)| Some((graph.paths.get(&key)?.clone(), violation)));
    file_findings(by_path, filed, overrides);
}

/// Append each finding to the list of its path, then re-sort every list
/// that took one, once.
fn file_findings(
    by_path: &mut ViolationsByPath,
    findings: impl IntoIterator<Item = (PathBuf, Violation)>,
    overrides: &HashMap<RuleKind, Severity>,
) {
    let mut touched: HashSet<PathBuf> = HashSet::new();
    for (path, violation) in findings {
        by_path.entry(path.clone()).or_default().push(violation);
        touched.insert(path);
    }
    // Overrides are idempotent; re-applying sorts the appended findings in.
    for path in touched {
        if let Some(list) = by_path.get_mut(&path) {
            *list = crate::apply_overrides(std::mem::take(list), overrides);
        }
    }
}

/// The project-wide `UnitsNotPlaced` pass (#1286): units of one part are
/// often split across sheets, so the per-sheet findings of the project's
/// sheets are replaced by one pass over those sheets, in path order. A loose
/// tab outside the project keeps its own per-sheet findings. Each list that
/// takes a finding is re-sorted once.
pub(super) fn add_project_units_not_placed(
    by_path: &mut ViolationsByPath,
    snapshots: &HashMap<PathBuf, SchematicSheet>,
    project_paths: &HashSet<PathBuf>,
    overrides: &HashMap<RuleKind, Severity>,
) {
    let is_units = |v: &Violation| v.builtin_kind() == Some(RuleKind::UnitsNotPlaced);
    for (path, list) in by_path.iter_mut() {
        if project_paths.contains(path) {
            list.retain(|v| !is_units(v));
        }
    }
    let mut sheets: Vec<(&PathBuf, &SchematicSheet)> = snapshots
        .iter()
        .filter(|(path, _)| project_paths.contains(*path))
        .collect();
    sheets.sort_by(|a, b| a.0.cmp(b.0));
    let found = crate::project_units_not_placed(&sheets);
    let filed = (found.into_iter()).map(|(path, violation)| (path.clone(), violation));
    file_findings(by_path, filed, overrides);
}

/// Move every child-space violation (e.g. `BadHierSheetPin` on a child's
/// hierarchical label) from the parent's list to the child sheet that owns the
/// coordinate, so its marker and panel entry land on the right canvas (#956).
/// A child that was not part of the run stays under the parent as a
/// non-locatable entry: it is reported, never drawn at a foreign coordinate.
/// Every list a finding is filed back into is re-sorted. Returns each
/// reference the resolution refused (a blank one aside), in the order met,
/// for the caller to say.
pub(super) fn refile_child_sheet_violations(
    by_path: &mut ViolationsByPath,
    overrides: &HashMap<RuleKind, Severity>,
) -> Vec<ChildReferenceRefusal> {
    let ran: HashSet<PathBuf> = by_path.keys().cloned().collect();
    let mut moved: Vec<(PathBuf, Violation)> = Vec::new();
    let mut refused = Vec::new();
    for (parent, list) in by_path.iter_mut() {
        let dir = parent.parent().unwrap_or_else(|| Path::new(""));
        let (child_space, kept): (Vec<_>, Vec<_>) = std::mem::take(list)
            .into_iter()
            .partition(|v| v.location_space == LocationSpace::ChildSheet);
        *list = kept;
        let mut resolve =
            |name: &str| match signex_net::assemble::resolve_child_reference(dir, name) {
                Ok(path) => Some(path),
                Err(ChildReferenceRefusal::Empty) => None,
                Err(refusal) => {
                    refused.push(refusal);
                    None
                }
            };
        for v in child_space {
            let owner = v
                .child_sheet
                .as_deref()
                .and_then(&mut resolve)
                .filter(|p| p != parent && ran.contains(p));
            match owner {
                Some(child) => moved.push((child, v.into_child_sheet_space())),
                None => moved.push((parent.clone(), v)),
            }
        }
    }
    file_findings(by_path, moved, overrides);
    refused
}

/// A duplicate-designator clash between descendant sheets is found by each
/// sheet that sees both sides (the rule already stops ancestors above the
/// lowest one). When a sub-sheet is reused under several parents, those
/// parents still all report the identical finding; keep it once per ERC run,
/// under the first sheet path in sort order so the result is stable (#998).
/// Identity is the owning sheet's resolved key, not the display text: two
/// copied channels with identical file names and positions are distinct
/// sheets and each keep their own finding.
pub(super) fn dedupe_descendant_clashes(by_path: &mut ViolationsByPath) {
    let is_clash = |v: &Violation| {
        v.rule == RuleKind::DuplicateRefDesignator && v.location_space == LocationSpace::ChildSheet
    };
    let mut paths: Vec<PathBuf> = by_path.keys().cloned().collect();
    paths.sort();
    let key_of = |v: &Violation| {
        (
            v.message.clone(),
            v.location.x.to_bits(),
            v.location.y.to_bits(),
            v.owner_sheet.clone(),
        )
    };
    // Only findings from earlier sheets count as already reported, so two
    // distinct clashes inside one sheet's own list are never merged.
    let mut reported: HashSet<(String, u64, u64, Option<signex_net::SheetKey>)> = HashSet::new();
    for path in paths {
        let Some(list) = by_path.get_mut(&path) else {
            continue;
        };
        list.retain(|v| !is_clash(v) || !reported.contains(&key_of(v)));
        reported.extend(list.iter().filter(|v| is_clash(v)).map(key_of));
    }
}
