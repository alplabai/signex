//! The DRC run both the app and a headless caller (`signex-batch`'s
//! Validate) make (#3646, #3633, ADR-0006 N11): which rule layers a board is
//! checked with, the rule text compiled, the run itself and where the rules
//! came from. Pure: no file is read here. A caller reads the parts' 3D
//! bodies (the app from its open libraries, `signex-batch` from the
//! project's declared ones through its port, #3663) and hands them in.
//!
//! A hermetic run uses the project's stored rules, else the built-in
//! defaults, never this machine's preferences; its `rule_set` and notes are
//! the ones `signex-cli`'s `check_drc` reports (`signex_erc::rule_source`).

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};
use signex_drc::{BodyModels, DrcReport, DrcRules, LimitKind};
use signex_erc::rule_source::{self, RuleSource};
use signex_i18n_ids::{MessageRenderer, Translatable};
use signex_types::check::CheckReport;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::project::{DrcRuleSet, ProjectRules};

/// A run's result: the report and the net names its rows show.
pub type RunResult = Result<(DrcReport, BTreeMap<u32, String>), String>;

/// The rule layers, owned, for a background run.
pub struct Layers {
    pub profile: Option<DrcRuleSet>,
    pub project: Option<DrcRuleSet>,
}

/// The `(profile, project)` rule layers a DRC run reads, severities and
/// rule text alike, as ERC picks its rules: a project that stores a rule
/// set uses its `rules.drc` alone, so it checks the same on every machine;
/// otherwise the `machine` layer (the app's `User Default` profile; a
/// hermetic run passes the built-in defaults).
pub fn drc_layers<'a>(
    project: Option<&'a ProjectRules>,
    machine: &'a DrcRuleSet,
) -> (Option<&'a DrcRuleSet>, Option<&'a DrcRuleSet>) {
    match project {
        Some(rules) => (None, Some(&rules.drc)),
        None => (Some(machine), None),
    }
}

/// The rules a check of `board` applies, the rule text compiled: shared
/// by the check and Interactive Routing (#2389), so a route keeps exactly
/// the clearances the check asks.
pub fn compile_rules(
    board: &PcbBoard,
    classes: &[NetClass],
    layers: &Layers,
) -> Result<DrcRules, String> {
    let (profile, project) = (layers.profile.as_ref(), layers.project.as_ref());
    let written = crate::compile_layers(profile, project);
    let mut rules = DrcRules::for_board(board, classes)
        .map_err(|e| format!("the board's clearance rules are not usable: {e}"))?
        .with_user_rules(board, classes, written.rules.iter().cloned());
    rules.severities = signex_drc::resolve_severities_with(profile, project, &written.rules);
    // The text's own messages first, then what the rules lower.
    let lowered = std::mem::take(&mut rules.notes);
    rules.notes = written.messages;
    rules.notes.extend(lowered);
    rules.rules_not_applied = written.not_applied;
    rules.texts_not_applied = written.unparsed;
    Ok(rules)
}

/// The run of already compiled `rules`, the parts' 3D bodies from `bodies`.
pub fn run_compiled(board: &PcbBoard, rules: &DrcRules, bodies: &BodyModels) -> RunResult {
    let report = signex_drc::run_with_bodies(board, rules, bodies);
    let names = board
        .nets
        .iter()
        .map(|n| (n.number, n.name.clone()))
        .collect();
    Ok((report, names))
}

/// [`run_compiled`] with the parts' 3D bodies from `read_bodies`, asked
/// only when an active rule measures them ([`DrcRules::measures_bodies`]);
/// its notes (a model that could not be read, that part's stored height
/// used) join the rules' notes as catalog messages (#3681), so the report
/// says them. The app's Run DRC and `signex-batch`'s Validate both run this
/// (#3663).
pub fn run_reading_bodies(
    board: &PcbBoard,
    mut rules: DrcRules,
    read_bodies: impl FnOnce(&PcbBoard) -> (BodyModels, Vec<Translatable>),
) -> RunResult {
    let models = if rules.measures_bodies() {
        let (models, unread) = read_bodies(board);
        rules.notes.extend(unread);
        models
    } else {
        BodyModels::new()
    };
    run_whole_board(board, &rules, &models)
}

