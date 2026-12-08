//! Validate, the first step of a profile's run: ERC over the project, DRC over
//! its board when the run makes a board output, and the BOM checks of the BOM
//! outputs, in the order and shape of the app's `ChecksJob::run`.
//!
//! The ERC is the one `signex-batch erc` runs (`erc::project_report`): the
//! project's stored rules, else the built-in defaults, in the shared check
//! shape (`signex_erc::check::finding`). The DRC is the hermetic run of
//! `signex_drc_dsl::hermetic`: the project's stored rules, else the built-in
//! defaults, its net classes, no part bodies. A rule that measures bodies
//! cannot be run faithfully without the 3D models, so it refuses the run.

use signex_drc::BodyModels;
use signex_drc_dsl::hermetic::{
    Layers, body_rules_in_force, compile_rules, drc_layers, hermetic_rule_set, run_compiled,
};
use signex_i18n::{I18n, RenderTranslatable};
use signex_types::check::CheckReport;
use signex_types::output_job::ValidateOutcome;
use signex_types::project::DrcRuleSet;

use crate::board::LoadedBoard;
use crate::erc::project_report;
use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::{Project, load_sheets};

/// What the ERC, the DRC (`board`, given when the run makes a board output)
/// and the BOM checks (`bom`: errors, warnings) found. The checks' own notes
/// are added to `notes`. `Err` is a refusal (exit 1) that wrote nothing: a
/// DRC rule that measures part bodies.
pub(super) fn run(
    files: &dyn ProjectFiles,
    project: &Project,
    board: Option<&LoadedBoard>,
    bom: (usize, usize),
    notes: &mut Vec<String>,
) -> Result<ValidateOutcome, Outcome> {
    let set = load_sheets(files, project);
    let mut erc_notes = Vec::new();
    let report = project_report(files, project, &set, &mut erc_notes);
    let mut findings = Vec::new();
    for (path, list) in &report.by_path {
        let sheet = path.display().to_string();
        findings.extend(
            list.iter()
                .map(|violation| signex_erc::check::finding(violation, &sheet)),
        );
    }
    notes.extend(erc_notes.iter().cloned());
    let check = CheckReport::new("erc", findings, Vec::new(), Vec::new(), erc_notes);
    let mut outcome = ValidateOutcome::default();
    outcome.add("erc", "ERC", check);
    if let Some(board) = board {
        drc(&mut outcome, project, board, notes)?;
    }
    outcome.add_bom(bom.0, bom.1);
    outcome.finish();
    Ok(outcome)
}

/// Run the board's DRC into `outcome`: a report is added as a check, a run
/// that cannot start is the app's "the check could not run" error. What the
/// run says beside its findings goes to `notes`, in Run DRC's words (#3675).
fn drc(
    outcome: &mut ValidateOutcome,
    project: &Project,
    loaded: &LoadedBoard,
    notes: &mut Vec<String>,
) -> Result<(), Outcome> {
    let data = &project.data;
    let stored = data.rules.as_ref();
    let rule_set = hermetic_rule_set(stored, data.has_unreadable_rules(), &*I18n::en_us());
    notes.extend(rule_set.warnings.iter().cloned());
    let machine = DrcRuleSet::default();
    let (profile, project_layer) = drc_layers(stored, &machine);
    let layers = Layers {
        profile: profile.cloned(),
        project: project_layer.cloned(),
    };
    let rules = match compile_rules(&loaded.board, &data.net_classes, &layers) {
        Ok(rules) => rules,
        Err(why) => {
            outcome.add_drc_failure(&why);
            return Ok(());
        }
    };
    let bodies = body_rules_in_force(&rules);
    if !bodies.is_empty() {
        return Err(body_rules_refusal(notes, &bodies));
    }
    match run_compiled(&loaded.board, &rules, &BodyModels::default()) {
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
            outcome.add("drc", "DRC", check);
        }
        Err(why) => outcome.add_drc_failure(&why),
    }
    Ok(())
}

/// The refusal that names each DRC rule measuring part bodies; nothing was
/// written.
fn body_rules_refusal(notes: &[String], rules: &[String]) -> Outcome {
    let mut lines = notes.to_vec();
    lines.extend(rules.iter().map(|name| {
        format!(
            "signex-batch: DRC rule '{name}' measures part bodies; signex-batch does not read 3D models yet, and a follow-up will add it"
        )
    }));
    lines.push("signex-batch: nothing was written".to_string());
    Outcome::refused(lines)
}
