//! What a Rules tab shows that takes work to find: the rows of the stored
//! text, the rule flags and scope counts, the last DRC run's per-rule
//! results and "Why this value?" for the selected rule. Computed in
//! `update` (never in `view`), each part again only when what it was
//! computed from changed.

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_drc::{DrcRules, Effective, FlaggedRule, RuleResult, UserRule};
use signex_drc_dsl::table::{RuleRow, RuleTable};
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;

use crate::app::state::ProjectId;
use crate::app::state::queries::rules::{MatrixDefaults, board_defaults, class_defaults};
use crate::app::{Signex, TabKind};

/// What the rows, flags and counts were computed from.
#[derive(Debug, Clone, PartialEq)]
struct AnalysisKey {
    text: String,
    board: Option<(PathBuf, u64)>,
    classes: Vec<NetClass>,
}

/// [`AnalysisKey`] borrowed from the Model, so a pass where nothing moved
/// copies no rule text or classes.
struct AnalysisKeyRef<'a> {
    text: &'a str,
    board: Option<(PathBuf, u64)>,
    classes: &'a [NetClass],
}

impl AnalysisKeyRef<'_> {
    fn is(&self, key: &AnalysisKey) -> bool {
        self.text == key.text && self.board == key.board && self.classes == key.classes.as_slice()
    }

    fn owned(&self) -> AnalysisKey {
        AnalysisKey {
            text: self.text.to_string(),
            board: self.board.clone(),
            classes: self.classes.to_vec(),
        }
    }
}

/// What the run results and "Why this value?" were read from, besides
/// [`AnalysisKey`]: the DRC run state and the selected rule.
#[derive(Debug, Clone, PartialEq)]
struct ShownKey {
    drc: (u64, bool),
    selected: Option<String>,
}

/// What the last DRC run of the project's board says, for the findings
/// badges and the detail strip's findings and blank reasons.
#[derive(Debug, Clone)]
pub(crate) enum Checked {
    NoBoard,
    NotRun,
    Ran {
        /// The board changed since.
        stale: bool,
        results: BTreeMap<String, RuleResult>,
        /// The written rules the run applied, by name.
        used: BTreeMap<String, UserRule>,
    },
}

/// One project's rules as its Rules tab shows them.
#[derive(Debug, Clone)]
pub struct RulesAnalysis {
    key: AnalysisKey,
    shown_key: Option<ShownKey>,
    /// The rows of the stored rule text.
    pub table: RuleTable,
    /// The rules resolved against the open board.
    resolved: Option<DrcRules>,
    /// Empty with no open board.
    pub flags: Vec<FlaggedRule>,
    /// Objects each applied rule covers, by rule name.
    pub scope: BTreeMap<String, usize>,
    /// The board was open, so flags and counts are known.
    pub has_board: bool,
    pub(crate) checked: Checked,
    /// The selected rule's sample value and the net it is for.
    pub why: Option<(Effective, String)>,
    /// What each class-matrix cell falls back to without its rule.
    pub(crate) defaults: MatrixDefaults,
}

impl RulesAnalysis {
    /// The flags on rule `name`.
    pub fn flags_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FlaggedRule> + 'a {
        self.flags.iter().filter(move |f| f.rule == name)
    }
}

impl Signex {
    /// Refresh the analysis of the Rules tab in view when what it was
    /// computed from changed. Called once per `update`.
    pub(crate) fn sync_rules_analysis(&mut self) {
        sync_rules_analysis(self)
    }

    fn rules_analysis_key(&self, id: ProjectId) -> Option<AnalysisKeyRef<'_>> {
        rules_analysis_key(self, id)
    }

    fn rules_shown_key(&self, id: ProjectId) -> ShownKey {
        rules_shown_key(self, id)
    }

    fn analyse_rules(&self, id: ProjectId, key: AnalysisKey) -> RulesAnalysis {
        analyse_rules(self, id, key)
    }

    /// What the last DRC run of `id`'s board says.
    pub(crate) fn rules_checked(&self, id: ProjectId) -> Checked {
        rules_checked(self, id)
    }

    /// "Why this value?" for the selected rule `name`.
    fn rules_why(
        &self,
        id: ProjectId,
        analysis: &RulesAnalysis,
        name: Option<&str>,
    ) -> Option<(Effective, String)> {
        rules_why(self, id, analysis, name)
    }
}

fn sync_rules_analysis(app: &mut Signex) {
    let docs = &app.document_state;
    let Some(TabKind::Rules(id)) = docs.tabs.get(docs.active_tab).map(|t| t.kind.clone()) else {
        return;
    };
    // Compared borrowed; the text and classes are copied only when they
    // moved.
    let Some(now) = app.rules_analysis_key(id) else {
        return;
    };
    let kept_key = app
        .document_view
        .project_tabs
        .get(&id)
        .and_then(|tab| tab.rules.analysis.as_ref())
        .map(|analysis| &analysis.key);
    let text_moved = kept_key.is_some_and(|kept| kept.text != now.text);
    let new_key = (!kept_key.is_some_and(|kept| now.is(kept))).then(|| now.owned());
    let rebuilt = new_key.is_some();
    let shown_key = app.rules_shown_key(id);
    let kept = app.rules_tab_mut(id).analysis.take();
    let mut analysis = match (kept, new_key) {
        (_, Some(key)) => app.analyse_rules(id, key),
        (Some(analysis), None) => analysis,
        (None, None) => return,
    };
    // A text view nobody typed in follows the stored text (an agent's
    // edit, an ERC dialog undo); typed text is kept.
    if text_moved
        && let Some(view) = app.rules_tab_mut(id).text.as_mut()
        && !view.edited
    {
        *view = super::RulesText::new(&analysis.key.text);
    }
    if analysis.shown_key.as_ref() != Some(&shown_key) {
        analysis.checked = app.rules_checked(id);
        analysis.why = app.rules_why(id, &analysis, shown_key.selected.as_deref());
        analysis.shown_key = Some(shown_key);
    }
    app.rules_tab_mut(id).analysis = Some(analysis);
    app.sync_rules_matrix(id);
    // The grid's rows follow the text, the board and the classes.
    if rebuilt {
        app.sync_rules_grid(id);
    }
    app.refresh_rules_drawing(id);
}

