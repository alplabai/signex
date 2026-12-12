//! The Power tree view (mockup row 171, #1313): one chain per root rail,
//! source → rail → loads, with each converter drawn once between its input
//! rail and the rails it feeds (`power_chain`). Each card has a budget bar.
//! A source's or converter's bar is the rail's draw against its limit, green
//! under 50 %, amber to 90 %, red above; a load's bar is its share of the
//! rail. A rail whose loads do not all state their current says "at least"
//! and lists its problems, and its bar never reads as a pass (#3183). The
//! side panel lists the rails and shows the picked one. The cards narrow so
//! the widest chain fits beside that panel (#3466). A pure view over the
//! last run.

use iced::widget::{Column, Row, Space, column, container, responsive, row, scrollable};
use iced::{Alignment, Color, Element, Length, Padding, Size, Widget as _};
use signex_i18n::{Localized, MessageId, UserText, ids, t};
use signex_net::power_tree::{
    BudgetLevel, PowerRail, PowerTopology, power_chains, scenario_summary, sources_beside,
};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::power_chain::{chain_columns, chain_row, problem_line};
use super::{Look, SP, TS, caption};
use crate::app::block_diagram::OpenDiagram;
use crate::app::block_diagram::TabEvent;
use crate::app::block_diagram::state::PowerTreeRead;
use crate::kit::surface;
use crate::styles::tokens::resolve;
use crate::styles::{Radii, ti};

/// A card's width when there is room, in body-text ems (mockup: 170 px
/// loads, 210 px sources).
const CARD_EMS: f32 = 14.0;
/// The narrowest a card gets before the chains scroll sideways, in
/// body-text ems.
const MIN_CARD_EMS: f32 = 6.0;
/// The arrow's slot between two columns, in body-text ems.
const ARROW_EMS: f32 = 1.25;
/// Room kept off the chains, px: the cards' widths are fractional and the
/// layout rounds them, so a row that fills the room exactly could pass it
/// by a pixel and scroll sideways.
const ROUNDING_SLACK_PX: f32 = 1.0;
/// A budget bar's height, in body-text ems (mockup: 6 px).
const BAR_EMS: f32 = 0.45;
/// Bar shares are drawn in thousandths of the bar.
const BAR_STEPS: f64 = 1000.0;

pub(super) type Items<'a> = Column<Element<'a, TabEvent>>;

/// Amps with two decimals, the mockup's "0.64 A".
pub(super) fn amps(value: f64) -> String {
    format!("{value:.2}")
}

pub(super) fn percent(share: f64) -> String {
    format!("{:.0}", share * 100.0)
}

pub(super) fn note<'a>(look: Look<'a>, line: Localized) -> Element<'a, TabEvent> {
    text(line)
        .size(TS.dense)
        .color(ti(look.tokens.text_secondary))
        .boxed()
}

pub(super) fn strong<'a>(
    look: Look<'a>,
    label: impl Into<signex_widgets::Label<'a>>,
) -> Element<'a, TabEvent> {
    text(label)
        .size(TS.body)
        .color(ti(look.tokens.text))
        .boxed()
}

/// A bar `share` full (0..=1) in `ink`, on the sunken track.
fn bar<'a>(look: Look<'a>, share: f64, ink: Color) -> Element<'a, TabEvent> {
    let track = resolve(look.tokens).sunken;
    let full = (share.clamp(0.0, 1.0) * BAR_STEPS).round() as u16;
    let fill = |colour: Color| surface::rounded_fill(Some(colour), Radii::GRAPHITE.button);
    let height = Length::Fixed(TS.body * BAR_EMS);
    let mut line: Row<Element<'a, TabEvent>> = Row::new().height(height);
    if full > 0 {
        line = line.push(
            container(Space::new())
                .width(Length::FillPortion(full))
                .height(height)
                .style(fill(ink))
                .boxed(),
        );
    }
    let rest = BAR_STEPS as u16 - full;
    if rest > 0 {
        line = line.push(
            container(Space::new())
                .width(Length::FillPortion(rest))
                .height(height)
                .style(fill(track))
                .boxed(),
        );
    }
    line.width(Length::Fill).boxed()
}

