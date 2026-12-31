//! The tab's groups (mockup row 107, `lm-grid`). Each group: a header with
//! its name, member count, the rule box (target, tolerance and topology,
//! typed in place), its rule with "Open in Rules" and the status pill; the
//! column heads Member / Length (mm) / Δ target over the axis ends
//! (target − 4 × tol, target, target + 4 × tol); one row per member with
//! its drag grip, length, Δ, bar and ok / over / short pill; and a callout
//! under each out-of-band member saying how far to shorten or lengthen it,
//! with Show on board. A dragged member let go over another group moves
//! there.

use iced::widget::canvas::Canvas;
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, column, container, mouse_area, row, stack, svg};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding, Widget as _, font, mouse};
use signex_engine::pcb::length_match::MemberStatus;
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_types::coord::Unit;
use signex_widgets::target_band::{
    AXIS_TOLERANCES, BandSize, TargetBandStyle, signed_delta, target_band,
};
use signex_widgets::{LengthFormat, button, text, text_input};
use uuid::Uuid;

use super::view::{caption, editor};
use super::{LengthField, LengthGroupRow, LengthMatchingFacts, LengthMatchingMsg, msg, topology};
use crate::kit::button::bare;
use crate::kit::note_face::selectable_row;
use crate::kit::svg_glyph::glyph_ink;
use crate::kit::{inset, panel_faces, surface};
use crate::panels::{PanelContext, PanelMsg, form_look};
use crate::styles::tokens::resolve;
use crate::styles::{
    CalloutTone, DashedOutline, PillTone, Radii, Spacing, TypeScale, dialog_callout, pill, ti,
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Widths of the Length and Δ columns, of a typed rule value and of the
/// pill column, in em of the body text.
const NUMBER_EM: f32 = 6.0;
const RULE_FIELD_EM: f32 = 4.5;
const PILL_EM: f32 = 5.0;
/// The drop target's edge (the mockup's `lm-drop` inset ring), px.
const DROP_EDGE: f32 = 2.0;
/// How much of a dragged row shows through (the mockup's `lm-dragging`).
const DRAGGED_OPACITY: f32 = 0.45;
/// A kind or state tag ("rule", "routing"): the neutral chip, as the dock
/// panel's tag pill (#3245, #3519).
pub(super) const TAG_TONE: PillTone = PillTone::Neutral;
/// Name and bar columns share the rest, 2 : 3.
const NAME_PORTION: u16 = 2;
const BAR_PORTION: u16 = 3;
/// The six-dot drag grip (the mockup's `lm-grip`).
const GRIP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 6 10" fill="currentColor"><circle cx="1.5" cy="1.5" r="1"/><circle cx="4.5" cy="1.5" r="1"/><circle cx="1.5" cy="5" r="1"/><circle cx="4.5" cy="5" r="1"/><circle cx="1.5" cy="8.5" r="1"/><circle cx="4.5" cy="8.5" r="1"/></svg>"#;

/// The groups `shown`, the picked one with its editor under it.
pub(super) fn groups<'a>(
    ctx: &'a PanelContext,
    facts: &'a LengthMatchingFacts,
    shown: Vec<&'a LengthGroupRow>,
) -> Element<'a, PanelMsg> {
    let ui = &ctx.length_matching_ui;
    let ours = ui.is_for(&facts.board);
    let dragging = ui.dragging.as_ref().filter(|_| ours);
    // Every widget below keeps its kind whether or not a drag is on, so
    // a drag's start keeps the focus and the open lists (iced rebuilds a
    // widget whose kind changes).
    let hint = match dragging {
        Some(drag) => {
            let hint = t!(ctx.i18n, ids::LENGTH_MATCHING_DRAG_HINT, "net" => drag.net.clone());
            container(caption(ctx, hint.into())).padding(Padding {
                bottom: SP.m,
                ..Padding::ZERO
            })
        }
        None => container(Space::new().boxed()),
    };
    let mut list: Column<Element<'a, PanelMsg>> = column![].spacing(SP.m).width(Length::Fill);
    for group in shown {
        let is_current = ours && ui.current == Some(group.uuid);
        let target = dragging.is_some_and(|d| d.from != group.uuid);
        let mut block: Column<Element<'a, PanelMsg>> = column![
            header(ctx, facts, group, is_current, target),
            axis_row(ctx, group),
        ]
        .width(Length::Fill);
        let selected = ui.selected.as_deref().filter(|_| is_current);
        for member in &group.members {
            let is_dragged = dragging.is_some_and(|d| d.from == group.uuid && d.net == member.net);
            block = block.push(member_row(ctx, facts, group, member, selected, is_dragged));
        }
        for member in &group.members {
            if let Some(help) = out_of_band_help(ctx, group, member) {
                block = block.push(help);
            }
        }
        if is_current && !facts.read_only {
            block = block.push(editor(ctx, facts, group));
        }
        let mut block = mouse_area(block);
        if target {
            block = block
                .on_release(msg(LengthMatchingMsg::MemberDropped(group.uuid)))
                .interaction(mouse::Interaction::Grabbing);
        }
        list = list.push(block.boxed());
    }
    column![hint, list].width(Length::Fill).boxed()
}

