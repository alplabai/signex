//! The project requirement checks (#2339): a project's requirements list
//! (`signex_types::project::Requirement`) evaluated as deterministic
//! checks, each passing or failing with evidence, in the shared check shape
//! (`signex_types::check`). Pure: the app prepares the facts (the ERC and
//! DRC reports, the board, the BOM, the library rows' lifecycle states, the
//! cached prices) and this crate decides. A requirement that cannot be
//! evaluated is a finding, never a pass. Kinds, fields and the report:
//! `docs/CLI.md`, "Requirement checks".

mod board;
mod bom;
mod parts;
mod rails;
mod run;
mod runs;

pub use parts::{LIFECYCLE_STATES, PartMiss, PartProblem, PartsShortfall, parts_shortfall};
pub use rails::{
    LOAD_PARAMETER, RailBudget, RailPart, SUPPLY_PARAMETER, UnreadCurrent, parse_current_a,
    rail_budgets,
};

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use signex_bom::{BomTable, PriceBook};
use signex_types::check::{BOM_RUN, CheckReport, DRC_RUN, ERC_RUN, Finding, Severity, run_warning};
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::project::{RailSpec, Requirement, RequirementEntry, RequirementKind};

/// The id a report names its check by.
pub const REQUIREMENTS_CHECK: &str = "requirements";

/// How many hex digits of the SHA-256 a finding key keeps (as ERC and DRC).
const KEY_HEX_DIGITS: usize = 32;

/// What the check needs the app to prepare, by the requirements it runs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    pub erc: bool,
    pub drc: bool,
    /// The board itself (its outline, its nets).
    pub board: bool,
    /// The parts the BOM buys, one row each.
    pub parts: bool,
    /// The grouped BOM and the cached prices.
    pub bom: bool,
}

impl Needs {
    /// What `entries` need; an unreadable or turned-off entry needs nothing.
    pub fn of(entries: &[RequirementEntry]) -> Self {
        Self::of_run(entries, None)
    }

    /// What a run of `entries` needs, of only the entries with id `only`
    /// when it names one.
    pub fn of_run(entries: &[RequirementEntry], only: Option<&str>) -> Self {
        let mut needs = Self::default();
        let only = run_only(only);
        let enabled = entries
            .iter()
            .filter(|entry| only.is_none() || entry.id().map(str::trim) == only)
            .filter_map(RequirementEntry::requirement)
            .filter(|requirement| requirement.enabled);
        for requirement in enabled {
            let one = Self::of_kind(&requirement.kind);
            needs.erc |= one.erc;
            needs.drc |= one.drc;
            needs.board |= one.board;
            needs.parts |= one.parts;
            needs.bom |= one.bom;
        }
        needs
    }

    /// What one requirement of `kind` needs. The Design Checklist reads it
    /// too, through [`Self::runs`]: a requirement link counts the warnings
    /// and cautions of only the runs its kind needs (#3937). Keep the match
    /// without a `_` arm, so a new kind decides both here. Per kind:
    /// `docs/DESIGN_CHECKLIST.md`, "When the run did not cover the whole
    /// design".
    pub fn of_kind(kind: &RequirementKind) -> Self {
        let mut needs = Self::default();
        match kind {
            RequirementKind::ErcClean { .. } => needs.erc = true,
            RequirementKind::DrcClean { .. } => needs.drc = true,
            RequirementKind::BoardSize { .. }
            | RequirementKind::NetClass { .. }
            | RequirementKind::LayerCount { .. } => needs.board = true,
            // A rail's loads and sources are parameters of the parts.
            RequirementKind::PartsState { .. } | RequirementKind::RailBudget { .. } => {
                needs.parts = true
            }
            RequirementKind::BomCost { .. } => needs.bom = true,
        }
        needs
    }

    /// The runs and the BOM these needs read, by the names a requirement
    /// report gives them (`ERC_RUN`, `DRC_RUN`, `BOM_RUN`).
    pub fn runs(self) -> Vec<String> {
        [
            (ERC_RUN, self.erc),
            (DRC_RUN, self.drc),
            (BOM_RUN, self.parts || self.bom),
        ]
        .into_iter()
        .filter(|(_, read)| *read)
        .map(|(run, _)| run.to_string())
        .collect()
    }
}

/// How [`Facts::variant_parts`] keys a variant: trimmed, ASCII lower case,
/// as variant names compare.
pub fn variant_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