/// The colour of a limit's use: `rail`'s draw against `limit`. A rail whose
/// draw is not all known is at least that full, so amber and red still hold
/// but green would be a pass nobody showed: it takes the neutral tone.
pub(super) fn limit_ink(tokens: &ThemeTokens, rail: &PowerRail, limit: f64) -> Color {
    match BudgetLevel::of(rail.total_a, limit) {
        Some(BudgetLevel::Fine) if rail.is_complete => ti(tokens.success),
        Some(BudgetLevel::Close) => ti(tokens.warning),
        Some(BudgetLevel::Over) => ti(tokens.error),
        Some(BudgetLevel::Fine) | None => ti(tokens.text_secondary),
    }
}

/// A load's bar, as mockup row 171 draws it: the accent under half the
/// rail, the warning tone to 90 %, the error tone above.
pub(super) fn load_ink(tokens: &ThemeTokens, share: f64) -> Color {
    match BudgetLevel::of(share, 1.0) {
        Some(BudgetLevel::Close) => ti(tokens.warning),
        Some(BudgetLevel::Over) => ti(tokens.error),
        Some(BudgetLevel::Fine) | None => ti(tokens.accent),
    }
}

/// `body` with the bar and line of `rail`'s draw against `limit`: "0.64 A
/// of 3.00 A · 21 %", or "at least …" while a load is not known.
pub(super) fn with_limit_use<'a>(
    look: Look<'a>,
    body: Items<'a>,
    rail: &PowerRail,
    limit: f64,
) -> Items<'a> {
    let share = rail.total_a / limit;
    let id = if rail.is_complete {
        ids::BLOCK_DIAGRAM_POWER_OF_LIMIT
    } else {
        ids::BLOCK_DIAGRAM_POWER_OF_LIMIT_PARTIAL
    };
    let line = t!(look.i18n, id,
        "used" => amps(rail.total_a), "limit" => amps(limit), "share" => percent(share));
    body.push(bar(look, share, limit_ink(look.tokens, rail, limit)))
        .push(note(look, line))
}

/// The card width that lays `columns` columns out across `room` px: the
/// mockup's width when there is room, else narrower, so the whole chain
/// shows beside the Rails pane at the default window (#3466); below
/// `MIN_CARD_EMS` the chains scroll sideways.
fn card_width(room: f32, columns: usize) -> f32 {
    let columns = columns.max(1) as f32;
    let arrows = (columns - 1.0) * (TS.body * ARROW_EMS + 2.0 * SP.m);
    ((room - arrows) / columns).clamp(TS.body * MIN_CARD_EMS, TS.body * CARD_EMS)
}

/// A source, converter or load card `width` px wide that opens its part's
/// sheet when clicked (#1313).
pub(super) fn part_card<'a>(
    look: Look<'a>,
    body: Items<'a>,
    part: usize,
    width: f32,
) -> Element<'a, TabEvent> {
    button(card(look, body, false, width))
        .padding(Padding::ZERO)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(TabEvent::PartOpened(part))
        .boxed()
}

/// The totals line (mockup row 171): the scenario, the sources active in it
/// and the rail with the least headroom, "at most" when that rail's draw is
/// not all known.
fn scenario_line(look: Look<'_>, read: &PowerTreeRead) -> Localized {
    let summary = scenario_summary(&read.tree);
    match summary.worst_rail {
        Some((rail, share)) => {
            let complete = read.tree.rail(&rail).is_some_and(|r| r.is_complete);
            let id = if complete {
                ids::BLOCK_DIAGRAM_POWER_SCENARIO
            } else {
                ids::BLOCK_DIAGRAM_POWER_SCENARIO_PARTIAL
            };
            t!(look.i18n, id,
                "active" => summary.active_sources,
                "sources" => summary.sources,
                "headroom" => percent(share),
                "rail" => rail)
        }
        None => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_SCENARIO_NO_LIMIT,
            "active" => summary.active_sources,
            "sources" => summary.sources),
    }
}

