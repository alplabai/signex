//! `erc <project.snxprj>`: the project ERC run without a window.
//!
//! The run is `signex_erc::run_project`, the function Run ERC calls, over the
//! sheets `project::load_sheets` read; the report is the `signex-output`
//! writer's. This file only joins them and decides the exit status.
//!
//! Known gaps against Run ERC: a missing image file is not reported (the
//! check lives in the app), and a project that stores no rule set is checked
//! with the built-in defaults, not this machine's preferences.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_erc::{ErcConfig, Severity};
use signex_net::assemble::{ChildReferenceRefusal, project_graph, project_roots, sheet_key_with};
use signex_net::{ProjectGraph, ProjectRoot, naming_for_design};
use signex_output::{
    ErcReportExporter, ErcReportFormat, ErcReportOptions, ExportContext, Exporter, ProjectMetadata,
};

use crate::args::{ErcArgs, ErcFormat, FailOn};
use crate::erc_report;
use crate::exit::ExitStatus;
use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};
use crate::outcome::Outcome;
use crate::project::{Project, SheetSet, load_project, load_sheets};

#[cfg(test)]
mod tests;

/// The names the project's own ERC rules may be saved under, first found
/// wins (as Run ERC looks).
const DSL_FILES: [&str; 2] = ["erc.dsl", "signex.erc.dsl"];

/// Run `erc` over the project `args.project` names.
pub(crate) fn run_erc(args: &ErcArgs, files: &dyn ProjectFiles) -> Outcome {
    let project = match load_project(files, &args.project) {
        Ok(project) => project,
        Err(error) => return Outcome::usage(format!("cannot read the project: {error}")),
    };
    let set = load_sheets(files, &project);
    let mut notes = sheet_notes(&set, "ERC");
    if let Some(refusal) = unusable_sheets(&project, &set) {
        notes.push(refusal);
        return Outcome::usage_with(notes);
    }

    let sheets = &set.assembled.sheets;
    let dir = project.dir.as_path();
    let fold = project.fold;
    let graph = project_graph(
        sheets,
        Some(dir),
        Some(project.root.as_path()),
        fold,
        |_| {},
    );
    let root_key = sheet_key_with(&project.root, Some(dir), fold);
    // No root that assembled, no project netlist (and so no net-name passes).
    let roots: Vec<ProjectRoot> = if graph.sheets.contains_key(&root_key) {
        project_roots(
            root_key,
            &set.assembled.pages_outside_the_hierarchy,
            &graph,
            Some(dir),
            fold,
        )
    } else {
        Vec::new()
    };
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();

    let dsl_rules = load_dsl_rules(files, dir, &mut notes);
    let (overrides, config, rule_notes) = rule_settings(&project);
    notes.extend(rule_notes);
    let data = &project.data;
    let naming_unreadable = data.has_unreadable_schematic_design();
    let naming = naming_for_design(
        &data.schematic_design.channel_naming,
        naming_unreadable,
        &ProjectGraph {
            sheets: &graph.sheets,
            resolved: &graph.resolved,
            roots: &roots,
        },
    );
    if naming.is_none() {
        notes.push(
            "ERC: the project's saved channel naming cannot be read, so no finding names an exported net"
                .to_string(),
        );
    }
    let no_waivers = signex_erc::waivers::NetWaivers::new();
    let net_waivers = data
        .rules
        .as_ref()
        .map_or(&no_waivers, |r| &r.erc_net_waivers);
    let violation_waivers = data.rules.as_ref().map_or(&[][..], |r| &r.erc_waivers[..]);
    let missing_images = HashMap::<PathBuf, BTreeSet<(String, String)>>::new();
    let report = signex_erc::run_project(signex_erc::ProjectErcInput {
        sheets,
        project_paths: &project_paths,
        graph: &graph,
        roots: &roots,
        base_dir: Some(dir),
        fold,
        dsl_rules: &dsl_rules,
        config: &config,
        overrides: &overrides,
        missing_images: &missing_images,
        channel_naming: naming,
        net_waivers,
        violation_waivers,
    });
    for refusal in &report.refused_references {
        push_refusal(&mut notes, refusal, "ERC");
    }
    for refusal in &set.refusals {
        push_refusal(&mut notes, refusal, "ERC");
    }

    let options = ErcReportOptions {
        format: match args.format {
            ErcFormat::Text => ErcReportFormat::Text,
            ErcFormat::Json => ErcReportFormat::Json,
        },
        violations: Some(erc_report::rows(&report, sheets, dir)),
        rule_set: Some(erc_report::rule_set(data)),
        waivers: erc_report::waivers(data, &report),
        ..ErcReportOptions::default()
    };
    let bytes = match ErcReportExporter.export(&no_context(), &options) {
        Ok(output) => output.bytes,
        Err(error) => {
            notes.push(format!("ERC report: {error}"));
            return Outcome::usage_with(notes);
        }
    };
    let threshold = match args.fail_on {
        FailOn::Error => Severity::Error,
        FailOn::Warning => Severity::Warning,
    };
    let status = if report.fails(threshold) {
        ExitStatus::Failed
    } else {
        ExitStatus::Clean
    };
    deliver(args.out.as_deref(), bytes, status, notes, files)
}

