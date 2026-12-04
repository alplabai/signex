//! The By Net list: the heading row, then one row per net; an expanded net
//! takes the selection fill on its own row and lists its members under it,
//! with a "+ N more" row past the preview. Both lists are one kit table.

use iced::alignment::Horizontal;
use iced::widget::{Row, Space, column, container, row, svg};
use iced::{Alignment, Color, Element, Length, Padding, Widget as _};
use signex_i18n::{Localized, MessageId, UserText, ids, t};
use signex_widgets::chips::{ChipMetrics, ChipTone, kind_chip};
use signex_widgets::text;

use super::{
    CELL_PAD_X, NetInspectorMsg, NetInspectorView, NetMemberRow, NetMemberRowKind, NetRow, SP, TS,
    msg,
};
use crate::kit::{
    self, ChevronSpec, HeaderStyle, RowFace, RowRules, TableCell, TableColumn, TableEmpty,
    TableHeader, TableRow, TableSpec,
};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ChromeMetrics, ti, tokens::resolve};

const CM: ChromeMetrics = ChromeMetrics::DEFAULT;
/// Id of a net row's line, which carries its expanded wash, for layout probes.
const NET_WASH_ID: &str = "net_inspector.expanded_wash";
/// Width of the Class column.
pub(super) const CLASS_W: f32 = TS.body * 7.0;
/// Width of the Pins column.
pub(super) const PINS_W: f32 = TS.body * 3.5;

/// The look both lists share: no cell padding, the rows' side inset and a
/// gap between the cells, the chevron column in `ink3` (the headings start
/// past it), a rule between blocks only, and a square hover.
pub(super) fn spec(ctx: &PanelContext) -> TableSpec {
    let tokens = &ctx.tokens;
    let chevron = ChevronSpec {
        size: TS.body,
        gap: SP.s,
        ink: Some(resolve(tokens).ink3),
    };
    let header = HeaderStyle {
        padding: Padding::ZERO,
        lead: chevron.width(),
        ..HeaderStyle::kit(tokens)
    };
    TableSpec::default()
        .row_height(CM.field)
        .header(TableHeader::Styled(header))
        .child_indent(0.0)
        .rules(RowRules::TopLevel)
        .trailing_rule(true)
        .face(RowFace::Plain { radius: 0.0 })
        .row_padding(kit::inset::horizontal(CELL_PAD_X))
        .cell_padding(Padding::ZERO)
        .column_gap(SP.s)
        .chevron(chevron)
}

/// What shows when there are no rows: nothing, the lists answer an empty
/// list with the no-match card before they get here.
pub(super) fn no_rows<'a>() -> TableEmpty<'a, PanelMsg> {
    TableEmpty::Note(Space::new().boxed())
}

/// The heading row and the nets, or the no-match card.
pub(super) fn list<'a>(ctx: &'a PanelContext, view: &'a NetInspectorView) -> Element<'a, PanelMsg> {
    if view.nets.is_empty() {
        return column![
            super::no_match(
                ctx,
                ids::PANELS_NET_INSPECTOR_EMPTY,
                ids::PANELS_NET_INSPECTOR_EMPTY_BODY,
                view.total,
            ),
            Space::new().width(Length::Fill).height(Length::Fill),
        ]
        .boxed();
    }
    let i18n = &*ctx.i18n;
    let columns = [
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_NET),
            Length::Fill,
        ),
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_CLASS),
            Length::Fixed(CLASS_W),
        ),
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_PINS),
            Length::Fixed(PINS_W),
        )
        .align(Horizontal::Right)
        .mono(true),
    ];
    let rows = view
        .nets
        .iter()
        .map(|net| {
            let hovered = view.hovered_net.as_deref() == Some(net.name.as_str());
            net_block(ctx, net, hovered)
        })
        .collect();
    let table = kit::table_with(&ctx.tokens, &spec(ctx), &columns, rows, no_rows());
    super::scrolled(ctx, table)
}

/// A net row and, when expanded, its members. Only the open net row takes
/// the selection fill; its members stay on the panel (D8, mockup row 58).
fn net_block<'a>(
    ctx: &'a PanelContext,
    net: &'a NetRow,
    hovered: bool,
) -> TableRow<'a, PanelMsg> {
    let mut members: Vec<TableRow<'a, PanelMsg>> = net
        .members
        .iter()
        .map(|member| member_row(ctx, &net.name, member))
        .collect();
    if net.more > 0 {
        members.push(more_row(
            ctx,
            more_members_label(&ctx.i18n, net.more),
            net.name.clone(),
        ));
    }
    net_row(ctx, net, hovered).children(members)
}