pub(super) fn card<'a>(
    look: Look<'a>,
    body: Items<'a>,
    picked: bool,
    width: f32,
) -> Element<'a, TabEvent> {
    let r = resolve(look.tokens);
    let edge = if picked {
        ti(look.tokens.accent)
    } else {
        ti(look.tokens.border)
    };
    let fill = r.raised;
    container(body.spacing(SP.xs))
        .padding(SP.s)
        .width(Length::Fixed(width))
        .style(surface::framed(Some(fill), edge, Radii::GRAPHITE.button))
        .boxed()
}

/// "U1 TPS54331": a part's designator and value.
pub(super) fn part_name(topology: &PowerTopology, at: usize) -> String {
    topology.parts.get(at).map_or_else(String::new, |part| {
        format!("{} {}", part.designator, part.value)
            .trim()
            .to_string()
    })
}

pub(super) fn voltage_line(look: Look<'_>, rail: &PowerRail) -> Localized {
    match rail.voltage {
        Some(v) => match v.tolerance_percent {
            Some(tol) => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_VOLTAGE_TOL,
                "volts" => format!("{:.2}", v.volts), "tolerance" => format!("{tol}")),
            None => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_VOLTAGE,
                "volts" => format!("{:.2}", v.volts)),
        },
        None => look.t(ids::BLOCK_DIAGRAM_POWER_NO_VOLTAGE),
    }
}

/// A rail's draw: "0.64 A max", or "at least 0.21 A · 2 loads not known"
/// while a load does not state its current (#3183).
pub(super) fn total_line(look: Look<'_>, rail: &PowerRail) -> Localized {
    if rail.is_complete {
        return t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_TOTAL, "amps" => amps(rail.total_a));
    }
    let unknown = rail
        .loads
        .iter()
        .filter(|load| load.current_a.is_none())
        .count();
    t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_TOTAL_PARTIAL,
        "amps" => amps(rail.total_a), "unknown" => unknown)
}

/// The sources drawn beside a rail in the chain (`sources_beside`): kind,
/// part, and the rail's draw against the source's limit. A converter drawn
/// under its own input is left out, so it is drawn once. `None` when there
/// is nothing to draw; a rail no part supplies says so. Every card, and the
/// line, is `width` px wide.
pub(super) fn sources<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    rail: &'a PowerRail,
    width: f32,
) -> Option<Items<'a>> {
    if rail.sources.is_empty() {
        let none = note(look, look.t(ids::BLOCK_DIAGRAM_POWER_NO_SOURCE));
        return Some(Column::new().push(none).width(Length::Fixed(width)));
    }
    let mut list: Items<'a> = Column::new().spacing(SP.s);
    let mut any = false;
    for source in sources_beside(&read.tree, rail) {
        any = true;
        let kind = if source.is_converter {
            ids::BLOCK_DIAGRAM_POWER_CONVERTER
        } else {
            ids::BLOCK_DIAGRAM_POWER_SOURCE
        };
        let mut body: Items<'a> = column![
            strong(look, UserText::new(part_name(&read.topology, source.part))),
            note(look, look.t(kind)),
        ];
        if let Some(limit) = source.limit_a.filter(|l| *l > 0.0) {
            body = with_limit_use(look, body, rail, limit);
        }
        list = list.push(part_card(look, body, source.part, width));
    }
    any.then_some(list)
}