/// The group's header on the sunken band: name, member count, the rule
/// box, the rule and its link, the status pill. A press anywhere on the
/// band outside its fields, list and link picks the group. While a member
/// of another group is dragged, the band is lit as the drop target (the
/// mockup's `lm-drop`).
fn header<'a>(
    ctx: &'a PanelContext,
    facts: &'a LengthMatchingFacts,
    group: &'a LengthGroupRow,
    is_current: bool,
    is_drop_target: bool,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let uuid = group.uuid;
    let name = button(
        text(UserText::new(group.name.clone()))
            .size(TS.body)
            .font(Font {
                weight: font::Weight::Semibold,
                ..Font::MONOSPACE
            })
            .wrapping(Wrapping::None),
    )
    .padding(Padding::ZERO)
    .style(form_look::ghost_button)
    .on_press(msg(LengthMatchingMsg::GroupPicked(uuid)));
    let members = t!(ctx.i18n, ids::LENGTH_MATCHING_MEMBERS, "count" => group.members.len());
    let rule = t!(ctx.i18n, ids::LENGTH_MATCHING_RULE, "rule" => group.rule.clone());
    let link = button(
        text(t!(ctx.i18n, ids::LENGTH_MATCHING_OPEN_IN_RULES))
            .size(TS.dense)
            .color(r.accent_text),
    )
    .padding(Padding::ZERO)
    .style(bare)
    .on_press(msg(LengthMatchingMsg::RulesOpened(uuid)));
    let out = group.out_of_band();
    let status = if out > 0 {
        status_pill(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_OUT_COUNT, "count" => out),
            PillTone::Err,
        )
    } else if group.is_over_skew() {
        // The skew pill beside it says by how much (#4381 review).
        status_pill(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_OVER_SKEW),
            PillTone::Err,
        )
    } else if group.not_measured() > 0 {
        status_pill(
            ctx,
            t!(
                ctx.i18n,
                ids::LENGTH_MATCHING_NOT_MEASURED_COUNT,
                "count" => group.not_measured()
            ),
            PillTone::Warn,
        )
    } else {
        status_pill(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_ALL_IN_BAND),
            PillTone::Ok,
        )
    };
    let fields = row![
        name,
        muted(ctx, members),
        rule_box(ctx, facts, group, is_current),
        muted(ctx, rule),
        link,
        Space::new().width(Length::Fill),
        spread_readout(ctx, group),
        skew_pill(ctx, group),
        skew_source(ctx, group),
        status,
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    let ground = if is_current || is_drop_target {
        r.selected
    } else {
        r.sunken
    };
    let (edge, edge_width) = if is_drop_target {
        (r.ink4, DROP_EDGE)
    } else {
        (Color::TRANSPARENT, 0.0)
    };
    let band = container(fields)
        .padding(inset::xy(SP.m, SP.xs))
        .width(Length::Fill)
        .style(panel_faces::swatch(
            ground,
            edge,
            edge_width,
            Radii::GRAPHITE.button,
        ));
    // The fields, the list and the links take their own presses first.
    mouse_area(band)
        .on_press(msg(LengthMatchingMsg::GroupPicked(uuid)))
        .boxed()
}

