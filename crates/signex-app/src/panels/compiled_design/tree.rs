//! The Sheets mode: the compiled hierarchy as a tree of rows with Parts and
//! Nets columns, and the out-of-date banner above it.

use iced::alignment::Horizontal;
use iced::widget::{Space, column, container, row, svg};
use iced::{Alignment, Color, Element, Length, Padding, Widget as _};
use signex_i18n::{Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::command_press::CommandPress;
use signex_widgets::text;

use super::{CompiledPanelView, CompiledRow, CompiledRowKind, PanelContext, PanelMsg, SP, TS, msg};
use crate::app::CompiledDesignMsg;
use crate::kit::{
    ChevronSpec, HeaderStyle, RowFace, RowRules, TableCell, TableColumn, TableHeader, TableRow,
    TableSpec, inset, row_chevron_with, surface,
};
use crate::styles::{ti, tokens::resolve};

/// Row height: 26 px at the 12 px body.
pub(super) const ROW_H: f32 = TS.body * 26.0 / 12.0;
/// Width of the Parts and Nets columns: 40 px at the 12 px body.
pub(super) const COUNT_W: f32 = TS.body * 40.0 / 12.0;
/// Indent per hierarchy level: 16 px at the 12 px body.
const INDENT: f32 = TS.body * 16.0 / 12.0;
/// Width of the selected row's accent bar.
const BAR_W: f32 = 2.0;
/// Diameter of the amber out-of-date dot.
const DOT: f32 = TS.body * 6.0 / 12.0;
/// Size of a row icon.
const ICON: f32 = TS.body * 14.0 / 12.0;

/// The heading row, then one row per sheet, repeated sheet and channel.
pub(super) fn view<'a>(
    ctx: &'a PanelContext,
    view: &'a CompiledPanelView,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let columns = [
        TableColumn::new(
            t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_SHEET),
            Length::Fill,
        ),
        count_column(t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_PARTS)),
        count_column(t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_NETS)),
    ];
    let mut rows = Vec::with_capacity(view.rows.len());
    for r in &view.rows {
        rows.push(sheet_row(ctx, view, r));
        if r.is_expanded {
            rows.extend(child_rows(ctx, r));
        }
    }
    let note = no_match_note(ctx);
    let table = crate::kit::table_with(&ctx.tokens, &table_spec(ctx), &columns, rows, note);
    // The rows pad their own sides, so their hover fill runs the full
    // width: the scroller keeps only the bar's room.
    crate::kit::pane_scroll::pane_scroll_room(&ctx.tokens, table).boxed()
}

/// The line under the heading when the search keeps no row.
pub(super) fn no_match_note<'a>(ctx: &PanelContext) -> Element<'a, PanelMsg> {
    container(
        text(t!(ctx.i18n, ids::PANELS_COMPILED_DESIGN_NO_MATCH))
            .size(TS.body)
            .color(resolve(&ctx.tokens).ink3),
    )
    .padding([SP.m, SP.l])
    .boxed()
}

/// The table of both modes: 26 px rows with no rules, a 2 px accent edge on
/// the selected row, a plain heading with the rule under it.
pub(super) fn table_spec(ctx: &PanelContext) -> TableSpec {
    let head = HeaderStyle {
        band: None,
        text_size: TS.section,
        ink: resolve(&ctx.tokens).ink3,
        upper: false,
        medium: false,
        padding: Padding::ZERO,
        height: Some(ROW_H),
        rule: true,
        lead: 0.0,
        inset: None,
        column_gap: Some(0.0),
        wrap: false,
    };
    TableSpec::default()
        .row_height(ROW_H)
        .header(TableHeader::Styled(head))
        .rules(RowRules::None)
        .face(RowFace::Edge {
            width: BAR_W,
            hover: true,
            keep_room: false,
        })
        .row_padding(inset::horizontal(SP.l))
        .cell_padding(Padding::ZERO)
        .column_gap(SP.s)
        .align_y(Alignment::Center)
}

/// A Parts, Nets or Sheets column: 40 px, right-aligned, caption-size mono.
pub(super) fn count_column<'a>(title: Localized) -> TableColumn<'a> {
    TableColumn::measured(title, COUNT_W)
        .align(Horizontal::Right)
        .text_size(TS.caption)
        .mono(true)
}

/// A count in `ink`, caption-size mono, in a [`count_column`].
pub(super) fn count_cell<'a>(n: usize, ink: Color) -> TableCell<'a, PanelMsg> {
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    TableCell::Element(
        text(UserText::new(n.to_string()))
            .size(TS.caption)
            .font(mono)
            .color(ink)
            .boxed(),
    )
}

