//! The Add installed font... picker (Caner, 2026-12-02, #3401 Q13): a small
//! card centred over a click-outside layer, with a filter box, the machine's
//! font families once the scan lands, and Cancel. Esc, Cancel or a click
//! outside closes it; a family picked is added to the project.

use super::*;
use crate::app::InstalledFontPickerMsg;
use crate::styles::{DialogButtonKind, dialog_button, dialog_search_field, ti};

/// Card width and the list's height before it scrolls, in px.
const CARD_W: f32 = crate::styles::chrome_px(360.0);
const LIST_H: f32 = crate::styles::chrome_px(260.0);

impl Signex {
    /// The picker's layers in the main window, while it is open.
    pub(in crate::app::view) fn installed_font_picker_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        installed_font_picker_overlay(self, window_id)
    }

    /// The picker card; `None` while it is closed.
    pub(crate) fn installed_font_picker_card(&self) -> Option<Element<'_, Message>> {
        installed_font_picker_card(self)
    }
}

fn installed_font_picker_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return Vec::new();
    }
    let Some(card) = app.installed_font_picker_card() else {
        return Vec::new();
    };
    Signex::dismiss_and_centre(Message::from(InstalledFontPickerMsg::Cancelled), card)
}

fn installed_font_picker_card(app: &Signex) -> Option<Element<'_, Message>> {
    use signex_i18n::{UserText, ids, t};
    use signex_widgets::text;
    let picker = app.document_view.installed_font_picker.as_ref()?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = &app.ui_state.i18n;
    let ts = crate::styles::TypeScale::DEFAULT;
    let sp = crate::styles::Spacing::DEFAULT;
    let ink = ti(tokens.text);
    let muted = crate::styles::tokens::resolve(tokens).ink3;
    let title: Element<'_, Message> = text(t!(i18n, ids::PROJECT_FONTS_PICKER_TITLE))
        .size(ts.title)
        .font(crate::styles::medium_font())
        .color(ink)
        .boxed();
    let filter = dialog_search_field(
        t!(i18n, ids::PROJECT_FONTS_PICKER_FILTER),
        &picker.filter,
        |filter| Message::from(InstalledFontPickerMsg::FilterChanged(filter)),
        None,
        tokens,
    );
    let list: Element<'_, Message> = match picker.families.as_ref() {
        None => text(t!(i18n, ids::PROJECT_FONTS_PICKER_SCANNING))
            .size(ts.body)
            .color(muted)
            .boxed(),
        Some(_) if picker.shown().is_empty() => text(t!(i18n, ids::PROJECT_FONTS_PICKER_EMPTY))
            .size(ts.body)
            .color(muted)
            .boxed(),
        Some(_) => {
            let rows = picker.shown().into_iter().map(|family| {
                signex_widgets::button(text(UserText::new(family)).size(ts.body).color(ink))
                    .width(Length::Fill)
                    .padding([sp.xs, sp.m])
                    .on_press(Message::from(InstalledFontPickerMsg::Picked(
                        family.to_string(),
                    )))
                    .style(crate::styles::menu_item(tokens))
                    .boxed()
            });
            iced::widget::scrollable(iced::widget::Column::with_children(rows))
                .height(Length::Fixed(LIST_H))
                .boxed()
        }
    };
    let cancel = dialog_button(
        t!(i18n, ids::DIALOG_BUTTON_CANCEL),
        DialogButtonKind::Cancel,
        Some(Message::from(InstalledFontPickerMsg::Cancelled)),
        tokens,
    );
    let body = iced::widget::Column::with_children(vec![title, filter, list, cancel])
        .spacing(sp.m)
        .width(Length::Fixed(CARD_W));
    Some(
        iced::widget::container(body)
            .padding(sp.l)
            .style(crate::styles::modal_card(tokens))
            .boxed(),
    )
}
