//! The Unions dock panel (mockup row 158): a filter field, the This
//! sheet / Project scope switch and the tag chips over the list of unions
//! (`rows`), and the picked union's members and actions at the foot
//! (`foot`). A pure view over `UnionsPanelView`, which `update` builds
//! (`app/unions/state.rs`). It draws at the panel context's text scale
//! (#4084), so its text, gaps and row height follow the Text size
//! preference.

mod foot;
mod rows;
#[cfg(test)]
mod tests;

use iced::widget::{Column, Row, column, container, svg};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::{ChipMetrics, chip};
use signex_widgets::{SegmentedStyle, segmented, text};

use super::{PanelContext, PanelMsg, empty_state_card};
use crate::app::unions::{UnionScope, UnionsMsg};
use crate::styles::{TextScale, chip_style, ti, tokens::resolve};

fn um(msg: UnionsMsg) -> PanelMsg {
    PanelMsg::Unions(msg)
}

/// Segmented-switch colours of the Graphite tokens, at `scale`.
pub(crate) fn segmented_style(tokens: &ThemeTokens, scale: TextScale) -> SegmentedStyle {
    let r = resolve(tokens);
    r.segmented(scale.type_scale.body)
        .resting_ink(ti(tokens.text_secondary))
}

/// A tinted icon, 14 px at the default text size.
pub(super) fn icon<'a>(handle: svg::Handle, ink: Color, scale: TextScale) -> Element<'a, PanelMsg> {
    let side = scale.type_scale.body + scale.spacing.xs;
    crate::kit::svg_glyph(handle, side, Some(ink))
}

/// The panel, at `ctx.text_scale`.
pub fn view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let v = &ctx.unions;
    let tokens = &ctx.tokens;
    let sp = ctx.text_scale.spacing;
    if !v.has_sheet {
        return empty_state_card(
            tokens,
            t!(ctx.i18n, ids::UNIONS_PANEL_EMPTY_TITLE),
            t!(ctx.i18n, ids::UNIONS_PANEL_EMPTY_BODY),
            None,
        );
    }
    let header = container(head(ctx)).padding(sp.m).width(Length::Fill);
    let mut col: Column<Element<'_, PanelMsg>> = Column::new().width(Length::Fill);
    col = col.push(header.boxed());
    col = col.push(crate::kit::divider::horizontal(tokens));
    col = col.push(crate::panels::panel_scrollable(rows::list(ctx)).boxed());
    if let Some(foot) = foot::view(ctx) {
        col = col.push(crate::kit::divider::horizontal(tokens));
        col = col.push(foot);
    }
    col.height(Length::Fill).boxed()
}

/// Filter field, the scope switch, the tag chips. Create Union is in the
/// dock title bar (`title_actions`).
fn head(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let v = &ctx.unions;
    let tokens = &ctx.tokens;
    let scale = ctx.text_scale;
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let r = resolve(tokens);
    let filter = crate::kit::search_field(
        tokens,
        t!(ctx.i18n, ids::UNIONS_PANEL_FILTER),
        &v.filter,
        |s| um(UnionsMsg::FilterEdited(s)),
        None,
    );
    let scope = segmented(
        [
            (
                UnionScope::ThisSheet,
                t!(ctx.i18n, ids::UNIONS_PANEL_THIS_SHEET).into(),
            ),
            (
                UnionScope::Project,
                t!(ctx.i18n, ids::UNIONS_PANEL_PROJECT).into(),
            ),
        ],
        v.scope,
        segmented_style(tokens, scale).fill_width(true),
        |scope| um(UnionsMsg::ScopePicked(scope)),
    );
    let metrics = ChipMetrics::from_text_size(ts.body);
    let mut tags: Row<Element<'_, PanelMsg>> =
        Row::new().spacing(sp.xs).align_y(Alignment::Center).push(
            text(t!(ctx.i18n, ids::UNIONS_PANEL_TAGS))
                .size(ts.caption)
                .color(r.ink3)
                .boxed(),
        );
    for (tag, on) in &v.tags {
        tags = tags.push(chip(
            UserText::new(format!("#{tag}")),
            None,
            *on,
            chip_style(tokens),
            metrics,
            &ctx.i18n,
            Some(um(UnionsMsg::TagChipToggled(tag.clone()))),
        ));
    }
    column![filter, scope, tags.wrap().vertical_spacing(sp.xs)]
        .spacing(sp.s)
        .boxed()
}
