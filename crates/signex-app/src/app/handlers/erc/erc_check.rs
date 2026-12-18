//! The ERC run behind `check_erc` (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157): the
//! same job as Run ERC, over the project of a named sheet (a loose sheet on
//! its own), with its inputs captured from memory and its sheets read off the
//! UI thread. It changes no ERC state and says nothing in Messages; what it
//! found comes back as a `signex_types::check` report. See `docs/CLI.md`,
//! "Checks on demand".

use std::path::Path;

use serde_json::json;
use signex_erc::check::{finding, finding_waiver, net_waiver};
use signex_types::check::{CheckReport, WaivedFinding};

use super::erc_job::{ErcRunInputs, run_erc_check_job};
use super::erc_run::unrecognised_rule_note;
use crate::app::Signex;
use crate::app::project_sheets::{open_sheets_snapshot, project_pages, project_root_sheet_path};
use crate::app::state::LoadedProject;

type RuleOverrides = std::collections::HashMap<signex_erc::RuleKind, signex_erc::Severity>;
type PinMatrixOverrides = std::collections::HashMap<(u8, u8), signex_erc::Severity>;
/// The severities, the pin matrix and the warnings about the rule set.
type QuietRuleSettings = (RuleOverrides, PinMatrixOverrides, Vec<String>);

/// The id a report names its check by.
pub(crate) const ERC_CHECK: &str = "erc";

impl Signex {
    /// The check of `sheet`'s `project` (`None`: a loose sheet), ready to run
    /// off the UI thread. Captured here from memory: no file is read.
    /// A headless run or an agent reads only what a headless query may
    /// (`document_ids::confined_read`) of the project's folder, or of a
    /// loose sheet's own folder (#3886).
    pub(crate) fn erc_check_job(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
    ) -> impl FnOnce() -> CheckReport + Send + 'static {
        erc_check_job(self, sheet, project)
    }

    /// What Run ERC would read for this project, with no tab of its own: the
    /// open sheets as they are in memory, every other sheet from disk; and
    /// what Run ERC would warn about the rule set.
    fn erc_check_inputs(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
    ) -> (ErcRunInputs, Vec<String>) {
        erc_check_inputs(self, sheet, project)
    }

    /// The rule settings Run ERC uses for `project`, said nowhere: the
    /// project's stored rule set, else this machine's preferences; and the
    /// warnings Run ERC says about them (an unreadable stored set, an
    /// unrecognised entry), in its words.
    pub(super) fn erc_rule_settings_quiet(
        &self,
        project: Option<&LoadedProject>,
    ) -> QuietRuleSettings {
        erc_rule_settings_quiet(self, project)
    }
}

fn erc_check_job(
    app: &Signex,
    sheet: &Path,
    project: Option<&LoadedProject>,
) -> impl FnOnce() -> CheckReport + Send + 'static {
    let (inputs, mut notes) = app.erc_check_inputs(sheet, project);
    let confine = app.document_read_confinement(project.map(LoadedProject::dir), sheet);
    let stores_rules = project.and_then(|p| p.data.rules.as_ref()).is_some();
    let mut rule_set = json!({
        "source": if stores_rules { "project" } else { "machine" },
        "profile": inputs.rule_set.profile_name,
        "sha256": inputs.rule_set.sha256,
    });
    if let Some(fields) = rule_set.as_object_mut() {
        notes.extend(app.insert_rule_source(stores_rules, fields));
    }
    move || {
        let report = erc_check_report(inputs, confine.as_deref(), notes);
        report.with_rule_set(rule_set)
    }
}

fn erc_check_inputs(
    app: &Signex,
    sheet: &Path,
    project: Option<&LoadedProject>,
) -> (ErcRunInputs, Vec<String>) {
    let (overrides, pin_matrix_overrides, notes) = app.erc_rule_settings_quiet(project);
    let rules = project.and_then(|p| p.data.rules.as_ref());
    let inputs = ErcRunInputs {
        open: open_sheets_snapshot(&app.document_state),
        tab_paths: Vec::new(),
        pages: project_pages(project),
        root: Some(
            project
                .and_then(project_root_sheet_path)
                .unwrap_or_else(|| sheet.to_path_buf()),
        ),
        project_dir: project.map(|p| p.dir().to_path_buf()),
        overrides,
        rule_set: app.rule_set_identity_of(project),
        // The one config builder Run ERC and `signex-batch erc` use, so
        // the layout rules (#3666) reach `check_erc` too.
        config: signex_erc::project_rules::config_for(
            project.map(|p| &p.data),
            &pin_matrix_overrides,
        ),
        net_waivers: rules.map(|r| r.erc_net_waivers.clone()).unwrap_or_default(),
        violation_waivers: rules.map(|r| r.erc_waivers.clone()).unwrap_or_default(),
        channel_naming: project
            .map(|p| crate::app::saved_channel_naming::SavedChannelNaming::of(&p.data))
            .unwrap_or_default(),
        fold: crate::app::state::project_case::fold_of(project),
        images: app.erc_images(),
        templates: app.ui_state.sheet_templates.set().clone(),
    };
    (inputs, notes)
}

fn erc_rule_settings_quiet(app: &Signex, project: Option<&LoadedProject>) -> QuietRuleSettings {
    match project.and_then(|p| p.data.rules.as_ref()) {
        Some(rules) => {
            let resolved = signex_erc::project_rules::resolve(&rules.erc);
            let notes = resolved
                .unrecognised
                .iter()
                .map(unrecognised_rule_note)
                .collect();
            (resolved.severity, resolved.pin_matrix, notes)
        }
        None => {
            let unreadable = project.is_some_and(|p| p.data.has_unreadable_rules());
            let notes = unreadable
                .then(|| app.unreadable_rules_note())
                .into_iter()
                .collect();
            (
                app.document_state.machine_rules.severity.clone(),
                app.document_state.machine_rules.pin_matrix.clone(),
                notes,
            )
        }
    }
}

/// Run the check and put what it found in the shared shape, the rule-set
/// `notes` first among its warnings. Blocking.
fn erc_check_report(
    inputs: ErcRunInputs,
    confine: Option<&Path>,
    notes: Vec<String>,
) -> CheckReport {
    let waivers = inputs.violation_waivers.clone();
    let (outcome, net_waived) = run_erc_check_job(inputs, confine);
    let name = |path: &Path| path.display().to_string();
    let findings = outcome
        .by_path
        .iter()
        .flat_map(|(path, list)| list.iter().map(move |v| finding(v, &name(path))))
        .collect();
    let per_finding = outcome.waived_findings.iter().map(|w| WaivedFinding {
        finding: finding(&w.violation, &name(&w.path)),
        waiver: finding_waiver(&w.waiver),
    });
    let per_net = net_waived
        .iter()
        .map(|(path, v, (rule, net))| WaivedFinding {
            finding: finding(v, &name(path)),
            waiver: net_waiver(rule, net),
        });
    let lapsed = outcome
        .lapsed_waivers
        .iter()
        .map(|(rule, objects)| {
            waivers
                .iter()
                .find(|w| w.same_identity(rule, objects))
                .map_or_else(
                    || json!({"kind": "finding", "rule_id": rule, "objects": objects}),
                    finding_waiver,
                )
        })
        .collect();
    CheckReport::new(
        ERC_CHECK,
        findings,
        per_finding.chain(per_net).collect(),
        lapsed,
        notes.into_iter().chain(outcome.warnings).collect(),
    )
}
