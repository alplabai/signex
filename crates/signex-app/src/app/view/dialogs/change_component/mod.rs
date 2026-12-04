//! Change Component in two steps (mockup row 129, #3018):
//!
//! ```text
//! ┌─[Change Component   R5 · buck_channel.snxsch ─────────────────── X]─┐
//! │ [⌕ Search parts                           ] │ [SYMBOL             ] │
//! │ (Same symbol)(Same value)(In stock)         │                       │
//! │ RC0603FR-0731K6L                same pins   │ [FOOTPRINT          ] │
//! │ YC164-FR-0731K6L           4 pins, not 2    │                       │
//! ├─────────────────────────────────────────────┴───────────────────────┤
//! │ Pick a part in the list to compare it …      [ Cancel ] [ Next ]    │
//! └─────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! Next leads to the comparison: Placed now › Replace with, the Now /
//! After table, what is kept and Apply to, with Back, Cancel and
//! "Change N parts". The shell is `kit::dialog_card` (title bar, footer);
//! the list and the tiles scroll themselves. Pure: the session, the
//! comparison, the step and the hidden rows are built in `update`
//! (`app::handlers::placed_part`).

mod compare;
mod list;
mod pin_map;

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{column, container, row};
use iced::{Border, Element, Length, Theme, Widget};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use crate::kit::dialog::{Dialog, dialog_card};
use crate::kit::dialog_footer::FooterKind;
use crate::kit::modal::{ModalSize, ModalSpec};
use crate::library::PickerState;
use crate::library::browser::PreviewLook;
use crate::library::messages::{LibraryMessage, PlacedPartMsg};
use crate::library::state::{ChangePreview, ChangeSession, ChangeStep, PickerMode};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The card as mockup row 129 draws it, the same size on both steps.
const CARD_W: f32 = 880.0;
const CARD_H: f32 = 600.0;

/// The session the dialog draws and the comparison, when a part is read.
fn stage(mode: &PickerMode) -> Option<(&ChangeSession, Option<&ChangePreview>)> {
    match mode {
        PickerMode::ChangeComponent(session) => Some((&**session, None)),
        PickerMode::ChangePreview(change) => Some((&change.session, Some(&**change))),
        PickerMode::Place | PickerMode::Datasheets(_) => None,
    }
}

/// Whether Next acts: a comparison is read and the list still shows and
/// picks the part it compares. A mapping the sheet cannot follow still
/// leads on, since the pins are remapped on the compare step.
fn can_compare(picker: &PickerState, change: Option<&ChangePreview>) -> bool {
    let shown = picker.shown_selection().map(|(_, summary)| summary.row_id);
    change.is_some_and(|change| change.compares_shown(shown))
}

/// Whether Change applies: Next would act and the comparison's pin mapping
/// can be followed.
fn can_apply(picker: &PickerState, change: Option<&ChangePreview>) -> bool {
    can_compare(picker, change) && change.is_some_and(|c| c.preview.refused.is_none())
}

/// The dialog; `None` outside the Change Component stages.
pub(crate) fn view<'a>(
    picker: &'a PickerState,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
    windowed: bool,
    look: PreviewLook,
) -> Option<Element<'a, LibraryMessage>> {
    let (session, change) = stage(&picker.mode)?;
    let note = t!(
        i18n,
        ids::LIBRARY_CHANGE_COMPONENT_NOTE,
        "reference" => session.reference.as_str(),
        "sheet" => session.sheet_name.as_str()
    )
    .into_string();
    let title = crate::library::picker::title(&picker.mode, i18n);
    let mut spec = ModalSpec::new(
        "change-component",
        UserText::new(title).into(),
        ModalSize::Large,
        LibraryMessage::ClosePicker,
    )
    .sized(CARD_W, Some(CARD_H))
    .own_scroll()
    .windowed(windowed);
    let compared = change.filter(|c| c.step == ChangeStep::Compare);
    let body = match compared {
        Some(change) => {
            spec = compare_spec(spec, picker, change, i18n);
            compare::view(change, tokens, i18n)
        }
        None => {
            spec = pick_spec(spec, picker, session, change, i18n);
            pick_body(picker, session, look, tokens, i18n)
        }
    };
    // The OS window's title bar carries the title, so the note stays as one
    // line above the body, cut with an ellipsis where the card runs out; in
    // the main window it follows the title.
    let body = if windowed {
        let ink = crate::styles::tokens::resolve(tokens).ink3;
        let line = text(UserText::new(note))
            .size(TS.caption)
            .color(ink)
            .width(Length::Fill)
            .wrapping(Wrapping::None)
            .ellipsis(Ellipsis::End);
        column![
            container(line)
                .padding([SP.xs, SP.l])
                .width(Length::Fill)
                .clip(true),
            body,
        ]
        .height(Length::Fill)
        .boxed()
    } else {
        spec = spec.subtitle(UserText::new(note).into());
        body
    };
    Some(dialog_card(
        tokens,
        Dialog {
            spec,
            body,
            preview: None,
        },
    ))
}