/// Target, tolerance, skew (empty = none) and topology in a dashed box
/// tagged "rule"; a skew-only group's target and tolerance are empty too.
/// Typing picks the group; Enter applies the value.
fn rule_box<'a>(
    ctx: &'a PanelContext,
    facts: &LengthMatchingFacts,
    group: &'a LengthGroupRow,
    is_current: bool,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let format = LengthFormat::new(&ctx.i18n, Unit::Mm);
    let editable = !facts.read_only;
    // A skew-only group's target and tolerance read empty, as no skew does.
    let band_value = |mm: f64| {
        if group.has_target() {
            format.number(mm)
        } else {
            String::new()
        }
    };
    let target = rule_value(
        ctx,
        group.uuid,
        LengthField::Target,
        band_value(group.target_mm),
        is_current,
        editable,
    );
    let tolerance = rule_value(
        ctx,
        group.uuid,
        LengthField::Tolerance,
        band_value(group.tolerance_mm),
        is_current,
        editable,
    );
    let skew = rule_value(
        ctx,
        group.uuid,
        LengthField::Skew,
        group
            .skew_mm
            .map(|mm| format.number(mm))
            .unwrap_or_default(),
        is_current,
        editable,
    );
    let topology = topology::picker(ctx, editable.then_some(group.uuid), group.topology);
    let values = row![
        status_pill(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_RULE_TAG), TAG_TONE),
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_TARGET)),
        target,
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_MM_PLUS_MINUS)),
        tolerance,
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_MM)),
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_SKEW_FIELD)),
        skew,
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_MM)),
        muted(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_TOPOLOGY)),
        topology,
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let outline = DashedOutline {
        color: r.line_strong,
        width: 1.0,
        radius: Radii::GRAPHITE.button,
        dash: [SP.xs, SP.xs],
    };
    stack![
        container(values).padding([SP.xs, SP.s]),
        Canvas::new(outline)
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .boxed()
}

/// One typed rule value of `group`: its draft while it is the picked
/// group, else the stored value.
fn rule_value<'a>(
    ctx: &PanelContext,
    group: Uuid,
    field: LengthField,
    stored: String,
    is_current: bool,
    editable: bool,
) -> Element<'a, PanelMsg> {
    let shown = if is_current {
        ctx.length_matching_ui.shown(field, || stored)
    } else {
        stored
    };
    let input = text_input(UserText::new(String::new()), shown)
        .size(TS.dense)
        .padding(SP.xs)
        .font(Font::MONOSPACE)
        .style(form_look::text_input_style)
        .width(Length::Fixed(TS.body * RULE_FIELD_EM));
    let input = if editable {
        input
            .on_input(move |text| msg(LengthMatchingMsg::RuleTyped { group, field, text }))
            .on_submit(msg(LengthMatchingMsg::FieldSubmitted(field)))
    } else {
        input
    };
    input.boxed()
}