/// The overflow row of a net. It counts members (pins, labels, ports and
/// sheet entries), so it does not call them pins: the Pins column counts
/// pins alone (mockup row 58).
fn more_members_label(i18n: &signex_i18n::I18n, count: usize) -> Localized {
    t!(i18n, ids::PANELS_NET_INSPECTOR_MORE_MEMBERS, "count" => count)
}

/// The Name cell of a net row: the name, and on hover the row's Highlight
/// on the right, as a board row has it (mockup row 58). The chevron before
/// it is the table's.
fn name_cell<'a>(ctx: &'a PanelContext, net: &'a NetRow, hovered: bool) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let name = text(UserText::new(net.name.as_str()))
        .size(TS.body)
        .font(mono)
        .color(ti(tokens.text))
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed();
    let mut cell: Row<Element<'a, PanelMsg>> = Row::new()
        .push(name)
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if hovered {
        let highlight = text(t!(ctx.i18n, ids::PANELS_NET_INSPECTOR_HIGHLIGHT))
            .size(TS.caption)
            .color(r.ink3);
        cell = cell
            .push(
                Space::new()
                    .width(Length::Fill)
                    .height(Length::Shrink)
                    .boxed(),
            )
            .push(
                signex_widgets::button(highlight)
                    .padding([SP.xs, SP.s])
                    .on_press(msg(NetInspectorMsg::NetHighlighted(net.name.clone())))
                    .style(crate::styles::menu_item(tokens))
                    .boxed(),
            );
    }
    container(cell).width(Length::Fill).clip(true).boxed()
}

/// A net: chevron and name, its class as a pill, pin count. Clicking folds
/// or unfolds it; the pointer over it shows its Highlight. Open, it takes
/// the theme's `selection` wash under its own row.
fn net_row<'a>(ctx: &'a PanelContext, net: &'a NetRow, hovered: bool) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let metrics = ChipMetrics::from_text_size(TS.body);
    // A class is the neutral chip; "No class" is outlined, faint and
    // unfilled, so a classed and an unclassed net read apart (#3245).
    let class: Element<'a, PanelMsg> = match &net.class {
        Some(class) => kind_chip(
            UserText::new(class.as_str()),
            ChipTone {
                fill: r.chip_neutral,
                ink: r.chip_neutral_ink,
            },
            metrics,
        ),
        None => kit::outline_chip(
            tokens,
            t!(i18n, ids::PANELS_NET_INSPECTOR_NO_CLASS),
            metrics,
        ),
    };
    let pins = t!(i18n, ids::PANELS_NET_INSPECTOR_PINS, "count" => net.pins);
    let mut row = TableRow::new(vec![
        TableCell::Element(name_cell(ctx, net, hovered)),
        TableCell::Element(container(class).width(Length::Fill).clip(true).boxed()),
        TableCell::Text(pins.into()),
    ])
    .chevron(net.expanded)
    .expanded(net.expanded)
    .id(iced::advanced::widget::Id::new(NET_WASH_ID))
    .on_press(msg(NetInspectorMsg::NetToggled(net.name.clone())))
    .on_enter(msg(NetInspectorMsg::NetRowEntered(net.name.clone())))
    .on_exit(msg(NetInspectorMsg::NetRowLeft(net.name.clone())));
    if net.expanded {
        row = row.fill(ti(tokens.selection));
    }
    row
}

/// A member of an expanded net: its kind icon (the kind word as tooltip),
/// its text, its sheet on the right. Clicking goes to it.
fn member_row<'a>(
    ctx: &'a PanelContext,
    net: &str,
    member: &'a NetMemberRow,
) -> TableRow<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let (ink, muted) = (ti(tokens.text), resolve(tokens).ink3);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let mut what = row![
        text(UserText::new(member.text.as_str()))
            .size(TS.body)
            .font(mono)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if !member.pin_name.is_empty() {
        what = what.push(
            text(UserText::new(member.pin_name.as_str()))
                .size(TS.caption)
                .font(mono)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    let line = row![
        Space::new().width(SP.xl).height(Length::Shrink),
        kind_icon(ctx, member.kind),
        container(what).width(Length::Fill).clip(true),
        text(UserText::new(member.sheet.as_str()))
            .size(TS.caption)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    TableRow::full(inset_y(line.boxed()))
        .content_height()
        .on_press(msg(NetInspectorMsg::MemberClicked {
            net: net.to_string(),
            anchor: member.anchor.clone(),
        }))
}

/// A member row's own line, with room of [`SP`]`.xs` above and below it.
pub(super) fn inset_y<'a>(line: Element<'a, PanelMsg>) -> Element<'a, PanelMsg> {
    container(line)
        .padding(kit::inset::vertical(SP.xs))
        .width(Length::Fill)
        .boxed()
}

/// The "+ N more" row under a long list; a click lists the rest of `name`.
pub(super) fn more_row<'a>(
    ctx: &'a PanelContext,
    label: Localized,
    name: String,
) -> TableRow<'a, PanelMsg> {
    let muted = resolve(&ctx.tokens).ink3;
    let line = row![
        Space::new().width(SP.xl).height(Length::Shrink),
        text(label).size(TS.caption).color(muted),
    ]
    .align_y(Alignment::Center);
    TableRow::full(inset_y(line.boxed()))
        .content_height()
        .on_press(msg(NetInspectorMsg::MoreMembersShown(name)))
}