fn rules_analysis_key(app: &Signex, id: ProjectId) -> Option<AnalysisKeyRef<'_>> {
    let drc = app.document_state.drc_rules_of(id)?;
    let text = drc.dsl.as_deref().unwrap_or_default();
    let project = app.document_state.project_by_id(id)?;
    let board = app.rules_board(id).map(|(path, _)| {
        let revision = app
            .document_state
            .pcb_revisions
            .get(&path)
            .copied()
            .unwrap_or(0);
        (path, revision)
    });
    Some(AnalysisKeyRef {
        text,
        board,
        classes: &project.data.net_classes,
    })
}

fn rules_shown_key(app: &Signex, id: ProjectId) -> ShownKey {
    let drc = &app.document_state.pcb_drc;
    let running = app
        .document_state
        .rules_board_path(id)
        .is_some_and(|path| drc.is_running_for(&path));
    ShownKey {
        drc: (drc.generation(), running),
        selected: app
            .document_view
            .project_tabs
            .get(&id)
            .and_then(|tab| tab.rules.selected.clone()),
    }
}

fn analyse_rules(app: &Signex, id: ProjectId, key: AnalysisKey) -> RulesAnalysis {
    let key_classes = key.classes.clone();
    let mut analysis = RulesAnalysis {
        table: signex_drc_dsl::table::table(&key.text),
        key,
        shown_key: None,
        resolved: None,
        flags: Vec::new(),
        scope: BTreeMap::new(),
        has_board: false,
        checked: Checked::NoBoard,
        why: None,
        defaults: class_defaults(&key_classes),
    };
    let (Ok(rules), Some((_, board)), Some(project)) = (
        app.document_state.rules_resolved(id),
        app.rules_board(id),
        app.document_state.project_by_id(id),
    ) else {
        return analysis;
    };
    analysis.has_board = true;
    analysis.flags = rules.rule_flags(board, &project.data.net_classes);
    analysis.defaults = board_defaults(&rules, board, &project.data.net_classes);
    for rule in rules.user_rules() {
        if let Some(items) = rules.scope_items(board, &rule.name) {
            analysis.scope.insert(rule.name.clone(), items.len());
        }
    }
    analysis.resolved = Some(rules);
    analysis
}

fn rules_checked(app: &Signex, id: ProjectId) -> Checked {
    let Some((path, _)) = app.rules_board(id) else {
        return Checked::NoBoard;
    };
    let Some(done) = app.document_state.pcb_drc.done_for(&path) else {
        return Checked::NotRun;
    };
    let revision = app
        .document_state
        .pcb_revisions
        .get(&path)
        .copied()
        .unwrap_or(0);
    // A rules edit is judged rule by rule against `used` (`Frame::result`),
    // so only the board and its net classes make the whole run stale here.
    Checked::Ran {
        stale: done.is_board_stale(revision, app.board_net_classes(&path)),
        results: done.report.rule_results(),
        used: done
            .report
            .rules
            .user_rules()
            .map(|r| (r.name.clone(), r.clone()))
            .collect(),
    }
}

fn rules_why(
    app: &Signex,
    id: ProjectId,
    analysis: &RulesAnalysis,
    name: Option<&str>,
) -> Option<(Effective, String)> {
    let row = analysis.table.row(name?)?;
    let rules = analysis.resolved.as_ref()?;
    let (_, board) = app.rules_board(id)?;
    sample(rules, board, row)
}

/// The value that governs the first net `row` takes in, on the layers and
/// objects it names, for its first limit, and that net's name. `None` for
/// an off or invalid rule or a rule with no net on the board.
fn sample(rules: &DrcRules, board: &PcbBoard, row: &RuleRow) -> Option<(Effective, String)> {
    let compiled = row.compiled.as_ref().filter(|_| row.applied)?;
    let field = row.limits.first()?.field;
    // A class-pair rule (#2398) is resolved with a net of the other class
    // across.
    let (net, other) = rules.first_pair_of(board, &row.name)?;
    let objects = compiled
        .pair
        .map_or([None, None], |[a, b]| [Some(a), Some(b)]);
    let layers = compiled.layers.unwrap_or(u32::MAX);
    let effective = rules.effective_between(field.limit_kind(), net, other, layers, objects);
    let net_name = board
        .nets
        .iter()
        .find(|n| n.number == net)
        .map(|n| n.name.clone())
        .unwrap_or_default();
    Some((effective, net_name))
}
