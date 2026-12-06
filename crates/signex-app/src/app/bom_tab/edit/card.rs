//! The cards of the edits: the Add MPN card, the Find alternates review in
//! the details column, and the approved list of a line.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container};
use iced::{Alignment, Element, Font, Length, Widget as _, font::Weight};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::StudioLine;
use signex_widgets::{button, text};

use super::msg::EditEvent;
use super::state::{AddMode, AddMpn, Suggestion, Verdict};
use super::suggest::{package_candidates, rating_text};
use crate::app::Message;
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::bom_tab::view::Studio;
use crate::kit::segmented::{Segment, segmented};
use crate::kit::{PipMark, button as kit_button, check_pip, inset, plain_chip};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Spacing, TypeScale, pill, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Width of the Add MPN card.
const CARD_WIDTH: f32 = 460.0;
/// Height of the suggestion list.
const LIST_HEIGHT: f32 = 220.0;

fn semibold() -> Font {
    Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    }
}

fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The value, footprint and rating a parametric search matches, as chips.
fn criteria(line: &StudioLine) -> Vec<(signex_i18n::MessageId, String)> {
    let mut out = Vec::new();
    if !line.value.trim().is_empty() {
        out.push((ids::BOM_STUDIO_MATCH_VALUE, line.value.trim().to_string()));
    }
    if !package_candidates(&line.footprint).is_empty() {
        out.push((
            ids::BOM_STUDIO_MATCH_FOOTPRINT,
            line.footprint.trim().to_string(),
        ));
    }
    if let Some(rating) = rating_text(&line.description) {
        out.push((ids::BOM_STUDIO_MATCH_RATING, rating));
    }
    out
}

/// One suggestion: its tick, MPN, maker and lifecycle.
fn suggestion_row<'a>(s: &Studio<'a>, found: &Suggestion, ticked: bool) -> Element<'a, Message> {
    let mark = if ticked { PipMark::On } else { PipMark::Off };
    let r = resolve(s.tokens);
    let mut line = Row::<Element<'a, Message>>::new()
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .push(check_pip(s.tokens, mark))
        .push(
            text(UserText::new(found.mpn.clone()))
                .size(TS.body)
                .font(mono())
                .wrapping(Wrapping::None)
                .boxed(),
        )
        .push(
            text(UserText::new(found.manufacturer.clone()))
                .size(TS.caption)
                .color(r.ink3)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    if !found.lifecycle.is_empty() {
        line = line.push(
            container(
                text(UserText::new(found.lifecycle.clone()))
                    .size(TS.caption)
                    .wrapping(Wrapping::None),
            )
            .padding(inset::horizontal(SP.s))
            .style(pill(s.tokens, PillTone::Neutral))
            .boxed(),
        );
    }
    button(line)
        .width(Length::Fill)
        .padding([SP.xs, SP.s])
        .style(kit_button::bare)
        .on_press(s.send(TabEvent::Edit(EditEvent::AddTicked(found.row.clone()))))
        .boxed()
}