pub(super) fn rail_card<'a>(
    look: Look<'a>,
    rail: &'a PowerRail,
    picked: bool,
    width: f32,
) -> Element<'a, TabEvent> {
    let net = text(UserText::new(rail.net.clone()))
        .size(TS.body)
        .font(iced::Font::MONOSPACE)
        .color(ti(look.tokens.error))
        .boxed();
    let mut body = column![
        net,
        note(look, voltage_line(look, rail)),
        strong(look, total_line(look, rail)),
        note(
            look,
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_LOADS, "count" => rail.loads.len())
        ),
    ];
    if !rail.passive.is_empty() {
        body = body.push(note(
            look,
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_PASSIVE, "count" => rail.passive.len()),
        ));
    }
    let face = card(look, with_problems(look, body, rail), picked, width);
    button(face)
        .padding(Padding::ZERO)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(TabEvent::RailPicked(rail.net.clone()))
        .boxed()
}

/// `body` with what keeps `rail`'s budget from being told, in the warning
/// tone; unchanged when nothing does.
fn with_problems<'a>(look: Look<'a>, mut body: Items<'a>, rail: &PowerRail) -> Items<'a> {
    for problem in &rail.problems {
        body = body.push(
            text(problem_line(look, problem))
                .size(TS.dense)
                .color(ti(look.tokens.warning))
                .boxed(),
        );
    }
    body
}

/// The load cards of `rail` at `places` (places in its `loads`), `width`
/// px wide. A load's share of the rail is shown only when the rail's whole
/// draw is known.
pub(super) fn loads<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    rail: &'a PowerRail,
    places: &[usize],
    width: f32,
) -> Items<'a> {
    let mut list: Items<'a> = Column::new().spacing(SP.s);
    for load in places.iter().filter_map(|&at| rail.loads.get(at)) {
        let mut body: Items<'a> = column![strong(
            look,
            UserText::new(part_name(&read.topology, load.part))
        )];
        match load.current_a {
            Some(current) => {
                let share =
                    (rail.is_complete && rail.total_a > 0.0).then(|| current / rail.total_a);
                body = body.push(note(
                    look,
                    t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_DRAW, "amps" => amps(current)),
                ));
                if let Some(share) = share {
                    let ink = load_ink(look.tokens, share);
                    body = body.push(bar(look, share, ink)).push(note(
                        look,
                        t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_SHARE, "share" => percent(share)),
                    ));
                }
            }
            None => body = body.push(note(look, look.t(ids::BLOCK_DIAGRAM_POWER_UNKNOWN_DRAW))),
        }
        list = list.push(part_card(look, body, load.part, width));
    }
    list
}

/// The arrow between two columns, in a slot of its own width (`card_width`
/// counts it).
pub(super) fn arrow<'a>(look: Look<'a>) -> Element<'a, TabEvent> {
    let glyph = text(look.t(ids::BLOCK_DIAGRAM_POWER_ARROW))
        .size(TS.body)
        .color(ti(look.tokens.error));
    container(glyph)
        .width(Length::Fixed(TS.body * ARROW_EMS))
        .align_x(Alignment::Center)
        .boxed()
}

/// The chains in `room` px across, one row per chain, their cards as wide
/// as lets the widest chain fit (`card_width`); they scroll both ways.
fn chains<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    picked: Option<&'a str>,
    room: f32,
) -> Element<'a, TabEvent> {
    let all = power_chains(&read.tree);
    let columns = all.iter().map(|c| chain_columns(&read.tree, c)).max();
    // The rows' padding and the rounding slack come off the room.
    let width = card_width(room - 2.0 * SP.s - ROUNDING_SLACK_PX, columns.unwrap_or(1));
    let mut rows: Items<'a> = Column::new().spacing(SP.l);
    for chain in &all {
        rows = rows.push(chain_row(look, read, chain, picked, width));
    }
    scrollable(rows.padding(SP.s))
        .direction(crate::styles::thin_both())
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// The canvas area: a chain per root rail (#3184), or why there is none.
pub(super) fn main<'a>(look: Look<'a>, editor: OpenDiagram<'a>) -> Element<'a, TabEvent> {
    let power = &editor.tab.power;
    let body: Element<'a, TabEvent> = match &power.read {
        None => note(look, look.t(ids::BLOCK_DIAGRAM_POWER_READING)),
        Some(Err(reason)) => note(
            look,
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_UNREAD, "reason" => reason.as_str()),
        ),
        Some(Ok(read)) if read.tree.rails.is_empty() => {
            note(look, look.t(ids::BLOCK_DIAGRAM_POWER_EMPTY))
        }
        Some(Ok(read)) => {
            // The chains scroll both ways; the totals line and the legend
            // stay outside, so they wrap at the pane's width.
            let picked = power.rail.as_deref();
            let across = responsive(move |size: Size| chains(look, read, picked, size.width));
            column![
                strong(look, scenario_line(look, read)),
                across.boxed(),
                note(look, look.t(ids::BLOCK_DIAGRAM_POWER_LEGEND)),
            ]
            .spacing(SP.m)
            .padding(SP.s)
            .boxed()
        }
    };
    container(body)
        .padding(SP.s)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// A name on the left, a value on the right.
