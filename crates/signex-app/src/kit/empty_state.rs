//! The empty state of a list or table (mockup `.empty`): a 13px title in
//! the body ink, an optional hint in muted ink, and optional actions, centred
//! in 24 14 padding.

use iced::alignment::Horizontal;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{EMPTY_ACTIONS_GAP, EMPTY_PAD_X, EMPTY_PAD_Y, EMPTY_TITLE_GAP};
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// What an empty list says.
pub struct EmptyState<'a, M> {
    pub title: Label<'a>,
    pub hint: Option<Label<'a>>,
    /// Buttons under the message ("Add part").
    pub actions: Vec<Element<'a, M>>,
}

/// The empty state, centred across the width.
pub fn empty_state<'a, M: 'a>(tokens: &ThemeTokens, spec: EmptyState<'a, M>) -> Element<'a, M> {
    let r = resolve(tokens);
    let mut column = Column::<Element<'a, M>>::new()
        .align_x(Alignment::Center)
        .push(
            text(spec.title)
                .size(TS.label)
                .color(ti(tokens.text))
                .boxed(),
        );
    if let Some(hint) = spec.hint {
        column = column.push(
            container(
                text(hint)
                    .size(TS.body)
                    .color(r.ink3)
                    .wrapping(Wrapping::Word),
            )
            .padding(Padding {
                top: EMPTY_TITLE_GAP,
                ..Padding::ZERO
            })
            .boxed(),
        );
    }
    if !spec.actions.is_empty() {
        let mut actions = Row::<Element<'a, M>>::new().spacing(EMPTY_ACTIONS_GAP);
        for action in spec.actions {
            actions = actions.push(action);
        }
        column = column.push(
            container(actions)
                .padding(Padding {
                    top: EMPTY_ACTIONS_GAP,
                    ..Padding::ZERO
                })
                .boxed(),
        );
    }
    container(column)
        .width(Length::Fill)
        .align_x(Horizontal::Center)
        .padding(Padding::from([EMPTY_PAD_Y, EMPTY_PAD_X]))
        .boxed()
}
