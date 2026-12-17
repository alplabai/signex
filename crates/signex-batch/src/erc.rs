//! `erc <project.snxprj>`: the project ERC run without a window.
//!
//! The run is `signex_erc::run_project`, the function Run ERC calls, over the
//! sheets `project::load_sheets` read; the report is the `signex-output`
//! writer's. This file only joins them and decides the exit status.
//!
//! A placed image whose file is missing is reported as Run ERC reports it
//! (`images::missing_images_by_sheet`, over the same pure part, #3641). Known
//! gap against Run ERC: a project that stores no rule set is checked with the
//! built-in defaults, not this machine's preferences. Each sheet's layout is
//! measured by `signex_output::erc_layout`, as Run ERC measures it; its frame
//! templates are the project's and the built-ins, not an open library's, and
//! a sheet naming a template neither holds gets no border or title block.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_erc::{ErcConfig, Severity};
use signex_erc_dsl::project_file;
use signex_i18n::RenderTranslatable;
use signex_net::assemble::{ChildReferenceRefusal, project_graph, project_roots, sheet_key_with};
use signex_net::{ProjectGraph, ProjectRoot, naming_for_design};
use signex_output::context::erc_unchecked_lines;
use signex_output::{
    ErcReportExporter, ErcReportFormat, ErcReportOptions, ExportContext, Exporter, ProjectMetadata,
};
use signex_types::schematic::SchematicSheet;

use crate::args::{ErcArgs, ErcFormat, FailOn};
use crate::erc_report;
use crate::exit::ExitStatus;
use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};
use crate::gaps::{ERC_NOT_WHOLE, erc_left_out, status_with_gaps};
use crate::outcome::Outcome;
use crate::project::{Project, ProjectRead, SheetSet};

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;

/// Run `erc` over the project `args.project` names, as `read` read it.
pub(crate) fn run_erc(args: &ErcArgs, files: &dyn ProjectFiles, read: ProjectRead) -> Outcome {
    let (project, set) = match read {
        Ok(read) => read,
        Err(error) => return Outcome::usage(format!("cannot read the project: {error}")),
    };
    let mut notes = sheet_notes(&set, "ERC");
    if let Some(refusal) = unusable_sheets(&project, &set) {
        notes.push(refusal);
        return Outcome::usage_with(notes);
    }

    let said_before = notes.len();
    let report = project_report(files, &project, &set, &mut notes);
    let noted = notes.len() > said_before;
    // In the words the Export Job's Validate says them.
    notes.extend(erc_unchecked_lines(&[], &[], &report.stitch_issues));
    let left_out = erc_left_out(&set, &report, noted);
    let sheets = &set.assembled.sheets;
    let dir = project.dir.as_path();
    let data = &project.data;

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
    let gaps: &[&str] = if left_out { &[ERC_NOT_WHOLE] } else { &[] };
    let status = status_with_gaps(status, gaps, "ERC", &mut notes);
    deliver(args.out.as_deref(), bytes, status, notes, files)
}

/// The project ERC run over the sheets `set` holds, as Run ERC runs it: the
/// stored rules, else the built-in defaults. What the run says on the way is
/// added to `notes`. The caller has checked [`unusable_sheets`].
pub(crate) fn project_report(
    files: &dyn ProjectFiles,
    project: &Project,
    set: &SheetSet,
    notes: &mut Vec<String>,
) -> signex_erc::ProjectErcReport {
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

    let dsl_rules = load_dsl_rules(files, dir, notes);
    let (overrides, config, rule_notes) = rule_settings(project);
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
    let missing_images = crate::images::missing_images_by_sheet(files, dir, sheets);
    let layouts = erc_layouts(files, dir, sheets, notes);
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
        layouts,
        channel_naming: naming,
        net_waivers,
        violation_waivers,
    });
    for refusal in &report.refused_references {
        push_refusal(notes, refusal, "ERC");
    }
    for refusal in &set.refusals {
        push_refusal(notes, refusal, "ERC");
    }
    report
}

