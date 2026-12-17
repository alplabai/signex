//! A numeric field with a unit tag (mockup v16 `.field.num`): the field frame,
//! a bare input and the unit at its right in `ink3`. A value the owner
//! refuses draws the frame in the error colour. The typed text is the
//! owner's state, not the widget's.

use iced::widget::container;
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text, text_input};

use super::metrics::{FIELD_GAP, FIELD_HEIGHT, FIELD_PAD_X};
use crate::styles::tokens::{resolve, selection_tint};
use crate::styles::{Radii, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// The field: `value` is the text shown, `on_input` reports every edit and
/// `on_submit` Enter.
pub fn unit_field<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    value: String,
    unit: impl Into<Label<'a>>,
    is_refused: bool,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: M,
) -> Element<'a, M> {
    let plain = FieldExtras::default();
    unit_field_with(tokens, value, unit, is_refused, plain, on_input, on_submit)
}

/// What a [`unit_field_with`] adds to the plain field.
#[derive(Debug, Clone, Default)]
pub struct FieldExtras {
    /// The input's id, for a task that focuses it (Tab while placing).
    pub id: Option<iced::widget::Id>,
    /// The value in the medium weight: a value changed from the rule's
    /// (mockup row 223's `.pv-ov`).
    pub is_bold: bool,
}

/// [`unit_field`] with an id and the changed-value weight.
pub fn unit_field_with<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    value: String,
    unit: impl Into<Label<'a>>,
    is_refused: bool,
    extras: FieldExtras,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: M,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (ink, muted, tag) = (ti(tokens.text), r.ink4, r.ink3);
    // The text input's selection highlight, which the rule allows (not a row or selected state).
    // ast-grep-ignore: no-copper-wash
    let selection = selection_tint(tokens);
    let (fill, line) = (
        r.field,
        if is_refused {
            ti(tokens.error)
        } else {
            ti(tokens.border)
        },
    );
    let mut input = text_input(signex_i18n::UserText::new(String::new()), value)
        .on_input(on_input)
        .on_submit(on_submit)
        .padding(0)
        .size(TS.body)
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: muted,
            value: ink,
            selection,
        });
    if let Some(id) = extras.id {
        input = input.id(id);
    }
    if extras.is_bold {
        input = input.font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..signex_widgets::ui_font::regular()
        });
    }
    let field = container(
        iced::widget::row![input, text(unit).size(TS.caption).color(tag)]
            .spacing(FIELD_GAP)
            .align_y(Alignment::Center),
    )
    .padding([0.0, FIELD_PAD_X])
    .width(Length::Fill)
    .center_y(Length::Fixed(FIELD_HEIGHT))
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    });
    // The keypad's decimal key types `.` on a comma layout too (#2182).
    signex_widgets::numpad_point::numpad_point(iced::Widget::boxed(field))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_inputs, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The field shows the typed text with the unit tag after it, on the
    /// field height, in both Graphite themes.
    #[test]
    fn the_field_shows_the_value_and_the_unit() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let size = iced::Size::new(200.0, 40.0);
            let el = || {
                unit_field(
                    &t,
                    "2.54".to_owned(),
                    UserText::new("mm"),
                    false,
                    |s| s,
                    String::new(),
                )
            };
            let inputs = lay_out_inputs(el(), size);
            assert!(inputs.iter().any(|i| i.text == "2.54"), "{id:?}");
            let texts = lay_out_texts(el(), size);
            let unit = find(&texts, "mm");
            let input = inputs.iter().find(|i| i.text == "2.54").expect("input");
            assert!(unit.bounds.x > input.bounds.x, "{id:?}: unit after input");
            assert_eq!(
                crate::layout_probe::root_size(el(), size).height,
                FIELD_HEIGHT,
                "{id:?}"
            );
        }
    }

    /// A field with an id and the changed-value weight lays out as the
    /// plain one: same height, the value and the unit shown.
    #[test]
    fn a_field_with_an_id_and_bold_value_lays_out_as_the_plain_one() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let size = iced::Size::new(200.0, 40.0);
        let extras = FieldExtras {
            id: Some(iced::widget::Id::new("kit.unit_field.test")),
            is_bold: true,
        };
        let el = || {
            unit_field_with(
                &t,
                "0.250".to_owned(),
                UserText::new("mm"),
                false,
                extras.clone(),
                |s| s,
                String::new(),
            )
        };
        let inputs = lay_out_inputs(el(), size);
        assert!(inputs.iter().any(|i| i.text == "0.250"));
        assert_eq!(
            crate::layout_probe::root_size(el(), size).height,
            FIELD_HEIGHT
        );
    }
}
