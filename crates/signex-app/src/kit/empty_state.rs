//! The empty state of a list or table (mockup `.empty`): a 13px title in
//! the body ink, an optional hint in muted ink, and optional actions, centred
//! in 24 14 padding. Drawn by the shared empty state
//! (`signex_widgets::cards`) in its block layout: the lines shrink to their
//! text and the block is centred.

use iced::Element;
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;
use signex_widgets::cards::{self, EmptyLayout};

use crate::styles::TypeScale;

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
    let shared = cards::EmptyState::new(spec.title)
        .hint(spec.hint)
        .actions(spec.actions)
        .layout(EmptyLayout::Block);
    cards::empty_state_with(shared, tokens, TS.body)
}
