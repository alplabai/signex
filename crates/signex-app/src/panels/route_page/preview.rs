//! The Preview section of the routing page (mockup row 223): the top view
//! of the track entering its via, the via's side view on the board's stack,
//! then the values the rules give (Via Diameter, Via Hole Size, Width, and
//! Gap for a pair), each overridable for this route, and the Via Style.
//! Hide folds the drawings only; the fields stay.

use iced::widget::tooltip::Position;
use iced::widget::{Column, Row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use signex_widgets::{Label, text};

use super::{FieldFacts, RoutePageFacts, RoutePageMsg, SP, TS, msg};
use crate::app::{RouteField, RouteSection};
use crate::kit::{
    FieldExtras, PropertyRow, RULE_OPENING_MM, RouteTopSpec, Section, SectionCopper,
    SectionProtection, ViaSectionSpec,
};
use crate::panels::pcb_primitive_properties::PLACEMENT_INPUT_ID;
use crate::panels::{PanelContext, PanelMsg};
use crate::pcb_canvas::layer_style::layer_colour;
use crate::styles::tokens::resolve;

/// A length as the page shows it, three decimals.
pub(super) fn mm3(value: f64) -> String {
    format!("{value:.3}")
}

/// The Preview section.
pub(super) fn section<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let mut body = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .width(Length::Fill);
    if !f.preview_hidden {
        body = body
            .push(crate::kit::route_top_view(&ctx.tokens, &top_spec(ctx, f)))
            .push(crate::kit::via_section(&ctx.tokens, &side_spec(ctx, f)));
    }
    body = body.push(fields(ctx, f));
    let caption = match (&f.gap, &f.net) {
        (Some(_), Some(pair)) => t!(i18n, ids::ROUTE_PAGE_GAP_CAPTION, "pair" => pair.clone()),
        (_, net) => t!(
            i18n,
            ids::ROUTE_PAGE_FIELDS_CAPTION,
            "net" => net.clone().unwrap_or_default()
        ),
    };
    body = body.push(
        text(caption)
            .size(TS.caption)
            .color(resolve(&ctx.tokens).ink4)
            .boxed(),
    );
    let hide = if f.preview_hidden {
        ids::ROUTE_PAGE_SHOW
    } else {
        ids::ROUTE_PAGE_HIDE
    };
    let hide = crate::kit::button::small_labelled(
        t!(i18n, hide).into(),
        crate::kit::ghost(&ctx.tokens),
        Some(msg(RoutePageMsg::PreviewHiddenToggled)),
    );
    crate::kit::section(
        &ctx.tokens,
        i18n,
        |_| msg(RoutePageMsg::SectionToggled(RouteSection::Preview)),
        Section {
            id: "route.preview",
            title: t!(i18n, ids::ROUTE_PAGE_PREVIEW).into(),
            collapsed: f.is_folded(RouteSection::Preview),
            count: None,
            trailing: vec![hide],
            body: body.boxed(),
        },
    )
}

/// The fields, as one property grid, then the Via Style.
fn fields<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let mut rows = Vec::new();
    rows.push(field_row(
        ctx,
        ids::ROUTE_PAGE_VIA_DIAMETER,
        &f.via_diameter,
    ));
    rows.push(field_row(ctx, ids::ROUTE_PAGE_VIA_HOLE, &f.via_hole));
    rows.push(field_row(ctx, ids::ROUTE_PAGE_WIDTH, &f.width));
    if let Some(gap) = &f.gap {
        rows.push(field_row(ctx, ids::ROUTE_PAGE_GAP, gap));
    }
    let style = crate::kit::dropdown::dropdown(
        &f.via_styles,
        f.via_style.clone(),
        Some(|choice: super::ViaStyleChoice| msg(RoutePageMsg::ViaStylePicked(choice.key))),
    );
    let style = crate::kit::tooltip(
        style,
        t!(i18n, ids::ROUTE_PAGE_VIA_STYLE_SPAN),
        &ctx.tokens,
        Position::Bottom,
    );
    rows.push(PropertyRow::field(
        t!(i18n, ids::ROUTE_PAGE_VIA_STYLE).into(),
        style,
    ));
    crate::kit::property_grid(&ctx.tokens, rows)
}

