//! The project ERC run (#1304): every sheet of a project checked the way Run
//! ERC checks it, the project-wide passes, the severity overrides and the
//! waivers, with a summary a headless caller can gate on.
//!
//! Pure: the caller reads the files, assembles the project
//! ([`signex_net::assemble`]), checks which images exist, parses the
//! `erc.dsl` rules and hands them in. The GUI and the batch CLI both call
//! [`run_project`], so they find the same violations.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::{AssembledGraph, ChildReferenceRefusal};
use signex_net::{ProjectRoot, StitchIssue};
use signex_types::path_key::CaseFold;
use signex_types::project::{ChannelNaming, ErcWaiver, SheetRule, SheetRuleScope};
use signex_types::schematic::SchematicSheet;

use crate::{ErcConfig, ErcContext, HierarchyMemo, RuleKind, Severity, SheetLayout, Violation};

mod passes;

#[cfg(test)]
mod net_names_tests;
#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;

/// Findings by the file path of the sheet they are filed under.
pub type ViolationsByPath = HashMap<PathBuf, Vec<Violation>>;

/// The findings a net waiver hid, in sheet path order: the sheet, the finding
/// and the (rule id, net) waiver.
pub type NetWaived = Vec<(PathBuf, Violation, (String, String))>;

/// A finding a per-finding waiver hid, with the waiver that hid it.
#[derive(Debug, Clone)]
pub struct WaivedFinding {
    pub path: PathBuf,
    pub violation: Violation,
    pub waiver: ErcWaiver,
}

/// What [`run_project`] checks, as plain data the caller has read.
pub struct ProjectErcInput<'a> {
    /// Every sheet to check by file path: the project's sheets, plus loose
    /// sheets (open tabs) from elsewhere, which are checked on their own.
    pub sheets: &'a HashMap<PathBuf, SchematicSheet>,
    /// The paths in `sheets` that are the project's own; the project-wide
    /// passes span these only.
    pub project_paths: &'a HashSet<PathBuf>,
    /// The project's sheets keyed for the stitcher
    /// ([`signex_net::assemble::project_graph`]).
    pub graph: &'a AssembledGraph,
    /// The netlist roots ([`signex_net::assemble::project_roots`]); empty
    /// without a project root, which skips the project netlist passes.
    pub roots: &'a [ProjectRoot],
    /// The base every sheet key is relative to.
    pub base_dir: Option<&'a Path>,
    /// The project's key rules.
    pub fold: CaseFold,
    /// The project's compiled `erc.dsl` rules; empty for none.
    pub dsl_rules: &'a [crate::engine::EvalFn],
    pub config: &'a ErcConfig,
    /// Per-rule severity overrides of the rule profile.
    pub overrides: &'a HashMap<RuleKind, Severity>,
    /// Per sheet path: the (image, path) pairs it names and cannot show.
    pub missing_images: &'a HashMap<PathBuf, BTreeSet<(String, String)>>,
    /// Per sheet path: its layout as drawn (#3665), from
    /// `signex_output::erc_layout::sheet_layouts`; a sheet with none is
    /// checked with an empty layout. Taken by value: each sheet's layout
    /// moves into its context, uncopied.
    pub layouts: HashMap<PathBuf, SheetLayout>,
    /// The saved channel naming; `None` when it cannot be read and the
    /// design has a channel, so no finding claims an exported net name.
    pub channel_naming: Option<&'a ChannelNaming>,
    /// The project's net waivers (#1581).
    pub net_waivers: &'a crate::waivers::NetWaivers,
    /// The project's per-finding waivers (#1285).
    pub violation_waivers: &'a [ErcWaiver],
}

/// How many findings of each severity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeverityCounts {
    pub error: usize,
    pub warning: usize,
    pub info: usize,
}

impl SeverityCounts {
    fn count(&mut self, severity: Severity) {
        match severity {
            Severity::Error => self.error += 1,
            Severity::Warning => self.warning += 1,
            Severity::Info => self.info += 1,
            Severity::Off => {}
        }
    }

