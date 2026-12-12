//! What the tab says when there is nothing to draw: no project open, a
//! model still being built or one that failed, and a table with no lines
//! (the DNP chip's own words, or a filter that matches none).

use iced::widget::container;
use iced::widget::text::Wrapping;
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_output::bom::studio::StudioFilter;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::{SP, Studio, TS};
use crate::app::Message;
use crate::app::bom_tab::export::ExportEvent;
use crate::app::bom_tab::msg::BomStudioMsg;
use crate::kit::button as kit_button;
use crate::kit::{EmptyState, empty_state};
use crate::menu_bar::MenuMessage;
use crate::styles::tokens::resolve;

/// "No project open", its text and Open Project…, which is the File menu's
/// open-project action.
pub(super) fn no_project<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, Message> {
    let size = kit_button::size(false);
    let open = button(kit_button::centred(
        text(t!(i18n, ids::BOM_STUDIO_OPEN_PROJECT)).size(TS.body),
    ))
    .height(size.height)
    .padding(size.padding)
    .style(kit_button::primary(tokens))
    .on_press(Message::Menu(MenuMessage::OpenProject))
    .boxed();
    // Open .snxbom…: a saved snapshot, read-only (mockup row 113).
    let open_snapshot = button(kit_button::centred(
        text(t!(i18n, ids::BOM_STUDIO_SNAPSHOT_OPEN)).size(TS.body),
    ))
    .height(size.height)
    .padding(size.padding)
    .style(kit_button::secondary(tokens))
    .on_press(Message::from(BomStudioMsg::Export(
        ExportEvent::SnapshotOpenRequested,
    )))
    .boxed();
    let state = empty_state(
        tokens,
        EmptyState {
            title: t!(i18n, ids::BOM_STUDIO_NO_PROJECT_TITLE).into(),
            hint: Some(t!(i18n, ids::BOM_STUDIO_NO_PROJECT_TEXT).into()),
            actions: vec![open, open_snapshot],
        },
    );
    container(state).center(Length::Fill).boxed()
}

/// A project whose lines are not there yet: being read, or why they could
/// not be.
pub(super) fn without_model<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let words = match &s.tab.build.error {
        Some(why) => t!(s.i18n, ids::BOM_STUDIO_BUILD_FAILED, "why" => why.clone()),
        None => s.words(ids::BOM_STUDIO_BUILDING),
    };
    container(
        text(words)
            .size(TS.body)
            .color(resolve(s.tokens).ink3)
            .wrapping(Wrapping::Word),
    )
    .center(Length::Fill)
    .padding(SP.l)
    .boxed()
}

/// Under the headings of a table with no line: the DNP chip says what a DNP
/// line is, a filter says it matches none, and a project with no parts says
/// there is nothing.
pub(super) fn table_note<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let has_lines = s.tab.model().is_some_and(|model| !model.lines.is_empty());
    let words = if !has_lines {
        s.words(ids::BOM_STUDIO_FOOTER_NOTHING)
    } else if s.tab.query.filter == StudioFilter::Dnp && s.tab.query.text.is_empty() {
        let variant = match &s.tab.variant {
            Some(name) => name.clone(),
            None => s.words(ids::BOM_STUDIO_VARIANT_BASE).into_string(),
        };
        t!(s.i18n, ids::BOM_STUDIO_DNP_EMPTY, "variant" => variant)
    } else {
        s.words(ids::BOM_STUDIO_NO_MATCH)
    };
    container(
        text(words)
            .size(TS.body)
            .color(resolve(s.tokens).ink3)
            .wrapping(Wrapping::Word),
    )
    .width(Length::Fill)
    .padding(SP.l)
    .boxed()
}
