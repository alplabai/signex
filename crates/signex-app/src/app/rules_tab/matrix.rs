//! The class-to-class clearance matrix in the app (#2398): what a cell
//! holds or falls back to, and the one edit path the tab's cells and
//! `rules_matrix_set` share. The cells are rules of the text
//! (`signex_drc_dsl::table::matrix`); the fallbacks are the core's
//! (`state/queries/rules/matrix.rs`). Behaviour: `docs/DRC_RULES.md`,
//! "Class matrix".

use signex_drc::LimitKind;
use signex_drc_dsl::table::matrix::{self, CellChange, CellKey};
use signex_drc_dsl::table::{RuleRow, RuleTable};
use signex_types::net_class::NetClass;
use signex_widgets::constraint_grid::{ClassPair, PairClearance, PairValues};

use super::drawing::PreviewTarget;
use super::source::store_drc_rules;
use super::{RulesTabState, rule_refusal};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::app::state::queries::rules::mm;
pub(crate) use crate::app::state::queries::rules::{MatrixDefaults, default_key};

/// The clearance a written cell holds, in mm.
fn written_mm(row: &RuleRow) -> Option<f64> {
    row.compiled
        .as_ref()?
        .limit(LimitKind::MinClearance)
        .map(mm)
}

/// The clearance a cell shows, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Shown {
    /// Its own rule's value.
    Written(f64),
    /// What it falls back to without a rule.
    Fallback(f64),
}

impl Shown {
    pub fn mm(self) -> f64 {
        match self {
            Shown::Written(mm) | Shown::Fallback(mm) => mm,
        }
    }
}

/// What the cell at `key` shows. An object pair with no rule of its own
/// shows its cell's All objects value; a whole cell with none shows its
/// fallback. `None` when nothing gives the pair a value.
pub(crate) fn shown(table: &RuleTable, defaults: &MatrixDefaults, key: &CellKey) -> Option<Shown> {
    if let Some(value) = matrix::cell(table, key).and_then(written_mm) {
        return Some(Shown::Written(value));
    }
    if key.pair.is_some() {
        let whole = CellKey {
            pair: None,
            ..key.clone()
        };
        return shown(table, defaults, &whole).map(|all| Shown::Fallback(all.mm()));
    }
    defaults
        .get(&default_key(key))
        .map(|nm| Shown::Fallback(mm(*nm)))
}

/// The matrix widget's read of the clearances: the project's classes by
/// index, the rule rows and the fallbacks.
pub(crate) struct ClassClearances<'a> {
    pub classes: &'a [String],
    pub table: &'a RuleTable,
    pub defaults: &'a MatrixDefaults,
}

impl ClassClearances<'_> {
    /// The cell of `pair`: the row class first, as a new rule is named.
    pub fn key(&self, pair: ClassPair) -> Option<CellKey> {
        let a = self.classes.get(pair.row)?;
        let b = self.classes.get(pair.col)?;
        Some(CellKey::new(a.clone(), b.clone()))
    }
}

impl PairValues for ClassClearances<'_> {
    fn resolve(&self, pair: ClassPair) -> Option<PairClearance> {
        let key = self.key(pair)?;
        // A pair nothing gives a value keeps a live cell, so it can be set.
        Some(match shown(self.table, self.defaults, &key) {
            Some(Shown::Written(value)) => PairClearance::Written(value),
            Some(Shown::Fallback(value)) => PairClearance::Fallback(value),
            None => PairClearance::Fallback(0.0),
        })
    }

    fn fallback(&self, pair: ClassPair) -> Option<f64> {
        let key = self.key(pair)?;
        self.defaults.get(&default_key(&key)).map(|nm| mm(*nm))
    }
}

/// What the matrix preview draws: a class pair, or one object pair of it,
/// at the value it shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MatrixPreview {
    pub key: CellKey,
    pub shown: Option<Shown>,
}

impl MatrixPreview {
    /// The drawing: two tracks for a class pair, the two objects for an
    /// object pair, at the shown gap. `None` while nothing gives a value.
    pub(super) fn drawing_target(self) -> Option<PreviewTarget> {
        let gap_mm = self.shown?.mm();
        let CellKey { a, b, pair, .. } = self.key;
        Some(match pair {
            None => PreviewTarget::ClassPair { a, b, gap_mm },
            Some(objects) => PreviewTarget::ObjectPair { objects, gap_mm },
        })
    }
}

/// The preview of the hovered cell or row, else of the pinned one.
pub(crate) fn matrix_preview(
    state: &RulesTabState,
    table: &RuleTable,
    defaults: &MatrixDefaults,
) -> Option<MatrixPreview> {
    let key = state
        .matrix_hover
        .as_ref()
        .or(state.matrix_pin.as_ref())?
        .clone();
    let shown = shown(table, defaults, &key);
    Some(MatrixPreview { key, shown })
}

impl Signex {
    /// The net classes of `id`, in table order.
    pub(crate) fn rules_classes(&self, id: ProjectId) -> Vec<NetClass> {
        rules_classes(self, id)
    }

    /// Keep the matrix widget's classes the project's, in table order. A
    /// change of classes drops the widget's pin and edit.
    pub(crate) fn sync_rules_matrix(&mut self, id: ProjectId) {
        sync_rules_matrix(self, id)
    }

    /// The fallback of every cell: resolved on the open board, else from
    /// the classes alone.
    pub(crate) fn rules_matrix_defaults(&self, id: ProjectId) -> MatrixDefaults {
        self.document_state.rules_matrix_defaults(id)
    }

    /// Set the cell at `key` of `id`'s matrix to `value` (empty clears it)
    /// as one undo step. Both classes must be the project's.
    pub(crate) fn set_matrix_cell(
        &mut self,
        id: ProjectId,
        key: &CellKey,
        value: &str,
    ) -> Result<CellChange, String> {
        set_matrix_cell(self, id, key, value)
    }
}

fn rules_classes(app: &Signex, id: ProjectId) -> Vec<NetClass> {
    #[cfg(test)]
    super::source::count_rules_copy();
    app.document_state.rules_net_classes(id).to_vec()
}

fn sync_rules_matrix(app: &mut Signex, id: ProjectId) {
    // Borrowed: the names are copied only when they changed.
    let project_classes = app.document_state.rules_net_classes(id);
    let tab = &mut app.document_view.project_tabs.entry(id).or_default().rules;
    let same = tab
        .matrix
        .classes()
        .iter()
        .map(|c| c.name.as_str())
        .eq(project_classes.iter().map(|c| c.name.as_str()));
    if !same {
        let classes = project_classes
            .iter()
            .map(|c| signex_widgets::constraint_grid::MatrixClass {
                name: c.name.clone(),
            })
            .collect();
        tab.matrix = signex_widgets::constraint_grid::ClassMatrix::new(classes);
    }
}

fn set_matrix_cell(
    app: &mut Signex,
    id: ProjectId,
    key: &CellKey,
    value: &str,
) -> Result<CellChange, String> {
    let (drc, change) =
        (app.document_state.matrix_cell_set(id, key, value)).map_err(rule_refusal)?;
    if let Some(drc) = drc {
        store_drc_rules(app, id, drc)?;
    }
    Ok(change)
}
