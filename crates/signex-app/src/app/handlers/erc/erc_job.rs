//! The ERC run as a pure, blocking job: everything that reads the disk or
//! walks the project graph, with no borrow of the live `Signex` state, so
//! `handle_run_erc` can hand it to `spawn_blocking` instead of running it on
//! the UI thread (#111).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use crate::app::core::checks::erc::ErcRunOutcome;
use crate::app::project_sheets::{self, OpenSheets};

/// Everything the job needs, captured from `update` as plain owned data.
pub(super) struct ErcRunInputs {
    /// Snapshot of every open engine's document.
    pub open: OpenSheets,
    /// Open tabs that have an engine.
    pub tab_paths: Vec<PathBuf>,
    /// Declared pages of the owning project.
    pub pages: Vec<PathBuf>,
    /// The netlist root; `None` when there is no active document.
    pub root: Option<PathBuf>,
    pub project_dir: Option<PathBuf>,
    pub overrides: HashMap<signex_erc::RuleKind, signex_erc::Severity>,
    /// Identity of the rule set `overrides`/`config` came from, carried to the
    /// outcome so the report header names the set that produced the rows.
    pub rule_set: signex_output::ErcReportRuleSet,
    pub config: signex_erc::ErcConfig,
    /// The project's net waivers (#1581); empty without stored rules.
    pub net_waivers: signex_erc::waivers::NetWaivers,
    /// The project's per-finding waivers (#1285); empty without stored rules.
    pub violation_waivers: Vec<signex_types::project::ErcWaiver>,
    /// The project's saved channel naming; the default without a project.
    pub channel_naming: crate::app::saved_channel_naming::SavedChannelNaming,
    /// The owning project's key rules, chosen once by whoever picked the project.
    pub fold: crate::app::state::scope::CaseFold,
    /// Each open sheet's image root and the picks a save will copy (#1116,
    /// #3249): a waiting pick is not missing in its own root.
    pub images: crate::app::images::ErcImages,
    /// The frame templates the sheets draw with (#3510), for the layout
    /// checks' border and title block (#3665).
    pub templates: crate::app::sheet_templates::TemplateSet,
}

pub use signex_erc::project_run::NetWaived;

pub(super) fn run_erc_job(inputs: ErcRunInputs) -> ErcRunOutcome {
    run_job(inputs, true, None).0
}

