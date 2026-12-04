//! A list panel: a toolbar of controls, then the kit table with its header,
//! rows and empty state. The surface passes the toolbar controls, columns
//! and rows as data. It is the body of a [`super::panel`] in its pane
//! scroller, which keeps the side insets: the toolbar adds only the top and
//! bottom.

use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;

use super::empty_state::EmptyState;
use super::inset;
use super::metrics::LIST_TOOLBAR_GAP;
use super::table::{TableColumn, TableRow, TableSpec, table_with};

/// What a list panel shows.
pub struct ListPanel<'a, M> {
    /// Controls above the table (a search field, filter chips, buttons).
    pub toolbar: Vec<Element<'a, M>>,
    pub columns: Vec<TableColumn<'a>>,
    pub rows: Vec<TableRow<'a, M>>,
    /// Shown under the header when there are no rows.
    pub empty: EmptyState<'a, M>,
    /// Row height, header visibility and child indent of the table.
    pub options: TableSpec,
}

/// The toolbar (when it has controls), then the table.
pub fn list_panel<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    spec: ListPanel<'a, M>,
) -> Element<'a, M> {
    let mut column = Column::<Element<'a, M>>::new().width(Length::Fill);
    if !spec.toolbar.is_empty() {
        let mut bar = Row::<Element<'a, M>>::new()
            .spacing(LIST_TOOLBAR_GAP)
            .align_y(Alignment::Center);
        for control in spec.toolbar {
            bar = bar.push(control);
        }
        column = column.push(
            container(bar)
                .width(Length::Fill)
                .padding(inset::panel_scrolled())
                .boxed(),
        );
    }
    column
        .push(table_with(
            tokens,
            &spec.options,
            &spec.columns,
            spec.rows,
            spec.empty,
        ))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::{Label, text};

    fn u(s: &'static str) -> Label<'static> {
        UserText::new(s).into()
    }

    fn spec<'a>(with_rows: bool) -> ListPanel<'a, ()> {
        ListPanel {
            toolbar: vec![text(u("Filter")).boxed()],
            columns: vec![TableColumn {
                title: u("Name"),
                width: Length::Fill,
            }],
            rows: if with_rows {
                vec![TableRow::text(vec![u("R1")])]
            } else {
                Vec::new()
            },
            empty: EmptyState {
                title: u("No parts"),
                hint: Some(u("Place one to see it here")),
                actions: Vec::new(),
            },
            options: TableSpec::default(),
        }
    }

    /// The table options pass through: a hidden header and a taller row.
    #[test]
    fn the_table_options_pass_through() {
        use crate::layout_probe::lay_out_containers;
        use iced::advanced::widget::Id;
        let window = iced::Size::new(300.0, 300.0);
        let t = theme_tokens(ThemeId::GraphiteLight);
        let mut panel = spec(true);
        panel.options = TableSpec::default().show_header(false).row_height(40.0);
        panel.rows = vec![TableRow::text(vec![u("R1")]).id(Id::new("row"))];
        let laid = lay_out_texts(list_panel(&t, panel), window);
        assert!(laid.iter().all(|l| l.text != "NAME"));
        let mut panel = spec(true);
        panel.options = TableSpec::default().row_height(40.0);
        panel.rows = vec![TableRow::text(vec![u("R1")]).id(Id::new("row"))];
        let boxes = lay_out_containers(list_panel(&t, panel), window);
        let row = boxes.iter().find(|(i, _)| *i == Id::new("row")).unwrap();
        assert!((row.1.height - 40.0).abs() < 0.5);
    }

    /// Toolbar, then header, then rows; with no rows the empty state replaces
    /// the rows and its title and hint show.
    #[test]
    fn toolbar_header_rows_in_order_and_the_empty_state_without_rows() {
        let window = iced::Size::new(300.0, 300.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let laid = lay_out_texts(list_panel(&t, spec(true)), window);
            let y = |s: &str| find(&laid, s).bounds.y;
            assert!(y("Filter") < y("NAME") && y("NAME") < y("R1"), "{id:?}");
            assert!(laid.iter().all(|l| l.text != "No parts"), "{id:?}");
            let none = lay_out_texts(list_panel(&t, spec(false)), window);
            assert!(
                find(&none, "No parts").bounds.y > find(&none, "NAME").bounds.y,
                "{id:?}"
            );
            assert!(
                none.iter().any(|l| l.text == "Place one to see it here"),
                "{id:?}"
            );
        }
    }

    /// #3480: a list panel as the body of the kit panel keeps K0's insets:
    /// the toolbar starts one side inset in from the left (not two), and the
    /// rows end before the inset and the bar's room at the right.
    #[test]
    fn a_list_panel_in_the_kit_panel_keeps_the_scroll_margins() {
        use super::super::metrics::{PANE_SCROLL_ROOM, PANEL_SIDE_INSET};
        use super::super::panel::{Panel, PanelBody, panel};
        let window = iced::Size::new(300.0, 300.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let body = PanelBody::Scrolled {
                content: list_panel(&t, spec(true)),
                scroll_id: None,
            };
            let laid = lay_out_texts(panel(&t, Panel::new(u("Objects"), body)), window);
            let filter = find(&laid, "Filter").bounds;
            assert!(
                (filter.x - PANEL_SIDE_INSET).abs() < 0.5,
                "{id:?}: toolbar at {}",
                filter.x
            );
            let end = window.width - PANEL_SIDE_INSET - PANE_SCROLL_ROOM;
            for text in ["NAME", "R1"] {
                let b = find(&laid, text).bounds;
                assert!(b.x >= PANEL_SIDE_INSET - 0.5, "{id:?}: {text} at {}", b.x);
                assert!(
                    b.x + b.width <= end + 0.5,
                    "{id:?}: {text} ends at {}",
                    b.x + b.width
                );
            }
        }
    }
}
