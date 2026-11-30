//! What each table message does to the model. Pure: the dispatcher turns
//! the returned [`TableEffects`] into tasks (the preference write, the
//! header scroll) and rebuilds the cache afterwards.

use std::collections::HashSet;

use signex_library::components_view::{SortEdit, ViewSetup, group_paths};
use signex_library::templates::ColumnKey;

use super::state::{
    ColumnResize, ComponentsTable, MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH, TableDrag, TablePopover,
};
use crate::library::messages::{ComponentsTableMsg, HeaderAction, RangeBound, RangeFilterMsg};

/// What the dispatcher owes after a message.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableEffects {
    /// The saved setups or the category changed: write them to
    /// `prefs.json`, off the UI thread.
    pub save_prefs: bool,
    /// The body scrolled sideways: move the header strip with it.
    pub header_x: Option<f32>,
    /// The body is to scroll back to its top (a new category, Collapse
    /// all).
    pub body_to_top: bool,
}

impl ComponentsTable {
    /// Apply one message.
    pub fn apply(&mut self, msg: ComponentsTableMsg) -> TableEffects {
        let mut fx = TableEffects::default();
        match msg {
            ComponentsTableMsg::CategoryPicked(key) => {
                if self.category != key {
                    self.category = key;
                    self.popover = None;
                    self.resize = None;
                    self.drag = None;
                    self.cursor = None;
                    fx.body_to_top = true;
                    // The last category is remembered (Caner, 2026-11-27).
                    fx.save_prefs = true;
                }
            }
            ComponentsTableMsg::HeaderPressed(column) => {
                // A resize whose release was lost outside the table ends
                // here instead of sorting.
                if self.resize.is_some() {
                    return self.apply(ComponentsTableMsg::ResizeEnded);
                }
                let nested = self.shift_held;
                let sort_edit = if nested {
                    SortEdit::Additive
                } else {
                    SortEdit::Replacing
                };
                self.edit_setup_as(&mut fx, sort_edit, |s| s.click_sort(&column, nested));
            }
            ComponentsTableMsg::HeaderRightClicked(column) => {
                self.popover = Some(TablePopover::HeaderMenu(column));
            }
            ComponentsTableMsg::HeaderMenuPicked(action) => self.header_menu(action, &mut fx),
            ComponentsTableMsg::HeaderDragStarted(column) => {
                // As with a click: a resize whose release was lost ends here.
                if self.resize.is_some() {
                    return self.apply(ComponentsTableMsg::ResizeEnded);
                }
                self.drag = Some(TableDrag::Column {
                    column,
                    over: None,
                    left: false,
                });
            }
            ComponentsTableMsg::HeaderDragEntered(target) => {
                if let Some(TableDrag::Column { column, over, left }) = self.drag.as_mut() {
                    // Entering another header means the pressed one was
                    // left, even if its exit event came late or not at all.
                    if &target != column {
                        *left = true;
                    }
                    *over = Some(target);
                }
            }
            ComponentsTableMsg::HeaderDragLeft => {
                if let Some(TableDrag::Column { over, left, .. }) = self.drag.as_mut() {
                    *over = None;
                    *left = true;
                }
            }
            ComponentsTableMsg::GroupDragLeft => {
                if let Some(TableDrag::Group { over, .. }) = self.drag.as_mut() {
                    *over = None;
                }
            }
            ComponentsTableMsg::GroupDragStarted(level) => {
                self.drag = Some(TableDrag::Group { level, over: None });
            }
            ComponentsTableMsg::GroupDragEntered(target) => {
                if let Some(TableDrag::Group { over, .. }) = self.drag.as_mut() {
                    *over = Some(target);
                }
            }
            ComponentsTableMsg::DragEnded => return self.end_drag(),
            ComponentsTableMsg::PointerEntered => self.pointer_inside = true,
            ComponentsTableMsg::PointerLeft => self.pointer_inside = false,
            // Both need the panel's selection: `handle_components_table`.
            ComponentsTableMsg::NavKeyPressed(_) | ComponentsTableMsg::AcceptKeyPressed => {}
            ComponentsTableMsg::ResizeStarted(column) => {
                let width = self.width_of(&column);
                self.resize = Some(ColumnResize {
                    column,
                    start_width: width,
                    start_x: None,
                    width,
                });
            }
            ComponentsTableMsg::ResizeMoved(x) => {
                if let Some(r) = self.resize.as_mut() {
                    let start = *r.start_x.get_or_insert(x);
                    r.width = (r.start_width + x - start).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
                }
            }
            ComponentsTableMsg::ResizeEnded => {
                if let Some(r) = self.resize.take()
                    && r.width != r.start_width
                {
                    self.edit_setup(&mut fx, |s| s.set_width(&r.column, r.width));
                }
            }
            ComponentsTableMsg::GroupToggled(path) => {
                let open = self.open_groups.entry(self.category.clone()).or_default();
                if !open.remove(&path) {
                    open.insert(path);
                }
                // The keyboard highlight stays where it is: only the arrow
                // keys move it, so a clicked part keeps its selection tint.
                self.open_generation += 1;
            }
            ComponentsTableMsg::ExpandAllPressed => {
                let all: HashSet<_> = group_paths(&self.cache.nodes).into_iter().collect();
                self.open_groups.insert(self.category.clone(), all);
                self.open_generation += 1;
            }
            ComponentsTableMsg::CollapseAllPressed => {
                self.open_groups.remove(&self.category);
                self.cursor = None;
                self.open_generation += 1;
                fx.body_to_top = true;
            }
            ComponentsTableMsg::GroupMenuToggled => self.toggle_popover(TablePopover::GroupMenu),
            ComponentsTableMsg::GroupAdded(column) => {
                self.popover = None;
                self.edit_setup(&mut fx, |s| {
                    let innermost = s.group.len();
                    s.insert_group(&column, innermost);
                });
            }
            ComponentsTableMsg::GroupFlipped(level) => {
                self.edit_setup(&mut fx, |s| s.flip_group(level));
            }
            ComponentsTableMsg::GroupRemoved(level) => {
                self.edit_setup(&mut fx, |s| s.remove_group(level));
            }
            ComponentsTableMsg::ColumnsToggled => {
                self.column_search.clear();
                self.toggle_popover(TablePopover::Columns);
            }
            ComponentsTableMsg::ColumnShown { column, shown } => {
                self.edit_setup(&mut fx, |s| {
                    if shown {
                        s.show_column(&column);
                    } else {
                        s.hide_column(&column);
                    }
                });
            }
            ComponentsTableMsg::ColumnMoved { column, later } => {
                let delta = if later { 1 } else { -1 };
                self.edit_setup(&mut fx, |s| s.move_column_by(&column, delta));
            }
            ComponentsTableMsg::ColumnSearchChanged(text) => self.column_search = text,
            ComponentsTableMsg::ResetPressed => {
                // Back to the category's configuration, which then follows
                // later template edits. Pins are not part of the setup's
                // default and stay.
                let key = self.category.pref_key().to_owned();
                if let Some(saved) = self.setups.remove(&key) {
                    if !saved.pinned.is_empty() && saved.pinned != self.cache.default_view.pinned {
                        let mut kept =
                            ViewSetup::from_view(&self.cache.default_view, &self.cache.offered);
                        kept.pinned = saved.pinned;
                        self.setups.insert(key, kept);
                    }
                    fx.save_prefs = true;
                }
            }
            ComponentsTableMsg::FilterToggled => self.toggle_popover(TablePopover::Filter),
            ComponentsTableMsg::InStockToggled(on) => self.filters_mut().in_stock = on,
            ComponentsTableMsg::RangeFilter(msg) => self.range_filter(msg),
            ComponentsTableMsg::BoundPrefixPicked { key, high, prefix } => {
                let range = &mut self.filters_mut().range;
                range.close_prefix_menu();
                range.set_any_prefix(&key, high, prefix.is_none());
                if let Some(prefix) = prefix {
                    let bound = if high {
                        RangeBound::High
                    } else {
                        RangeBound::Low
                    };
                    range.apply(RangeFilterMsg::PrefixPicked { key, bound, prefix });
                }
            }
            ComponentsTableMsg::RangeTargetPicked { key, on } => {
                self.filters_mut().range.set_target(&key, on);
            }
            ComponentsTableMsg::FiltersCleared => {
                self.filters.remove(&self.category);
            }
            ComponentsTableMsg::PopoverDismissed => self.popover = None,
            ComponentsTableMsg::ListOnlyPicked(list_only) => self.list_only = list_only,
            ComponentsTableMsg::Scrolled { x, y, viewport_h } => {
                if x != self.scroll.x {
                    fx.header_x = Some(x);
                }
                self.scroll.x = x;
                self.scroll.y = y;
                self.scroll.viewport_h = viewport_h;
            }
            ComponentsTableMsg::PinToggled(name) => self.toggle_pin(&name, &mut fx),
            ComponentsTableMsg::ShowAllParametersToggled => {
                self.show_all_parameters = !self.show_all_parameters;
            }
            ComponentsTableMsg::TextFilterToggled { column, value } => {
                self.filters_mut().toggle_text(&column, &value);
            }
            ComponentsTableMsg::FootprintViewPicked(view) => self.footprint_view = view,
            // Opening is IO: the dispatcher handles these before `apply`.
            ComponentsTableMsg::DocumentOpened(_)
            | ComponentsTableMsg::DistributorOpened
            | ComponentsTableMsg::PlacedPartOpened { .. } => {}
        }
        fx
    }