/// The variants the switched-on `parts_state` requirements of `entries`
/// name, each once (first spelling kept), in list order. The app builds one
/// BOM per name for [`Facts::variant_parts`].
pub fn part_variants(entries: &[RequirementEntry]) -> Vec<String> {
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter_map(RequirementEntry::requirement)
        .filter(|requirement| requirement.enabled)
        .filter_map(|requirement| match &requirement.kind {
            RequirementKind::PartsState {
                variant: Some(name),
                ..
            } => Some(name.trim().to_string()),
            _ => None,
        })
        .filter(|name| !name.is_empty() && seen.insert(variant_key(name)))
        .collect()
}

/// The project's board, as the app found it.
#[derive(Debug, Clone)]
pub enum Board {
    /// The project lists no board.
    NotListed,
    Read {
        path: String,
        board: Box<PcbBoard>,
    },
    Unreadable(UnreadBoard),
}

impl Board {
    /// The board when it is listed and was not read.
    fn unread(&self) -> Option<&UnreadBoard> {
        match self {
            Self::Unreadable(unread) => Some(unread),
            Self::NotListed | Self::Read { .. } => None,
        }
    }
}

/// The project's board when it was not read, and why.
#[derive(Debug, Clone)]
pub struct UnreadBoard {
    pub path: String,
    /// The fixed word for why, one of `docs/CLI.md`, "Why a file was not
    /// read".
    pub reason: String,
    /// The word with what is known beside it, such as the size and the limit.
    pub words: String,
    /// The reader's own text, for a person only.
    pub told: Option<String>,
}

impl UnreadBoard {
    /// The miss over the board; `effect` continues the sentence about it.
    fn miss(&self, effect: &str) -> Miss {
        let told = self.told.as_deref();
        let told = told.map_or_else(String::new, |told| format!(": {told}"));
        Miss::not_checked(format!(
            "The board {} was not read ({}){effect}{told}",
            self.path, self.words
        ))
        .with("reason", json!(self.reason))
    }
}

/// Everything a run checks. A fact is `None` when the app did not prepare it
/// (no requirement needed it).
#[derive(Debug, Clone)]
pub struct Facts {
    /// The project file, as the report names it: the `sheet` of a finding
    /// about the project and part of every key.
    pub project: String,
    pub requirements: Vec<RequirementEntry>,
    /// The stored `requirements` value is not a list.
    pub unreadable_list: bool,
    pub erc: Option<Result<CheckReport, String>>,
    /// The DRC run of the project's board; `None` also when it lists none.
    pub drc: Option<Result<CheckReport, String>>,
    pub board: Board,
    pub classes: Vec<NetClass>,
    /// The parts the BOM buys, one row per part (an ungrouped BOM), in the
    /// project's active variant.
    pub parts: Option<Result<BomTable, String>>,
    /// The same, for each variant a `parts_state` names (#2686), by
    /// [`variant_key`]; an `Err` says why that variant's BOM was not built.
    pub variant_parts: HashMap<String, Result<BomTable, String>>,
    /// Lifecycle state name (`released`) by library row key
    /// (`signex_bom::library_row_key`), for the rows of the open libraries.
    pub row_states: HashMap<String, String>,
    /// The grouped BOM, unpriced.
    pub bom: Option<Result<BomTable, String>>,
    pub prices: PriceBook,
    /// The project's rails by net name (#2943), or why they cannot be read.
    pub rails: Result<BTreeMap<String, RailSpec>, String>,
    /// What the app could not prepare completely, said in the report; the
    /// Design Checklist counts it for every link.
    pub warnings: Vec<String>,
    /// What the BOM could not prepare completely, said in the report after
    /// `warnings`; only the requirements read it (#3937).
    pub bom_warnings: Vec<String>,
    /// The one requirement to check, by id (#3066); `None`: every one.
    pub only: Option<String>,
}

/// One way a requirement is not met, before it is made a finding.
#[derive(Debug, Clone)]
pub(crate) struct Miss {
    pub(crate) message: String,
    pub(crate) evidence: Map<String, Value>,
    /// The document the finding is filed under; `None`: the project file.
    pub(crate) sheet: Option<String>,
    /// What tells this miss apart from the requirement's others (a part's
    /// designator, a net); part of the key.
    pub(crate) subject: String,
    /// The requirement could not be evaluated here (a missing fact, or it
    /// is written so nothing could pass): not checked unless another miss
    /// is a measured shortfall, and no waiver hides it.
    pub(crate) unchecked: bool,
}

