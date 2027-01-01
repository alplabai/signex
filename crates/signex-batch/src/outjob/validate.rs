//! Validate, the first step of a profile's run: ERC over the project, DRC over
//! its board when the run makes a board output, and the BOM checks of the BOM
//! outputs, in the order and shape of the app's `ChecksJob::run`.
//!
//! The ERC is the one `signex-batch erc` runs (`erc::project_report`): the
//! project's stored rules, else the built-in defaults, in the shared check
//! shape (`signex_erc::check::finding`). The DRC is the hermetic run of
//! `signex_drc_dsl::hermetic`: the project's stored rules, else the built-in
//! defaults, and its net classes. A rule that measures part bodies measures
//! the 3D models of the libraries the project declares, read through the
//! library port and built into bodies as the app builds them
//! (`footprint_model::body_models`, #3663); a model that cannot be read
//! is the app's note, and that part's stored height is used.

use std::path::PathBuf;

use signex_drc::{BodyModels, DrcRules, OneWorker};
use signex_drc_dsl::hermetic::{
    Layers, compile_rules, drc_layers, hermetic_rule_set, run_reading_bodies,
};
use signex_i18n::{I18n, RenderTranslatable, Translatable};
use signex_library::footprint_model::{board_model_sources, body_models};
use signex_types::check::CheckReport;
use signex_types::output_job::{CheckedRules, RulesSource, ValidateOutcome};
use signex_types::pcb::PcbBoard;
use signex_types::project::{DrcRuleSet, ProjectRules};

use crate::board::LoadedBoard;
use signex_output::context::erc_unchecked_lines;

use crate::erc::{project_report, refused_page_notes};
use crate::files::ProjectFiles;
use crate::library_columns::declared_libraries;
use crate::project::{Project, SheetSet};

/// What the ERC over `set` (the sheets the outputs are made from), the DRC
/// (`board`, given when the run makes a board output) and the BOM checks
/// (`bom`: errors, warnings) found. The checks' own notes are added to
/// `notes`.
pub(super) fn run(
    files: &dyn ProjectFiles,
    project: &Project,
    set: &SheetSet,
    board: Option<&LoadedBoard>,
    bom: (usize, usize),
    notes: &mut Vec<String>,
) -> ValidateOutcome {
    let mut erc_notes = Vec::new();
    let report = project_report(files, project, set, &mut erc_notes);
    let mut findings = Vec::new();
    for (path, list) in &report.by_path {
        let sheet = path.display().to_string();
        findings.extend(
            list.iter()
                .map(|violation| signex_erc::check::finding(violation, &sheet)),
        );
    }
    notes.extend(erc_notes.iter().cloned());
    // The sheets the walk did not read are what this ERC could not check, as
    // in the app's report (#3887). The run's notes say them too, led by
    // `Export Job:`, not `ERC:`, so standard error says each under both
    // labels (#3921). A sheet waiting for symbol bodies was read, so it
    // stays a run note only. The stitcher's issues fail Validate here as in
    // the app, from the same lines (#3920).
    let mut warnings = erc_unchecked_lines(
        &set.assembled.failed,
        &set.assembled.absent,
        &report.stitch_issues,
    );
    warnings.extend(refused_page_notes(set, "ERC"));
    warnings.extend(erc_notes);
    let check = CheckReport::new("erc", findings, Vec::new(), Vec::new(), warnings);
    let mut outcome = ValidateOutcome::default();
    outcome.add("erc", "ERC", check);
    if let Some(board) = board {
        drc(&mut outcome, files, project, board, notes);
    }
    outcome.add_bom(bom.0, bom.1);
    outcome.finish();
    outcome
}