    /// Change the category's setup and mark it saved per user (decision 1).
    /// The edit is made on the setup as shown; what the saved setup holds
    /// for columns not offered now (an unmounted library's) is kept
    /// (#3236), sort keys included unless the edit replaces the sort.
    fn edit_setup(&mut self, fx: &mut TableEffects, edit: impl FnOnce(&mut ViewSetup)) {
        self.edit_setup_as(fx, SortEdit::Additive, edit);
    }

    /// [`Self::edit_setup`] for an edit that adds to the sort or replaces
    /// it (a plain header click, Sort ascending / descending), Caner,
    /// 2026-11-29, #3246.
    fn edit_setup_as(
        &mut self,
        fx: &mut TableEffects,
        sort_edit: SortEdit,
        edit: impl FnOnce(&mut ViewSetup),
    ) {
        let mut setup = self.cache.setup.clone();
        edit(&mut setup);
        if setup == self.cache.setup {
            return;
        }
        let key = self.category.pref_key().to_owned();
        let saved = match self.setups.get(&key) {
            Some(saved) => setup.clone().keeping_unoffered(
                saved,
                &self.cache.setup,
                &self.cache.offered,
                sort_edit,
            ),
            None => setup.clone(),
        };
        self.cache.setup = setup;
        self.setups.insert(key, saved);
        // Group paths may no longer exist.
        self.cursor = None;
        fx.save_prefs = true;
    }

