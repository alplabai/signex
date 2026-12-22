//! The routing page's settings (mockup row 223): Conflict Resolution and
//! Corner Style with their cycle keys, the Behaviour switches, and the
//! rules the router applies to the net. A closed section's header shows
//! its value.

use iced::widget::Column;
use iced::{Element, Length, Widget as _};
use signex_engine::pcb::route::{GlossEffort, RouteMode};
use signex_i18n::{MessageId, UserText, ids, t};
use signex_widgets::text;

use super::preview::mm3;
use super::{
    CornerStyle, ModeChoice, RoutePageFacts, RoutePageMsg, RuleFacts, RuleKind, RuleSource, SP, TS,
    msg,
};
use crate::app::{RouteSection, RouteToggle};
use crate::kit::{DropdownItem, DropdownMenu, RuleCard, Section, Segment, ToggleRow};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::tokens::resolve;

/// A section with `body`, its header showing `value` while it is closed and
/// `key` (the cycle key) at the right end.
fn titled<'a>(
    ctx: &'a PanelContext,
    f: &RoutePageFacts,
    (section, id, title): (RouteSection, &'static str, MessageId),
    trailing: Vec<Element<'a, PanelMsg>>,
    body: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    crate::kit::section(
        &ctx.tokens,
        i18n,
        move |_| msg(RoutePageMsg::SectionToggled(section)),
        Section {
            id,
            title: t!(i18n, title).into(),
            collapsed: f.is_folded(section),
            count: None,
            trailing,
            body,
        },
    )
}

/// A key cap for `key`, when the profile binds one.
fn key<'a>(ctx: &'a PanelContext, key: &str) -> Vec<Element<'a, PanelMsg>> {
    if key.is_empty() {
        return Vec::new();
    }
    vec![crate::kit::key_cap(
        &ctx.tokens,
        signex_i18n::UserText::new(key.to_string()),
    )]
}

/// A caption under a control.
fn caption<'a>(ctx: &'a PanelContext, id: MessageId) -> Element<'a, PanelMsg> {
    text(t!(ctx.i18n, id))
        .size(TS.caption)
        .color(resolve(&ctx.tokens).ink4)
        .boxed()
}

fn mode_help(mode: RouteMode) -> MessageId {
    match mode {
        RouteMode::IgnoreObstacles => ids::ROUTE_PAGE_MODE_IGNORE_HELP,
        RouteMode::Walkaround => ids::ROUTE_PAGE_MODE_WALKAROUND_HELP,
        RouteMode::Shove => ids::ROUTE_PAGE_MODE_PUSH_HELP,
        RouteMode::StopAtObstacle => ids::ROUTE_PAGE_MODE_STOP_HELP,
    }
}

/// The modes the new router brings (Phase B): listed, greyed, each with why.
const PHASE_B_MODES: [MessageId; 3] = [
    ids::ROUTE_PAGE_MODE_HUG_PUSH,
    ids::ROUTE_PAGE_MODE_AUTO_LAYER,
    ids::ROUTE_PAGE_MODE_AUTO_ACROSS,
];

/// The Conflict Resolution list: the four modes the router has, then under
/// "Needs the new router" each Phase B mode as its own greyed row.
pub(super) fn conflict_items<'a>(
    ctx: &PanelContext,
    modes: &[ModeChoice],
) -> Vec<DropdownItem<'a, Option<RouteMode>>> {
    let i18n = &*ctx.i18n;
    let mut items: Vec<DropdownItem<'a, Option<RouteMode>>> = modes
        .iter()
        .map(|m| DropdownItem::entry(Some(m.mode), UserText::new(m.label.clone())))
        .collect();
    items.push(DropdownItem::Heading(
        t!(i18n, ids::ROUTE_PAGE_NEEDS_ROUTER).into(),
    ));
    for id in PHASE_B_MODES {
        items.push(DropdownItem::disabled(
            None,
            t!(i18n, id),
            t!(i18n, ids::ROUTE_PAGE_PHASE_B_REASON),
        ));
    }
    items
}