/// Member / Length (mm) / Δ target over the axis ends of the bars.
fn axis_row<'a>(ctx: &PanelContext, group: &LengthGroupRow) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    // A skew-only group's axis is centred on its members (`bar_axis_mm`).
    let (centre, half) = group.bar_axis_mm();
    let span = AXIS_TOLERANCES * half;
    let end = |mm: f64| {
        text(UserText::new(fixed(mm)))
            .size(TS.caption)
            .font(Font::MONOSPACE)
            .color(r.ink4)
    };
    let axis = row![
        end(centre - span),
        Space::new().width(Length::Fill),
        text(UserText::new(fixed(centre)))
            .size(TS.caption)
            .font(Font {
                weight: font::Weight::Bold,
                ..Font::MONOSPACE
            })
            .color(ti(ctx.tokens.text)),
        Space::new().width(Length::Fill),
        end(centre + span),
    ]
    .width(Length::FillPortion(BAR_PORTION));
    let head = |id: MessageId, width: Length| {
        text(t!(ctx.i18n, id))
            .size(TS.caption)
            .color(r.ink3)
            .width(width)
    };
    row![
        head(
            ids::LENGTH_MATCHING_COLUMN_MEMBER,
            Length::FillPortion(NAME_PORTION)
        ),
        head(ids::LENGTH_MATCHING_COLUMN_LENGTH, number_width()),
        head(ids::LENGTH_MATCHING_COLUMN_DELTA, number_width()),
        axis,
        Space::new().width(pill_width()),
    ]
    .spacing(SP.m)
    .padding([SP.xs, SP.m])
    .align_y(Alignment::Center)
    .boxed()
}

fn number_width() -> Length {
    Length::Fixed(TS.body * NUMBER_EM)
}

fn pill_width() -> Length {
    Length::Fixed(TS.body * PILL_EM)
}

/// A member's row: grip, name with its pair or routing note, length, Δ,
/// bar and pill. A press on the row picks it and highlights its net. The
/// row being dragged is dimmed.
fn member_row<'a>(
    ctx: &'a PanelContext,
    facts: &LengthMatchingFacts,
    group: &LengthGroupRow,
    member: &'a super::LengthMemberRow,
    selected: Option<&str>,
    is_dragged: bool,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let format = LengthFormat::new(&ctx.i18n, Unit::Mm);
    let is_selected = selected == Some(member.net.as_str());
    let is_out = member.status.is_out_of_band();
    let (ink, muted_ink, err) = if is_selected {
        (r.selected_ink, r.selected_ink_muted, r.selected_ink)
    } else {
        (ti(ctx.tokens.text), r.ink4, ti(ctx.tokens.error))
    };
    let mut name: Row<Element<'a, PanelMsg>> = Row::new()
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .clip(true)
        .width(Length::FillPortion(NAME_PORTION))
        .push(
            text(UserText::new(member.net.clone()))
                .size(TS.body)
                .font(Font::MONOSPACE)
                .color(ink)
                .wrapping(Wrapping::None)
                .ellipsis(Ellipsis::End)
                .boxed(),
        );
    if let Some(pair) = &member.pair {
        let note = t!(ctx.i18n, ids::LENGTH_MATCHING_PAIR, "pair" => pair.clone());
        name = name.push(text(note).size(TS.caption).color(muted_ink).boxed());
    }
    if facts.is_routing(&member.net) {
        name = name.push(status_pill(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_ROUTING),
            TAG_TONE,
        ));
    }
    let number = |shown: String, color: Color| {
        text(UserText::new(shown))
            .size(TS.body)
            .font(Font::MONOSPACE)
            .color(color)
            .width(number_width())
            .boxed()
    };
    let length = member.length_mm.map(fixed).unwrap_or_default();
    let delta: Element<'a, PanelMsg> = match member.delta_mm {
        Some(delta) => text(signed_delta(&format, delta))
            .size(TS.body)
            .font(Font::MONOSPACE)
            .color(if is_out { err } else { ink })
            .width(number_width())
            .boxed(),
        None => Space::new().width(number_width()).boxed(),
    };
    let (centre, half) = group.bar_axis_mm();
    let bar = container(target_band(
        member.length_mm.unwrap_or(0.0),
        centre,
        half,
        BandSize::Full,
        TargetBandStyle::from_tokens(&ctx.tokens, TS.body),
    ))
    .width(Length::FillPortion(BAR_PORTION));
    let cells = row![
        name,
        number(length, ink),
        delta,
        bar,
        container(member_pill(ctx, member.status)).width(pill_width()),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    let net = member.net.clone();
    let uuid = group.uuid;
    let pressable = button(cells)
        .width(Length::Fill)
        .padding([SP.xs, SP.s])
        .on_press(msg(LengthMatchingMsg::MemberClicked {
            group: uuid,
            net: net.clone(),
        }))
        .style(selectable_row(
            is_selected,
            r.selected,
            r.selected_hover,
            ink,
            Border::default(),
        ));
    let grip_glyph = svg(crate::icons::static_glyph(GRIP))
        .width(Length::Fixed(TS.body * 0.5))
        .height(Length::Fixed(TS.body * 0.8))
        .style(glyph_ink(r.ink4));
    let grip: Element<'a, PanelMsg> = if facts.read_only {
        container(grip_glyph)
            .padding(inset::horizontal(SP.xs))
            .boxed()
    } else {
        mouse_area(container(grip_glyph).padding([SP.s, SP.xs]))
            .on_press(msg(LengthMatchingMsg::MemberDragged { group: uuid, net }))
            .interaction(mouse::Interaction::Grab)
            .boxed()
    };
    let cells = row![grip, pressable]
        .align_y(Alignment::Center)
        .width(Length::Fill);
    // Opacity as a veil of the page's ground; always stacked, so the row
    // keeps its widgets when the drag starts. It takes no presses.
    let veil = Color {
        a: 1.0 - DRAGGED_OPACITY,
        ..ti(ctx.tokens.panel_bg)
    };
    let veil = container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(surface::fill(is_dragged.then_some(veil)));
    stack![cells, veil].width(Length::Fill).boxed()
}