/// The Add MPN card of mockup row 113: the MPN / Parametric switch, the
/// search box, what the suggestions match, the suggestions to tick, and
/// Cancel and Add selected.
pub(super) fn add_card<'a>(s: &Studio<'a>, add: &AddMpn) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let id = s.project_id;
    let line = s
        .tab
        .model()
        .and_then(|model| model.lines.iter().find(|l| l.id == add.line));
    let about = line
        .map(|l| format!("{} · {}", l.value, l.designators.join(", ")))
        .unwrap_or_default();
    let mode = segmented(
        s.tokens,
        vec![
            Segment::new(AddMode::Mpn, s.words(ids::BOM_STUDIO_ADD_MODE_MPN)),
            Segment::new(
                AddMode::Parametric,
                s.words(ids::BOM_STUDIO_ADD_MODE_PARAMETRIC),
            ),
        ],
        add.mode,
        move |mode| {
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::Edit(EditEvent::AddModeChanged(mode)),
            })
        },
    );
    let head = Row::<Element<'a, Message>>::new()
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .push(
            text(s.words(ids::BOM_STUDIO_ADD_TITLE))
                .size(TS.label)
                .font(semibold())
                .boxed(),
        )
        .push(
            text(UserText::new(about))
                .size(TS.caption)
                .color(r.ink3)
                .wrapping(Wrapping::None)
                .boxed(),
        )
        .push(Space::new().width(Length::Fill).boxed())
        .push(container(mode).width(Length::Fixed(176.0)).boxed());
    let search = crate::kit::search_field::search_field_enabled(
        s.tokens,
        s.words(ids::BOM_STUDIO_ADD_SEARCH),
        add.query.clone(),
        add.mode == AddMode::Mpn,
        move |query| {
            Message::from(BomStudioMsg::Tab {
                project_id: id,
                event: TabEvent::Edit(EditEvent::AddQueryEdited(query)),
            })
        },
        None,
    );
    let mut chips = Row::<Element<'a, Message>>::new().spacing(SP.s);
    if add.mode == AddMode::Parametric
        && let Some(line) = line
    {
        for (name, value) in criteria(line) {
            let label = t!(s.i18n, name, "value" => value);
            chips = chips.push(plain_chip(s.tokens, label, true, None::<Message>));
        }
    }
    let mut list = Column::<Element<'a, Message>>::new().width(Length::Fill);
    for found in &add.found {
        list = list.push(suggestion_row(s, found, add.ticked.contains(&found.row)));
    }
    if add.found.is_empty() {
        list = list.push(
            container(
                text(s.words(ids::BOM_STUDIO_ADD_NONE))
                    .size(TS.caption)
                    .color(r.ink3),
            )
            .padding([SP.s, SP.xs])
            .boxed(),
        );
    }
    let list = crate::kit::pane_scroll::pane_scroll_room(s.tokens, list.boxed());
    let foot = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            text(s.words(ids::BOM_STUDIO_ADD_NOTE))
                .size(TS.caption)
                .color(r.ink3)
                .width(Length::Fill)
                .boxed(),
        )
        .push(s.button(
            s.words(ids::BOM_STUDIO_ADD_CANCEL).into(),
            kit_button::small(s.tokens),
            Some(s.send(TabEvent::Edit(EditEvent::AddCancelled))),
        ))
        .push(s.button(
            s.words(ids::BOM_STUDIO_ADD_SELECTED).into(),
            kit_button::primary(s.tokens),
            (!add.ticked.is_empty()).then(|| s.send(TabEvent::Edit(EditEvent::AddConfirmed))),
        ));
    let body = Column::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .push(head.boxed())
        .push(search)
        .push(
            text(s.words(ids::BOM_STUDIO_ADD_MATCHES))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        )
        .push(chips.boxed())
        .push(container(list).height(Length::Fixed(LIST_HEIGHT)).boxed())
        .push(foot.boxed());
    container(crate::kit::card(s.tokens, body.boxed()))
        .width(Length::Fixed(CARD_WIDTH))
        .boxed()
}

/// The Find alternates review that takes the details column's place: one
/// proposal per ticked line, each with Accept and Reject, and Accept all.
pub(in crate::app::bom_tab) fn review_panel<'a>(s: &Studio<'a>) -> Option<Element<'a, Message>> {
    let review = s.tab.edit.review.as_ref()?;
    let r = resolve(s.tokens);
    let send = |event| s.send(TabEvent::Edit(event));
    let head = Row::<Element<'a, Message>>::new()
        .align_y(Alignment::Start)
        .push(
            Column::<Element<'a, Message>>::new()
                .push(
                    text(s.words(ids::BOM_STUDIO_FIND_ALTERNATES))
                        .size(TS.label)
                        .font(semibold())
                        .boxed(),
                )
                .push(
                    text(s.words(ids::BOM_STUDIO_REVIEW_CAPTION))
                        .size(TS.caption)
                        .color(r.ink3)
                        .boxed(),
                )
                .boxed(),
        )
        .push(Space::new().width(Length::Fill).boxed())
        .push(s.button(
            s.words(ids::BOM_STUDIO_REVIEW_CLOSE).into(),
            kit_button::small(s.tokens),
            Some(send(EditEvent::ReviewClosed)),
        ));
    let any_pending = review
        .iter()
        .any(|p| p.verdict == Verdict::Pending && p.found.is_some());
    let all = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(s.button(
            s.words(ids::BOM_STUDIO_ACCEPT_ALL).into(),
            kit_button::primary(s.tokens),
            any_pending.then(|| send(EditEvent::AcceptAll)),
        ))
        .push(
            text(s.words(ids::BOM_STUDIO_REVIEW_NOTE))
                .size(TS.caption)
                .color(r.ink3)
                .width(Length::Fill)
                .boxed(),
        );
    let mut rows = Column::<Element<'a, Message>>::new()
        .spacing(SP.m)
        .width(Length::Fill);
    for proposal in review {
        let line = s
            .tab
            .model()
            .and_then(|model| model.lines.iter().find(|l| l.id == proposal.line));
        let title = line
            .map(|l| format!("{} · {}", l.value, l.designators.join(", ")))
            .unwrap_or_default();
        let found: Element<'a, Message> = match &proposal.found {
            Some(found) => text(UserText::new(format!(
                "{} {}",
                found.mpn, found.manufacturer
            )))
            .size(TS.body)
            .font(mono())
            .wrapping(Wrapping::WordOrGlyph)
            .boxed(),
            None => text(s.words(ids::BOM_STUDIO_NO_PROPOSAL))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        };
        let verdict: Element<'a, Message> = match proposal.verdict {
            Verdict::Accepted => text(s.words(ids::BOM_STUDIO_ACCEPTED))
                .size(TS.caption)
                .color(ti(s.tokens.success))
                .boxed(),
            Verdict::Rejected => text(s.words(ids::BOM_STUDIO_REJECTED))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
            Verdict::Pending => Row::<Element<'a, Message>>::new()
                .spacing(SP.s)
                .push(
                    s.button(
                        s.words(ids::BOM_STUDIO_ACCEPT).into(),
                        kit_button::small(s.tokens),
                        proposal
                            .found
                            .is_some()
                            .then(|| send(EditEvent::ProposalAccepted(proposal.line.clone()))),
                    ),
                )
                .push(s.button(
                    s.words(ids::BOM_STUDIO_REJECT).into(),
                    kit_button::small(s.tokens),
                    Some(send(EditEvent::ProposalRejected(proposal.line.clone()))),
                ))
                .boxed(),
        };
        rows = rows.push(
            Column::<Element<'a, Message>>::new()
                .spacing(SP.xs)
                .push(
                    text(UserText::new(title))
                        .size(TS.body)
                        .font(semibold())
                        .wrapping(Wrapping::None)
                        .boxed(),
                )
                .push(found)
                .push(verdict)
                .boxed(),
        );
    }
    Some(
        Column::<Element<'a, Message>>::new()
            .width(Length::Fill)
            .spacing(SP.m)
            .push(head.boxed())
            .push(all.boxed())
            .push(rows.boxed())
            .boxed(),
    )
}