/// One tree row: the amber dot when stale, the indent, the fold chevron of a
/// repeated row, the icon, the name (never cut) and its caption (cut first),
/// then the counts.
fn sheet_row<'a>(
    ctx: &'a PanelContext,
    view: &'a CompiledPanelView,
    r: &'a CompiledRow,
) -> TableRow<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let res = resolve(tokens);
    let warn = ti(tokens.warning);
    // A selected row's text takes the `selected` inks. A stale row keeps its
    // warning ink on the fill where it reads (4.5:1 as text, 3:1 for the
    // dot), else takes `selected_ink` (#3245).
    let on_fill = |min| crate::styles::tokens::status_on_selected(warn, tokens, min);
    let stale_text = on_fill(crate::styles::tokens::MIN_TEXT_CONTRAST);
    let (ink, muted, chevron_ink) = match (r.is_selected, r.is_stale) {
        (true, true) => (stale_text, stale_text, res.selected_ink_muted),
        (true, false) => (
            res.selected_ink,
            res.selected_ink_muted,
            res.selected_ink_muted,
        ),
        (false, true) => (warn, warn, res.ink3),
        (false, false) => (ti(tokens.text), res.ink3, res.ink3),
    };
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);

    let mut name = text(UserText::new(r.name.as_str()))
        .size(TS.body)
        .color(ink)
        .wrapping(iced::widget::text::Wrapping::None);
    if r.kind == CompiledRowKind::Channel {
        name = name.font(mono);
    }
    let mut label = row![name].spacing(SP.s).align_y(Alignment::Center);
    if let Some(variant) = &r.not_fitted_in {
        label = label.push(not_fitted_tag(ctx, variant));
    }
    if let Some(caption) = &r.caption {
        // Cut first and with an ellipsis ("top.snx…"), never mid-glyph.
        label = label.push(
            text(UserText::new(caption.as_str()))
                .size(TS.caption)
                .font(mono)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::None)
                .ellipsis(iced::widget::text::Ellipsis::End)
                .width(Length::Fill)
                .boxed(),
        );
    }

    // The fold chevron sits after the dot and the indent, so the cell lays it
    // out itself (the table's own chevron would come before the dot).
    let fold = ChevronSpec {
        size: TS.body,
        gap: 0.0,
        ink: Some(chevron_ink),
    };
    let lead: Element<'a, PanelMsg> = match r.kind {
        CompiledRowKind::Repeated { open } => row_chevron_with(
            tokens,
            fold,
            open,
            Some(msg(CompiledDesignMsg::RowToggled(r.index))),
        ),
        _ if r.has_children => row_chevron_with(
            tokens,
            fold,
            r.is_expanded,
            Some(msg(CompiledDesignMsg::RowExpanded(r.index))),
        ),
        _ => Space::new().width(TS.body).height(Length::Shrink).boxed(),
    };
    let icon = match r.kind {
        CompiledRowKind::Sheet => crate::icons::icon_dd_sheet_symbol(ctx.theme_id),
        CompiledRowKind::Repeated { .. } => crate::icons::icon_dd_sheet_actions(ctx.theme_id),
        CompiledRowKind::Channel => crate::icons::icon_dd_device_sheet(ctx.theme_id),
    };
    let dot: Element<'a, PanelMsg> = if r.is_stale && r.is_selected {
        stale_dot(tokens, on_fill(crate::styles::tokens::MIN_GLYPH_CONTRAST))
    } else if r.is_stale {
        stale_dot(tokens, warn)
    } else {
        Space::new().width(DOT).height(Length::Shrink).boxed()
    };
    let first = row![
        dot,
        Space::new()
            .width(INDENT * r.depth as f32)
            .height(Length::Shrink),
        lead,
        svg(icon).width(ICON).height(ICON),
        container(label).width(Length::Fill).clip(true),
    ]
    .spacing(SP.s)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let tip = r.is_stale.then(|| {
        let words = t!(
            ctx.i18n,
            ids::PANELS_COMPILED_DESIGN_STALE_ROW,
            "time" => view.compiled_at.as_str()
        );
        container(text(words).size(TS.caption))
            .padding([SP.xs, SP.s])
            .style(crate::styles::context_menu(tokens))
            .boxed()
    });
    let index = r.index;
    TableRow::new(vec![
        TableCell::Element(first.boxed()),
        count_cell(r.parts, ink),
        count_cell(r.nets, ink),
    ])
    .selected(r.is_selected)
    .on_press(msg(CompiledDesignMsg::RowClicked(index)))
    .wrap_with(move |button: Element<'a, PanelMsg>| {
        // Ctrl+click (Cmd on macOS) opens the source sheet on Editor (#2658).
        let button: Element<'a, PanelMsg> =
            CommandPress::new(button, msg(CompiledDesignMsg::RowSourceClicked(index))).boxed();
        match tip {
            Some(tip) => {
                signex_widgets::tooltip(button, tip, signex_widgets::tooltip::Position::Bottom)
                    .boxed()
            }
            None => button,
        }
    })
}