/// The run `check_erc` makes (#2199): [`run_erc_job`] raising no Messages
/// line (what Run ERC would say there is in the outcome's `warnings`), with
/// the findings a net waiver hid kept. With `confine`, the project folder, a
/// file is read from disk only as a headless query may read it
/// (`document_ids::confined_read`); one that is not is in `warnings`.
pub(super) fn run_erc_check_job(
    inputs: ErcRunInputs,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> (ErcRunOutcome, NetWaived) {
    run_job(inputs, false, confine)
}

/// The sheets of the open tabs as the run reads them: each engine's document.
pub(super) fn open_tab_sheets(inputs: &ErcRunInputs) -> HashMap<PathBuf, SchematicSheet> {
    inputs
        .tab_paths
        .iter()
        .filter_map(|p| inputs.open.get(p).map(|s| (p.clone(), s.clone())))
        .collect()
}

/// Each sheet's layout as drawn (#3665), by the helper `signex-batch erc`
/// calls, its frame read on the template it draws with on screen: a
/// library's too, and the standard one for an id nothing holds.
fn erc_layouts(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    templates: &crate::app::sheet_templates::TemplateSet,
) -> HashMap<PathBuf, signex_erc::SheetLayout> {
    let drawn = |sheet: &SchematicSheet| Some(templates.for_sheet(sheet));
    signex_output::erc_layout::sheet_layouts(sheets, &drawn)
}

/// `logged`: a refused child reference is said in Messages as it is met;
/// otherwise it is a warning of the outcome.
fn run_job(
    inputs: ErcRunInputs,
    logged: bool,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> (ErcRunOutcome, NetWaived) {
    let inputs_rule_set = inputs.rule_set.clone();
    let mut warnings = Vec::new();
    let mut infos = Vec::new();
    let may_read = |path: &Path| {
        confine.map_or(Ok(()), |dir| {
            crate::app::document_ids::confined_read(dir, path)
        })
    };
    let dsl_eval_fns = load_project_dsl_eval_fns(
        inputs.project_dir.as_deref(),
        &may_read,
        &mut infos,
        &mut warnings,
    );

    let mut snapshots = open_tab_sheets(&inputs);

    // The project itself, from the one assembler the export and the cached
    // canvas netlist also use (#406).
    let sheet_guard = |path: &Path| may_read(path).map_err(|why| format!("is not read: {why}"));
    let project_set = match &inputs.root {
        Some(root) if logged => project_sheets::assemble_project_sheets_from(
            &inputs.open,
            &inputs.pages,
            root,
            inputs.fold,
        ),
        Some(root) => project_sheets::assemble_project_sheets_guarded_from(
            &inputs.open,
            &inputs.pages,
            root,
            inputs.fold,
            &sheet_guard,
        ),
        None => project_sheets::ProjectSheetSet::empty(),
    };
    for (path, why) in &project_set.unreadable {
        warnings.push(format!("ERC: sheet {} {why}", path.display()));
    }
    if !logged {
        warnings.extend(refused_reference_lines(&project_set));
    }
    let base_dir = inputs.project_dir.clone().or_else(|| {
        project_set
            .root
            .as_ref()
            .and_then(|r| r.parent().map(PathBuf::from))
    });
    // Built exactly as the export builds it, so a key collision keeps the
    // same sheet. ERC still reports on every sheet, reached or not.
    let fold = project_set.fold;
    let stitch = if logged {
        project_sheets::project_graph_with
    } else {
        project_sheets::project_graph_quiet
    };
    let graph = stitch(
        &project_set.sheets,
        base_dir.as_deref(),
        project_set.root.as_deref(),
        fold,
    );
    warnings.extend(
        graph
            .issues
            .iter()
            .map(project_sheets::stitch_issue_message),
    );

    // The export's own roots (the netlist root plus the declared pages its
    // hierarchy never reaches), so "the netlist uses 'X'" is what the export
    // writes. No root, or one that did not assemble: no project netlist.
    let roots = project_set
        .root
        .as_ref()
        .map(|r| project_sheets::sheet_key_with(r, base_dir.as_deref(), fold))
        .filter(|key| graph.sheets.contains_key(key))
        .map(|key| {
            project_sheets::project_roots(key, &project_set, &graph, base_dir.as_deref(), fold)
        })
        .unwrap_or_default();

    // Loose open tabs are on screen, so their violations are wanted too.
    // The project's own sheets, for the project-wide passes; loose tabs from
    // elsewhere are checked on their own.
    let project_paths: std::collections::HashSet<PathBuf> =
        project_set.sheets.keys().cloned().collect();
    for (path, sheet) in project_set.sheets {
        snapshots.entry(path).or_insert(sheet);
    }

    // The image files each sheet names and cannot show (#1116), read here,
    // each against its own sheet's folder or project (#3249).
    let missing_images = crate::app::images::missing_images_by_sheet(
        inputs.project_dir.as_deref(),
        &project_paths,
        &snapshots,
        &inputs.images,
    );
    // Without the saved naming a channel net's exported name is unknown, so
    // the sheets keep their own findings, which claim no exported name.
    let naming = inputs.channel_naming.for_design(&signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots: &roots,
    });
    if let Err(refused) = naming {
        warnings.push(format!("ERC: {refused}"));
    }
    let layouts = erc_layouts(&snapshots, &inputs.templates);
    let report = signex_erc::run_project(signex_erc::ProjectErcInput {
        sheets: &snapshots,
        project_paths: &project_paths,
        graph: &graph,
        roots: &roots,
        base_dir: base_dir.as_deref(),
        fold,
        dsl_rules: dsl_eval_fns.as_deref().unwrap_or(&[]),
        config: &inputs.config,
        overrides: &inputs.overrides,
        missing_images: &missing_images,
        layouts,
        channel_naming: naming.ok(),
        net_waivers: &inputs.net_waivers,
        violation_waivers: &inputs.violation_waivers,
    });
    // Run ERC says a refused child reference in Messages as it is met; a
    // check reports it once as a warning of the outcome.
    for refusal in &report.refused_references {
        if logged {
            project_sheets::log_refusal(refusal);
        } else if let Some(line) = project_sheets::refusal_message(refusal)
            && !warnings.contains(&line)
        {
            warnings.push(line);
        }
    }

    let page_frames = snapshots
        .iter()
        .map(|(path, sheet)| {
            let height = signex_types::schematic::paper_height_mm(&sheet.paper_size);
            (path.clone(), (sheet.page.origin, height))
        })
        .collect();
    let total: usize = report.by_path.values().map(Vec::len).sum();
    infos.push(format!(
        "ERC: {total} total violations across {} sheet(s)",
        report.by_path.len()
    ));
    let outcome = ErcRunOutcome {
        by_path: report.by_path,
        warnings,
        infos,
        rule_set: inputs_rule_set,
        waived_hidden: report.waived_hidden,
        waived_findings: report.waived_findings,
        lapsed_waivers: report.lapsed_waivers,
        page_frames,
        checked: report.checked,
    };
    (outcome, report.net_waived)
}

/// What Run ERC says in Messages for each child reference the walk refused
/// (`project_sheets::log_refusal`), once each.
fn refused_reference_lines(set: &project_sheets::ProjectSheetSet) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for refused in &set.refused {
        let dir = refused.parent.parent().unwrap_or_else(|| Path::new(""));
        let Err(refusal) = project_sheets::resolve_child_reference_quiet(dir, &refused.reference)
        else {
            continue;
        };
        if let Some(line) = project_sheets::refusal_message(&refusal)
            && !lines.contains(&line)
        {
            lines.push(line);
        }
    }
    lines
}

/// The project's DSL rules; `may_read` refuses a file a headless check may
/// not read (always allows for Run ERC).
fn load_project_dsl_eval_fns(
    project_root: Option<&Path>,
    may_read: &dyn Fn(&Path) -> Result<(), String>,
    infos: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> Option<Vec<signex_erc::engine::EvalFn>> {
    let project_root = project_root?;
    let dsl_path = signex_erc_dsl::project_file::DSL_FILES
        .iter()
        .map(|name| project_root.join(name))
        .find(|p| p.exists())?;
    if let Err(why) = may_read(&dsl_path) {
        warnings.push(format!("ERC DSL: {why}"));
        return None;
    }

    let src = match std::fs::read_to_string(&dsl_path) {
        Ok(src) => src,
        Err(e) => {
            warnings.push(signex_erc_dsl::project_file::read_failure(&dsl_path, e));
            return None;
        }
    };
    match signex_erc_dsl::project_file::compile(&src) {
        Ok(eval_fns) => {
            infos.push(format!(
                "ERC DSL: loaded {} compiled rule(s) from {}",
                eval_fns.len(),
                dsl_path.display()
            ));
            Some(eval_fns)
        }
        // Warning: the user's rules are not running.
        Err(errors) => {
            warnings.extend(errors);
            None
        }
    }
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
