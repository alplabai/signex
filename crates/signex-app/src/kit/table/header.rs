//! The header row of a table: the kit header or a styled one, its headings
//! lined up with the cells under them.

use iced::advanced::widget::Id;
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Background, Element, Font, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::super::table_header::upper;
use super::row::TableColumn;
use super::spec::{HeaderStyle, TableHeader, TableSpec};
use super::{HEADER_BAND_ID, HEADER_RULE_ID, table_rule};

/// The header `spec` asks for over `columns`, or `None` when it is hidden.
pub(super) fn header<'a, M: 'a>(
    tokens: &ThemeTokens,
    spec: &TableSpec,
    columns: &[TableColumn<'a>],
) -> Option<Element<'a, M>> {
    let style = match spec.header {
        TableHeader::Hidden => return None,
        TableHeader::Styled(style) => style,
        TableHeader::Kit => {
            let cell = spec.effective_cell_padding();
            HeaderStyle {
                padding: Padding {
                    left: cell.left,
                    right: cell.right,
                    ..Padding::ZERO
                },
                ..HeaderStyle::kit(tokens)
            }
        }
    };
    let inset = style.inset.unwrap_or_else(|| lined_up_inset(spec));
    let mut line = Row::<Element<'a, M>>::new()
        .width(Length::Fill)
        .spacing(style.column_gap.unwrap_or(spec.column_gap));
    if inset != Padding::ZERO {
        line = line.padding(inset);
    }
    for (at, column) in columns.iter().enumerate() {
        let lead = if at == 0 { style.lead } else { 0.0 };
        line = line.push(heading(&style, column, lead));
    }
    let band = style.band;
    let band = container(line)
        .id(Id::new(HEADER_BAND_ID))
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: band.map(Background::Color),
            ..container::Style::default()
        });
    let mut whole = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(band.boxed());
    if style.rule {
        whole = whole.push(table_rule(tokens, HEADER_RULE_ID));
    }
    Some(whole.boxed())
}

/// The header row's padding that puts each heading over its cells: the
/// row inset, the row padding and the room an edge keeps on every row.
fn lined_up_inset(spec: &TableSpec) -> Padding {
    let edge = spec.edge_room(false);
    Padding {
        left: spec.row_inset.left + spec.row_padding.left + edge,
        right: spec.row_inset.right + spec.row_padding.right,
        ..Padding::ZERO
    }
}

/// One heading in its column's width, `lead` in from the column's start.
fn heading<'a, M: 'a>(style: &HeaderStyle, column: &TableColumn<'a>, lead: f32) -> Element<'a, M> {
    let label = if style.upper {
        upper(column.title.clone())
    } else {
        column.title.clone()
    };
    let mut words = text(label)
        .size(style.text_size)
        .color(style.ink)
        .wrapping(if style.wrap {
            Wrapping::default()
        } else {
            Wrapping::None
        });
    if style.medium {
        words = words.font(Font {
            weight: Weight::Medium,
            ..signex_widgets::ui_font::regular()
        });
    }
    let height = style.height.map_or(Length::Shrink, Length::Fixed);
    let inner_width = if lead > 0.0 {
        Length::Fill
    } else {
        column.width
    };
    let cell = container(words)
        .width(inner_width)
        .height(height)
        .padding(style.padding)
        .align_x(column.align)
        .align_y(Vertical::Center)
        .boxed();
    if lead <= 0.0 {
        return cell;
    }
    container(
        Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .push(Space::new().width(Length::Fixed(lead)).boxed())
            .push(cell),
    )
    .width(column.width)
    .boxed()
}
