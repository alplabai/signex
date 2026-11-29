//! The Components panel table (mockup row 52): applies a table message,
//! rebuilds the cache, and turns what the message owes into tasks: the
//! saved setups and last category written off the UI thread, the header strip moved with the
//! body.

use super::*;

use crate::library::messages::ComponentsTableMsg;
use crate::panels::components_panel::table::{
    BODY_SCROLL, HEADER_SCROLL, NavKey, NavOutcome, TableLine, scroll_to_show,
};

/// The background-write key of the saved setups.
const VIEWS_PREF: &str = crate::fonts::COMPONENTS_VIEWS_KEY;

impl Signex {
    pub(super) fn handle_components_table(&mut self, msg: ComponentsTableMsg) -> Task<Message> {
        match msg {
            ComponentsTableMsg::NavKeyPressed(nav) => return self.components_table_navigated(nav),
            ComponentsTableMsg::AcceptKeyPressed => return self.components_table_accepted(),
            _ => {}
        }
        let fx = self.library.components_panel.table.apply(msg);
        self.library.sync_view_caches_in(&self.ui_state.i18n);
        let mut tasks = Vec::new();
        if fx.save_prefs {
            let views = self.library.components_panel.table.prefs();
            tasks.push(crate::fonts::background_pref_write(VIEWS_PREF, move || {
                crate::fonts::write_components_views(&views)
            }));
        }
        if let Some(x) = fx.header_x {
            tasks.push(iced::widget::operation::scrollable::scroll_to(
                HEADER_SCROLL,
                iced::widget::scrollable::AbsoluteOffset {
                    x: Some(x),
                    y: None,
                },
                iced::widget::operation::Animation::Instant,
            ));
        }
        if fx.body_to_top {
            let table = &mut self.library.components_panel.table;
            table.scroll.y = 0.0;
            tasks.push(iced::widget::operation::scrollable::scroll_to(
                BODY_SCROLL,
                iced::widget::scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(0.0),
                },
                iced::widget::operation::Animation::Instant,
            ));
        }
        Task::batch(tasks)
    }

    /// An arrow key over the table: move the highlight, or open or close
    /// the highlighted group, and keep the highlighted line in view.
    fn components_table_navigated(&mut self, nav: NavKey) -> Task<Message> {
        let panel = &self.library.components_panel;
        let outcome = panel.table.navigate(panel.selected.as_ref(), nav);
        let mut tasks = Vec::new();
        match outcome {
            NavOutcome::Stay => return Task::none(),
            NavOutcome::ToggleGroup(path) => {
                return self.handle_components_table(ComponentsTableMsg::GroupToggled(path));
            }
            NavOutcome::HighlightGroup(path) => {
                self.library.components_panel.table.cursor = Some(path);
            }
            NavOutcome::SelectPart(key) => tasks.push(self.select_components_panel_row(key)),
        }
        let panel = &mut self.library.components_panel;
        let previews = panel.row_style.shows_previews();
        let table = &mut panel.table;
        let shown = table.highlighted_line(panel.selected.as_ref());
        if let Some(y) = shown
            .and_then(|at| scroll_to_show(at, table.scroll.y, table.scroll.viewport_h, previews))
        {
            table.scroll.y = y;
            tasks.push(iced::widget::operation::scrollable::scroll_to(
                BODY_SCROLL,
                iced::widget::scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
                iced::widget::operation::Animation::Instant,
            ));
        }
        Task::batch(tasks)
    }

    /// The key bound to `placement_accept` over the table: the highlighted
    /// part places (the row menu's Place, #2631); a highlighted group opens
    /// or closes.
    fn components_table_accepted(&mut self) -> Task<Message> {
        let panel = &self.library.components_panel;
        let table = &panel.table;
        let Some(line) = table
            .highlighted_line(panel.selected.as_ref())
            .and_then(|at| table.cache.lines.get(at))
        else {
            return Task::none();
        };
        match line {
            TableLine::Group { path, .. } => {
                let path = path.clone();
                self.handle_components_table(ComponentsTableMsg::GroupToggled(path))
            }
            TableLine::Row { row, .. } => {
                let Some(key) = table.cache.base.get(*row).map(|r| r.key.clone()) else {
                    return Task::none();
                };
                self.handle_components_panel_place(key.library_path, key.table, key.row_id)
            }
        }
    }
}