/// [`run_compiled`] for a check of the whole board, Run DRC's and
/// `check_drc`'s: a board with no outline gets the missing-outline finding
/// and the coverage gap of the edge rules it left unchecked (#4095,
/// `signex_drc::missing_outline`). An edit's answer
/// ([`check_report_in_memory`]) reads only the findings that name its
/// copper and does not add them.
fn run_whole_board(board: &PcbBoard, rules: &DrcRules, bodies: &BodyModels) -> RunResult {
    let (mut report, names) = run_compiled(board, rules, bodies)?;
    signex_drc::missing_outline::note_missing_outline(&mut report, board);
    Ok((report, names))
}

/// The check of `board` as it is in memory, with compiled `rules`, as
/// `check_drc` reports the board file named `path`: the same findings,
/// keys and waivers (less the missing-outline finding and its gap, #4095,
/// which name no copper), the run's notes rendered with `i18n`. No 3D body is
/// read, so a part's body is its stored height. The route commands' and a
/// footprint move's answers read their findings from it (`docs/CLI.md`,
/// "Routing a board").
pub fn check_report_in_memory<R: MessageRenderer + ?Sized>(
    board: &PcbBoard,
    rules: &DrcRules,
    path: &str,
    i18n: &R,
) -> Result<CheckReport, String> {
    let (report, names) = run_compiled(board, rules, &BodyModels::new())?;
    Ok(signex_drc::findings::check_report(
        &report,
        board,
        &names,
        path,
        Vec::new(),
        Map::new(),
        i18n,
    ))
}

/// The whole check: [`compile_rules`] then [`run_compiled`]. `bodies` are
/// the models already read; empty, a part's 3D body is its stored height.
pub fn run_check(
    board: &PcbBoard,
    classes: &[NetClass],
    layers: &Layers,
    bodies: &BodyModels,
) -> RunResult {
    let rules = compile_rules(board, classes, layers)?;
    run_whole_board(board, &rules, bodies)
}

/// The names of the active rules that measure a part's 3D body, which a
/// run without the library models cannot do faithfully: those setting a
/// component height or a 3D clearance limit (the rules
/// [`DrcRules::measures_bodies`] looks for). Empty when none does.
pub fn body_rules_in_force(rules: &DrcRules) -> Vec<String> {
    let measures = |kind| {
        matches!(
            kind,
            LimitKind::MaxComponentHeight | LimitKind::MinBodyClearance
        )
    };
    rules
        .user_rules()
        .filter(|rule| rule.limits.iter().any(|l| measures(l.split().0)))
        .map(|rule| rule.name.clone())
        .collect()
}

/// A hermetic run's `rule_set` for the report, and the warnings it adds.
pub struct HermeticRuleSet {
    pub rule_set: Map<String, Value>,
    pub warnings: Vec<String>,
}

/// Where a hermetic run's rules came from, as `check_drc` reports it
/// (a run that names no profile): the project's stored rules
/// (`source` `project`, `rule_source` `project`), else the built-in defaults
/// (`built_in_defaults`, with the `no_profile_named` note). `unreadable`
/// says the project holds a rule set this build cannot read (`ProjectData::
/// has_unreadable_rules`): the report then warns, with the hermetic note.
/// The notes are rendered with `i18n` (#3689).
pub fn hermetic_rule_set<R: MessageRenderer + ?Sized>(
    stored: Option<&ProjectRules>,
    unreadable: bool,
    i18n: &R,
) -> HermeticRuleSet {
    let identity =
        signex_erc::report_facts::rule_set_identity(stored, &HashMap::new(), &HashMap::new());
    // `source`/`sha256` as the app's `drc_rule_set` writes them: with no
    // stored rules the machine layer, here the built-in defaults.
    let (source, section, note) = match stored {
        Some(rules) => ("project", rules.drc.clone(), None),
        None => (
            "machine",
            DrcRuleSet::default(),
            Some(rule_source::no_profile_named().render(i18n)),
        ),
    };
    let mut rule_set = Map::new();
    rule_set.insert("source".into(), json!(source));
    rule_set.insert("profile".into(), json!(identity.profile_name));
    rule_set.insert("sha256".into(), json!(section.sha256_hex()));
    let token = match stored {
        Some(_) => RuleSource::Project,
        None => RuleSource::BuiltInDefaults,
    };
    rule_set.insert("rule_source".into(), token.as_str().into());
    if let Some(note) = note {
        rule_set.insert("rule_source_note".into(), note.into());
    }
    let warnings = (unreadable && stored.is_none())
        .then(|| rule_source::unreadable_rules_hermetic().render(i18n))
        .into_iter()
        .collect();
    HermeticRuleSet { rule_set, warnings }
}

#[cfg(test)]
#[path = "hermetic_tests.rs"]
mod tests;