    /// The release of a header or chip press: a move to the header or chip
    /// the pointer is over, or the click's sort when it never left.
    fn end_drag(&mut self) -> TableEffects {
        let mut fx = TableEffects::default();
        match self.drag.take() {
            Some(TableDrag::Column {
                column,
                left: false,
                ..
            }) => {
                return self.apply(ComponentsTableMsg::HeaderPressed(column));
            }
            Some(TableDrag::Column {
                column,
                over: Some(target),
                ..
            }) if target != column => {
                let order = self.cache.setup.visible_columns();
                let place = |c: &ColumnKey| order.iter().position(|o| o == c);
                let after = place(&column) < place(&target);
                self.edit_setup(&mut fx, |s| s.move_column_to(&column, &target, after));
            }
            Some(TableDrag::Group {
                level,
                over: Some(target),
            }) if target != level => {
                self.edit_setup(&mut fx, |s| {
                    let Some(column) = s.group.get(level).map(|k| k.column.clone()) else {
                        return;
                    };
                    // `insert_group` drops before an index of the list as it
                    // is: past the target when moving later.
                    s.insert_group(&column, if target > level { target + 1 } else { target });
                });
            }
            _ => {}
        }
        fx
    }

    fn header_menu(&mut self, action: HeaderAction, fx: &mut TableEffects) {
        let Some(TablePopover::HeaderMenu(column)) = self.popover.take() else {
            return;
        };
        match action {
            HeaderAction::SortAscending => {
                self.edit_setup_as(fx, SortEdit::Replacing, |s| s.sort_only(&column, false));
            }
            HeaderAction::SortDescending => {
                self.edit_setup_as(fx, SortEdit::Replacing, |s| s.sort_only(&column, true));
            }
            HeaderAction::ToggleSort => self.edit_setup(fx, |s| s.toggle_in_sort(&column)),
            HeaderAction::ToggleGroup => self.edit_setup(fx, |s| s.toggle_group(&column)),
            HeaderAction::Hide => self.edit_setup(fx, |s| s.hide_column(&column)),
            HeaderAction::ResetWidth => self.edit_setup(fx, |s| s.reset_width(&column)),
            HeaderAction::OpenColumns => {
                self.column_search.clear();
                self.popover = Some(TablePopover::Columns);
            }
        }
    }