/// The context the ERC report writer is handed: it formats the rows it is
/// given and reads nothing from the context.
fn no_context() -> ExportContext {
    ExportContext {
        sheets: Vec::new(),
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    }
}

/// The report to `--out` through the port, or to standard output.
pub(crate) fn deliver(
    out: Option<&Path>,
    bytes: Vec<u8>,
    status: ExitStatus,
    mut notes: Vec<String>,
    files: &dyn ProjectFiles,
) -> Outcome {
    let Some(out) = out else {
        return Outcome {
            status,
            stdout: bytes,
            stderr: notes,
        };
    };
    let written = files
        .absolute(out)
        .and_then(|target| files.write_atomic(&target, &bytes).map(|()| target));
    match written {
        Ok(_) => Outcome {
            status,
            stdout: Vec::new(),
            stderr: notes,
        },
        Err(why) => {
            notes.push(format!("cannot write {}: {why}", out.display()));
            Outcome::usage_with(notes)
        }
    }
}

/// Lines for the sheets the walk could not use: unparseable, absent, and
/// still waiting for their symbol bodies, each line led by `label` (`ERC`,
/// `BOM`, ...).
pub(crate) fn sheet_notes(set: &SheetSet, label: &str) -> Vec<String> {
    let mut notes = Vec::new();
    for (path, why) in &set.assembled.failed {
        notes.push(format!("{label}: sheet {} {why}", path.display()));
    }
    for path in &set.assembled.absent {
        notes.push(format!("{label}: sheet {} was not found", path.display()));
    }
    for path in &set.bodies_pending {
        notes.push(format!(
            "{label}: sheet {} waits for symbol bodies its project does not hold; its parts are read as missing bodies",
            path.display()
        ));
    }
    notes
}

/// Why the run cannot be trusted to have checked the whole project, when it
/// cannot: a sheet that is there and cannot be used (a pass on it would be
/// false), or no root sheet. A page or child that is merely absent is a
/// finding of the run, not a reason to stop.
pub(crate) fn unusable_sheets(project: &Project, set: &SheetSet) -> Option<String> {
    if !set.assembled.failed.is_empty() {
        return Some(format!(
            "{} sheet(s) could not be used, so the project was not checked",
            set.assembled.failed.len()
        ));
    }
    if !set.assembled.sheets.contains_key(&project.root) {
        return Some(format!(
            "the root sheet {} was not found, so the project was not checked",
            project.root.display()
        ));
    }
    None
}

/// The project's `erc.dsl` rules, compiled; a file that cannot be read or
/// compiled is a note and the run goes on without its rules.
fn load_dsl_rules(
    files: &dyn ProjectFiles,
    dir: &Path,
    notes: &mut Vec<String>,
) -> Vec<signex_erc::engine::EvalFn> {
    for name in DSL_FILES {
        let path = dir.join(name);
        let bytes = match files.read_capped(&path, MAX_FILE_BYTES) {
            Ok(bytes) => bytes,
            Err(FileError::NotFound) => continue,
            Err(why) => {
                notes.push(format!("ERC DSL: failed to read {}: {why}", path.display()));
                return Vec::new();
            }
        };
        let Ok(source) = String::from_utf8(bytes) else {
            notes.push(format!("ERC DSL: {} is not UTF-8 text", path.display()));
            return Vec::new();
        };
        return match signex_erc_dsl::parse_validate_compile_to_eval_fns(&source) {
            Ok(rules) => rules,
            // The user's rules are not running: say so.
            Err(errors) => {
                notes.extend(errors.into_iter().map(|e| format!("ERC DSL: {e}")));
                Vec::new()
            }
        };
    }
    Vec::new()
}

/// The severity overrides and pin matrix the project stores, and a note for
/// each entry this build could not map.
fn rule_settings(
    project: &Project,
) -> (
    HashMap<signex_erc::RuleKind, Severity>,
    ErcConfig,
    Vec<String>,
) {
    let data = &project.data;
    let harness = data.schematic_design.harness_definitions.as_slice();
    let Some(rules) = data.rules.as_ref() else {
        let mut notes = Vec::new();
        if data.has_unreadable_rules() {
            notes.push(
                "ERC: the project's rules cannot be read; the built-in rules are used".to_string(),
            );
        }
        let config = ErcConfig::default().with_harness_definitions(harness);
        return (HashMap::new(), config, notes);
    };
    let resolved = signex_erc::project_rules::resolve(&rules.erc);
    let notes = (resolved.unrecognised.iter())
        .map(|entry| {
            format!("ERC: the project's rules hold `{entry}`, which this build does not know")
        })
        .collect();
    let config = ErcConfig::with_pin_matrix_overrides(&resolved.pin_matrix)
        .with_harness_definitions(harness);
    (resolved.severity, config, notes)
}

/// One line per refused child reference, once each, to the notes, led by
/// `label`.
pub(crate) fn push_refusal(notes: &mut Vec<String>, refusal: &ChildReferenceRefusal, label: &str) {
    let ChildReferenceRefusal::Escapes {
        reference,
        resolved,
        root,
    } = refusal
    else {
        return;
    };
    let line = format!(
        "{label}: child sheet '{reference}' resolves to {} which escapes {}; it was not followed",
        resolved.display(),
        root.display()
    );
    if !notes.contains(&line) {
        notes.push(line);
    }
}