/// The Validate `lines` the run's `notes` did not say already. A check's
/// warning that is also a run note in the same words (a DRC note) would be
/// said twice on standard error (#3887); each note stands for one equal
/// line. A line no note equals, such as an unread sheet's `ERC:` line, is
/// kept.
pub(super) fn unsaid_lines(lines: &[String], notes: &[String]) -> Vec<String> {
    let mut said: Vec<&String> = notes.iter().collect();
    lines
        .iter()
        .filter(|line| match said.iter().position(|note| note == line) {
            Some(at) => {
                said.swap_remove(at);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

/// The rules the DRC of `board` applies: the project's stored rules, else
/// the built-in defaults, and its net classes. The board outputs keep the
/// pours' board-edge clearance from them too (#4299).
pub(super) fn drc_rules(project: &Project, board: &PcbBoard) -> Result<DrcRules, String> {
    let data = &project.data;
    let machine = DrcRuleSet::default();
    let (profile, project_layer) = drc_layers(data.rules.as_ref(), &machine);
    let layers = Layers {
        profile: profile.cloned(),
        project: project_layer.cloned(),
    };
    compile_rules(board, &data.net_classes, &layers)
}

/// Run the board's DRC into `outcome`: a report is added as a check, a run
/// that cannot start is the app's "the check could not run" error. What the
/// run says beside its findings goes to `notes`, in Run DRC's words (#3675).
fn drc(
    outcome: &mut ValidateOutcome,
    files: &dyn ProjectFiles,
    project: &Project,
    loaded: &LoadedBoard,
    notes: &mut Vec<String>,
) {
    let data = &project.data;
    let stored = data.rules.as_ref();
    let rule_set = hermetic_rule_set(stored, data.has_unreadable_rules(), &*I18n::en_us());
    notes.extend(rule_set.warnings.iter().cloned());
    let rules = match drc_rules(project, &loaded.board) {
        Ok(rules) => rules,
        Err(why) => {
            outcome.add_drc_failure(&why);
            return;
        }
    };
    let read = |board: &PcbBoard| part_bodies(files, project, board, notes);
    match run_reading_bodies(&loaded.board, rules, read, &OneWorker) {
        Ok((report, names)) => {
            // The run's notes, in en-US as Run DRC's Messages say them.
            let said = signex_drc::findings::run_notes(&report);
            notes.extend(said.iter().map(RenderTranslatable::render_en_us));
            let name = loaded.path.display().to_string();
            let check = signex_drc::findings::check_report(
                &report,
                &loaded.board,
                &names,
                &name,
                rule_set.warnings,
                rule_set.rule_set,
                &*I18n::en_us(),
            );
            outcome.add_drc(check, checked_rules(stored));
        }
        Err(why) => outcome.add_drc_failure(&why),
    }
}

/// The rules [`drc_rules`] applies, as the files state them (#4259): the
/// project's stored rules, else the built-in defaults.
pub(super) fn checked_rules(stored: Option<&ProjectRules>) -> CheckedRules {
    match stored {
        Some(stored) => CheckedRules::of(RulesSource::Project, &stored.drc),
        None => CheckedRules::of(RulesSource::BuiltIn, &DrcRuleSet::default()),
    }
}

/// The 3D bodies of `board`'s parts from the libraries `project` declares,
/// and the app's note per model that could not be read, which the run says
/// with its own notes. A declared library that is not read is said in
/// `notes`.
fn part_bodies(
    files: &dyn ProjectFiles,
    project: &Project,
    board: &PcbBoard,
    notes: &mut Vec<String>,
) -> (BodyModels, Vec<Translatable>) {
    let mut libraries: Vec<PathBuf> = Vec::new();
    for (path, refused) in declared_libraries(files, project) {
        match refused {
            Some(why) => notes.push(format!(
                "DRC: library {} skipped, so its parts' 3D models are not read: {why}",
                path.display()
            )),
            None => libraries.push(path),
        }
    }
    if libraries.is_empty() {
        return (BodyModels::new(), Vec::new());
    }
    let read = files.read_footprint_models(&board_model_sources(board), &libraries);
    body_models(&read)
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;
