//! The find bar over the editor (#3101, Q29): the field, the match count,
//! the previous and next buttons and close. Its keys are in
//! `notebook_tab::keys`; its matches are painted by the highlighter.

use iced::widget::{Space, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Localized, MessageId, ids, t};
use signex_widgets::{button, text, text_input};

use super::{Look, SP, TS};
use crate::app::notebook_tab::NotebookMsg;
use crate::app::notebook_tab::find::{FIND_INPUT_ID, Find};
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::resolve;

/// The field's width, in body-text ems.
const FIELD_EMS: f32 = 14.0;

pub(super) fn bar<'a>(look: Look<'a>, find: &'a Find) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let r = resolve(look.tokens);
    let field = text_input(
        look.t(ids::NOTEBOOK_TAB_FIND_PLACEHOLDER),
        find.query.as_str(),
    )
    .id(iced::widget::Id::new(FIND_INPUT_ID))
    .on_input(move |query| NotebookMsg::FindQueryChanged {
        project_id: id,
        query,
    })
    // Enter and Shift+Enter step only here, where the field takes them
    // (DECISIONS 2026-11-29); Shift held steps back.
    .on_submit(NotebookMsg::FindSubmitted { project_id: id })
    .size(TS.dense)
    .padding([SP.xs, SP.s])
    .width(Length::Fixed(TS.body * FIELD_EMS));
    let has = !find.matches.is_empty();
    let step = |forward: bool| {
        has.then_some(NotebookMsg::FindStepped {
            project_id: id,
            forward,
        })
    };
    let count: Element<'a, NotebookMsg> = match count(look, find) {
        Some(count) => text(count)
            .size(TS.caption)
            .color(r.ink3)
            .width(Length::Fill)
            .boxed(),
        None => Space::new().width(Length::Fill).boxed(),
    };
    row![
        field.boxed(),
        count,
        tool(
            look,
            ids::NOTEBOOK_TAB_FIND_PREVIOUS,
            ids::NOTEBOOK_TAB_FIND_PREVIOUS_TIP,
            step(false)
        ),
        tool(
            look,
            ids::NOTEBOOK_TAB_FIND_NEXT,
            ids::NOTEBOOK_TAB_FIND_NEXT_TIP,
            step(true)
        ),
        tool(
            look,
            ids::NOTEBOOK_TAB_FIND_CLOSE,
            ids::NOTEBOOK_TAB_FIND_CLOSE_TIP,
            Some(NotebookMsg::FindClosed { project_id: id }),
        ),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// "2 of 7", "7 matches" before one is selected, or "No matches";
/// nothing while the field is empty.
fn count(look: Look<'_>, find: &Find) -> Option<Localized> {
    if find.query.is_empty() {
        return None;
    }
    let total = find.matches.len();
    Some(match find.current {
        _ if total == 0 => look.t(ids::NOTEBOOK_TAB_FIND_NONE),
        Some(at) => t!(
            look.i18n,
            ids::NOTEBOOK_TAB_FIND_COUNT,
            "current" => at + 1,
            "count" => total
        ),
        None => t!(look.i18n, ids::NOTEBOOK_TAB_FIND_MATCHES, "count" => total),
    })
}

fn tool<'a>(
    look: Look<'a>,
    label: MessageId,
    tip: MessageId,
    on_press: Option<NotebookMsg>,
) -> Element<'a, NotebookMsg> {
    let face = button(text(look.t(label)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(on_press);
    hint_tooltip(
        face.boxed(),
        look.t(tip),
        look.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}