/// Conflict Resolution: the dropdown of [`conflict_items`] and the current
/// mode's help line.
pub(super) fn conflict<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let shown = (f.modes.iter())
        .find(|m| m.mode == f.conflict_mode)
        .map_or_else(String::new, |m| m.label.clone());
    let list = crate::kit::dropdown_menu(
        &ctx.tokens,
        ctx.text_scale,
        DropdownMenu {
            items: conflict_items(ctx, &f.modes),
            shown: UserText::new(shown).into(),
            is_open: f.conflict_menu_open,
            on_toggle: msg(RoutePageMsg::ConflictMenuToggled),
            on_close: msg(RoutePageMsg::ConflictMenuClosed),
        },
        |mode: Option<RouteMode>| match mode {
            Some(mode) => msg(RoutePageMsg::ConflictModePicked(mode)),
            None => msg(RoutePageMsg::ConflictMenuClosed),
        },
    );
    let body = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .width(Length::Fill)
        .push(list)
        .push(caption(ctx, mode_help(f.conflict_mode)))
        .boxed();
    titled(
        ctx,
        f,
        (
            RouteSection::Conflict,
            "route.conflict",
            ids::ROUTE_PAGE_CONFLICT,
        ),
        key(ctx, &f.keys.conflict),
        body,
    )
}

fn corner_name(style: CornerStyle) -> MessageId {
    match style {
        CornerStyle::Ortho90 => ids::ROUTE_PAGE_CORNER_90,
        CornerStyle::Arc90 => ids::ROUTE_PAGE_CORNER_90_ARC,
        CornerStyle::Angle45 => ids::ROUTE_PAGE_CORNER_45,
        CornerStyle::Arc45 => ids::ROUTE_PAGE_CORNER_45_ARC,
        CornerStyle::AnyAngle => ids::ROUTE_PAGE_CORNER_ANY,
    }
}

/// Corner Style: the five styles, the arcs greyed with the reason under.
pub(super) fn corner<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let segments = CornerStyle::ALL
        .into_iter()
        .map(|style| {
            Segment::new(style, t!(i18n, corner_name(style))).enabled(style.is_available())
        })
        .collect();
    let row = crate::kit::segmented(&ctx.tokens, segments, f.corner, |style| {
        msg(RoutePageMsg::CornerPicked(style))
    });
    let body = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .width(Length::Fill)
        .push(row)
        .push(caption(ctx, ids::ROUTE_PAGE_CORNER_CAPTION))
        .boxed();
    titled(
        ctx,
        f,
        (RouteSection::Corner, "route.corner", ids::ROUTE_PAGE_CORNER),
        key(ctx, &f.keys.corner),
        body,
    )
}

/// One switch's message: set to the other value.
fn set(toggle: RouteToggle, on: bool) -> PanelMsg {
    msg(RoutePageMsg::ToggleSet { toggle, on: !on })
}

/// Behaviour: terminate at a pad, clearance boundaries (and its reduced
/// area under it), the length gauge.
pub(super) fn behaviour<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tg = f.toggles;
    let terminate = ToggleRow::new(
        t!(i18n, ids::ROUTE_PAGE_TERMINATE),
        tg.terminate_at_pad,
        Some(set(RouteToggle::TerminateAtPad, tg.terminate_at_pad)),
    );
    let clearance = ToggleRow::new(
        t!(i18n, ids::ROUTE_PAGE_CLEARANCE),
        tg.clearance_boundaries,
        Some(set(
            RouteToggle::ClearanceBoundaries,
            tg.clearance_boundaries,
        )),
    )
    .key(f.keys.clearance.clone());
    let reduce = ToggleRow::new(
        t!(i18n, ids::ROUTE_PAGE_REDUCE),
        tg.reduce_clearance_area,
        tg.clearance_boundaries
            .then(|| set(RouteToggle::ReduceClearanceArea, tg.reduce_clearance_area)),
    )
    .sub()
    .reason(t!(i18n, ids::ROUTE_PAGE_REDUCE_OFF));
    let gauge = ToggleRow::new(
        t!(i18n, ids::ROUTE_PAGE_GAUGE),
        tg.length_gauge,
        Some(set(RouteToggle::LengthGauge, tg.length_gauge)),
    )
    .key(f.keys.gauge.clone());
    let mut body = Column::<Element<'a, PanelMsg>>::new().width(Length::Fill);
    let [loops, loop_vias, antennas] = loop_rows(ctx, f);
    for row in [
        terminate, clearance, reduce, gauge, loops, loop_vias, antennas,
    ] {
        body = body.push(crate::kit::toggle_row(&ctx.tokens, row));
    }
    for row in gloss_rows(ctx, f) {
        body = body.push(row);
    }
    let summary = if f.is_folded(RouteSection::Behaviour) {
        let on = t!(i18n, ids::ROUTE_PAGE_BEHAVIOUR_ON, "count" => tg.count_on());
        vec![caption_label(ctx, on)]
    } else {
        Vec::new()
    };
    titled(
        ctx,
        f,
        (
            RouteSection::Behaviour,
            "route.behaviour",
            ids::ROUTE_PAGE_BEHAVIOUR,
        ),
        summary,
        body.boxed(),
    )
}

