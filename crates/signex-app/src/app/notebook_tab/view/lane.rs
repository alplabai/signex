//! The margin lane beside the preview (mockup rows 196 and 199): the card
//! of the reference picked in References, the timeline of the target opened
//! from a card, a badge or Properties, and the card of each stale
//! attachment. The views are the reference and measurement slices'; this
//! mounts them and turns what they publish into the tab's messages. A card
//! opened from the page sits level with its reference (#3094), placed by
//! `view::place`.

use iced::widget::{Column, Space, container, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::ids;
use signex_notebook::{CardAction, CardFacts, Reference};
use signex_widgets::{button, text};

use super::place::CardPlace;
use super::{Look, SP, TS};
use crate::app::notebook_measurements::views::stale::{StaleActions, stale_card};
use crate::app::notebook_measurements::views::timeline::{
    TimelineActions, TimelineView, timeline_panel,
};
use crate::app::notebook_references::NotebookReferenceMsg;
use crate::app::notebook_references::views::reference_card_on_page;
use crate::app::notebook_tab::open::MAIN_FILE;
use crate::app::notebook_tab::page_map::uses_on_shown_page;
use crate::app::notebook_tab::{NotebookMsg, NotebookTab};
use crate::app::{Message, ProjectId};
use crate::kit::inset;

/// What the lane's timeline and stale cards publish, before the project
/// is named.
#[derive(Debug, Clone)]
enum LaneMsg {
    TargetPicked(Reference),
    QuantityPicked(String),
    ReadingClicked(String, u32),
    ExportPressed,
    Remeasure,
    MarkValid { file: String, source_file: String },
    ShowChange(String),
}

impl LaneMsg {
    fn of(self, project_id: ProjectId) -> NotebookMsg {
        match self {
            LaneMsg::TargetPicked(reference) => NotebookMsg::TimelineOpened {
                project_id,
                reference,
            },
            LaneMsg::QuantityPicked(quantity) => NotebookMsg::TimelineQuantityPicked {
                project_id,
                quantity,
            },
            LaneMsg::ReadingClicked(file, line) => NotebookMsg::TimelineReadingClicked {
                project_id,
                file,
                line,
            },
            LaneMsg::ExportPressed => NotebookMsg::TimelineExportPressed { project_id },
            LaneMsg::Remeasure => NotebookMsg::RemeasurePressed { project_id },
            LaneMsg::MarkValid { file, source_file } => NotebookMsg::AttachmentMarkedValid {
                project_id,
                file,
                source_file,
            },
            LaneMsg::ShowChange(part) => NotebookMsg::ChangeShown { project_id, part },
        }
    }
}

/// A card's button: Timeline opens in this lane, Show in source and Update
/// all act on this tab (question 19); the rest go to the references slice,
/// as they do from the schematic.
fn card_message(project_id: ProjectId, msg: NotebookReferenceMsg) -> Message {
    match msg {
        NotebookReferenceMsg::CardActionPicked { reference, action } => match action {
            CardAction::Timeline => Message::from(NotebookMsg::TimelineOpened {
                project_id,
                reference,
            }),
            CardAction::ShowInSource => Message::from(NotebookMsg::ShowInSourcePressed {
                project_id,
                reference,
            }),
            CardAction::UpdateAllStale => {
                Message::from(NotebookMsg::UpdateAllStalePressed { project_id })
            }
            CardAction::CrossProbe
            | CardAction::OpenSheet
            | CardAction::HighlightNet
            | CardAction::CopyReference => {
                references_slice(NotebookReferenceMsg::CardActionPicked { reference, action })
            }
        },
        other => references_slice(other),
    }
}

fn references_slice(msg: NotebookReferenceMsg) -> Message {
    Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::NotebookReferences(msg),
    ))
}

/// The reference card with Close at its top right.
pub(super) fn card_with_close<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
) -> Option<Element<'a, Message>> {
    let id = look.id;
    let (card, stale) = tab.card.as_ref()?;
    let close = Message::from(NotebookMsg::ReferenceShown {
        project_id: id,
        reference: None,
    });
    // Only a stale card counts its uses on the shown page.
    let on_page = matches!(card.facts, CardFacts::Stale { .. })
        .then(|| uses_on_shown_page(tab, &card.reference))
        .flatten();
    let card = reference_card_on_page(card, MAIN_FILE, *stale, on_page, look.i18n, look.tokens)
        .map(move |msg| card_message(id, msg));
    Some(
        Column::new()
            .spacing(SP.xs)
            .width(Length::Fill)
            .push(close_button(look, close))
            .push(card.boxed())
            .boxed(),
    )
}

/// The lane, or `None` when it has nothing to show.
pub(super) fn view<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    place: CardPlace,
) -> Option<Element<'a, Message>> {
    let id = look.id;
    let mut lane: Column<Element<'a, Message>> = Column::new().spacing(SP.s).width(Length::Fill);
    let mut shown = false;
    if let CardPlace::InLane { top } = place
        && let Some(card) = card_with_close(look, tab)
    {
        if top > 0.0 {
            lane = lane.push(Space::new().height(Length::Fixed(top)).boxed());
        }
        lane = lane.push(card);
        shown = true;
    }
    let measured = tab.compile.lane();
    if let (Some(open), Some(measured)) = (&tab.timeline, measured)
        && let Some(timeline) = measured.timeline.as_ref()
    {
        let close = Message::from(NotebookMsg::TimelineClosed { project_id: id });
        let panel = timeline_panel(
            TimelineView {
                timeline,
                targets: &open.targets,
                quantities: &measured.timeline_quantities,
                tokens: look.tokens,
                i18n: look.i18n,
            },
            TimelineActions {
                target_picked: LaneMsg::TargetPicked,
                quantity_picked: LaneMsg::QuantityPicked,
                reading_clicked: LaneMsg::ReadingClicked,
                export_pressed: LaneMsg::ExportPressed,
            },
        );
        lane = lane
            .push(close_button(look, close))
            .push(panel.map(move |msg| Message::from(msg.of(id))).boxed());
        shown = true;
    }
    for state in measured.map_or(&[][..], |lane| &lane.attachments) {
        let part = state
            .changes
            .first()
            .map(|change| change.part.clone())
            .unwrap_or_default();
        let actions = StaleActions {
            remeasure: LaneMsg::Remeasure,
            mark_valid: LaneMsg::MarkValid {
                file: state.attachment.file.clone(),
                source_file: state.attachment.source_file.clone(),
            },
            show_change: LaneMsg::ShowChange(part),
        };
        if let Some(card) = stale_card(state, look.tokens, look.i18n, actions) {
            lane = lane.push(card.map(move |msg| Message::from(msg.of(id))).boxed());
            shown = true;
        }
    }
    shown.then(|| {
        // The scrollbar takes its own gutter, so it never draws over the
        // cards' right edge, Close included (#3388).
        scrollable(lane.padding(SP.s))
            .direction(scrollable::Direction::Vertical(
                crate::styles::thin_scrollbar().spacing(SP.xs),
            ))
            .style(crate::styles::scrollbar_style(look.tokens))
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    })
}

/// Close, at the top right of a lane card: on the lane's far side, so it
/// never runs into the preview's Next page beside the lane (#3099).
fn close_button<'a>(look: Look<'a>, close: Message) -> Element<'a, Message> {
    let close = button(text(look.t(ids::NOTEBOOK_TIMELINE_CLOSE)).size(TS.caption))
        .padding(inset::horizontal(SP.xs))
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(close);
    container(close).align_right(Length::Fill).boxed()
}