/// One overridable value: the field, bold while it overrides the rule, and
/// after it the reset arrow, or the "rule" tag while it does not.
fn field_row<'a>(
    ctx: &'a PanelContext,
    label: signex_i18n::MessageId,
    facts: &'a FieldFacts,
) -> PropertyRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let field = facts.field;
    let (shown, refused) = match &facts.draft {
        Some((typed, refused)) => (typed.clone(), *refused),
        None => (mm3(facts.value_mm), false),
    };
    let extras = FieldExtras {
        id: (field == RouteField::Width).then(|| PLACEMENT_INPUT_ID.clone()),
        is_bold: facts.overridden,
    };
    let input = crate::kit::unit_field_with(
        &ctx.tokens,
        shown,
        t!(i18n, ids::PROPERTIES_UNIT_MM),
        refused,
        extras,
        move |text| msg(RoutePageMsg::FieldTyped { field, text }),
        msg(RoutePageMsg::FieldSubmitted(field)),
    );
    let after: Element<'a, PanelMsg> = if facts.overridden {
        crate::kit::tooltip(
            crate::kit::icon_button(
                &ctx.tokens,
                crate::icons::icon_undo(ctx.theme_id),
                Some(msg(RoutePageMsg::FieldReset(field))),
            ),
            t!(i18n, ids::ROUTE_PAGE_RESET),
            &ctx.tokens,
            Position::Left,
        )
    } else {
        crate::kit::plain_chip(
            &ctx.tokens,
            t!(i18n, ids::ROUTE_PAGE_RULE_TAG),
            false,
            None::<PanelMsg>,
        )
    };
    let value = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(iced::widget::container(input).width(Length::Fill).boxed())
        .push(after)
        .boxed();
    PropertyRow::field(t!(i18n, label).into(), value)
}

fn word(i18n: &I18n, id: signex_i18n::MessageId, value: f64) -> Label<'static> {
    t!(i18n, id, "value" => mm3(value)).into()
}

/// The top view's data: the fields as the route uses them.
fn top_spec(ctx: &PanelContext, f: &RoutePageFacts) -> RouteTopSpec {
    let i18n = &*ctx.i18n;
    let caption = t!(
        i18n,
        ids::ROUTE_PAGE_TOP_CAPTION,
        "net" => f.net.clone().unwrap_or_default(),
        "layer" => f.layer_name.clone()
    );
    RouteTopSpec {
        width_mm: f.width.value_mm,
        via_diameter_mm: f.via_diameter.value_mm,
        hole_mm: f.via_hole.value_mm,
        gap_mm: f.gap.as_ref().map(|g| g.value_mm),
        colour: layer_colour(PcbLayer::Copper(f.layer), &ctx.tokens),
        width_label: word(i18n, ids::ROUTE_PAGE_CALLOUT_WIDTH, f.width.value_mm),
        diameter_label: word(
            i18n,
            ids::ROUTE_PAGE_CALLOUT_DIAMETER,
            f.via_diameter.value_mm,
        ),
        hole_label: word(i18n, ids::ROUTE_PAGE_CALLOUT_HOLE, f.via_hole.value_mm),
        gap_label: f
            .gap
            .as_ref()
            .map(|g| word(i18n, ids::ROUTE_PAGE_CALLOUT_GAP, g.value_mm)),
        caption: caption.into(),
    }
}

/// The side view's data: the board's stack, the via style's span, the
/// fields as the route uses them.
pub(super) fn side_spec(ctx: &PanelContext, f: &RoutePageFacts) -> ViaSectionSpec {
    let i18n = &*ctx.i18n;
    let s = &f.section;
    let copper = s
        .copper
        .iter()
        .map(|(name, layer, below)| SectionCopper {
            name: UserText::new(name.clone()).into(),
            colour: layer_colour(PcbLayer::Copper(*layer), &ctx.tokens),
            dielectric_below_mm: *below,
        })
        .collect();
    let depth = mm3(s.depth_mm);
    let stack = mm3(s.stack_mm);
    let caption = match &f.pair_nets {
        Some((positive, negative)) => t!(
            i18n,
            ids::ROUTE_PAGE_SIDE_CAPTION_PAIR,
            "positive" => positive.clone(),
            "negative" => negative.clone(),
            "style" => s.style_name.clone(),
            "depth" => stack.clone()
        ),
        None => t!(
            i18n,
            ids::ROUTE_PAGE_SIDE_CAPTION,
            "style" => s.style_name.clone(),
            "depth" => stack.clone()
        ),
    };
    ViaSectionSpec {
        copper,
        span: s.span,
        // A via style keeps every ring (#3499).
        bare_rows: Vec::new(),
        bare_label: None,
        // The style's protection; the mask opening is the rule's (#3618).
        protection: s.protection.map(|protection| SectionProtection {
            protection,
            expansion_mm: (RULE_OPENING_MM, RULE_OPENING_MM),
            from_hole_edge: false,
            mask: layer_colour(
                PcbLayer::Technical(TechnicalLayer::SolderMaskTop),
                &ctx.tokens,
            ),
        }),
        diameter_mm: f.via_diameter.value_mm,
        row_diameters_mm: None,
        hole_mm: f.via_hole.value_mm,
        is_micro: s.is_micro,
        is_pair: f.is_pair_tool,
        read_only: false,
        diameter_label: word(
            i18n,
            ids::ROUTE_PAGE_CALLOUT_DIAMETER,
            f.via_diameter.value_mm,
        ),
        hole_label: word(i18n, ids::ROUTE_PAGE_CALLOUT_HOLE, f.via_hole.value_mm),
        depth_label: UserText::new(depth).into(),
        caption: caption.into(),
        // The routing page has no field rows for the side view to light.
        links: Default::default(),
    }
}
