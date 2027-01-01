//! The Display row of a Net Parameters, Differential Pair or Net Blanket
//! directive (#3397, mockup row 153): Box (the default), Tag or Glyph only,
//! chosen per directive. A pick is one undo step. A Differential Pair gets
//! its own Display section; the other two carry the row in a section they
//! already have. A Net Parameters directive and a Differential Pair also
//! carry their flag look there (#4358), a Net Blanket its Color, Fill and
//! Line style (#4423). Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Drawing" and "Flag look".

use super::super::*;
use super::directive::{DirectivePanel, DirectivePanelMsg, control_row, msg};
use super::rows::PanelStyle;
use iced::Widget;
use signex_i18n::{ids, t};
use signex_types::schematic::{DirectiveDisplay, FlagDirection, SchDirective};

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
            move || {
                Column::new()
                    .push(display_row(ctx, panel, muted))
                    .push(look_rows(ctx, panel, st))
            },
        )
        .boxed(),
    )
}

/// The flag look rows of a Net Parameters directive or a Differential Pair
/// (#4358): its Color on the shared colour field (Theme draws it in the
/// theme's directive colour) and, for a Net Parameters directive, which way
/// its Box flag points. Each pick is one undo step.
pub(super) fn look_rows<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let mut col: Column<Element<'a, PanelMsg>> = Column::new().push(color_row(ctx, panel, st));
    if matches!(panel.directive, SchDirective::NetParameters { .. }) {
        col = col.push(direction_row(ctx, panel, st.muted));
        if !panel.directive.display().is_box() {
            col = col.push(super::directive::caption_row(
                t!(i18n, ids::PANELS_DIRECTIVE_DIRECTION_BOX_ONLY),
                ctx,
            ));
        }
    }
    col.boxed()
}

/// A Net Blanket's look rows (#4423): its outline Color (Theme draws the
/// directive colour), its see-through Fill (None draws no fill) and the
/// outline's Line style. Each pick is one undo step.
pub(super) fn blanket_look_rows<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Element<'a, PanelMsg> {
    Column::new()
        .push(color_row(ctx, panel, st))
        .push(fill_row(ctx, panel, st))
        .push(line_style_row(ctx, panel, st.muted))
        .boxed()
}

fn fill_row<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let id = panel.directive.uuid();
    let current = (panel.directive.region_fill()).map(|c| [c.r, c.g, c.b, c.a]);
    let on_pick: std::rc::Rc<dyn Fn([u8; 4]) -> PanelMsg + 'static> =
        std::rc::Rc::new(move |rgba| msg(DirectivePanelMsg::FillPicked(id, Some(rgba))));
    color_field(
        ColorFieldProps {
            label: t!(i18n, ids::PANELS_BLANKET_FILL).into(),
            current,
            none_label: t!(i18n, ids::PANELS_BLANKET_FILL_NONE).into(),
            show_palette: panel.fill_picker.is_some(),
            show_advanced: panel.fill_picker == Some(true),
            muted: st.muted,
            border_c: st.border_c,
            on_toggle: msg(DirectivePanelMsg::FillPaletteToggled),
            on_advanced: msg(DirectivePanelMsg::FillAdvancedOpened),
            on_cancel: msg(DirectivePanelMsg::ColorPickerCancelled),
            on_pick,
            on_clear: current
                .is_some()
                .then(|| msg(DirectivePanelMsg::FillPicked(id, None))),
        },
        i18n,
    )
}

fn line_style_row<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    muted: Color,
) -> Element<'a, PanelMsg> {
    use crate::kit::segmented::{Segment, segmented};
    use signex_types::net_class::NetLineStyle;
    let i18n = &ctx.i18n;
    let id = panel.directive.uuid();
    let segments = (NetLineStyle::ALL.iter())
        .map(|&line| {
            let label = match line {
                NetLineStyle::Solid => ids::PANELS_NET_CLASSES_LINE_SOLID,
                NetLineStyle::Dashed => ids::PANELS_NET_CLASSES_LINE_DASHED,
                NetLineStyle::Dotted => ids::PANELS_NET_CLASSES_LINE_DOTTED,
            };
            Segment::new(line, t!(i18n, label))
        })
        .collect();
    let control = segmented(
        &ctx.tokens,
        segments,
        panel.directive.region_line_style(),
        move |line| msg(DirectivePanelMsg::LineStylePicked(id, line)),
    );
    control_row(t!(i18n, ids::PANELS_BLANKET_LINE_STYLE), control, muted)
}

fn color_row<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    st: PanelStyle,
) -> Element<'a, PanelMsg> {
    let i18n = &ctx.i18n;
    let id = panel.directive.uuid();
    let current = (panel.directive.color()).map(|c| [c.r, c.g, c.b, c.a]);
    let on_pick: std::rc::Rc<dyn Fn([u8; 4]) -> PanelMsg + 'static> =
        std::rc::Rc::new(move |rgba| msg(DirectivePanelMsg::ColorPicked(id, Some(rgba))));
    color_field(
        ColorFieldProps {
            label: t!(i18n, ids::PANELS_DIRECTIVE_COLOR).into(),
            current,
            none_label: t!(i18n, ids::PANELS_DIRECTIVE_COLOR_THEME).into(),
            show_palette: panel.color_picker.is_some(),
            show_advanced: panel.color_picker == Some(true),
            muted: st.muted,
            border_c: st.border_c,
            on_toggle: msg(DirectivePanelMsg::ColorPaletteToggled),
            on_advanced: msg(DirectivePanelMsg::ColorAdvancedOpened),
            on_cancel: msg(DirectivePanelMsg::ColorPickerCancelled),
            on_pick,
            on_clear: current
                .is_some()
                .then(|| msg(DirectivePanelMsg::ColorPicked(id, None))),
        },
        i18n,
    )
}

fn direction_row<'a>(
    ctx: &'a PanelContext,
    panel: &'a DirectivePanel,
    muted: Color,
) -> Element<'a, PanelMsg> {
    use crate::kit::segmented::{Segment, segmented};
    let i18n = &ctx.i18n;
    let id = panel.directive.uuid();
    let boxed = panel.directive.display().is_box();
    let segments = (FlagDirection::ALL.iter())
        .map(|&way| {
            let label = match way {
                FlagDirection::Up => ids::PANELS_DIRECTIVE_DIRECTION_UP,
                FlagDirection::Right => ids::PANELS_DIRECTIVE_DIRECTION_RIGHT,
                FlagDirection::Left => ids::PANELS_DIRECTIVE_DIRECTION_LEFT,
                FlagDirection::Down => ids::PANELS_DIRECTIVE_DIRECTION_DOWN,
            };
            Segment::new(way, t!(i18n, label)).enabled(boxed)
        })
        .collect();
    let control = segmented(
        &ctx.tokens,
        segments,
        panel.directive.flag_direction(),
        move |way| msg(DirectivePanelMsg::DirectionPicked(id, way)),
    );
    control_row(t!(i18n, ids::PANELS_DIRECTIVE_DIRECTION), control, muted)
}