/// Loop removal (#3498): Remove loops, and under it whether the old run
/// may go through vias and whether its dead-ended stubs go too, greyed
/// while loops stay.
pub(super) fn loop_rows<'a>(
    ctx: &'a PanelContext,
    f: &'a RoutePageFacts,
) -> [ToggleRow<'a, PanelMsg>; 3] {
    let i18n = &*ctx.i18n;
    let tg = f.toggles;
    let loops = ToggleRow::new(
        t!(i18n, ids::ROUTE_PAGE_LOOPS),
        tg.remove_loops,
        Some(set(RouteToggle::RemoveLoops, tg.remove_loops)),
    );
    let under = |id: MessageId, toggle: RouteToggle| {
        let on = tg.get(toggle);
        ToggleRow::new(t!(i18n, id), on, tg.remove_loops.then(|| set(toggle, on)))
            .sub()
            .reason(t!(i18n, ids::ROUTE_PAGE_LOOPS_OFF))
    };
    [
        loops,
        under(ids::ROUTE_PAGE_LOOP_VIAS, RouteToggle::RemoveLoopsWithVias),
        under(
            ids::ROUTE_PAGE_LOOP_ANTENNAS,
            RouteToggle::RemoveNetAntennas,
        ),
    ]
}

fn gloss_name(effort: GlossEffort) -> MessageId {
    match effort {
        GlossEffort::Off => ids::ROUTE_PAGE_GLOSS_OFF,
        GlossEffort::Weak => ids::ROUTE_PAGE_GLOSS_WEAK,
        GlossEffort::Strong => ids::ROUTE_PAGE_GLOSS_STRONG,
    }
}

/// Gloss while routing (#3498): the route's own tracks and the tracks it
/// pushes, Off / Weak / Strong each; greyed with the reason for a pair or
/// bus, and for a route of one net of a pair (#3547: the engine glosses
/// neither row then); a warning while either is Strong.
fn gloss_rows<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Vec<Element<'a, PanelMsg>> {
    let i18n = &*ctx.i18n;
    let greyed = f.is_pair_tool || f.half_of_pair.is_some();
    let mut rows = Vec::new();
    for (pushed, label, chosen) in [
        (false, ids::ROUTE_PAGE_GLOSS_ROUTE, f.gloss.route),
        (true, ids::ROUTE_PAGE_GLOSS_PUSHED, f.gloss.pushed),
    ] {
        let segments = GlossEffort::ALL
            .into_iter()
            .map(|effort| Segment::new(effort, t!(i18n, gloss_name(effort))).enabled(!greyed))
            .collect();
        let pick = move |effort| msg(RoutePageMsg::GlossPicked { pushed, effort });
        rows.push(caption(ctx, label));
        rows.push(crate::kit::segmented(&ctx.tokens, segments, chosen, pick));
    }
    if greyed {
        rows.push(caption(ctx, ids::ROUTE_PAGE_GLOSS_PAIRS));
    } else if f.gloss.route == GlossEffort::Strong || f.gloss.pushed == GlossEffort::Strong {
        rows.push(caption(ctx, ids::ROUTE_PAGE_GLOSS_STRONG_WARNING));
    }
    rows
}

