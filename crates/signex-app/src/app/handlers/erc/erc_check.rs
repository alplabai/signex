//! The ERC run behind `check_erc` (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157): the
//! same job as Run ERC, over the project of a named sheet (a loose sheet on
//! its own), with its inputs captured from memory and its sheets read off the
//! UI thread. It changes no ERC state and says nothing in Messages; what it
//! found comes back as a `signex_types::check` report. See `docs/CLI.md`,
//! "Checks on demand".

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use signex_erc::check::{finding, finding_waiver, net_waiver};
use signex_types::check::{CheckReport, WaivedFinding};

use super::erc_job::{ErcRunInputs, run_erc_check_job};
use super::erc_run::{UNREADABLE_RULES_NOTE, unrecognised_rule_note};
use super::named_rules::NamedRules;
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
    /// (`document_ids::confined_read`) of the project's folder.
    pub(crate) fn erc_check_job(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
    ) -> impl FnOnce() -> CheckReport + Send + 'static {
        let parts = self.erc_check_parts(sheet, project, true);
        move || parts.run()
    }

    /// [`Self::erc_check_job`] with the rule profile `named` in place of the
    /// machine's rules (#3625), read by the job; a project's stored rules
    /// still win. The job fails when no profile has that name.
    pub(crate) fn erc_check_job_named(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
        named: NamedRules,
    ) -> impl FnOnce() -> Result<CheckReport, String> + Send + 'static {
        let stores_rules = project.and_then(|p| p.data.rules.as_ref()).is_some();
        let mut parts = self.erc_check_parts(sheet, project, false);
        move || {
            let profile = named.read()?;
            if stores_rules {
                named.note_not_used(&mut parts.rule_set);
            } else {
                let ErcCheckParts {
                    inputs,
                    notes,
                    rule_set,
                    ..
                } = &mut parts;
                named.apply_to_erc(&profile, inputs, rule_set, notes);
            }
            Ok(parts.run())
        }
    }

    /// What a check job captures from memory. `machine_source`: name the
    /// machine's rules as the source when the project stores none.
    fn erc_check_parts(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
        machine_source: bool,
    ) -> ErcCheckParts {
        let (inputs, mut notes) = self.erc_check_inputs(sheet, project);
        let confined = self.headless_answers().is_some() || self.agent.serving;
        let confine = project.filter(|_| confined).map(|p| p.dir().to_path_buf());
        let stores_rules = project.and_then(|p| p.data.rules.as_ref()).is_some();
        let mut rule_set = Map::new();
        rule_set.insert(
            "source".into(),
            json!(if stores_rules { "project" } else { "machine" }),
        );
        rule_set.insert("profile".into(), json!(inputs.rule_set.profile_name));
        rule_set.insert("sha256".into(), json!(inputs.rule_set.sha256));
        if stores_rules || machine_source {
            notes.extend(self.insert_rule_source(stores_rules, &mut rule_set));
        }
        ErcCheckParts {
            inputs,
            notes,
            rule_set,
            confine,
        }
    }

    /// What Run ERC would read for this project, with no tab of its own: the
    /// open sheets as they are in memory, every other sheet from disk; and
    /// what Run ERC would warn about the rule set.
    fn erc_check_inputs(
        &self,
        sheet: &Path,
        project: Option<&LoadedProject>,
    ) -> (ErcRunInputs, Vec<String>) {
        let (overrides, pin_matrix_overrides, notes) = self.erc_rule_settings_quiet(project);
        let rules = project.and_then(|p| p.data.rules.as_ref());
        let inputs = ErcRunInputs {
            open: open_sheets_snapshot(&self.document_state),
            tab_paths: Vec::new(),
            pages: project_pages(project),
            root: Some(
                project
                    .and_then(project_root_sheet_path)
                    .unwrap_or_else(|| sheet.to_path_buf()),
            ),
            project_dir: project.map(|p| p.dir().to_path_buf()),
            overrides,
            rule_set: self.rule_set_identity_of(project),
            config: signex_erc::ErcConfig::with_pin_matrix_overrides(&pin_matrix_overrides)
                .with_harness_definitions(
                    project
                        .map(|p| p.data.schematic_design.harness_definitions.as_slice())
                        .unwrap_or_default(),
                ),
            net_waivers: rules.map(|r| r.erc_net_waivers.clone()).unwrap_or_default(),
            violation_waivers: rules.map(|r| r.erc_waivers.clone()).unwrap_or_default(),
            channel_naming: project
                .map(|p| crate::app::saved_channel_naming::SavedChannelNaming::of(&p.data))
                .unwrap_or_default(),
            fold: crate::app::state::project_case::fold_of(project),
            images: self.erc_images(),
        };
        (inputs, notes)
    }

    /// The rule settings Run ERC uses for `project`, said nowhere: the
    /// project's stored rule set, else this machine's preferences; and the
    /// warnings Run ERC says about them (an unreadable stored set, an
    /// unrecognised entry), in its words.
    pub(super) fn erc_rule_settings_quiet(
        &self,
        project: Option<&LoadedProject>,
    ) -> QuietRuleSettings {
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
                    .then(|| UNREADABLE_RULES_NOTE.to_string())
                    .into_iter()
                    .collect();
                (
                    self.document_state.machine_rules.severity.clone(),
                    self.document_state.machine_rules.pin_matrix.clone(),
                    notes,
                )
            }
        }
    }
}

/// A check of ERC as captured, ready to run off the UI thread.
struct ErcCheckParts {
    inputs: ErcRunInputs,
    /// Warnings about the rule set, first in the report's.
    notes: Vec<String>,
    /// The report's `rule_set`.
    rule_set: Map<String, Value>,
    /// The project folder reads are confined to, if any.
    confine: Option<PathBuf>,
}

impl ErcCheckParts {
    /// Run it. Blocking.
    fn run(self) -> CheckReport {
        erc_check_report(self.inputs, self.confine.as_deref(), self.notes)
            .with_rule_set(Value::Object(self.rule_set))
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