fn fact<'a>(
    look: Look<'a>,
    name: MessageId,
    value: impl Into<signex_widgets::Label<'a>>,
) -> Element<'a, TabEvent> {
    row![
        text(look.t(name))
            .size(TS.dense)
            .color(resolve(look.tokens).ink3)
            .width(Length::FillPortion(2))
            .boxed(),
        text(value)
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .width(Length::FillPortion(3))
            .boxed(),
    ]
    .spacing(SP.s)
    .boxed()
}

/// The picked rail's facts (mockup: Rail, Nominal, Source, Limit, Load,
/// Headroom), then its problems. While a load is not known the load reads
/// "at least" and the headroom "at most" (#3183).
fn rail_facts<'a>(look: Look<'a>, read: &'a PowerTreeRead, rail: &'a PowerRail) -> Items<'a> {
    let unknown = || look.t(ids::BLOCK_DIAGRAM_POWER_NOT_KNOWN);
    let source: signex_widgets::Label<'a> = match rail.sources.as_slice() {
        [one] => UserText::new(part_name(&read.topology, one.part)).into(),
        _ => unknown().into(),
    };
    let limit = rail.limit_a().map_or_else(
        unknown,
        |limit| t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_DRAW, "amps" => amps(limit)),
    );
    let free = if rail.is_complete {
        ids::BLOCK_DIAGRAM_POWER_FREE
    } else {
        ids::BLOCK_DIAGRAM_POWER_FREE_PARTIAL
    };
    let headroom = match (rail.headroom_a(), rail.limit_a()) {
        (Some(left), Some(limit)) if limit > 0.0 => {
            t!(look.i18n, free, "share" => percent(left / limit))
        }
        _ => unknown(),
    };
    let facts = column![
        fact(
            look,
            ids::BLOCK_DIAGRAM_POWER_RAIL,
            UserText::new(rail.net.clone())
        ),
        fact(
            look,
            ids::BLOCK_DIAGRAM_POWER_NOMINAL,
            voltage_line(look, rail)
        ),
        fact(look, ids::BLOCK_DIAGRAM_POWER_SOURCE, source),
        fact(look, ids::BLOCK_DIAGRAM_POWER_LIMIT, limit),
        fact(look, ids::BLOCK_DIAGRAM_POWER_LOAD, total_line(look, rail)),
        fact(look, ids::BLOCK_DIAGRAM_POWER_HEADROOM, headroom),
    ]
    .spacing(SP.xs);
    if rail.problems.is_empty() {
        return facts;
    }
    with_problems(
        look,
        facts.push(caption(look, ids::BLOCK_DIAGRAM_POWER_PROBLEMS)),
        rail,
    )
}

