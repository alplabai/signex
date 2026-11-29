//! The Components panel table (mockup row 52): applies a table message,
//! rebuilds the cache, and turns what the message owes into tasks: the
//! saved setups and last category written off the UI thread, the header strip moved with the
//! body.

use super::*;

use crate::library::messages::{ComponentsTableMsg, PlacedPartMsg};
use crate::panels::components_panel::table::{BODY_SCROLL, HEADER_SCROLL};

/// The background-write key of the saved setups.
const VIEWS_PREF: &str = crate::fonts::COMPONENTS_VIEWS_KEY;

impl Signex {
    pub(super) fn handle_components_table(&mut self, msg: ComponentsTableMsg) -> Task<Message> {
        match msg {
            ComponentsTableMsg::DocumentOpened(index) => self.open_selected_document(index),
            ComponentsTableMsg::DistributorOpened => self.open_selected_distributor(),
            msg => self.apply_table_message(msg),
        }
    }

    /// Open document `index` of the selected part's row (the Datasheet
    /// button, or a link under References) through the datasheet opener.
    /// A link that is not `http(s)` is refused with the advice line.
    fn open_selected_document(&mut self, index: usize) -> Task<Message> {
        use crate::library::placed_part::{location_of, opener::open_task};
        let Some(key) = self.library.components_panel.selected.clone() else {
            return Task::none();
        };
        let libraries = &self.library.open_libraries;
        let Some((lib, row)) = crate::panels::components_panel::table::cache::row_at(libraries, &key)
        else {
            return Task::none();
        };
        let part = row.internal_pn.as_str().to_owned();
        let Some(doc) = row
            .documents()
            .into_iter()
            .nth(index)
            .filter(|doc| !doc.source.is_empty())
        else {
            return Task::none();
        };
        match location_of(&doc.source, &lib.root) {
            Some(location) => open_task(
                location,
                part,
                self.library.datasheet_opener,
                self.ui_state.io.opener,
            ),
            None => Task::done(Message::Library(LibraryMessage::PlacedPart(
                PlacedPartMsg::DatasheetOpenFailed(format!(
                    "Fix the datasheet link of {part}: it must start with https:// or http://."
                )),
            ))),
        }
    }

    /// Open the first web page the selected part's row lists for a
    /// distributor.
    fn open_selected_distributor(&mut self) -> Task<Message> {
        let table = &self.library.components_panel.table;
        let (Some(key), Some(url)) = (
            self.library.components_panel.selected.as_ref(),
            table.cache.details.distributor_page.clone(),
        ) else {
            return Task::none();
        };
        if table.cache.details.key.as_ref() != Some(key) {
            return Task::none();
        }
        let part = crate::panels::components_panel::table::cache::row_at(
            &self.library.open_libraries,
            key,
        )
        .map_or_else(String::new, |(_, row)| row.internal_pn.as_str().to_owned());
        crate::library::placed_part::opener::open_page_task(url, part, self.ui_state.io.opener)
    }

    fn apply_table_message(&mut self, msg: ComponentsTableMsg) -> Task<Message> {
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
}
