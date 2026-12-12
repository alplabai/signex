//! The Nets mode of the PCB panel (mockup row 106): filter, chips, the
//! Net / Class / Nodes / Length table and, under it, the selected net; and
//! the page every mode shares (list, detail, foot).

use iced::alignment::Horizontal;
use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::net_class::first_matching_class;
use signex_widgets::chips::{ChipMetrics, chip};
use signex_widgets::{Label, text};

use super::model::{PcbNetChip, PcbNetRow, PcbNetsSummary, PcbPanelMsg, class_of, net_chips};
use super::{SP, TS, board_classes, msg, separator};
use crate::kit::{RowFace, RowRules, TableCell, TableColumn, TableEmpty, TableRow, TableSpec};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{chip_style, ti, tokens::resolve};

/// Height of one table row.
const ROW_H: f32 = TS.body * 2.4;
const CLASS_W: f32 = TS.body * 5.0;
const NODES_W: f32 = TS.body * 3.5;
const LENGTH_W: f32 = TS.body * 4.5;
/// Width of the colour-dot column ahead of the net name.
const DOT_COL: f32 = 14.0;
/// Side padding inside a cell: the header and the rows share it, and the
/// scroller brings the panel's side inset.
const CELL_PAD_X: f32 = crate::kit::metrics::TABLE_HEADER_PAD_LEFT;
/// While a detail shows, the list keeps the height of its rows up to this
/// many net rows and the detail takes the rest, so a short list leaves the
/// detail room to show whole at the dock's usual height (#3001).
const LIST_MAX_ROWS: f32 = 8.0;
const LIST_MAX_H: f32 = ROW_H * LIST_MAX_ROWS;

fn chip_label<'a>(i18n: &I18n, value: &PcbNetChip) -> Label<'a> {
    match value {
        PcbNetChip::All => t!(i18n, ids::PANELS_PCB_NETS_CHIP_ALL).into(),
        PcbNetChip::Unrouted => t!(i18n, ids::PANELS_PCB_NETS_CHIP_UNROUTED).into(),
        PcbNetChip::Class(name) => UserText::new(name.clone()).into(),
    }
}

/// The filter field and the All / Unrouted / per-class chips.
fn top<'a>(ctx: &'a PanelContext, summary: &PcbNetsSummary) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let ui = &ctx.pcb_panel;
    let classes = board_classes(ctx);
    let filter = crate::kit::search_field(
        &ctx.tokens,
        t!(i18n, ids::PANELS_PCB_NETS_FILTER),
        &ui.filter,
        |s| msg(PcbPanelMsg::FilterChanged(s)),
        None,
    );
    let in_force = ui.chip_in_force(summary, classes);
    let metrics = ChipMetrics::from_text_size(TS.body);
    let mut chips: Row<Element<'a, PanelMsg>> = Row::new().spacing(metrics.row_gap);
    for (value, count) in net_chips(summary, classes) {
        chips = chips.push(chip(
            chip_label(i18n, &value),
            Some(u32::try_from(count).unwrap_or(u32::MAX)),
            value == in_force,
            chip_style(&ctx.tokens),
            metrics,
            i18n,
            Some(msg(PcbPanelMsg::ChipPicked(value))),
        ));
    }
    let chips = chips.wrap().vertical_spacing(metrics.row_gap).boxed();
    column![filter, chips]
        .spacing(SP.s)
        .padding([SP.m, SP.l])
        .width(Length::Fill)
        .boxed()
}

/// The table's columns: the colour dot's, the name, the class and the two
/// number columns, which sit (and are headed) at their right edge.
fn columns<'a>(i18n: &I18n) -> Vec<TableColumn<'a>> {
    let head = |id: MessageId, width: f32| TableColumn::new(t!(i18n, id), Length::Fixed(width));
    vec![
        TableColumn::blank(Length::Fixed(DOT_COL)),
        TableColumn::new(t!(i18n, ids::PANELS_PCB_NETS_COLUMN_NET), Length::Fill),
        head(ids::PANELS_PCB_NETS_COLUMN_CLASS, CLASS_W),
        head(ids::PANELS_PCB_NETS_COLUMN_NODES, NODES_W).align(Horizontal::Right),
        head(ids::PANELS_PCB_NETS_COLUMN_LENGTH, LENGTH_W).align(Horizontal::Right),
    ]
}

/// The table's look: no cell padding, the rows' own side inset, a square
/// hover, a rule under every row.
fn spec() -> TableSpec {
    TableSpec::default()
        .row_height(ROW_H)
        .cell_padding(Padding::ZERO)
        .row_padding(crate::kit::inset::horizontal(CELL_PAD_X))
        .face(RowFace::Overlay { radius: 0.0 })
        .trailing_rule(true)
}

/// The kit header row on the chrome strip over the table's columns, a
/// table of no rows. It sits above the scroller in a headed pane: it takes
/// the scroller's edges, so the band, its rule and the rows' rules span the
/// same width whether the rows fit or scroll.
fn header<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let bare = crate::kit::table_with(
        &ctx.tokens,
        &spec(),
        &columns(&ctx.i18n),
        Vec::new(),
        TableEmpty::Note(Space::new().boxed()),
    );
    container(bare)
        .padding(crate::kit::inset::pane_edges())
        .width(Length::Fill)
        .boxed()
}

