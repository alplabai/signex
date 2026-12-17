//! The Sourcing pane (#2793, mockup row 113), full width under the table:
//! a header with the line's summary, its overage, pick rule, Add MPN and the
//! Price breaks toggle, then one block per line (the selected line, or the
//! ticked ones): the matrix of its approved MPNs against the distributors.

use iced::font::Weight;
use iced::overlay::Position;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Element, Font, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::{SourcedLine, StudioLine};
use signex_widgets::{button, text};

use super::pick_rule::{caption, choice_of, rule_control, sourcing};
use super::{SP, Studio, TS, matrix};
use crate::app::Message;
use crate::app::bom_tab::edit::{EditEvent, is_keyed};
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::sourcing::SourcingEvent;
use crate::kit::button as kit_button;
use crate::kit::pane_scroll::pane_scroll_room;
use crate::kit::tooltip::tooltip;
use crate::kit::{EmptyState, empty_state, surface, unit_field};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, pill, ti};

/// Width of a line's Overage box, with its unit.
const OVERAGE_WIDTH: f32 = 76.0;

/// The lines the pane shows: the ticked ones in table order, else the
/// selected one.
fn shown_lines<'a>(s: &Studio<'a>) -> Vec<&'a StudioLine> {
    let tab = s.tab;
    if tab.checked.is_empty() {
        return tab.selected_line().into_iter().collect();
    }
    tab.model()
        .map(|model| {
            model
                .lines
                .iter()
                .filter(|line| tab.checked.contains(&line.id))
                .collect()
        })
        .unwrap_or_default()
}

/// The pane: header over the blocks, or the header alone while collapsed.
pub(super) fn view<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let lines = shown_lines(s);
    let header = header(s, &lines);
    let mut pane = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .push(header)
        .push(crate::kit::divider::horizontal(s.tokens));
    if !s.tab.sourcing.collapsed {
        pane = pane.push(
            pane_scroll_room(s.tokens, blocks(s, &lines))
                .height(Length::Fill)
                .boxed(),
        );
    }
    container(pane)
        .width(Length::Fill)
        .height(if s.tab.sourcing.collapsed {
            Length::Shrink
        } else {
            Length::Fill
        })
        .style(surface::fill(Some(resolve(s.tokens).raised)))
        .boxed()
}

fn semibold() -> Font {
    Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    }
}

fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The sourced line of `line`, if it has an approved part.
fn sourced_of<'b>(s: &Studio<'b>, line: &StudioLine) -> Option<&'b SourcedLine> {
    let tab = s.tab;
    tab.built.as_ref()?.sourcing.line(&line.id)
}

fn header<'a>(s: &Studio<'a>, lines: &[&'a StudioLine]) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let collapse = tooltip(
        button(
            text(s.words(if s.tab.sourcing.collapsed {
                ids::BOM_STUDIO_SRC_PANE_CLOSED_MARK
            } else {
                ids::BOM_STUDIO_SRC_PANE_OPEN_MARK
            }))
            .size(TS.body)
            .color(r.ink3),
        )
        .padding(crate::kit::inset::horizontal(SP.s))
        .style(kit_button::bare)
        .on_press(sourcing(s.project_id, SourcingEvent::PaneToggled))
        .boxed(),
        s.words(ids::BOM_STUDIO_SRC_COLLAPSE),
        s.tokens,
        Position::Right,
    );
    let mut bar = Row::<Element<'a, Message>>::new()
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .push(collapse)
        .push(
            text(s.words(ids::BOM_STUDIO_SRC_PANE))
                .size(TS.body)
                .font(semibold())
                .color(ti(s.tokens.text))
                .boxed(),
        );
    match lines {
        [] => {
            bar = bar.push(caption(s, s.words(ids::BOM_STUDIO_SRC_NONE_SELECTED_TITLE)));
        }
        [line] => {
            for item in summary_items(s, line) {
                bar = bar.push(item);
            }
        }
        many => {
            bar = bar.push(caption(
                s,
                t!(s.i18n, ids::BOM_STUDIO_SRC_SELECTED_LINES, "count" => many.len()),
            ));
        }
    }
    bar = bar.push(Space::new().width(Length::Fill).boxed());
    let on = s.tab.sourcing.breaks_open;
    bar = bar.push(crate::kit::chip::plain_chip(
        s.tokens,
        s.words(ids::BOM_STUDIO_SRC_PRICE_BREAKS),
        on,
        Some(sourcing(s.project_id, SourcingEvent::BreaksToggled)),
    ));
    container(bar)
        .width(Length::Fill)
        .padding([SP.xs, SP.m])
        .boxed()
}

