//! A BOM Studio tab's view state, kept per project in
//! [`crate::app::DocumentViewState::bom_studio_tabs`] until the project
//! closes: the top bar's settings, the filter and sort, the selected,
//! expanded and ticked lines, the columns, and the model built off the update
//! thread.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use signex_output::bom::studio::{
    Overage, Sourcing, StudioColumn, StudioColumnGroup, StudioFilter, StudioLine, StudioModel,
    StudioQuery,
};
use uuid::Uuid;

use super::export::{ExportState, OwedFile, SnapshotMeta};
use super::sourcing::SourcingView;
use crate::app::state::reads::ProjectTaken;

/// Where a designator sits: the sheet to open and the part to select there.
#[derive(Debug, Clone, PartialEq)]
pub struct PartPlace {
    /// The sheet's name, as the kid rows and the Sheets parameter show it.
    pub sheet: String,
    pub path: PathBuf,
    pub symbol: Uuid,
}

/// What the price cache holds, for the currency select and the footer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriceCache {
    /// Upper-case currency codes, sorted.
    pub currencies: Vec<String>,
    /// Distributor names, sorted.
    pub distributors: Vec<String>,
    /// When the newest cached price was fetched.
    pub newest: Option<DateTime<Utc>>,
}

/// What one build off the update thread answers with.
#[derive(Debug, Clone, PartialEq)]
pub struct StudioBuilt {
    pub model: StudioModel,
    /// The approved parts, offers and picks of the lines (#2793).
    pub sourcing: Sourcing,
    /// By designator.
    pub places: HashMap<String, PartPlace>,
    pub cache: PriceCache,
}

/// The one open popup of the top bar, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Variant,
    Currency,
    Columns,
}

/// Where the tab's build stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BuildState {
    /// Bumped by every request; an answer for another one is dropped.
    pub generation: u64,
    pub pending: bool,
    /// The sheet content count the last answer was built for.
    pub epoch: Option<u64>,
    /// The project's BOM alternates and picks the last request read; a
    /// change of them (an edit, an undo) asks for a build again.
    pub alternates_seen: Option<Vec<signex_types::project::BomLineAlternates>>,
    /// Why the last build failed, in words.
    pub error: Option<String>,
    /// What the last request read.
    pub(crate) requested: Option<ProjectTaken>,
    /// What the model shown was built from.
    pub(crate) taken: Option<ProjectTaken>,
}

/// What one project's BOM Studio tab holds.
#[derive(Debug, Clone)]
pub struct BomStudioTab {
    /// The variant the tab shows; `None` is Base. The project's active
    /// variant when the tab opens, or the one it was opened with from the
    /// Variant Manager.
    pub variant: Option<String>,
    /// Boards in the build: the project's Build quantity, the export
    /// dialog's too (#3715). This and the overages are the tab's copy of
    /// the project's (`bom_tab::settings`); a snapshot keeps its own.
    pub boards: u32,
    /// What the Build qty box shows, valid or not.
    pub boards_text: String,
    pub overage: Overage,
    /// What the Overage box shows, valid or not.
    pub overage_text: String,
    /// The lines that have an overage of their own, by line id; the others
    /// follow `overage`.
    pub line_overage: std::collections::BTreeMap<String, Overage>,
    /// The currency picked; `None` takes the first priced line's.
    pub currency: Option<String>,
    pub query: StudioQuery,
    /// The selected line, by [`StudioLine::id`].
    pub selected: Option<String>,
    pub expanded: BTreeSet<String>,
    pub checked: BTreeSet<String>,
    /// Every column of the chooser, in the order the chooser lists them.
    pub order: Vec<StudioColumn>,
    pub shown: HashSet<StudioColumn>,
    pub menu: Option<Menu>,
    /// The column whose grip is held in the chooser.
    pub drag: Option<StudioColumn>,
    pub built: Option<StudioBuilt>,
    pub build: BuildState,
    /// A Refresh prices run is going: the button is inert until it ends.
    pub refreshing: bool,
    /// The in-place edits, the row menu, Add MPN and Find alternates.
    pub edit: super::edit::EditState,
    /// The Export popover.
    pub export: ExportState,
    /// Files to write once the build under way lands (#4445).
    pub(super) owed_files: Vec<OwedFile>,
    /// `Some` for a tab opened from a `.snxbom`: read-only, never built.
    pub snapshot: Option<SnapshotMeta>,
    /// The column mode, the Sourcing pane and its divider.
    pub sourcing: SourcingView,
}