/// The net's colour dot: its class's colour, or a ring with no class colour.
pub(super) fn net_dot<'a>(ctx: &PanelContext, net: &str, side: f32) -> Element<'a, PanelMsg> {
    let color = first_matching_class(board_classes(ctx), net)
        .and_then(crate::panels::board_net_classes::class_color);
    crate::kit::dot(&ctx.tokens, color, side)
}

/// One net: a click selects it and highlights it on the board.
fn net_row<'a>(ctx: &'a PanelContext, net: &'a PcbNetRow) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let is_selected = ctx.pcb_panel.selected.as_deref() == Some(net.name.as_str());
    // The selected net is on the `selected` fill: its text takes the ink.
    let ink = if is_selected {
        crate::panels::graphite::selected_row_inks(&ctx.tokens).0
    } else {
        ti(ctx.tokens.text)
    };
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    // A length is an engineering value: `.` in every locale.
    let length: Label<'a> = if net.length_mm > 0.0 {
        UserText::new(format!("{:.2}", net.length_mm)).into()
    } else {
        t!(i18n, ids::PANELS_PCB_NETS_NO_LENGTH).into()
    };
    let class: Label<'a> = match class_of(super::board_classes(ctx), &net.name) {
        Some(name) => UserText::new(name.to_owned()).into(),
        None => t!(i18n, ids::PANELS_PCB_NETS_NO_CLASS).into(),
    };
    // A cell's content fills it and clips there; numbers sit at the right.
    let cell = |content: Element<'a, PanelMsg>, align: Horizontal| {
        TableCell::Element(
            container(content)
                .width(Length::Fill)
                .align_x(align)
                .clip(true)
                .boxed(),
        )
    };
    TableRow::new(vec![
        cell(
            net_dot(ctx, &net.name, crate::panels::board_net_classes::DOT_SIDE),
            Horizontal::Left,
        ),
        cell(
            text(UserText::new(net.name.as_str()))
                .size(TS.body)
                .font(mono)
                .color(ink)
                .boxed(),
            Horizontal::Left,
        ),
        cell(
            text(class).size(TS.caption).color(ink).boxed(),
            Horizontal::Left,
        ),
        cell(
            text(t!(i18n, ids::PANELS_PCB_NETS_NODES, "count" => net.nodes))
                .size(TS.body)
                .font(mono)
                .color(ink)
                .boxed(),
            Horizontal::Right,
        ),
        cell(
            text(length).size(TS.body).font(mono).color(ink).boxed(),
            Horizontal::Right,
        ),
    ])
    .selected(is_selected)
    .on_press(msg(PcbPanelMsg::NetClicked(net.name.clone())))
}

/// A note in a list's place: why it is empty.
pub(super) fn note<'a>(ctx: &PanelContext, id: MessageId) -> Element<'a, PanelMsg> {
    container(
        text(t!(&*ctx.i18n, id))
            .size(TS.body)
            .color(resolve(&ctx.tokens).ink3),
    )
    .padding([SP.m, CELL_PAD_X])
    .width(Length::Fill)
    .boxed()
}

/// The rows, or why there are none.
fn rows<'a>(ctx: &'a PanelContext, summary: &'a PcbNetsSummary) -> Column<Element<'a, PanelMsg>> {
    let i18n = &*ctx.i18n;
    let shown = ctx.pcb_panel.shown(summary, board_classes(ctx), i18n);
    let id = if summary.nets.is_empty() {
        ids::PANELS_PCB_NETS_EMPTY
    } else {
        ids::PANELS_PCB_NETS_NO_MATCH
    };
    let rows: Vec<TableRow<'a, PanelMsg>> =
        shown.into_iter().map(|net| net_row(ctx, net)).collect();
    // The header is drawn above the scroller, so the table draws none.
    let spec = spec().show_header(false);
    let table = crate::kit::table_with(
        &ctx.tokens,
        &spec,
        &columns(i18n),
        rows,
        TableEmpty::Note(note(ctx, id)),
    );
    Column::new().width(Length::Fill).push(table)
}

/// A mode's foot line: its counts.
pub(super) fn foot<'a>(ctx: &PanelContext, label: Label<'a>) -> Element<'a, PanelMsg> {
    container(
        text(label)
            .size(TS.caption)
            .color(resolve(&ctx.tokens).ink3),
    )
    .padding([SP.m, SP.l])
    .width(Length::Fill)
    .boxed()
}

fn footer<'a>(ctx: &'a PanelContext, summary: &PcbNetsSummary) -> Element<'a, PanelMsg> {
    let counts = t!(
        &*ctx.i18n,
        ids::PANELS_PCB_NETS_SUMMARY,
        "nets" => summary.nets.len(),
        "pads" => summary.pads
    );
    foot(ctx, counts.into())
}

