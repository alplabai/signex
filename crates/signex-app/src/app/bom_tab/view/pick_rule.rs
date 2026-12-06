//! The controls of the pick rules (#2793, mockup row 113): the segmented
//! "Chosen supplier" / "Compare suppliers" of toolbar row two and the
//! segmented pick rule of a line. The selection bar with "Pick cheapest in
//! stock" is the edits' (`edit::selection_bar`).

use iced::widget::container;
use iced::{Element, Length, Widget as _};
use signex_i18n::ids;
use signex_output::bom::studio::PickRule;
use signex_widgets::text;

use super::{Studio, TS};
use crate::app::Message;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::sourcing::{ColumnMode, RuleChoice, SourcingEvent};
use crate::kit::segmented::{Segment, segmented};
use crate::styles::tokens::resolve;

/// Width of the column mode switch.
const MODE_WIDTH: f32 = 272.0;
/// Width of a line's pick rule control.
const RULE_WIDTH: f32 = 336.0;

/// The rule the control shows for `rule`.
pub(super) fn choice_of(rule: &PickRule) -> RuleChoice {
    match rule {
        PickRule::PreferredFirst => RuleChoice::PreferredFirst,
        PickRule::CheapestInStock => RuleChoice::CheapestInStock,
        PickRule::Fixed(_) => RuleChoice::Fixed,
    }
}

/// "Chosen supplier" / "Compare suppliers": which columns the table draws.
pub(super) fn mode_switch<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let (id, tokens) = (s.project_id, s.tokens);
    let segments = vec![
        Segment::new(ColumnMode::Chosen, s.words(ids::BOM_STUDIO_SRC_MODE_CHOSEN)),
        Segment::new(
            ColumnMode::Compare,
            s.words(ids::BOM_STUDIO_SRC_MODE_COMPARE),
        ),
    ];
    let control = segmented(tokens, segments, s.tab.sourcing.mode, move |mode| {
        sourcing(id, SourcingEvent::ModePicked(mode))
    });
    container(control).width(Length::Fixed(MODE_WIDTH)).boxed()
}

/// A line's pick rule: Preferred MPN first, Cheapest in stock, Fixed.
pub(super) fn rule_control<'a>(
    s: &Studio<'a>,
    line: &str,
    current: RuleChoice,
) -> Element<'a, Message> {
    let (id, tokens, line) = (s.project_id, s.tokens, line.to_string());
    let segments = vec![
        Segment::new(
            RuleChoice::PreferredFirst,
            s.words(ids::BOM_STUDIO_SRC_RULE_PREFERRED),
        ),
        Segment::new(
            RuleChoice::CheapestInStock,
            s.words(ids::BOM_STUDIO_SRC_RULE_CHEAPEST),
        ),
        Segment::new(RuleChoice::Fixed, s.words(ids::BOM_STUDIO_SRC_RULE_FIXED)),
    ];
    let control = segmented(tokens, segments, current, move |rule| {
        sourcing(
            id,
            SourcingEvent::RulePicked {
                line: line.clone(),
                rule,
            },
        )
    });
    container(control).width(Length::Fixed(RULE_WIDTH)).boxed()
}

/// `event` of project `id`'s tab as the message that carries it.
pub(super) fn sourcing(id: crate::app::state::ProjectId, event: SourcingEvent) -> Message {
    Message::from(crate::app::bom_tab::msg::BomStudioMsg::Tab {
        project_id: id,
        event: TabEvent::Sourcing(event),
    })
}

/// The caption beside a control: small, muted.
pub(super) fn caption<'a>(
    s: &Studio<'a>,
    words: impl Into<signex_widgets::Label<'a>>,
) -> Element<'a, Message> {
    text(words)
        .size(TS.caption)
        .color(resolve(s.tokens).ink3)
        .boxed()
}
