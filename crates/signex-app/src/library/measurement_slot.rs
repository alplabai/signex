//! The measurement slot (mockup row 139): a mono number field and its prefix / unit
//! picker drawn as one control. The two share one border; the picker is
//! the right segment behind a hairline divider, and only the outer corners
//! are rounded. Without a picker the field keeps all four corners.

use iced::widget::{Space, container, row, text_input as text_input_mod};
use iced::{Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{Localized, UserText};
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, text_input, theme_ext};

use crate::panels::form_look::text_input_style;
use crate::styles::{HAIRLINE, Radii};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Corner radius of the joined control: a form field's.
const RADIUS: f32 = Radii::GRAPHITE.control;

/// Width shares of the number and the picker: a table laying the slot
/// across its Value and Unit columns uses them as the column shares.
pub(crate) const NUMBER_SHARE: u16 = 3;
pub(crate) const PICKER_SHARE: u16 = 2;

/// What the number half of a slot shows and sends.
pub(crate) struct SlotNumber<'a, M> {
    pub value: String,
    pub placeholder: Localized,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
    /// Sent on Enter.
    pub on_submit: Option<M>,
    /// The field's widget id, for a surface that focuses it.
    pub id: Option<iced::widget::Id>,
    /// A pending edit that does not parse: the slot gets the error outline.
    pub is_refused: bool,
}

/// The slot: the number in a mono input, with `picker` (a unit menu or a
/// read-only label) as its right segment.
pub(crate) fn measurement_slot<'a, M: Clone + 'a>(
    number: SlotNumber<'a, M>,
    picker: Option<Element<'a, M>>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let SlotNumber {
        value,
        placeholder,
        on_input,
        on_submit,
        id,
        is_refused,
    } = number;
    let error = theme_ext::error_color(tokens);
    let mut input = text_input(placeholder, value)
        .on_input(on_input)
        .on_submit_maybe(on_submit)
        .font(crate::fonts::iced_font_for_family(
            crate::fonts::CHROME_MONO_FONT,
        ))
        .padding([SP.xs + SP.xs, SP.s + SP.xs])
        .size(TS.body)
        .width(Length::Fill);
    if let Some(id) = id {
        input = input.id(id);
    }
    let Some(picker) = picker else {
        return input
            .style(move |theme: &Theme, status| {
                let mut style = text_input_style(theme, status);
                style.border.radius = RADIUS.into();
                if is_refused {
                    style.border.color = error;
                    style.border.width = 1.0;
                }
                style
            })
            .boxed();
    };
    // The outer frame draws the shared border; the input shows its own only
    // as the focus ring, on its rounded side.
    let input = input.style(|theme: &Theme, status| {
        let mut style = text_input_style(theme, status);
        style.border.radius = iced::border::left(RADIUS);
        if !matches!(status, text_input_mod::Status::Focused { .. }) {
            style.border.width = 0.0;
        }
        style
    });
    let line = if is_refused {
        error
    } else {
        theme_ext::border_color(tokens)
    };
    let field = crate::styles::tokens::resolve(tokens).field;
    let input = input.width(Length::FillPortion(NUMBER_SHARE));
    let picker = container(picker).width(Length::FillPortion(PICKER_SHARE));
    let joined = row![input, segment_divider(tokens), picker]
        .height(Length::Shrink)
        .align_y(iced::Alignment::Center);
    container(joined)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(field)),
            border: Border {
                width: 1.0,
                color: line,
                radius: RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A read-only right segment: a unit that takes no prefix, or one kept as
/// written, in the muted mono of the menu face.
pub(crate) fn unit_label<'a, M: 'a>(glyph: &str, tokens: &ThemeTokens) -> Element<'a, M> {
    let ink4 = crate::styles::tokens::resolve(tokens).ink4;
    container(
        text(UserText::new(glyph.to_string()))
            .size(TS.body)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .color(ink4),
    )
    .padding([SP.xs + SP.xs, SP.s + SP.xs])
    .boxed()
}

/// The hairline between two segments of a slot.
fn segment_divider<'a, M: 'a>(tokens: &ThemeTokens) -> Element<'a, M> {
    let line = theme_ext::border_color(tokens);
    container(Space::new())
        .width(HAIRLINE)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        })
        .boxed()
}