/// The approved list of `line` when Show approved MPNs asked for it.
pub(in crate::app::bom_tab) fn approved_block<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
) -> Option<Element<'a, Message>> {
    let list = s.tab.edit.approved.as_ref().filter(|a| a.line == line.id)?;
    let r = resolve(s.tokens);
    let mut block = Column::<Element<'a, Message>>::new().spacing(SP.xs).push(
        text(s.words(ids::BOM_STUDIO_APPROVED_TITLE))
            .size(TS.label)
            .font(semibold())
            .boxed(),
    );
    if list.parts.is_empty() {
        block = block.push(
            text(s.words(ids::BOM_STUDIO_APPROVED_NONE))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    for part in &list.parts {
        block = block.push(
            text(UserText::new(part.clone()))
                .size(TS.body)
                .font(mono())
                .wrapping(Wrapping::WordOrGlyph)
                .boxed(),
        );
    }
    Some(block.boxed())
}

/// The most lines Move to line… offers.
const MOVE_CHOICES: usize = 8;

/// Each approved list that has no line, with Move to line…, which offers the
/// selected line first and a few others. `None` when there is none.
pub(in crate::app::bom_tab) fn stranded_block<'a>(s: &Studio<'a>) -> Option<Element<'a, Message>> {
    let model = s.tab.model()?;
    let keys = super::stranded::stranded_keys(s.alternates, model);
    if keys.is_empty() {
        return None;
    }
    let r = resolve(s.tokens);
    let send = |event| s.send(TabEvent::Edit(event));
    let mut block = Column::<Element<'a, Message>>::new()
        .width(Length::Fill)
        .spacing(SP.s)
        .padding(SP.m);
    for key in keys {
        let mpn = super::stranded::mpn_of(&key).to_string();
        block = block
            .push(
                text(t!(s.i18n, ids::BOM_STUDIO_STRANDED, "mpn" => mpn))
                    .size(TS.body)
                    .color(ti(s.tokens.warning))
                    .wrapping(Wrapping::WordOrGlyph)
                    .boxed(),
            )
            .push(s.button(
                s.words(ids::BOM_STUDIO_MOVE_TO_LINE).into(),
                kit_button::small(s.tokens),
                Some(send(EditEvent::MoveListRequested(key.clone()))),
            ));
        if s.tab.edit.moving.as_deref() != Some(key.as_str()) {
            continue;
        }
        let selected = s.tab.selected_line().map(|line| line.id.clone());
        let mut lines: Vec<&StudioLine> = model
            .lines
            .iter()
            .filter(|line| super::apply::is_keyed(&line.id) && line.id != key)
            .collect();
        lines.sort_by_key(|line| Some(&line.id) != selected.as_ref());
        block = block.push(
            text(s.words(ids::BOM_STUDIO_MOVE_PICK))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
        for line in lines.into_iter().take(MOVE_CHOICES) {
            let name = format!("{} · {}", line.value, line.designators.join(", "));
            block = block.push(s.button(
                UserText::new(name).into(),
                kit_button::small(s.tokens),
                Some(send(EditEvent::ListMoved {
                    from: key.clone(),
                    to: line.id.clone(),
                })),
            ));
        }
        block = block.push(s.button(
            s.words(ids::BOM_STUDIO_ADD_CANCEL).into(),
            kit_button::small(s.tokens),
            Some(send(EditEvent::MoveListCancelled)),
        ));
    }
    Some(block.boxed())
}
