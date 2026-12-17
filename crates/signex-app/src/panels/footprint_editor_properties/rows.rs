//! Label / value rows of the footprint Properties panel. The shared form
//! rows give the label two parts of seven, which clips "Description" in this
//! narrow dock; these give it four of nine so a long label wraps by word.

use iced::widget::{container, row};
use iced::{Color, Element, Length, Widget};
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{raw, text, text_input};

use super::{PanelMsg, SP, TS};
use crate::panels::form_look;

const LABEL_PORTION: u16 = 4;
const VALUE_PORTION: u16 = 5;
/// The rows' own left inset: none, the pane scroller keeps the page's.
pub(super) const ROW_INSET: f32 = 0.0;

fn label<'a, M: 'a>(label: &str, color: Color) -> Element<'a, M> {
    container(
        text(raw(label.to_string()))
            .size(TS.body)
            .color(color)
            .wrapping(iced::widget::text::Wrapping::Word),
    )
    .width(Length::FillPortion(LABEL_PORTION))
    .clip(true)
    .boxed()
}

/// An editable text row.
pub(super) fn edit_row<'a>(
    key: &str,
    value: &str,
    label_c: Color,
    on_input: impl Fn(String) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    control_row(
        key,
        text_input(raw(""), value.to_owned())
            .on_input(on_input)
            .size(TS.body)
            .padding(SP.s)
            .style(form_look::text_input_style)
            .width(Length::Fill)
            .boxed(),
        label_c,
    )
}

/// An editable text row with a short muted note after the field
/// ("default", "Axes off").
pub(super) fn edit_row_note<'a>(
    key: &str,
    value: &str,
    note: signex_i18n::Localized,
    label_c: Color,
    on_input: impl Fn(String) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let field = row![
        text_input(signex_i18n::UserText::new(String::new()), value.to_owned())
            .on_input(on_input)
            .size(TS.body)
            .padding(SP.s)
            .style(form_look::text_input_style)
            .width(Length::Fill),
        text(note)
            .size(TS.caption)
            .color(label_c)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    control_row(key, field.boxed(), label_c)
}

/// An editable number row outlined in `error` while its text is refused,
/// with an optional muted note after the field.
pub(super) fn refusable_edit_row<'a>(
    key: &str,
    value: &str,
    error: Option<Color>,
    note: Option<signex_i18n::Localized>,
    label_c: Color,
    on_input: impl Fn(String) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let input = text_input(signex_i18n::UserText::new(String::new()), value.to_owned())
        .on_input(on_input)
        .size(TS.body)
        .padding(SP.s)
        .style(form_look::refusable_input_style(error))
        .width(Length::Fill);
    // One tree for both, so a note coming and going keeps the field's focus.
    let gap = if note.is_some() { SP.s } else { 0.0 };
    let note: Element<'a, PanelMsg> = match note {
        Some(note) => text(note)
            .size(TS.caption)
            .color(label_c)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
        None => iced::widget::Space::new().boxed(),
    };
    let field = row![input, note]
        .spacing(gap)
        .align_y(iced::Alignment::Center);
    // The keypad's decimal key types `.` on a comma layout too (#2182).
    let field = signex_widgets::numpad_point::numpad_point(field.boxed());
    control_row(key, field, label_c)
}

/// A row with `control` in the value column.
pub(super) fn control_row<'a>(
    key: &str,
    control: Element<'a, PanelMsg>,
    label_c: Color,
) -> Element<'a, PanelMsg> {
    crate::kit::property_row_in(
        label(key, label_c),
        control,
        iced::Alignment::Center,
        SP.m,
        crate::kit::metrics::PROPERTY_ROW_PAD_Y,
        crate::kit::LabelColumn::Portions(LABEL_PORTION, VALUE_PORTION),
    )
}

/// A checkbox row: the label, then the checkbox in the value column.
pub(super) fn check_row<'a>(
    key: &str,
    checked: bool,
    on_toggle: impl Fn(bool) -> PanelMsg + 'a,
    label_c: Color,
) -> Element<'a, PanelMsg> {
    control_row(
        key,
        signex_widgets::checkbox(checked)
            .on_toggle(on_toggle)
            .size(TS.body)
            .spacing(iced::Pixels::ZERO)
            .style(form_look::checkbox_style)
            .boxed(),
        label_c,
    )
}