impl Default for BomStudioTab {
    fn default() -> Self {
        Self::seeded(None, 1, crate::bom_overage::DEFAULT)
    }
}

impl BomStudioTab {
    /// A tab on `variant` for `boards` boards and `overage`.
    pub fn seeded(variant: Option<String>, boards: u32, overage: Overage) -> Self {
        let no_suppliers: [&str; 0] = [];
        Self {
            variant,
            boards,
            boards_text: boards.to_string(),
            overage,
            overage_text: crate::bom_overage::percent_text(overage),
            line_overage: std::collections::BTreeMap::new(),
            currency: None,
            query: StudioQuery::default(),
            selected: None,
            expanded: BTreeSet::new(),
            checked: BTreeSet::new(),
            order: StudioColumn::catalog(&no_suppliers),
            shown: StudioColumn::default_chosen(&no_suppliers)
                .into_iter()
                .collect(),
            menu: None,
            drag: None,
            built: None,
            build: BuildState::default(),
            refreshing: false,
            edit: super::edit::EditState::default(),
            export: ExportState::default(),
            owed_files: Vec::new(),
            snapshot: None,
            sourcing: SourcingView::seeded(&no_suppliers),
        }
    }

    pub fn model(&self) -> Option<&StudioModel> {
        self.built.as_ref().map(|built| &built.model)
    }

    /// The distributors the price cache holds: the chooser's suppliers.
    pub fn suppliers(&self) -> Vec<String> {
        self.built
            .as_ref()
            .map(|built| built.cache.distributors.clone())
            .unwrap_or_default()
    }

    /// Take a finished build: the chooser lists the cache's suppliers, a
    /// selection or tick of a line that is gone is dropped.
    pub fn apply_built(&mut self, built: StudioBuilt) {
        let suppliers = built.cache.distributors.clone();
        if self.built.is_none() || self.suppliers() != suppliers {
            self.relist_suppliers(&suppliers);
        }
        let ids: HashSet<&str> = built
            .model
            .lines
            .iter()
            .map(|line| line.id.as_str())
            .collect();
        self.checked.retain(|id| ids.contains(id.as_str()));
        self.expanded.retain(|id| ids.contains(id.as_str()));
        if self.selected.as_deref().is_some_and(|id| !ids.contains(id)) {
            self.selected = None;
        }
        self.built = Some(built);
    }

    /// Make the chooser list one row per supplier. A column that stays keeps
    /// its place and its tick; a supplier new to the cache starts unticked.
    fn relist_suppliers(&mut self, suppliers: &[String]) {
        let catalog = StudioColumn::catalog(suppliers);
        let mut order: Vec<StudioColumn> = self
            .order
            .iter()
            .filter(|column| catalog.contains(column))
            .cloned()
            .collect();
        for column in &catalog {
            if !order.contains(column) {
                order.push(column.clone());
            }
        }
        // The chooser lists its groups in their own order; a new column
        // lands at the end of its group.
        order.sort_by_key(StudioColumn::group);
        self.shown.retain(|column| catalog.contains(column));
        self.sourcing.relist(&catalog, &self.order);
        self.order = order;
    }

    /// The lines the query shows, in order.
    pub fn visible_lines(&self) -> Vec<&StudioLine> {
        self.model()
            .map(|model| model.visible(&self.query))
            .unwrap_or_default()
    }

    /// The selected line, or the first one shown while the selection is
    /// gone or filtered out (as the mockup does).
    pub fn selected_line(&self) -> Option<&StudioLine> {
        let visible = self.visible_lines();
        let held = self
            .selected
            .as_deref()
            .and_then(|id| visible.iter().copied().find(|line| line.id == id));
        held.or_else(|| visible.first().copied())
    }