impl Miss {
    /// A measured shortfall: the requirement was evaluated and not met.
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            evidence: Map::new(),
            sheet: None,
            subject: String::new(),
            unchecked: false,
        }
    }

    /// Why the requirement could not be evaluated.
    pub(crate) fn not_checked(message: impl Into<String>) -> Self {
        Self {
            unchecked: true,
            ..Self::new(message)
        }
    }

    pub(crate) fn with(mut self, key: &str, value: Value) -> Self {
        self.evidence.insert(key.to_string(), value);
        self
    }

    pub(crate) fn on(mut self, sheet: &str) -> Self {
        self.sheet = Some(sheet.to_string());
        self
    }

    pub(crate) fn about(mut self, subject: impl Into<String>) -> Self {
        self.subject = subject.into();
        self
    }
}

/// Run every requirement of `facts` (only the one `facts.only` names, when
/// it names one) and say what it found: a finding per way a requirement is
/// not met (rule `req::<id>`, the requirement's own severity), the measured
/// shortfalls of a waived requirement in `waived`, the requirements met in
/// `passed` and one verdict per entry (pass, fail or not checked, #3066),
/// in list order. A `facts.only` that no entry has is an error finding.
pub fn check_report(facts: &Facts) -> CheckReport {
    run::check_report(facts)
}

/// The width and height in mm of the board outline's bounding box, as
/// `board_size` measures it; `None` without a board read or an outline to
/// measure.
pub fn board_extent_mm(board: &Board) -> Option<(f64, f64)> {
    match board {
        Board::Read { board, .. } => board::outline_extent(board),
        Board::NotListed | Board::Unreadable(_) => None,
    }
}

/// The `query_rail_budget` answer's rails (#2943): every rail the project
/// lists or a fitted part names, by name, each with its voltage, source,
/// loads, total and headroom, and what keeps its budget from being told.
/// `board_unread`: the project's board was not read, so `parts` may hold
/// parts it leaves out.
pub fn rail_budget_answer(
    rails: &BTreeMap<String, RailSpec>,
    parts: &BomTable,
    board_unread: bool,
) -> Value {
    let budgets = rail_budgets(rails, parts);
    let answered = |budget: &RailBudget| budget.to_answer(board_unread);
    let listed: Vec<Value> = budgets.iter().map(answered).collect();
    json!({"count": listed.len(), "rails": listed})
}

/// What `requirement` finds unmet.
pub(crate) fn evaluate(requirement: &Requirement, facts: &Facts) -> Vec<Miss> {
    match &requirement.kind {
        RequirementKind::ErcClean { allow_warnings } => {
            runs::erc_clean(facts.erc.as_ref(), *allow_warnings)
        }
        RequirementKind::DrcClean { allow_warnings } => {
            runs::drc_clean(&facts.board, facts.drc.as_ref(), *allow_warnings)
        }
        RequirementKind::BoardSize {
            max_width_mm,
            max_height_mm,
        } => board::board_size(&facts.board, *max_width_mm, *max_height_mm),
        RequirementKind::PartsState {
            states,
            variant,
            fitted_only,
        } => {
            let variant = variant.as_deref().map(str::trim).filter(|v| !v.is_empty());
            let parts = match variant {
                None => facts.parts.as_ref(),
                Some(name) => facts.variant_parts.get(&variant_key(name)),
            };
            let scope = parts::PartsScope {
                variant,
                fitted_only: *fitted_only,
            };
            parts::parts_state(parts, &facts.row_states, states, scope)
        }
        RequirementKind::NetClass {
            nets,
            class,
            min_trace_width_mm,
            min_clearance_mm,
        } => board::net_class(
            &facts.board,
            &facts.classes,
            &board::NetClassWanted {
                nets,
                class: class.as_deref(),
                min_trace_width_mm: *min_trace_width_mm,
                min_clearance_mm: *min_clearance_mm,
            },
        ),
        RequirementKind::BomCost {
            quantity,
            currency,
            max_unit_cost,
        } => bom::bom_cost(
            facts.bom.as_ref(),
            &facts.prices,
            &bom::Budget {
                quantity: *quantity,
                currency,
                max_unit_cost: *max_unit_cost,
            },
        ),
        RequirementKind::RailBudget {
            net,
            voltage,
            tolerance_percent,
            max_current_a,
            margin_percent,
        } => rails::rail_budget(
            &facts.rails,
            facts.parts.as_ref(),
            facts.board.unread(),
            &rails::RailWanted {
                net,
                voltage: *voltage,
                tolerance_percent: *tolerance_percent,
                max_current_a: *max_current_a,
                margin_percent: *margin_percent,
            },
        ),
        RequirementKind::LayerCount {
            min_layers,
            max_layers,
        } => board::layer_count(&facts.board, *min_layers, *max_layers),
    }
}