    fn toggle_popover(&mut self, which: TablePopover) {
        self.popover = if self.popover.as_ref() == Some(&which) {
            None
        } else {
            Some(which)
        };
    }

    fn range_filter(&mut self, msg: RangeFilterMsg) {
        let picked = match &msg {
            RangeFilterMsg::ColumnPicked { key, .. } => Some(key.clone()),
            _ => None,
        };
        let is_new = picked
            .as_ref()
            .is_some_and(|key| self.filters().is_none_or(|f| f.range.get(key).is_none()));
        let min_to_max = picked.as_ref().is_some_and(|key| self.cache.is_range(key));
        let filters = self.filters_mut();
        filters.range.apply(msg);
        if let (Some(key), true) = (picked, is_new) {
            filters.range.start_panel_filter(&key, min_to_max);
        }
    }

    /// Pin or unpin `name` for the selected part's category.
    fn toggle_pin(&mut self, name: &str, fx: &mut TableEffects) {
        let details = &self.cache.details;
        if details.key.is_none() {
            return;
        }
        let key = details.category.pref_key().to_owned();
        let mut setup = match self.setups.get(&key) {
            Some(saved) => saved.clone(),
            None => ViewSetup::from_view(&details.view, &details.offered),
        };
        setup.toggle_pin(name);
        if details.category == self.category {
            self.cache.setup.pinned = setup.pinned.clone();
        }
        self.setups.insert(key, setup);
        fx.save_prefs = true;
    }
}

/// The columns "+ Group" offers: groupable ones not yet a level.
pub fn group_choices(setup: &ViewSetup) -> Vec<ColumnKey> {
    setup
        .order
        .iter()
        .filter(|c| super::columns::is_groupable(c))
        .filter(|c| !setup.group.iter().any(|k| k.column == **c))
        .cloned()
        .collect()
}

/// Whether `event`, seen anywhere in any window while a column is being
/// resized, ends the resize: a left-button release (inside the table or
/// not, captured or not), the pointer leaving the window, or the window
/// losing focus. Otherwise a release outside the table is never seen and
/// the width keeps following the pointer (#3236).
pub(crate) fn ends_column_resize(event: &iced::Event) -> bool {
    use iced::mouse::{Button, Event as Mouse};
    matches!(
        event,
        iced::Event::Mouse(Mouse::ButtonReleased(Button::Left) | Mouse::CursorLeft)
            | iced::Event::Window(iced::window::Event::Unfocused)
    )
}
