//! The "Replace outline / Keep outline" card (mockup row 219): shown over the
//! footprint canvas while a shape pick on a pad drawn from a sketch profile
//! waits for its answer. Pure view; the answer is
//! `FootprintEditorMsg::CustomShapeChangeAnswered`.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Space, column, container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, theme_ext};

use crate::app::FootprintDocument;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::styles::{DialogButtonKind, dialog_button};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The card at the canvas's top centre; an empty layer when no pick waits.
pub fn overlay<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let Some(held) = editor.gui.state.custom_shape_change.as_deref() else {
        return Space::new().boxed();
    };
    let designator = editor
        .draft
        .content
        .pads
        .iter()
        .find(|pad| pad.sketch_entity_id == Some(held.pad_entity))
        .map_or("", |pad| pad.number.as_str());
    let answer = |replace: bool| {
        Some(LibraryMessage::PrimitiveEditorEvent {
            path: editor.path.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::CustomShapeChangeAnswered(replace)),
        })
    };
    let question = text(t!(
        i18n,
        ids::EDITORS_PAD_SHAPE_CHANGE_QUESTION,
        "designator" => designator
    ))
    .size(TS.body)
    .color(theme_ext::text_primary(tokens));
    let buttons = row![
        dialog_button(
            t!(i18n, ids::EDITORS_PAD_SHAPE_CHANGE_KEEP),
            DialogButtonKind::Primary,
            answer(false),
            tokens,
        ),
        dialog_button(
            t!(i18n, ids::EDITORS_PAD_SHAPE_CHANGE_REPLACE),
            DialogButtonKind::Secondary,
            answer(true),
            tokens,
        ),
    ]
    .spacing(SP.s);
    let card = container(column![question, buttons].spacing(SP.m))
        .padding([SP.m, SP.l])
        .style(crate::styles::modal_card(tokens));
    container(card)
        .padding(SP.xl)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Top)
        .boxed()
}