    /// Whether the filter box or a chip is narrowing the lines.
    pub fn has_filter(&self) -> bool {
        !self.query.text.is_empty() || self.query.filter != StudioFilter::All
    }

    /// The up and down keys: the selection one line along the table.
    pub fn move_selection(&mut self, down: bool) {
        let ids: Vec<String> = self
            .visible_lines()
            .iter()
            .map(|line| line.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        let at = self
            .selected_line()
            .and_then(|line| ids.iter().position(|id| *id == line.id));
        let next = match (at, down) {
            (Some(at), true) => (at + 1).min(ids.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
            (None, true) => 0,
            (None, false) => ids.len() - 1,
        };
        self.selected = Some(ids[next].clone());
    }

    /// A header press: sort by `column`, or turn the sort around when it is
    /// the column already sorted by.
    pub fn sort_by(&mut self, column: StudioColumn) {
        if matches!(column, StudioColumn::PerSupplier(_)) {
            return;
        }
        let sort = &mut self.query.sort;
        if sort.column == column {
            sort.descending = !sort.descending;
        } else {
            sort.column = column;
            sort.descending = false;
        }
    }

    /// The columns the table draws, in order: the ticked ones, each group's
    /// together in the chooser's order, Part then a supplier's group, then
    /// Sourcing, then Status. A supplier's group draws only in Compare
    /// mode, which has its own ticks.
    pub fn shown_columns(&self) -> Vec<StudioColumn> {
        let compare = self.sourcing.is_compare();
        let mut columns: Vec<StudioColumn> = self
            .order
            .iter()
            .filter(|column| self.is_shown(column))
            .filter(|column| compare || !matches!(column, StudioColumn::PerSupplier(_)))
            .cloned()
            .collect();
        columns.sort_by_key(|column| table_rank(column.group()));
        columns
    }

    /// The tick of `column` in the shown mode.
    pub fn is_shown(&self, column: &StudioColumn) -> bool {
        if self.sourcing.is_compare() {
            self.sourcing.shown_compare.contains(column)
        } else {
            self.shown.contains(column)
        }
    }

    /// "13 / 19": the ticked columns over every column of the chooser.
    pub fn column_counts(&self) -> (usize, usize) {
        let shown = self
            .order
            .iter()
            .filter(|column| self.is_shown(column))
            .count();
        (shown, self.order.len())
    }

    /// The chooser's tick of `column`, in the shown mode.
    pub fn toggle_column(&mut self, column: StudioColumn) {
        let set = if self.sourcing.is_compare() {
            &mut self.sourcing.shown_compare
        } else {
            &mut self.shown
        };
        if !set.remove(&column) {
            set.insert(column);
        }
    }

    /// Reset to default: the columns and order the shown mode opens with.
    pub fn reset_columns(&mut self) {
        let suppliers = self.suppliers();
        self.order = StudioColumn::catalog(&suppliers);
        self.shown = StudioColumn::default_chosen(&suppliers)
            .into_iter()
            .collect();
        self.sourcing.shown_compare = StudioColumn::default_compare(&suppliers)
            .into_iter()
            .collect();
    }

    /// Drop `dragged` where `onto` is. Only within a group, and never a
    /// pinned column or onto one.
    pub fn reorder(&mut self, dragged: &StudioColumn, onto: &StudioColumn) {
        let movable = |column: &StudioColumn| column.pin().is_none();
        if dragged == onto || dragged.group() != onto.group() || !movable(dragged) || !movable(onto)
        {
            return;
        }
        let (Some(from), Some(to)) = (
            self.order.iter().position(|c| c == dragged),
            self.order.iter().position(|c| c == onto),
        ) else {
            return;
        };
        let column = self.order.remove(from);
        self.order.insert(to, column);
    }
}

/// Where a group's columns draw in the table: Part, a supplier's group,
/// Sourcing, Status (mockup row 113's column order).
fn table_rank(group: StudioColumnGroup) -> u8 {
    match group {
        StudioColumnGroup::Part => 0,
        StudioColumnGroup::PerSupplier => 1,
        StudioColumnGroup::Sourcing => 2,
        StudioColumnGroup::Status => 3,
    }
}
