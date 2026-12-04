//! The Net Inspector with a board in view (#2403): the board's nets, each
//! with its routed length, vias, pads, state and its Select and Highlight.

use iced::widget::{column, container};
use iced::{Element, Length, Widget as _};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_widgets::{Label, text};

use super::by_net::PINS_W;
use super::{BoardNetRow, BoardNetView, NetInspectorMsg, SP, TS, msg};
use crate::kit::{self, EmptyState, TableCell, TableColumn, TableRow, TableSpec};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ChromeMetrics, ti, tokens::resolve};

const CM: ChromeMetrics = ChromeMetrics::DEFAULT;
/// Width of the Length column of a board net row.
const LENGTH_W: f32 = TS.body * 6.5;
/// Width of the routed state column.
const STATE_W: f32 = TS.body * 5.0;

/// The filter, the board's nets and the footer.
pub(super) fn view<'a>(ctx: &'a PanelContext, board: &'a BoardNetView) -> Element<'a, PanelMsg> {
    let summary = t!(
        ctx.i18n,
        ids::BOARD_NETS_SUMMARY,
        "shown" => board.nets.len(),
        "total" => board.total
    );
    column![
        super::filter_field(
            ctx,
            ids::PANELS_NET_INSPECTOR_FILTER,
            &ctx.net_inspector.filter
        ),
        table(ctx, board),
        crate::kit::divider::horizontal(&ctx.tokens),
        super::footer(ctx, summary, None),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// A column of `content` px of room: the table's cell padding comes on top.
fn width_of(content: f32) -> Length {
    Length::Fixed(content + kit::table_header::padding().x())
}

/// The heading row, then one row per net, in the kit table.
fn table<'a>(ctx: &'a PanelContext, view: &'a BoardNetView) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let head = |id: MessageId, width: Length| TableColumn::new(t!(i18n, id), width);
    let blank = || TableColumn::new(UserText::new(""), Length::Shrink);
    let columns = vec![
        head(ids::PANELS_NET_INSPECTOR_COLUMN_NET, Length::Fill),
        head(ids::BOARD_NETS_COLUMN_LENGTH, width_of(LENGTH_W)),
        head(ids::BOARD_NETS_COLUMN_VIAS, width_of(PINS_W)),
        head(ids::BOARD_NETS_COLUMN_PADS, width_of(PINS_W)),
        head(ids::BOARD_NETS_COLUMN_STATE, width_of(STATE_W)),
        blank(),
        blank(),
    ];
    let rows = view.nets.iter().map(|net| net_row(ctx, net)).collect();
    let empty = EmptyState {
        title: t!(i18n, ids::BOARD_NETS_EMPTY).into(),
        hint: None,
        actions: Vec::new(),
    };
    let spec = TableSpec::default().row_height(CM.field);
    super::scrolled(
        ctx,
        kit::table_with(&ctx.tokens, &spec, &columns, rows, empty),
    )
}

/// A board net: name, length, vias, pads, state, then its two actions.
fn net_row<'a>(ctx: &'a PanelContext, net: &'a BoardNetRow) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let (ink, muted) = (ti(tokens.text), resolve(tokens).ink3);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let length = signex_types::measure::format_length_mm(net.routed_length_mm, ctx.unit);
    let state = if net.unrouted == 0 {
        t!(i18n, ids::BOARD_NETS_ROUTED)
    } else {
        t!(i18n, ids::BOARD_NETS_OPEN, "count" => net.unrouted)
    };
    let cell = |label: Label<'a>| -> TableCell<'a, PanelMsg> {
        TableCell::Element(
            container(text(label).size(TS.body).font(mono).color(ink))
                .width(Length::Fill)
                .clip(true)
                .boxed(),
        )
    };
    let action = |id: MessageId, message: NetInspectorMsg| -> TableCell<'a, PanelMsg> {
        TableCell::Element(
            signex_widgets::button(text(t!(i18n, id)).size(TS.caption).color(muted))
                .padding([SP.xs, SP.s])
                .on_press(msg(message))
                .style(crate::styles::menu_item(tokens))
                .boxed(),
        )
    };
    let numbers =
        |count: usize| -> signex_widgets::Label<'a> { UserText::new(count.to_string()).into() };
    TableRow::new(vec![
        cell(UserText::new(net.name.as_str()).into()),
        cell(UserText::new(length).into()),
        cell(numbers(net.vias)),
        cell(numbers(net.pads)),
        TableCell::Element(
            container(text(state).size(TS.body).color(muted))
                .width(Length::Fill)
                .boxed(),
        ),
        action(
            ids::BOARD_NETS_SELECT,
            NetInspectorMsg::BoardNetSelected(net.name.clone()),
        ),
        action(
            ids::BOARD_NETS_HIGHLIGHT,
            NetInspectorMsg::BoardNetHighlighted(net.name.clone()),
        ),
    ])
}