/// Each sheet's layout as drawn (#3665), by the helper Run ERC calls, its
/// frame read on the project's frame templates (`frames.rs`), else the
/// built-ins. A template neither holds (an open library's in the app, a
/// typo, a deleted file) is not guessed: that sheet has no border or title
/// block to check, and a note names the sheet and the id, once each, in path
/// order, so a CI run never skips those checks silently.
fn erc_layouts(
    files: &dyn ProjectFiles,
    dir: &Path,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    notes: &mut Vec<String>,
) -> HashMap<PathBuf, signex_erc::SheetLayout> {
    let frames = crate::frames::read_project_frames(files, dir, sheets, "ERC", notes);
    let mut unfound: Vec<(&PathBuf, &str)> = sheets
        .iter()
        .filter(|(_, sheet)| frames.known_for_sheet(sheet).is_none())
        .filter_map(|(path, sheet)| Some((path, sheet.page_template.as_deref()?)))
        .collect();
    unfound.sort();
    notes.extend(unfound.into_iter().map(|(path, id)| {
        format!(
            "ERC: sheet {} names frame template '{id}', which batch cannot find; \
             its border and title-block checks were skipped",
            path.display()
        )
    }));
    let known = |sheet: &SchematicSheet| frames.known_for_sheet(sheet);
    signex_output::erc_layout::sheet_layouts(sheets, &known)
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
    let mut notes = unread_sheet_notes(set, label);
    for path in &set.bodies_pending {
        notes.push(format!(
            "{label}: sheet {} waits for symbol bodies its project does not hold; its parts are read as missing bodies",
            path.display()
        ));
    }
    notes
}

/// Lines for the sheets the walk did not read: unparseable, absent and
/// refused, each led by `label`. A sheet waiting for symbol bodies was read,
/// so it has no line here, as the app's ERC report has none for it.
pub(crate) fn unread_sheet_notes(set: &SheetSet, label: &str) -> Vec<String> {
    let mut notes = Vec::new();
    for (path, why) in &set.assembled.failed {
        notes.push(format!("{label}: sheet {} {why}", path.display()));
    }
    for path in &set.assembled.absent {
        notes.push(format!("{label}: sheet {} was not found", path.display()));
    }
    notes.extend(refused_page_notes(set, label));
    notes
}

/// Lines for the declared pages the project refused, each led by `label`:
/// not read, like an absent page, and the run goes on without them (#3638).
pub(crate) fn refused_page_notes(set: &SheetSet, label: &str) -> Vec<String> {
    (set.refused_pages.iter())
        .map(|refusal| format!("{label}: {refusal}; it was not read"))
        .collect()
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
    // The first name that is there; a file that fails to read, or that is a
    // link leading out of the project (never followed, #3649), is a note, not
    // a reason to try the next name.
    let found = project_file::locate(dir, |path| {
        if files.escapes_through_symlink(dir, path) {
            return Some(None);
        }
        match files.read_capped(path, MAX_FILE_BYTES) {
            Err(FileError::NotFound) => None,
            read => Some(Some(read)),
        }
    });
    let Some((path, read)) = found else {
        return Vec::new();
    };
    let Some(read) = read else {
        notes.push(format!(
            "ERC DSL: {} leads out of the project; not read",
            path.display()
        ));
        return Vec::new();
    };
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(why) => {
            notes.push(project_file::read_failure(&path, why));
            return Vec::new();
        }
    };
    let Ok(source) = String::from_utf8(bytes) else {
        notes.push(format!("ERC DSL: {} is not UTF-8 text", path.display()));
        return Vec::new();
    };
    match project_file::compile(&source) {
        Ok(rules) => rules,
        // The user's rules are not running: say so.
        Err(lines) => {
            notes.extend(lines);
            Vec::new()
        }
    }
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
    let Some(rules) = data.rules.as_ref() else {
        let mut notes = Vec::new();
        if data.has_unreadable_rules() {
            // The note `signex-cli` gives a run that named no profile (#3648).
            notes.push(signex_erc::rule_source::unreadable_rules_hermetic().render_en_us());
        }
        let config = signex_erc::project_rules::config_for(Some(data), &HashMap::new());
        return (HashMap::new(), config, notes);
    };
    let resolved = signex_erc::project_rules::resolve(&rules.erc);
    let notes = (resolved.unrecognised.iter())
        .map(|entry| {
            format!("ERC: the project's rules hold `{entry}`, which this build does not know")
        })
        .collect();
    let config = signex_erc::project_rules::config_for(Some(data), &resolved.pin_matrix);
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
