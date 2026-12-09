//! What happened in a BOM Studio tab, namespaced under
//! `ExportMsg::BomStudio` and routed to
//! [`Signex::dispatch_bom_studio_message`](super::update).

use signex_output::bom::studio::{StudioColumn, StudioFilter};

use super::sourcing::SourcingEvent;
use super::state::StudioBuilt;
use crate::app::state::ProjectId;
use crate::app::{ExportMsg, Message};

impl From<BomStudioMsg> for Message {
    fn from(msg: BomStudioMsg) -> Self {
        Self::Export(ExportMsg::BomStudio(msg))
    }
}

/// A BOM Studio message: something that happened in one project's tab, a
/// build that finished, or a kept setting that was written.
#[derive(Debug, Clone)]
pub enum BomStudioMsg {
    /// Refresh prices: pressed, finished, or the libraries read again.
    Refresh(super::refresh::RefreshMsg),
    /// Something happened in `project_id`'s tab.
    Tab {
        project_id: ProjectId,
        event: TabEvent,
    },
    /// A build off the update thread finished. `generation` says which
    /// request it answers.
    Built {
        project_id: ProjectId,
        generation: u64,
        result: Box<Result<StudioBuilt, String>>,
    },
    /// The rewrite of `key` in `prefs.json` that cut project `project_id`'s
    /// moved entry (#3715) finished, or why not.
    PrefsForgotten {
        project_id: ProjectId,
        key: super::BomPrefsKey,
        result: Result<(), String>,
    },
    /// The Export popover, a file saved, or a `.snxbom` opened.
    Export(super::export::ExportEvent),
}

/// What happened in a tab.
#[derive(Debug, Clone, PartialEq)]
pub enum TabEvent {
    /// The Variant select was pressed, or a press outside closed it.
    VariantMenuToggled,
    /// A variant was picked; `None` is Base.
    VariantPicked(Option<String>),
    /// The Build qty box was edited to this text.
    BuildQtyEdited(String),
    /// The Overage box was edited to this text.
    OverageEdited(String),
    CurrencyMenuToggled,
    CurrencyPicked(String),
    FilterEdited(String),
    /// A state chip was pressed.
    FilterPicked(StudioFilter),
    /// Esc: the filter box, then the chip, goes back to empty.
    FilterCleared,
    /// Ctrl+F: the filter box takes the keyboard.
    FilterFocusRequested,
    /// A column heading was pressed: sort by it, or turn the sort around.
    HeaderPressed(StudioColumn),
    /// A line was pressed, by its id.
    LineSelected(String),
    /// The ▸ of a line: its parts show or hide.
    LineToggled(String),
    LineChecked(String),
    /// The checkbox of the heading: every shown line, or none.
    AllChecked,
    /// The up or down key.
    SelectionMoved {
        down: bool,
    },
    /// Enter or Space: the selected line's parts show or hide.
    SelectionToggled,
    ColumnsMenuToggled,
    ColumnToggled(StudioColumn),
    ColumnsReset,
    /// A grip was pressed in the chooser.
    ColumnGripPressed(StudioColumn),
    /// The pointer was released over a chooser row.
    ColumnDropped(StudioColumn),
    /// Save as column preset… was pressed.
    ColumnPresetRequested,
    /// Cross-probe to schematic, for a line by its id.
    CrossProbeRequested(String),
    /// An in-place edit, the row menu, Add MPN or Find alternates.
    Edit(super::edit::EditEvent),
    /// Something happened in the pick rules, Compare suppliers or the
    /// Sourcing pane (#2793).
    Sourcing(SourcingEvent),
}