/// A read-only value row.
pub(super) fn value_row<'a>(
    key: &str,
    value: &str,
    label_c: Color,
    input_bg: Color,
) -> Element<'a, PanelMsg> {
    let ink = crate::styles::tokens::readable_on(input_bg);
    container(
        row![
            label(key, label_c),
            container(
                container(
                    text(raw(value.to_string()))
                        .size(TS.body)
                        .color(ink)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fill)
                .clip(true),
            )
            .padding(crate::kit::inset::value_box())
            .width(Length::FillPortion(VALUE_PORTION))
            // The sunken look: a value the panel only reports (mockup
            // `fld ro`), not a field.
            .style(form_look::read_only_value),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding(crate::kit::inset::vertical(
        crate::kit::metrics::PROPERTY_ROW_PAD_Y,
    ))
    .width(Length::Fill)
    .boxed()
}

/// A row whose `control` takes half the value column and leaves the other
/// half empty (mockup `.pr.two`: a short number).
pub(super) fn half_row<'a>(
    key: &str,
    control: Element<'a, PanelMsg>,
    label_c: Color,
) -> Element<'a, PanelMsg> {
    control_row(
        key,
        row![
            container(control).width(Length::Fill),
            iced::widget::Space::new().width(Length::Fill),
        ]
        .spacing(SP.s)
        .boxed(),
        label_c,
    )
}

/// A pick-list row aligned with `edit_row`: the Graphite pick-list look and
/// the same label / value split, so a dropdown is as wide as a text field.
pub(super) fn pick_row<'a, T>(
    key: &str,
    options: &'a [T],
    selected: T,
    on_change: impl Fn(T) -> PanelMsg + 'a,
    label_c: Color,
) -> Element<'a, PanelMsg>
where
    T: Clone + Eq + std::fmt::Display + 'static,
{
    pick_row_labelled(
        key,
        options,
        selected,
        |t: &T| t.to_string(),
        on_change,
        label_c,
    )
}

/// [`pick_row`] with each option shown as `label_of` names it (a catalog
/// label rather than the option's `Display`).
pub(super) fn pick_row_labelled<'a, T>(
    key: &str,
    options: &'a [T],
    selected: T,
    label_of: impl Fn(&T) -> String + 'a,
    on_change: impl Fn(T) -> PanelMsg + 'a,
    label_c: Color,
) -> Element<'a, PanelMsg>
where
    T: Clone + Eq + 'static,
{
    container(
        row![
            label(key, label_c),
            iced::widget::pick_list(Some(selected), options, label_of)
                .graphite()
                .on_select(on_change)
                .padding(SP.s)
                .width(Length::FillPortion(VALUE_PORTION))
                .boxed(),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding(crate::kit::inset::vertical(
        crate::kit::metrics::PROPERTY_ROW_PAD_Y,
    ))
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::lay_out_inputs;
    use signex_types::theme::ThemeId;

    const DOCK: iced::Size = iced::Size::new(300.0, 80.0);

    fn field<'a>() -> Element<'a, PanelMsg> {
        text_input(raw(""), "1.750".to_owned())
            .width(Length::Fill)
            .boxed()
    }

    /// S80 (mockup `.pr.two`): a half row's field is about half the width of
    /// a full row's, in Graphite Light and Dark.
    #[test]
    fn a_half_row_takes_half_the_value_column() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = signex_types::theme::theme_tokens(id);
            let muted = crate::styles::ti(tokens.text_secondary);
            let full = lay_out_inputs(control_row("Height", field(), muted), DOCK)[0].bounds;
            let half = lay_out_inputs(half_row("Height", field(), muted), DOCK)[0].bounds;
            assert!(
                half.width < full.width * 0.6,
                "{id:?}: {half:?} vs {full:?}"
            );
            assert!(
                half.width > full.width * 0.4,
                "{id:?}: {half:?} vs {full:?}"
            );
            assert!((half.x - full.x).abs() < 0.5, "{id:?}: same left edge");
        }
    }

    /// S80: a read-only value (Version) is the sunken fill with no border,
    /// in both themes.
    #[test]
    fn a_read_only_value_is_sunken_and_borderless() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let theme = crate::app::Signex::id_to_iced_theme(id);
            let style = form_look::read_only_value(&theme);
            assert_eq!(style.border.width, 0.0, "{id:?}");
            assert!(style.background.is_some(), "{id:?}");
        }
    }

    /// #2182: a footprint number row takes the keypad's decimal key as `.`
    /// on a comma layout.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_a_number_row() {
        use crate::keypad_probe::{keypad_decimal_into, last_typed};
        let messages = keypad_decimal_into(|| {
            refusable_edit_row(
                "Height",
                "1",
                None,
                None,
                Color::BLACK,
                PanelMsg::FpEditorSetNextPadSizeX,
            )
        });
        let typed = last_typed(messages, |m| match m {
            PanelMsg::FpEditorSetNextPadSizeX(text) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }
}