    fn of<'a>(findings: impl IntoIterator<Item = &'a Violation>) -> Self {
        let mut counts = Self::default();
        for v in findings {
            counts.count(v.severity);
        }
        counts
    }

    /// Whether any finding is at `threshold` or more severe. `Off` is never
    /// reached.
    pub fn reaches(&self, threshold: Severity) -> bool {
        match threshold {
            Severity::Error => self.error > 0,
            Severity::Warning => self.error + self.warning > 0,
            Severity::Info => self.error + self.warning + self.info > 0,
            Severity::Off => false,
        }
    }
}

/// The findings a run left standing and the ones a waiver hid.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ErcSummary {
    pub unwaived: SeverityCounts,
    /// Per-finding and net waivers together.
    pub waived: SeverityCounts,
}

/// What [`run_project`] found.
#[derive(Debug)]
pub struct ProjectErcReport {
    /// The findings no waiver hid, by sheet path, each list sorted.
    pub by_path: ViolationsByPath,
    /// Findings a per-finding waiver hid (#1285).
    pub waived_findings: Vec<WaivedFinding>,
    /// (rule id, objects) of waivers whose finding came back because an
    /// involved object changed.
    pub lapsed_waivers: BTreeSet<(String, Vec<String>)>,
    /// Findings a net waiver hid (#1581).
    pub net_waived: NetWaived,
    /// Findings each waived (rule id, net) pair hid.
    pub waived_hidden: BTreeMap<(String, String), usize>,
    /// Child references a child-space finding named that resolve outside
    /// their parent's folder, in the order met; the caller says them.
    pub refused_references: Vec<ChildReferenceRefusal>,
    /// The issues the stitcher reported for the graph the run checked, for
    /// the caller's check report (#3920).
    pub stitch_issues: Vec<StitchIssue>,
    /// How many sheets, symbols and nets the run checked, in that order (#85).
    pub checked: [usize; 3],
    /// How many sheet contexts the run projected (#998).
    pub projected_sheets: usize,
    pub summary: ErcSummary,
}

impl ProjectErcReport {
    /// Whether an unwaived finding is at `threshold` or more severe.
    pub fn fails(&self, threshold: Severity) -> bool {
        self.summary.unwaived.reaches(threshold)
    }
}

/// The context one sheet of a project run is checked in: its hierarchy
/// through `memo` (what `run_with_project_memoised` checks) and its
/// `layout`, if the caller measured one. The sheet the graph holds under
/// `key` (read from `path`, the collision winner) shares the context it was
/// projected as under a parent; any other is projected on its own.
fn sheet_context(
    memo: &mut HierarchyMemo,
    path: &Path,
    snapshot: &SchematicSheet,
    key: &signex_net::SheetKey,
    graph: &AssembledGraph,
    layout: Option<SheetLayout>,
) -> ErcContext {
    let shared = (graph.paths.get(key).map(PathBuf::as_path) == Some(path))
        .then(|| memo.shared_context_for(key, &graph.resolved, &graph.sheets))
        .flatten();
    let mut ctx = shared
        .unwrap_or_else(|| memo.context_for(snapshot, Some(key), &graph.resolved, &graph.sheets));
    if let Some(layout) = layout {
        ctx.layout = layout;
    }
    ctx
}