/// The Parts and Nets of an expanded sheet instance, one level in.
fn child_rows<'a>(ctx: &'a PanelContext, r: &'a CompiledRow) -> Vec<TableRow<'a, PanelMsg>> {
    let i18n = &*ctx.i18n;
    let indent = DOT + SP.s + INDENT * (r.depth + 1) as f32 + TS.body + SP.s;
    let mut out = Vec::with_capacity(r.part_rows.len() + r.net_rows.len() + 2);
    let groups = [
        (
            t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_PARTS),
            &r.part_rows,
        ),
        (
            t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_NETS),
            &r.net_rows,
        ),
    ];
    for (title, rows) in groups {
        if rows.is_empty() {
            continue;
        }
        out.push(TableRow::full(
            row![
                Space::new().width(indent).height(Length::Shrink),
                text(title)
                    .size(TS.section)
                    .color(resolve(&ctx.tokens).ink3),
            ]
            .align_y(Alignment::Center)
            .boxed(),
        ));
        out.extend(rows.iter().map(|child| child_row(ctx, child, indent)));
    }
    out
}

/// One part or net under a sheet instance; a click goes to it.
fn child_row<'a>(
    ctx: &'a PanelContext,
    child: &'a super::CompiledChildRow,
    indent: f32,
) -> TableRow<'a, PanelMsg> {
    let ink = if child.is_power {
        ti(ctx.canvas_colors.power)
    } else {
        ti(ctx.tokens.text)
    };
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let line = row![
        Space::new().width(indent).height(Length::Shrink),
        container(
            text(UserText::new(child.label.as_str()))
                .size(TS.body)
                .font(mono)
                .color(ink)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center);
    TableRow::full(line.boxed())
        .on_press(msg(CompiledDesignMsg::TargetClicked(child.target.clone())))
}

/// The neutral grey "Not fitted (Lite)" pill of a channel the active
/// variant leaves out (#2662, mockup row 154): grey, so it never reads as
/// the amber out-of-date state.
fn not_fitted_tag<'a>(ctx: &PanelContext, variant: &str) -> Element<'a, PanelMsg> {
    container(
        text(t!(
            ctx.i18n,
            ids::PANELS_COMPILED_DESIGN_NOT_FITTED,
            "variant" => variant
        ))
        .size(TS.caption)
        .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(inset::horizontal(SP.s))
    .style(crate::styles::pill(
        &ctx.tokens,
        crate::styles::PillTone::Neutral,
    ))
    .boxed()
}

/// The amber dot of a sheet changed since the compile.
fn stale_dot<'a>(tokens: &ThemeTokens, warn: iced::Color) -> Element<'a, PanelMsg> {
    crate::kit::dot(tokens, Some(warn), DOT)
}

/// The warn banner over the tree: how many sheets changed since the
/// compile, and a Recompile button. Recompile is never automatic.
pub(super) fn stale_banner<'a>(
    ctx: &'a PanelContext,
    view: &'a CompiledPanelView,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let res = resolve(tokens);
    let (fill, edge) = (res.warn_soft, ti(tokens.warning));
    let recompile = signex_widgets::button(
        text(t!(i18n, ids::PANELS_COMPILED_DESIGN_RECOMPILE)).size(TS.caption),
    )
    .padding([SP.xs, SP.m])
    .on_press(msg(CompiledDesignMsg::CompileRequested))
    .style(crate::styles::ghost_button(tokens));
    let line = text(t!(
        i18n,
        ids::PANELS_COMPILED_DESIGN_STALE,
        "count" => view.stale_count,
        "time" => view.compiled_at.as_str()
    ))
    .size(TS.caption)
    .color(ti(tokens.text));
    container(
        container(column![line, recompile].spacing(SP.s))
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .style(surface::framed(
                Some(fill),
                edge,
                crate::styles::Radii::GRAPHITE.control,
            )),
    )
    .padding(iced::Padding {
        top: SP.m,
        right: SP.l,
        bottom: 0.0,
        left: SP.l,
    })
    .width(Length::Fill)
    .boxed()
}
