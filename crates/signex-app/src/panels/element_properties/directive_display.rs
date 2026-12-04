//! The Display row of a Net Parameters, Differential Pair or Net Blanket
//! directive (#3397, mockup row 153): Box (the default), Tag or Glyph only,
//! chosen per directive. A pick is one undo step. A Differential Pair gets
//! its own Display section; the other two carry the row in a section they
//! already have. Design note: `docs/SCHEMATIC_DIRECTIVES.md`, "Drawing".

use super::super::*;
use super::directive::{DirectivePanel, DirectivePanelMsg, control_row, msg};
use super::rows::PanelStyle;
use iced::Widget;
use signex_i18n::{ids, t};
use signex_types::schematic::{DirectiveDisplay, SchDirective};

const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The label a style shows in the pick: a pair's Box is its glyph.
fn label(i18n: &signex_i18n::I18n, style: DirectiveDisplay, pair: bool) -> String {
    let id = match style {
        DirectiveDisplay::Box if pair => ids::PANELS_DIRECTIVE_DISPLAY_BOX_GLYPH,
        DirectiveDisplay::Box => ids::PANELS_DIRECTIVE_DISPLAY_BOX,
        DirectiveDisplay::Tag => ids::PANELS_DIRECTIVE_DISPLAY_TAG,
        DirectiveDisplay::Glyph => ids::PANELS_DIRECTIVE_DISPLAY_GLYPH,
    };
    i18n.message_plain(id, &[])
}

/// The Display row: a pick of the three styles for `panel`'s directive.
pub(super) fn display_row<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    muted: Color,
) -> Element<'a, PanelMsg> {
    use signex_widgets::dropdown_style::GraphiteDropdown as _;
    let i18n = &ctx.i18n;
    let id = panel.directive.uuid();
    let pair = matches!(panel.directive, SchDirective::DiffPair { .. });
    let choices: Vec<crate::choice::Choice<DirectiveDisplay>> = (DirectiveDisplay::ALL.iter())
        .map(|style| crate::choice::Choice {
            value: *style,
            label: label(i18n, *style, pair),
        })
        .collect();
    let selected = crate::choice::chosen(&choices, &panel.directive.display());
    let list = iced::widget::pick_list(
        selected,
        choices,
        |c: &crate::choice::Choice<DirectiveDisplay>| c.label.clone(),
    )
    .graphite()
    .padding(crate::kit::inset::picker())
    .width(Length::Fill)
    .on_select(move |c| msg(DirectivePanelMsg::DisplayPicked(id, c.value)))
    .boxed();
    control_row(t!(i18n, ids::PANELS_NP_DISPLAY), list, muted)
}

/// A Differential Pair's Display section, after its Location.
pub(super) fn push_pair_display<'a>(
    col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Column<Element<'a, PanelMsg>> {
    let muted = st.muted;
    col.push(
        ctx.collapsible(
            "sel_pair_display",
            ids::PANELS_NP_DISPLAY,
            &ctx.collapsed_sections,
            move || Column::new().push(display_row(ctx, panel, muted)),
        )
        .boxed(),
    )
}