/// The summary of one line in the header: value, designators, the need,
/// "N MPNs × K distributors", then Overage, the pick rule and Add MPN.
fn summary_items<'a>(s: &Studio<'a>, line: &StudioLine) -> Vec<Element<'a, Message>> {
    let r = resolve(s.tokens);
    let mut items: Vec<Element<'a, Message>> = vec![
        text(UserText::new(line.value.clone()))
            .size(TS.body)
            .font(semibold())
            .color(ti(s.tokens.text))
            .boxed(),
        text(UserText::new(line.designators.join(", ")))
            .size(TS.caption)
            .font(mono())
            .color(r.ink3)
            .wrapping(Wrapping::None)
            .boxed(),
        caption(s, UserText::new(line.need_label())),
    ];
    let sourced = sourced_of(s, line);
    if let Some(sourced) = sourced {
        let suppliers = s
            .tab
            .built
            .as_ref()
            .map_or(0, |built| built.cache.distributors.len());
        items.push(caption(
            s,
            t!(
                s.i18n,
                ids::BOM_STUDIO_SRC_COUNTS,
                "mpns" => sourced.sourcing.parts.len(),
                "suppliers" => suppliers
            ),
        ));
    }
    items.push(Space::new().width(Length::Fill).boxed());
    items.push(overage_field(s, line));
    if let Some(sourced) = sourced {
        items.push(rule_control(s, &line.id, choice_of(&sourced.sourcing.rule)));
    }
    items.push(add_mpn(s, line));
    items
}

/// "Overage 2 %" with its tag: "project", or "line" for a per-line override.
/// The box is the line's own: a percentage sets the override, an empty box
/// gives the line the project's overage again.
fn overage_field<'a>(s: &Studio<'a>, line: &StudioLine) -> Element<'a, Message> {
    let (id, line_id) = (s.project_id, line.id.clone());
    let typed = match &s.tab.sourcing.overage_draft {
        Some((held, text)) if *held == line.id => text.clone(),
        _ => crate::bom_overage::percent_text(line.overage),
    };
    let is_refused =
        !typed.trim().is_empty() && crate::bom_overage::parse_percent(&typed).is_none();
    let edited = move |text: String| {
        sourcing(
            id,
            SourcingEvent::LineOverageEdited {
                line: line_id.clone(),
                text,
            },
        )
    };
    let submitted = edited(typed.clone());
    let field = unit_field(
        s.tokens,
        typed.clone(),
        s.words(ids::BOM_STUDIO_PERCENT),
        is_refused,
        edited,
        submitted,
    );
    let value = container(s.overage_tip(&typed, field)).width(Length::Fixed(OVERAGE_WIDTH));
    let tag: Element<'a, Message> = if line.overage_is_override {
        container(
            text(s.words(ids::BOM_STUDIO_SRC_OVERAGE_LINE))
                .size(TS.caption)
                .wrapping(Wrapping::None),
        )
        .padding(crate::kit::inset::horizontal(SP.s))
        .style(pill(s.tokens, PillTone::Info))
        .boxed()
    } else {
        caption(s, s.words(ids::BOM_STUDIO_SRC_OVERAGE_PROJECT))
    };
    Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(caption(s, s.words(ids::BOM_STUDIO_OVERAGE)))
        .push(value.boxed())
        .push(tag)
        .boxed()
}

/// "+ Add MPN": the row menu's Add MPN… for this line, which opens the same
/// card; inert for a line that can keep no approved list (`is_keyed`).
fn add_mpn<'a>(s: &Studio<'a>, line: &StudioLine) -> Element<'a, Message> {
    let opens = is_keyed(&line.id)
        .then(|| s.send(TabEvent::Edit(EditEvent::AddRequested(line.id.clone()))));
    kit_button::small_labelled(
        s.words(ids::BOM_STUDIO_SRC_ADD_MPN).into(),
        kit_button::small(s.tokens),
        opens,
    )
}