fn caption_label<'a>(
    ctx: &'a PanelContext,
    label: impl Into<signex_widgets::Label<'a>>,
) -> Element<'a, PanelMsg> {
    text(label)
        .size(TS.caption)
        .color(resolve(&ctx.tokens).ink4)
        .boxed()
}

fn rule_name(kind: RuleKind) -> MessageId {
    match kind {
        RuleKind::Width => ids::ROUTE_PAGE_RULE_WIDTH,
        RuleKind::PairGap => ids::ROUTE_PAGE_RULE_PAIR_GAP,
        RuleKind::Via => ids::ROUTE_PAGE_RULE_VIA,
        RuleKind::Clearance => ids::ROUTE_PAGE_RULE_CLEARANCE,
    }
}

/// Where a rule comes from, as its card's caption says.
fn source_line(ctx: &PanelContext, rule: &RuleFacts) -> String {
    let i18n = &*ctx.i18n;
    let source = match (&rule.source, rule.is_context) {
        (RuleSource::Class(class), _) => {
            t!(i18n, ids::ROUTE_PAGE_SOURCE_CLASS, "class" => class.clone())
        }
        (RuleSource::Board, _) => t!(i18n, ids::ROUTE_PAGE_SOURCE_BOARD),
        (RuleSource::Rule(name), _) => {
            t!(i18n, ids::ROUTE_PAGE_SOURCE_RULE, "rule" => name.clone())
        }
        (RuleSource::Clearance(scope), _) => {
            t!(i18n, ids::ROUTE_PAGE_SOURCE_CLEARANCE, "scope" => scope.clone())
        }
        (RuleSource::Pair(pair), false) => {
            t!(i18n, ids::ROUTE_PAGE_SOURCE_PAIR, "pair" => pair.clone())
        }
        (RuleSource::Pair(pair), true) => {
            t!(i18n, ids::ROUTE_PAGE_SOURCE_PAIR_CONTEXT, "pair" => pair.clone())
        }
    }
    .into_string();
    match rule.override_mm {
        Some(value) => t!(
            i18n,
            ids::ROUTE_PAGE_SOURCE_OVERRIDE,
            "source" => source,
            "value" => mm3(value)
        )
        .into_string(),
        None => source,
    }
}

/// The rules the router applies to the net, from the compiled rules; each
/// card's arrow opens the rule in the Rules tab.
pub(super) fn rules<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let mut body = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .width(Length::Fill);
    for rule in &f.rules {
        let value = match rule.kind {
            RuleKind::Via => rule.value.clone(),
            _ => t!(i18n, ids::ROUTE_PAGE_MM, "value" => rule.value.clone()).into_string(),
        };
        let open = RoutePageMsg::RuleOpened {
            domain: rule.domain,
            rule: rule.rule.clone(),
        };
        let card = crate::kit::rule_card(
            &ctx.tokens,
            RuleCard {
                name: t!(i18n, rule_name(rule.kind)).into(),
                value: signex_i18n::UserText::new(value).into(),
                source: signex_i18n::UserText::new(source_line(ctx, rule)).into(),
                is_context: rule.is_context,
                on_open: Some(msg(open)),
                open_glyph: crate::icons::icon_chrome_external_link(ctx.theme_id),
            },
        );
        let tip = t!(i18n, ids::ROUTE_PAGE_OPEN_RULE);
        body = body.push(crate::kit::tooltip(
            card,
            tip,
            &ctx.tokens,
            iced::widget::tooltip::Position::Left,
        ));
    }
    let net = f.net.clone().unwrap_or_default();
    let i18n = &*ctx.i18n;
    crate::kit::section(
        &ctx.tokens,
        i18n,
        |_| msg(RoutePageMsg::SectionToggled(RouteSection::Rules)),
        Section {
            id: "route.rules",
            title: t!(i18n, ids::ROUTE_PAGE_RULES, "net" => net).into(),
            collapsed: f.is_folded(RouteSection::Rules),
            count: Some(f.rules.len() as u32),
            trailing: Vec::new(),
            body: body.boxed(),
        },
    )
}