/// The side panel: the rails, then the picked rail's facts.
pub(super) fn side<'a>(look: Look<'a>, editor: OpenDiagram<'a>) -> Element<'a, TabEvent> {
    let mut list: Items<'a> = column![caption(look, ids::BLOCK_DIAGRAM_POWER_RAILS)].spacing(SP.xs);
    if let Some(Ok(read)) = &editor.tab.power.read {
        for rail in &read.tree.rails {
            let picked = editor.tab.power.rail.as_deref() == Some(rail.net.as_str());
            let ink = if picked {
                ti(look.tokens.accent)
            } else {
                ti(look.tokens.text)
            };
            let label = row![
                text(UserText::new(rail.net.clone()))
                    .size(TS.dense)
                    .font(iced::Font::MONOSPACE)
                    .color(ink)
                    .width(Length::Fill),
                text(voltage_line(look, rail))
                    .size(TS.dense)
                    .color(resolve(look.tokens).ink3),
            ]
            .spacing(SP.s);
            list = list.push(
                button(label)
                    .padding([SP.xs, SP.s])
                    .width(Length::Fill)
                    .style(crate::styles::ghost_button(look.tokens))
                    .on_press(TabEvent::RailPicked(rail.net.clone()))
                    .boxed(),
            );
        }
        let picked = editor
            .tab
            .power
            .rail
            .as_deref()
            .and_then(|net| read.tree.rail(net));
        if let Some(rail) = picked {
            list = list
                .push(caption(look, ids::BLOCK_DIAGRAM_POWER_RAIL))
                .push(rail_facts(look, read, rail).boxed());
        }
        for warning in &read.warnings {
            list = list.push(note(
                look,
                t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_WARNING, "text" => warning.as_str()),
            ));
        }
    }
    container(scrollable(list.padding(SP.s)).height(Length::Fill))
        .height(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// The footer's count: "3 rails · 1 converter".
pub(super) fn status(look: Look<'_>, editor: OpenDiagram<'_>) -> Localized {
    match &editor.tab.power.read {
        Some(Ok(read)) => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_FOOTER,
            "rails" => read.tree.rails.len(),
            "converters" => read.tree.converters.len()),
        _ => look.t(ids::BLOCK_DIAGRAM_POWER_READING),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use signex_net::power_tree::{RailLoad, RailSource};
    use signex_types::theme::{ThemeId, theme_tokens};

    use super::*;

    /// Mockup row 171's load bars: J2 at 78 % of the rail in the warning
    /// tone, U3 at 22 % in the accent, a load over 90 % in the error tone.
    #[test]
    fn a_load_bar_takes_its_colour_from_its_share_of_the_rail() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            assert_eq!(load_ink(&tokens, 0.22), ti(tokens.accent), "{theme:?}");
            assert_eq!(load_ink(&tokens, 0.78), ti(tokens.warning), "{theme:?}");
            assert_eq!(load_ink(&tokens, 0.95), ti(tokens.error), "{theme:?}");
            assert_ne!(load_ink(&tokens, 0.22), load_ink(&tokens, 0.78));
        }
    }

    fn rail(total_a: f64, is_complete: bool) -> PowerRail {
        PowerRail {
            net: "+3V3".into(),
            voltage: None,
            sources: vec![RailSource {
                part: 0,
                limit_a: Some(1.0),
                is_converter: false,
            }],
            listed_limit_a: None,
            loads: vec![RailLoad {
                part: 1,
                current_a: None,
                from: None,
            }],
            passive: Vec::new(),
            total_a,
            is_complete,
            fed_from: BTreeSet::new(),
            problems: Vec::new(),
        }
    }

    /// #3183: a rail whose draw is not all known never shows its source's
    /// bar as a pass; a lower bound already past amber or red still shows it.
    #[test]
    fn an_incomplete_rails_limit_bar_never_reads_as_a_pass() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            assert_eq!(
                limit_ink(&tokens, &rail(0.21, true), 1.0),
                ti(tokens.success),
                "{theme:?}"
            );
            let partial = limit_ink(&tokens, &rail(0.21, false), 1.0);
            assert_ne!(partial, ti(tokens.success), "{theme:?}");
            assert_eq!(partial, ti(tokens.text_secondary), "{theme:?}");
            assert_eq!(
                limit_ink(&tokens, &rail(0.95, false), 1.0),
                ti(tokens.error),
                "{theme:?}: at least 95 % is over"
            );
        }
    }
}
