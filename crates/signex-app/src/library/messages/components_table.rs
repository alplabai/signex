//! Messages of the Components panel table (mockup row 52):
//! category, columns, sort, grouping, range filters and the Details
//! parameter pins. Routed by `dispatch/library/components_table.rs`.

use signex_library::components_view::GroupPath;
use signex_library::templates::ColumnKey;

use super::RangeFilterMsg;
use crate::panels::components_panel::table::{CategoryKey, NavKey};

/// A header menu entry (right-click on a column header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderAction {
    SortAscending,
    SortDescending,
    /// Add to sort / Remove from sort.
    ToggleSort,
    /// Group by this / Remove from groups.
    ToggleGroup,
    Hide,
    ResetWidth,
    /// Columns…: the Columns picker opens.
    OpenColumns,
}

/// Something the user did to the Components panel table.
#[derive(Debug, Clone, PartialEq)]
pub enum ComponentsTableMsg {
    /// The category picker picked a category.
    CategoryPicked(CategoryKey),
    /// A header was clicked: sort by it (nested while Shift is held).
    HeaderPressed(ColumnKey),
    /// A header was right-clicked: its menu opens.
    HeaderRightClicked(ColumnKey),
    /// An entry of the open header menu was picked.
    HeaderMenuPicked(HeaderAction),
    /// The pointer went down on a header: a drag that ends on another
    /// header moves the column, one that ends in place sorts by it.
    HeaderDragStarted(ColumnKey),
    /// The dragged header's pointer entered a header.
    HeaderDragEntered(ColumnKey),
    /// The dragged header's pointer left a header.
    HeaderDragLeft,
    /// The pointer went down on a group chip (level, outermost first).
    GroupDragStarted(usize),
    /// The dragged chip's pointer entered a chip.
    GroupDragEntered(usize),
    /// The dragged chip's pointer left a chip.
    GroupDragLeft,
    /// The pointer was released while a header or chip was pressed.
    DragEnded,
    /// The pointer entered or left the table.
    PointerEntered,
    PointerLeft,
    /// An arrow key was pressed over the table. Needs the panel's
    /// selection, so the dispatcher handles it.
    NavKeyPressed(NavKey),
    /// The key bound to `placement_accept` was pressed over the table: the
    /// highlighted part places, a highlighted group opens or closes.
    AcceptKeyPressed,
    /// The pointer went down on a column's resize handle.
    ResizeStarted(ColumnKey),
    /// The pointer moved over the header strip, `x` from its left edge.
    ResizeMoved(f32),
    /// The pointer was released while resizing: the width is saved.
    ResizeEnded,
    /// A group line was clicked: it opens or closes.
    GroupToggled(GroupPath),
    ExpandAllPressed,
    CollapseAllPressed,
    /// The group bar's "+ Group" was pressed: its column menu opens.
    GroupMenuToggled,
    /// A column was picked in the "+ Group" menu: a new innermost level.
    GroupAdded(ColumnKey),
    /// A group chip's arrow was pressed: the level's direction flips.
    GroupFlipped(usize),
    /// A group chip's ✕ was pressed.
    GroupRemoved(usize),
    /// The Columns button was pressed.
    ColumnsToggled,
    /// A Columns picker check box was ticked or cleared.
    ColumnShown {
        column: ColumnKey,
        shown: bool,
    },
    /// A Columns picker ↑ / ↓ was pressed.
    ColumnMoved {
        column: ColumnKey,
        later: bool,
    },
    /// The Columns picker's search field was edited.
    ColumnSearchChanged(String),
    /// Reset to category default, in the Columns picker.
    ResetPressed,
    /// The Filter button was pressed.
    FilterToggled,
    /// In stock only, in the Filter popover.
    InStockToggled(bool),
    /// An edit of one of the category's range filters.
    RangeFilter(RangeFilterMsg),
    /// A bound's prefix menu of the range filter on `key` was picked: a
    /// prefix, or `None` for Any prefix (mockup row 52).
    BoundPrefixPicked {
        key: String,
        high: bool,
        prefix: Option<signex_types::quantity::SiPrefix>,
    },
    /// A min-to-max filter's target was picked: Covers, Min or Max.
    RangeTargetPicked {
        key: String,
        on: signex_library::RangeOn,
    },
    /// Clear filters, in the Filter popover or the empty table.
    FiltersCleared,
    /// A press outside the open popover, or its ✕, or Esc.
    PopoverDismissed,
    /// The view switch: list only (`true`) or list with details.
    ListOnlyPicked(bool),
    /// The table body scrolled.
    Scrolled {
        x: f32,
        y: f32,
        viewport_h: f32,
    },
    /// A Details parameter's star was pressed: pin or unpin it for the
    /// category.
    PinToggled(String),
    /// Show all / Show less under the pinned Details parameters.
    ShowAllParametersToggled,
    /// A text-value chip of the Filter popover was pressed: `value` (a
    /// `CellValue::text_chip_key`) of the column `column` (a
    /// `ColumnKey::as_str`) is picked or dropped.
    TextFilterToggled {
        column: String,
        value: String,
    },
    /// The footprint preview's 2D / 3D switch was set.
    FootprintViewPicked(crate::panels::components_panel::table::FootprintView),
    /// A document of the selected part was pressed: the Datasheet button
    /// (index 0, the primary) or a link under References; the index is
    /// into `ComponentRow::documents`. Opened off the update thread.
    DocumentOpened(usize),
    /// The Distributor button was pressed: the selected part's first
    /// listed distributor page opens.
    DistributorOpened,
    /// A placed reference under Details' Placed was pressed: the sheet
    /// opens (or comes forward) and the symbol is selected there.
    PlacedPartOpened {
        sheet: std::path::PathBuf,
        symbol_id: uuid::Uuid,
    },
}