/// Check every sheet of `input` in the project's context, then run the
/// project-wide passes and apply the overrides and waivers.
pub fn run_project(input: ProjectErcInput<'_>) -> ProjectErcReport {
    let ProjectErcInput {
        sheets,
        project_paths,
        graph,
        roots,
        base_dir,
        fold,
        dsl_rules,
        config,
        overrides,
        missing_images,
        mut layouts,
        channel_naming,
        net_waivers,
        violation_waivers,
    } = input;
    // The net names a timing lane may link to past its own sheet (#3522),
    // by the builder the app's Lanes and nets reads; none without a diagram.
    let has_diagram = (sheets.values()).any(|s| s.timing_diagrams().next().is_some());
    let lane_nets = if has_diagram {
        signex_net::project_lane_nets(project_paths.iter().filter_map(|p| sheets.get(p)))
    } else {
        Vec::new()
    };
    let run_config = (config.clone()).with_project_net_names(std::sync::Arc::new(lane_nets));
    let mut by_path: ViolationsByPath = HashMap::new();
    // One memo for the whole run: a sheet reached from several parents (or
    // from several sheets' runs) is projected once (#998).
    let mut hierarchy_memo = HierarchyMemo::new();
    for (path, snapshot) in sheets {
        let missing = missing_images.get(path);
        // A loose sheet (an open tab outside the project) takes no sheet rule.
        let sheet_rule = (project_paths.contains(path))
            .then(|| sheet_rule_of(&run_config, snapshot))
            .flatten();
        let sheet_config;
        let config = if missing.is_none() && sheet_rule.is_none() {
            &run_config
        } else {
            sheet_config = (run_config.clone())
                .with_missing_images(missing.cloned().unwrap_or_default())
                .with_sheet_rule(sheet_rule);
            &sheet_config
        };
        let key = signex_net::assemble::sheet_key_with(path, base_dir, fold);
        let ctx = sheet_context(
            &mut hierarchy_memo,
            path,
            snapshot,
            &key,
            graph,
            // Each path is checked once, so its layout moves out.
            layouts.remove(path),
        );
        let raw = crate::into_violations(crate::engine::run_all_with_dsl_and_config(
            &ctx, dsl_rules, config,
        ));
        by_path.insert(path.clone(), crate::apply_overrides(raw, overrides));
    }

    // Without the saved naming a channel net's exported name is unknown, so
    // the sheets keep their own findings, which claim no exported name.
    if let Some(naming) = channel_naming {
        passes::add_project_net_names(
            &mut by_path,
            graph,
            roots,
            base_dir,
            fold,
            overrides,
            naming,
        );
        passes::add_project_class_conflicts(
            &mut by_path,
            graph,
            roots,
            base_dir,
            fold,
            overrides,
            naming,
        );
    }
    // A net's policy (#3666) needs no exported name, only its names.
    let default_naming = ChannelNaming::default();
    passes::add_project_net_policies(
        &mut by_path,
        graph,
        roots,
        overrides,
        channel_naming.unwrap_or(&default_naming),
        config,
    );
    passes::add_project_local_labels(&mut by_path, graph, roots, overrides);
    passes::add_project_global_harness_ports(&mut by_path, graph, roots, overrides);
    passes::add_project_units_not_placed(&mut by_path, sheets, project_paths, overrides);
    let refused_references = passes::refile_child_sheet_violations(&mut by_path, overrides);
    passes::dedupe_descendant_clashes(&mut by_path);

    let (waived_findings, lapsed_waivers) =
        passes::apply_violation_waivers(&mut by_path, sheets, violation_waivers);

    // Last, so every pass above (including the project-wide net-name pass)
    // is waivable. Hidden findings are counted, not lost: the panel lists
    // the waivers and offers to restore them.
    let net_waived = passes::split_net_waived(&mut by_path, sheets, net_waivers);
    let mut waived_hidden = BTreeMap::new();
    for (_, _, key) in &net_waived {
        *waived_hidden.entry(key.clone()).or_default() += 1;
    }

    // A name never changes how many nets there are.
    let counted_with = channel_naming.unwrap_or(&default_naming);
    let checked = passes::checked_counts(sheets, graph, roots, counted_with);
    let summary = ErcSummary {
        unwaived: SeverityCounts::of(by_path.values().flatten()),
        waived: SeverityCounts::of(
            (waived_findings.iter().map(|w| &w.violation))
                .chain(net_waived.iter().map(|(_, v, _)| v)),
        ),
    };
    ProjectErcReport {
        by_path,
        waived_findings,
        lapsed_waivers,
        net_waived,
        waived_hidden,
        refused_references,
        stitch_issues: graph.issues.clone(),
        checked,
        projected_sheets: hierarchy_memo.projected_count(),
        summary,
    }
}

/// The sheet rule a project sheet is checked with (#3666): its template's,
/// else its paper size's (the size's name, whatever its orientation), else
/// the `other` rule (`LayoutRules::sheet_rule_for`).
fn sheet_rule_of(config: &ErcConfig, sheet: &SchematicSheet) -> Option<SheetRule> {
    let rules = config.layout_rules.as_ref()?;
    let size = SheetRuleScope::size_token(&sheet.paper_size);
    (rules.sheet_rule_for(sheet.page_template.as_deref(), &size)).cloned()
}
