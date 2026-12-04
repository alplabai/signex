//! The Nets mode: every compiled net with the number of sheets it crosses;
//! power nets in the schematic power colour. A click goes to the net.

use iced::widget::{Space, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::text;

use super::tree::{COUNT_W, count_cell, count_column, no_match_note, table_spec};
use super::{CompiledPanelView, PanelContext, PanelMsg, SP, TS, msg};
use crate::app::CompiledDesignMsg;
use crate::kit::{TableCell, TableColumn, TableRow};
use crate::styles::{ti, tinted_glyph, tokens::resolve};

/// Size of the net icon.
const ICON: f32 = TS.body * 14.0 / 12.0;

pub(super) fn view<'a>(
    ctx: &'a PanelContext,
    view: &'a CompiledPanelView,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let (info, power, ink) = (
        resolve(tokens).info,
        ti(ctx.canvas_colors.power),
        ti(tokens.text),
    );
    let columns = [
        TableColumn::new(
            t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_NET),
            Length::Fill,
        ),
        count_column(t!(i18n, ids::PANELS_COMPILED_DESIGN_COLUMN_SHEETS)),
        TableColumn::blank(Length::Fixed(COUNT_W)),
    ];
    let mut rows = Vec::with_capacity(view.nets.len());
    for net in &view.nets {
        let tint = if net.is_power { power } else { info };
        let name_ink = if net.is_power { power } else { ink };
        let icon = tinted_glyph(crate::icons::icon_dd_net_label(ctx.theme_id), ICON, tint);
        let first = row![
            icon,
            container(
                text(UserText::new(net.name.as_str()))
                    .size(TS.body)
                    .font(mono)
                    .color(name_ink)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(SP.s)
        .width(Length::Fill)
        .align_y(Alignment::Center);
        let mut line = TableRow::new(vec![
            TableCell::Element(first.boxed()),
            count_cell(net.sheets, ink),
            TableCell::Element(Space::new().width(COUNT_W).height(Length::Shrink).boxed()),
        ]);
        if let Some(target) = &net.target {
            line = line.on_press(msg(CompiledDesignMsg::TargetClicked(target.clone())));
        }
        rows.push(line);
    }
    let note = no_match_note(ctx);
    let table = crate::kit::table_with(tokens, &table_spec(ctx), &columns, rows, note);
    // The rows pad their own sides: the scroller keeps only the bar's room.
    crate::kit::pane_scroll::pane_scroll_room(&ctx.tokens, table).boxed()
}
