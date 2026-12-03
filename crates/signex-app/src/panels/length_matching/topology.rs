//! The topology diagrams of Length Matching (mockup row 107): a small
//! drawing of star, chain, fly-by or T beside a group's topology list, and
//! the legend strip under the groups with all four, the ones the board's
//! groups use lit, and how lengths are measured.

use iced::widget::{Row, container, pick_list, row, svg};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_types::pcb_length::LengthTopology;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::text;
use uuid::Uuid;

use super::model::topology_message;
use super::{LengthMatchingFacts, LengthMatchingMsg, msg};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::tokens::resolve;
use crate::styles::{Radii, Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// A diagram is 48 × 20 units; drawn this many body-text sizes wide.
const DIAGRAM_EM: f32 = 2.4;
const DIAGRAM_ASPECT: f32 = 20.0 / 48.0;

const STAR: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 20" fill="none" stroke="currentColor" stroke-width="1.3"><circle cx="5" cy="10" r="2.5" fill="currentColor"/><path d="M8 10 H18 M18 10 L40 3 M18 10 H40 M18 10 L40 17"/><rect x="40" y="1" width="4" height="4" fill="currentColor" stroke="none"/><rect x="40" y="8" width="4" height="4" fill="currentColor" stroke="none"/><rect x="40" y="15" width="4" height="4" fill="currentColor" stroke="none"/></svg>"#;
const CHAIN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 20" fill="none" stroke="currentColor" stroke-width="1.3"><circle cx="5" cy="10" r="2.5" fill="currentColor"/><path d="M8 10 H40"/><rect x="21" y="8" width="4" height="4" fill="currentColor" stroke="none"/><rect x="40" y="8" width="4" height="4" fill="currentColor" stroke="none"/></svg>"#;
const FLY_BY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 20" fill="none" stroke="currentColor" stroke-width="1.3"><circle cx="5" cy="6" r="2.5" fill="currentColor"/><path d="M8 6 H40 M17 6 V13 M27 6 V13 M37 6 V13"/><rect x="15" y="13" width="4" height="4" fill="currentColor" stroke="none"/><rect x="25" y="13" width="4" height="4" fill="currentColor" stroke="none"/><rect x="35" y="13" width="4" height="4" fill="currentColor" stroke="none"/><rect x="40" y="3.5" width="6" height="5" rx="1"/></svg>"#;
const TEE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 20" fill="none" stroke="currentColor" stroke-width="1.3"><circle cx="5" cy="10" r="2.5" fill="currentColor"/><path d="M8 10 H22 M22 3 V17 M22 3 H40 M22 17 H40"/><rect x="40" y="1" width="4" height="4" fill="currentColor" stroke="none"/><rect x="40" y="15" width="4" height="4" fill="currentColor" stroke="none"/></svg>"#;

/// The drawing of `topology`.
fn glyph(topology: LengthTopology) -> &'static [u8] {
    match topology {
        LengthTopology::Star => STAR,
        LengthTopology::Chain => CHAIN,
        LengthTopology::FlyBy => FLY_BY,
        LengthTopology::T => TEE,
    }
}

/// The diagram of `topology` in `ink`.
pub(super) fn diagram<'a>(topology: LengthTopology, ink: iced::Color) -> Element<'a, PanelMsg> {
    let width = TS.body * DIAGRAM_EM;
    svg(crate::icons::static_glyph(glyph(topology)))
        .width(Length::Fixed(width))
        .height(Length::Fixed(width * DIAGRAM_ASPECT))
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        })
        .boxed()
}

/// One entry of the topology list.
#[derive(Debug, Clone, PartialEq)]
struct Choice {
    value: LengthTopology,
    label: String,
}

/// The group's topology: its diagram, then the list (Star, Chain, Fly-by,
/// T); `None` for `group` shows the topology read only.
pub(super) fn picker<'a>(
    ctx: &PanelContext,
    group: Option<Uuid>,
    current: LengthTopology,
) -> Element<'a, PanelMsg> {
    let ink = resolve(&ctx.tokens).ink3;
    let drawing = diagram(current, ink);
    let Some(group) = group else {
        let name = text(t!(ctx.i18n, topology_message(current))).size(TS.dense);
        return row![drawing, name]
            .spacing(SP.xs)
            .align_y(Alignment::Center)
            .boxed();
    };
    let options: Vec<Choice> = LengthTopology::ALL
        .into_iter()
        .map(|value| Choice {
            value,
            label: t!(ctx.i18n, topology_message(value)).into_string(),
        })
        .collect();
    let picked = options.iter().find(|c| c.value == current).cloned();
    let list = pick_list(picked, options, |c: &Choice| c.label.clone())
        .graphite()
        .text_size(TS.dense)
        .padding([SP.xs, SP.s])
        .on_select(move |c: Choice| {
            msg(LengthMatchingMsg::TopologyPicked {
                group,
                topology: c.value,
            })
        });
    row![drawing, list]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
}

/// The strip under the groups: "Topology", the four diagrams (the ones a
/// group uses lit) and how a member's length is measured.
pub(super) fn legend<'a>(ctx: &PanelContext, facts: &LengthMatchingFacts) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let mut strip: Row<Element<'a, PanelMsg>> =
        Row::new().spacing(SP.m).align_y(Alignment::Center).push(
            text(t!(ctx.i18n, ids::LENGTH_MATCHING_TOPOLOGY))
                .size(TS.dense)
                .color(r.ink3)
                .boxed(),
        );
    for topology in LengthTopology::ALL {
        let used = facts.groups.iter().any(|g| g.topology == topology);
        let (ink, fill) = if used {
            (r.chip_neutral_ink, Some(r.chip_neutral))
        } else {
            (r.ink4, None)
        };
        let chip = container(
            row![
                diagram(topology, ink),
                text(t!(ctx.i18n, topology_message(topology)))
                    .size(TS.dense)
                    .color(ink),
            ]
            .spacing(SP.xs)
            .align_y(Alignment::Center),
        )
        .padding([SP.xs, SP.s])
        .style(move |_: &Theme| container::Style {
            background: fill.map(Background::Color),
            border: Border {
                radius: Radii::GRAPHITE.pill.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
        strip = strip.push(chip.boxed());
    }
    let caption = text(t!(ctx.i18n, ids::LENGTH_MATCHING_MEASURED))
        .size(TS.dense)
        .color(r.ink3)
        .width(Length::Fill);
    strip = strip.push(caption.boxed());
    container(strip)
        .padding([SP.s, 0.0])
        .width(Length::Fill)
        .boxed()
}
