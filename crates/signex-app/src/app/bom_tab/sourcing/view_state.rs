//! What a BOM Studio tab remembers of its sourcing views (#2793): the column
//! mode, the Compare columns' own ticks, the Price breaks toggle, the
//! Sourcing pane's share of the body and whether it is collapsed, and the
//! two drags in progress. Kept in the tab, so it outlives a rebuild.

use std::collections::HashSet;

use signex_output::bom::studio::StudioColumn;

/// The pane's default share of the body, in thousandths.
pub const DEFAULT_PERMILLE: u16 = 420;
/// The least and the most of the body the pane takes while it is open.
pub const MIN_PERMILLE: u16 = 150;
pub const MAX_PERMILLE: u16 = 800;

/// Which columns the table draws: today's chosen supplier, or every
/// supplier side by side.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColumnMode {
    #[default]
    Chosen,
    Compare,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourcingView {
    pub mode: ColumnMode,
    /// The chooser's ticks in Compare mode; Chosen mode's are
    /// `BomStudioTab::shown`.
    pub shown_compare: HashSet<StudioColumn>,
    /// Price breaks: every cell of the pane shows its full table.
    pub breaks_open: bool,
    /// The pane's share of the body, in thousandths.
    pub permille: u16,
    pub collapsed: bool,
    /// The divider is held and follows the pointer.
    pub divider_held: bool,
    /// The grip held in the pane: the line's id and the part's place.
    pub part_drag: Option<(String, usize)>,
    /// What the Overage box of a line shows while it is typed in, valid or
    /// not: the line's id and the text.
    pub overage_draft: Option<(String, String)>,
}

impl SourcingView {
    pub fn seeded<S: AsRef<str>>(suppliers: &[S]) -> Self {
        Self {
            mode: ColumnMode::Chosen,
            shown_compare: StudioColumn::default_compare(suppliers)
                .into_iter()
                .collect(),
            breaks_open: false,
            permille: DEFAULT_PERMILLE,
            collapsed: false,
            divider_held: false,
            part_drag: None,
            overage_draft: None,
        }
    }

    pub fn is_compare(&self) -> bool {
        self.mode == ColumnMode::Compare
    }

    /// The cache's suppliers changed: a column that is gone leaves the
    /// Compare ticks, a supplier new to the chooser starts ticked there.
    pub fn relist(&mut self, catalog: &[StudioColumn], old: &[StudioColumn]) {
        self.shown_compare.retain(|column| catalog.contains(column));
        for column in catalog {
            if matches!(column, StudioColumn::PerSupplier(_)) && !old.contains(column) {
                self.shown_compare.insert(column.clone());
            }
        }
    }

    /// The pointer is `from_top` of the body down (0 is the top edge): the
    /// pane takes what is below it, within its least and most.
    pub fn move_divider(&mut self, from_top: f32) {
        if !from_top.is_finite() {
            return;
        }
        let below = ((1.0 - from_top.clamp(0.0, 1.0)) * 1000.0).round();
        self.permille = (below as u16).clamp(MIN_PERMILLE, MAX_PERMILLE);
    }
}