/// Step 1: the list, a hairline, and the picked row's Symbol and Footprint
/// tiles (the Place Component preview column).
fn pick_body<'a>(
    picker: &'a PickerState,
    session: &'a ChangeSession,
    look: PreviewLook,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, LibraryMessage> {
    let rule = crate::styles::tokens::resolve(tokens).line_soft;
    let left = container(list::view(picker, session, tokens, i18n))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            border: Border::default().right(iced::border::Side::default().width(1.0).color(rule)),
            ..container::Style::default()
        });
    let tiles = crate::library::picker::preview_column(picker, look, tokens, i18n);
    row![left, tiles].height(Length::Fill).boxed()
}

/// Step 1's footer: the pick prompt, Cancel and Next, enabled once the
/// picked row is read.
fn pick_spec<'a>(
    spec: ModalSpec<'a, LibraryMessage>,
    picker: &PickerState,
    session: &ChangeSession,
    change: Option<&ChangePreview>,
    i18n: &I18n,
) -> ModalSpec<'a, LibraryMessage> {
    let prompt = t!(
        i18n,
        ids::LIBRARY_CHANGE_COMPONENT_PICK_PROMPT,
        "reference" => session.reference.as_str()
    );
    let next = LibraryMessage::PlacedPart(PlacedPartMsg::ChangeNextPressed);
    spec.hint(prompt.into())
        .action(
            FooterKind::Cancel,
            t!(i18n, ids::DIALOG_BUTTON_CANCEL).into(),
            Some(LibraryMessage::ClosePicker),
        )
        .action(
            FooterKind::Primary,
            t!(i18n, ids::LIBRARY_PICKER_NEXT).into(),
            can_compare(picker, change).then_some(next),
        )
}

/// Step 2's footer: the caption, Back, Cancel and "Change N parts" (with
/// "anyway" when the change loses connections).
fn compare_spec<'a>(
    spec: ModalSpec<'a, LibraryMessage>,
    picker: &PickerState,
    change: &ChangePreview,
    i18n: &I18n,
) -> ModalSpec<'a, LibraryMessage> {
    let label = t!(
        i18n,
        if change.preview.is_clean() {
            ids::LIBRARY_CHANGE_COMPONENT_APPLY
        } else {
            ids::LIBRARY_CHANGE_COMPONENT_APPLY_ANYWAY
        },
        "count" => change.part_count()
    );
    let apply = LibraryMessage::PlacedPart(PlacedPartMsg::ChangeConfirmed);
    spec.hint(t!(i18n, ids::LIBRARY_CHANGE_COMPONENT_FOOTER).into())
        .action(
            FooterKind::Secondary,
            t!(i18n, ids::DIALOG_BUTTON_BACK).into(),
            Some(LibraryMessage::PlacedPart(PlacedPartMsg::ChangeBackPressed)),
        )
        .action(
            FooterKind::Cancel,
            t!(i18n, ids::DIALOG_BUTTON_CANCEL).into(),
            Some(LibraryMessage::ClosePicker),
        )
        .action(
            FooterKind::Primary,
            label.into(),
            can_apply(picker, Some(change)).then_some(apply),
        )
}

#[cfg(test)]
mod tests;