/// One block per line, then the legend.
fn blocks<'a>(s: &Studio<'a>, lines: &[&'a StudioLine]) -> Element<'a, Message> {
    if lines.is_empty() {
        return empty_state(
            s.tokens,
            EmptyState {
                title: s.words(ids::BOM_STUDIO_SRC_NONE_SELECTED_TITLE).into(),
                hint: Some(s.words(ids::BOM_STUDIO_SRC_NONE_SELECTED_TEXT).into()),
                actions: Vec::new(),
            },
        );
    }
    let mut column = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .spacing(SP.m)
        .padding([SP.xs, SP.m]);
    for line in lines {
        column = column.push(block(s, line, lines.len() > 1));
    }
    column.push(legend(s)).boxed()
}

/// One line's block: its own header when several stack, then the matrix, or
/// the hint of a line with no approved MPN; notes of stale variants.
fn block<'a>(s: &Studio<'a>, line: &StudioLine, stacked: bool) -> Element<'a, Message> {
    let sourced = sourced_of(s, line);
    let mut block = Column::<Element<'a, Message>>::new().width(Length::Fill);
    if stacked {
        let mut head = Row::<Element<'a, Message>>::new()
            .spacing(SP.m)
            .align_y(Alignment::Center);
        for item in summary_items(s, line) {
            head = head.push(item);
        }
        block = block.push(head.boxed());
    }
    match sourced {
        Some(sourced) => {
            block = block.push(matrix::view(s, line, sourced));
            for name in &sourced.override_variants {
                let is_known = s.variants.iter().any(|v| v.eq_ignore_ascii_case(name));
                if !is_known {
                    block = block.push(stale_note(s, name));
                }
            }
        }
        None => {
            block = block.push(empty_state(
                s.tokens,
                EmptyState {
                    title: t!(
                        s.i18n,
                        ids::BOM_STUDIO_SRC_NO_APPROVED_TITLE,
                        "value" => line.value.clone()
                    )
                    .into(),
                    hint: Some(s.words(ids::BOM_STUDIO_SRC_NO_APPROVED_TEXT).into()),
                    actions: Vec::new(),
                },
            ));
        }
    }
    block.boxed()
}

/// The warning of an override whose variant the project no longer has.
fn stale_note<'a>(s: &Studio<'a>, name: &str) -> Element<'a, Message> {
    crate::kit::callout::callout(
        s.tokens,
        crate::styles::DialogIcon::Warn,
        t!(s.i18n, ids::BOM_STUDIO_SRC_STALE_VARIANT, "variant" => name.to_string()),
    )
}

/// What the colours mean, and where the list is stored.
fn legend<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let key = |fill: iced::Color, ring: Option<iced::Color>, words: signex_i18n::MessageId| {
        Row::<Element<'a, Message>>::new()
            .spacing(SP.xs)
            .align_y(Alignment::Center)
            .push(
                container(
                    Space::new()
                        .width(Length::Fixed(10.0))
                        .height(Length::Fixed(10.0)),
                )
                .style(super::compare::frame_of(Some(fill), ring))
                .boxed(),
            )
            .push(caption(s, s.words(words)))
            .boxed()
    };
    let legend = Row::<Element<'a, Message>>::new()
        .spacing(SP.m)
        .push(key(r.ok_soft, None, ids::BOM_STUDIO_SRC_LEGEND_CHEAPEST))
        .push(key(
            r.field,
            Some(ti(s.tokens.accent)),
            ids::BOM_STUDIO_SRC_LEGEND_PICK,
        ))
        .push(key(r.warn_soft, None, ids::BOM_STUDIO_SRC_LEGEND_SHORT));
    Column::<Element<'a, Message>>::new()
        .spacing(SP.xs)
        .push(legend.boxed())
        .push(caption(s, s.words(ids::BOM_STUDIO_SRC_LEGEND_NOTE)))
        .push(caption(s, s.words(ids::BOM_STUDIO_SRC_LEGEND_STORED)))
        .boxed()
}