/// A mode's page: `head` over the scrolling `list` (topped by `strip`, a
/// table header that ends where the rows do), the selected item's `detail`
/// under it, and the `foot`. With a detail the list shrinks to its rows, at
/// most [`LIST_MAX_H`], and the detail fills the rest.
pub(super) fn page<'a>(
    ctx: &PanelContext,
    head: Vec<Element<'a, PanelMsg>>,
    strip: Option<Element<'a, PanelMsg>>,
    list: Column<Element<'a, PanelMsg>>,
    detail: Option<Element<'a, PanelMsg>>,
    foot: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    // The find results box's bounded list: a shrinking scrollable in a
    // box that fits it up to the cap.
    let (scroll_h, box_h) = if detail.is_some() {
        (Length::Shrink, Length::Fit.max(LIST_MAX_H))
    } else {
        (Length::Fill, Length::Fill)
    };
    let list = container(crate::kit::pane_scroll(&ctx.tokens, list.boxed()).height(scroll_h))
        .width(Length::Fill)
        .height(box_h)
        .clip(true)
        .boxed();
    let list = match strip {
        Some(strip) => crate::kit::pane_head::headed_pane(strip, list),
        None => list,
    };
    let mut page: Column<Element<'a, PanelMsg>> =
        Column::new().width(Length::Fill).height(Length::Fill);
    for part in head {
        page = page.push(part);
    }
    page = page.push(list);
    if let Some(detail) = detail {
        page = page.push(separator(ctx));
        page = page.push(
            container(detail)
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed(),
        );
    }
    page.push(separator(ctx)).push(foot).boxed()
}

/// One net of the compact list (mockup `.lrow`): its colour dot, its name in
/// mono and its pad count; a click selects it like a row of the table.
fn compact_row<'a>(ctx: &'a PanelContext, net: &'a PcbNetRow) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let is_selected = ctx.pcb_panel.selected.as_deref() == Some(net.name.as_str());
    let (ink, muted) = if is_selected {
        crate::panels::graphite::selected_row_inks(&ctx.tokens)
    } else {
        (ti(ctx.tokens.text), resolve(&ctx.tokens).ink4)
    };
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let line = row![
        net_dot(ctx, &net.name, crate::panels::board_net_classes::DOT_SIDE),
        text(UserText::new(net.name.as_str()))
            .size(TS.body)
            .font(mono)
            .color(ink)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(t!(i18n, ids::PANELS_PCB_NETS_PAD_COUNT, "count" => net.pads.len()))
            .size(TS.caption)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    TableRow::full(line.boxed())
        .selected(is_selected)
        .on_press(msg(PcbPanelMsg::NetClicked(net.name.clone())))
}

/// The compact list's look: no header, no rules, a square hover and the
/// side padding of the row.
fn compact_spec() -> TableSpec {
    TableSpec::default()
        .row_height(ROW_H)
        .show_header(false)
        .rules(RowRules::None)
        .face(RowFace::Overlay { radius: 0.0 })
        .row_padding(Padding {
            left: SP.s,
            right: SP.s,
            ..Padding::ZERO
        })
}

/// The Nets mode of a detached panel window (mockup row 8): the filter over
/// the compact `.lrow` list, in place of the table.
pub(super) fn compact_nets<'a>(
    ctx: &'a PanelContext,
    summary: &'a PcbNetsSummary,
) -> Element<'a, PanelMsg> {
    let filter = crate::kit::search_field(
        &ctx.tokens,
        t!(&*ctx.i18n, ids::PANELS_PCB_NETS_FILTER),
        &ctx.pcb_panel.filter,
        |s| msg(PcbPanelMsg::FilterChanged(s)),
        None,
    );
    let shown = ctx.pcb_panel.shown(summary, board_classes(ctx), &ctx.i18n);
    let id = if summary.nets.is_empty() {
        ids::PANELS_PCB_NETS_EMPTY
    } else {
        ids::PANELS_PCB_NETS_NO_MATCH
    };
    let rows = shown.into_iter().map(|net| compact_row(ctx, net)).collect();
    let list = crate::kit::table_with(
        &ctx.tokens,
        &compact_spec(),
        &[],
        rows,
        TableEmpty::Note(note(ctx, id)),
    );
    column![
        container(filter)
            .padding(crate::kit::inset::panel_scrolled())
            .width(Length::Fill),
        list,
        footer(ctx, summary),
    ]
    .width(Length::Fill)
    .boxed()
}

/// The whole mode: list on top, the selected net's detail below it.
pub(super) fn nets_mode<'a>(
    ctx: &'a PanelContext,
    summary: &'a PcbNetsSummary,
) -> Element<'a, PanelMsg> {
    let detail = ctx
        .pcb_panel
        .selected_net(summary)
        .map(|net| super::detail::view(ctx, net));
    let head = vec![top(ctx, summary)];
    let strip = Some(header(ctx));
    page(
        ctx,
        head,
        strip,
        rows(ctx, summary),
        detail,
        footer(ctx, summary),
    )
}