/// The rule a report files entry `index` under: `req::<id>`, or
/// `req::#<place>` for an entry with no id. Readers of a report look an
/// entry's verdict up by this name.
pub fn entry_rule(entry: &RequirementEntry, index: usize) -> String {
    format!("req::{}", entry_label(entry, index))
}

/// How a finding names an entry: its id, else its place in the list (`#3`).
pub(crate) fn entry_label(entry: &RequirementEntry, index: usize) -> String {
    entry
        .id()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map_or_else(|| format!("#{}", index + 1), str::to_string)
}

/// `miss` as a finding of `rule`.
pub(crate) fn finding(
    facts: &Facts,
    rule: &str,
    severity: Severity,
    subject: &str,
    miss: Miss,
) -> Finding {
    let sheet = miss.sheet.clone().unwrap_or_else(|| facts.project.clone());
    Finding {
        rule: rule.to_string(),
        severity,
        key: key(&facts.project, rule, subject),
        message: miss.message,
        evidence: Value::Object(miss.evidence),
        items: Vec::new(),
        sheet,
    }
}

/// The project file, the rule and the subject: the same finding keeps its
/// key whatever its measured values are.
fn key(project: &str, rule: &str, subject: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(project.as_bytes());
    hasher.update(b"\n");
    hasher.update(rule.as_bytes());
    hasher.update(b"\nsubject:");
    hasher.update(subject.as_bytes());
    let mut hex = format!("{:x}", hasher.finalize());
    hex.truncate(KEY_HEX_DIGITS);
    hex
}

/// What a check run this one used said it could not do, named by the run
/// (`signex_types::check::run_warning`, which the checklist reads back).
pub(crate) fn run_warnings(name: &str, run: Option<&Result<CheckReport, String>>) -> Vec<String> {
    match run {
        Some(Ok(report)) => report
            .warnings
            .iter()
            .map(|warning| run_warning(name, warning))
            .collect(),
        _ => Vec::new(),
    }
}

/// The [`run_warnings`] that are cautions of that run (warnings about the
/// rules it chose, not a part it skipped, #3919), named the same way.
pub(crate) fn run_cautions(name: &str, run: Option<&Result<CheckReport, String>>) -> Vec<String> {
    match run {
        Some(Ok(report)) => report
            .cautions
            .iter()
            .map(|caution| run_warning(name, caution))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where the requirements came from: the project, how many, and the hash of
/// the list as stored (each entry's value as read, keys sorted), so two runs
/// over different lists can be told apart.
pub(crate) fn rule_set(facts: &Facts) -> Value {
    let text = serde_json::to_string(&facts.requirements).unwrap_or_default();
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    let mut set = json!({
        "source": "project",
        "requirements": facts.requirements.len(),
        "sha256": digest,
    });
    if let Some(only) = run_only(facts.only.as_deref()) {
        set["only"] = json!(only);
    }
    set
}

/// The id a run of one requirement names, trimmed; an all-blank `only`
/// names none, so the run checks the whole list.
pub(crate) fn run_only(only: Option<&str>) -> Option<&str> {
    only.map(str::trim).filter(|id| !id.is_empty())
}

/// `value` in mm as a person reads it: up to three decimals, no trailing
/// zeros.
pub(crate) fn mm(value: f64) -> String {
    trim_fixed(value, 3)
}

/// `value` rounded to `decimals` decimals, trailing zeros dropped; a value
/// that rounds to zero reads `0`, never `-0`. The app's panels share
/// `signex_widgets::length_format::trim_fixed`, a crate this one does not
/// depend on.
pub(crate) fn trim_fixed(value: f64, decimals: usize) -> String {
    let fixed = format!("{value:.decimals$}");
    let trimmed = if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.')
    } else {
        fixed.as_str()
    };
    match trimmed {
        "-0" | "" => "0".to_owned(),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests;