/// The tint of a member kind's glyph. `None` keeps the asset's colours: the
/// pin and sheet-entry glyphs are multi-colour, and a tint repaints every
/// path. A power port takes the power colour it has on the sheet.
fn kind_ink(kind: NetMemberRowKind, muted: Color, power: Color) -> Option<Color> {
    match kind {
        NetMemberRowKind::Pin | NetMemberRowKind::SheetEntry => None,
        NetMemberRowKind::Label => Some(muted),
        NetMemberRowKind::PowerPort => Some(power),
    }
}

/// The glyph of a member kind, its kind word as the tooltip.
fn kind_icon<'a>(ctx: &'a PanelContext, kind: NetMemberRowKind) -> Element<'a, PanelMsg> {
    let theme = ctx.theme_id;
    let (handle, word): (svg::Handle, MessageId) = match kind {
        NetMemberRowKind::Pin => (
            signex_widgets::tree_view::TreeIcon::Pin.svg(),
            ids::PANELS_NET_INSPECTOR_KIND_PIN,
        ),
        NetMemberRowKind::Label => (
            crate::icons::icon_dd_net_label(theme),
            ids::PANELS_NET_INSPECTOR_KIND_LABEL,
        ),
        NetMemberRowKind::PowerPort => (
            crate::icons::icon_dd_vcc(theme),
            ids::PANELS_NET_INSPECTOR_KIND_PORT,
        ),
        NetMemberRowKind::SheetEntry => (
            crate::icons::icon_dd_sheet_entry(theme),
            ids::PANELS_NET_INSPECTOR_KIND_SHEET_ENTRY,
        ),
    };
    let ink = kind_ink(kind, resolve(&ctx.tokens).ink3, ti(ctx.canvas_colors.power));
    let glyph = kit::svg_glyph(handle, TS.body, ink);
    crate::panels::graphite::hint_tooltip(
        container(glyph).boxed(),
        t!(ctx.i18n, word),
        &ctx.tokens,
        iced::widget::tooltip::Position::Top,
    )
}

#[cfg(test)]
#[path = "by_net_tests.rs"]
mod hover_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The multi-colour glyphs keep their asset's colours; the one-colour
    /// glyphs take their ink.
    #[test]
    fn only_the_one_colour_member_glyphs_are_tinted() {
        let (muted, power) = (Color::BLACK, Color::WHITE);
        let ink = |kind| kind_ink(kind, muted, power);
        assert_eq!(ink(NetMemberRowKind::Pin), None);
        assert_eq!(ink(NetMemberRowKind::SheetEntry), None);
        assert_eq!(ink(NetMemberRowKind::Label), Some(muted));
        assert_eq!(ink(NetMemberRowKind::PowerPort), Some(power));
    }

    fn plain(text: Localized) -> String {
        text.into_string().replace(['\u{2068}', '\u{2069}'], "")
    }

    /// Mockup row 58: a net's overflow row counts members and does not call
    /// them pins, so it cannot contradict the Pins column.
    #[test]
    fn a_nets_overflow_row_counts_members_not_pins() {
        let i18n = signex_i18n::I18n::en_us();
        assert_eq!(plain(more_members_label(&i18n, 1)), "+ 1 more");
        assert_eq!(plain(more_members_label(&i18n, 3)), "+ 3 more");
    }

    /// A part's overflow row does count pins, in the singular for one.
    #[test]
    fn a_parts_overflow_row_handles_the_singular() {
        let i18n = signex_i18n::I18n::en_us();
        let more =
            |count: usize| plain(t!(i18n, ids::PANELS_NET_INSPECTOR_MORE_PINS, "count" => count));
        assert_eq!(more(1), "+ 1 more pin");
        assert_eq!(more(8), "+ 8 more pins");
    }
}