/// ok, over or short; unrouted and missing members say so.
fn member_pill<'a>(ctx: &PanelContext, status: MemberStatus) -> Element<'a, PanelMsg> {
    let (id, tone) = match status {
        MemberStatus::InBand => (ids::LENGTH_MATCHING_STATUS_OK, PillTone::Ok),
        MemberStatus::Over => (ids::LENGTH_MATCHING_STATUS_OVER, PillTone::Err),
        MemberStatus::Short => (ids::LENGTH_MATCHING_STATUS_SHORT, PillTone::Err),
        MemberStatus::Unrouted => (ids::LENGTH_MATCHING_STATUS_UNROUTED, PillTone::Neutral),
        MemberStatus::Missing => (ids::LENGTH_MATCHING_STATUS_MISSING, PillTone::Neutral),
        MemberStatus::NotMeasured => (ids::LENGTH_MATCHING_STATUS_NOT_MEASURED, PillTone::Warn),
    };
    status_pill(ctx, t!(ctx.i18n, id), tone)
}

/// The callout under an out-of-band member: how far past the band it is,
/// what to do about it, and Show on board.
fn out_of_band_help<'a>(
    ctx: &PanelContext,
    group: &LengthGroupRow,
    member: &super::LengthMemberRow,
) -> Option<Element<'a, PanelMsg>> {
    let excess = member.excess_mm(group.tolerance_mm)?;
    let delta = member.delta_mm?;
    let line = help_line(&ctx.i18n, group, member, excess, delta);
    let show = button(
        text(t!(ctx.i18n, ids::LENGTH_MATCHING_SHOW_ON_BOARD))
            .size(TS.dense)
            .color(resolve(&ctx.tokens).accent_text),
    )
    .padding(Padding::ZERO)
    .style(bare)
    .on_press(msg(LengthMatchingMsg::MemberShown {
        net: member.net.clone(),
    }));
    let body = row![text(line).size(TS.dense).width(Length::Fill), show]
        .spacing(SP.m)
        .align_y(Alignment::Center);
    let callout = dialog_callout(CalloutTone::Error, body.boxed(), &ctx.tokens);
    Some(container(callout).padding(inset::vertical(SP.xs)).boxed())
}

/// "DDR_DQ6 is 0.16 mm over the band (28.25–28.75 mm; +0.41 mm from
/// target 28.50). Shorten …", or the short wording.
pub(super) fn help_line(
    i18n: &I18n,
    group: &LengthGroupRow,
    member: &super::LengthMemberRow,
    excess: f64,
    delta: f64,
) -> Localized {
    let (low, high) = group.band_mm();
    let id = if member.status == MemberStatus::Over {
        ids::LENGTH_MATCHING_OVER_HELP
    } else {
        ids::LENGTH_MATCHING_SHORT_HELP
    };
    let sign = if delta < 0.0 { '\u{2212}' } else { '+' };
    t!(
        i18n,
        id,
        "net" => member.net.clone(),
        "excess" => fixed(excess),
        "low" => fixed(low),
        "high" => fixed(high),
        "delta" => format!("{sign}{}", fixed(delta.abs())),
        "target" => fixed(group.target_mm)
    )
}

/// `mm` with two decimals kept, as the mockup's lengths read (28.50); a
/// negative zero reads 0.00.
fn fixed(mm: f64) -> String {
    let shown = format!("{mm:.2}");
    if shown == "-0.00" {
        "0.00".to_owned()
    } else {
        shown
    }
}

/// The group's current spread, longest minus shortest measured member,
/// beside its other readouts (#4366); a dash while fewer than two members
/// are routed. Nothing for a group held to a skew, its own or a rule's
/// (#4454): its pill shows the spread.
fn spread_readout<'a>(ctx: &PanelContext, group: &LengthGroupRow) -> Element<'a, PanelMsg> {
    if group.applied_skew_mm.is_some() {
        return Space::new().boxed();
    }
    let label = match group.spread_mm {
        Some(mm) => {
            let spread = LengthFormat::new(&ctx.i18n, Unit::Mm).number_rounded(mm, 3);
            t!(ctx.i18n, ids::LENGTH_MATCHING_SPREAD, "spread" => spread)
        }
        None => t!(ctx.i18n, ids::LENGTH_MATCHING_SPREAD_NONE),
    };
    muted(ctx, label)
}

/// A skew group's spread against its skew (#4365): red when over, green
/// when within, a neutral tag with only the skew while fewer than two
/// members are routed. Nothing for a group held to no skew. The skew is
/// the one the check applies: the group's own, else a rule's (#4454).
fn skew_pill<'a>(ctx: &PanelContext, group: &LengthGroupRow) -> Element<'a, PanelMsg> {
    let Some(skew_mm) = group.applied_skew_mm else {
        return Space::new().boxed();
    };
    let format = LengthFormat::new(&ctx.i18n, Unit::Mm);
    let skew = format.number_rounded(skew_mm, 3);
    match &group.spread {
        Some(spread) => {
            let label = t!(
                ctx.i18n, ids::LENGTH_MATCHING_SKEW,
                "spread" => format.number_rounded(spread.spread_mm, 3),
                "skew" => skew
            );
            let tone = if spread.is_over {
                PillTone::Err
            } else {
                PillTone::Ok
            };
            status_pill(ctx, label, tone)
        }
        None => {
            let label = t!(ctx.i18n, ids::LENGTH_MATCHING_SKEW_UNMEASURED, "skew" => skew);
            status_pill(ctx, label, TAG_TONE)
        }
    }
}

/// The rule a group with no skew of its own is held to (#4454), read-only
/// here: the rule is edited in the Rules tab. Nothing for any other group.
fn skew_source<'a>(ctx: &PanelContext, group: &LengthGroupRow) -> Element<'a, PanelMsg> {
    match &group.skew_rule {
        Some(rule) => muted(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_SKEW_FROM_RULE, "rule" => rule.clone()),
        ),
        None => Space::new().boxed(),
    }
}

/// A small rounded pill in `tone`.
fn status_pill<'a>(ctx: &PanelContext, label: Localized, tone: PillTone) -> Element<'a, PanelMsg> {
    container(text(label).size(TS.caption).wrapping(Wrapping::None))
        .padding(inset::horizontal(SP.s))
        .style(pill(&ctx.tokens, tone))
        .boxed()
}

fn muted<'a>(ctx: &PanelContext, label: Localized) -> Element<'a, PanelMsg> {
    text(label)
        .size(TS.dense)
        .color(resolve(&ctx.tokens).ink3)
        .wrapping(Wrapping::None)
        .boxed()
}
