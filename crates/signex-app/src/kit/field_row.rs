//! A labelled value row, as mockup v16's `.prm`: the label in a 42% column
//! in muted ink, the field in the rest, an optional unit after the field,
//! 23px high, a `line-soft` hairline under it.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::divider;
use super::metrics::{
    FIELD_ROW_HEIGHT, FIELD_ROW_LABEL_PORTION, FIELD_ROW_UNIT_GAP, FIELD_ROW_VALUE_PORTION,
};
use crate::styles::TypeScale;
use crate::styles::tokens::resolve;

const TS: TypeScale = TypeScale::DEFAULT;

/// One row: `label`, then `field`, then the `unit` when there is one.
pub fn field_row<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    field: Element<'a, M>,
    unit: Option<Label<'a>>,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let label = container(
        text(label)
            .size(TS.body)
            .color(r.ink3)
            .wrapping(Wrapping::None),
    )
    .width(Length::FillPortion(FIELD_ROW_LABEL_PORTION));
    let mut value = Row::<Element<'a, M>>::new()
        .spacing(FIELD_ROW_UNIT_GAP)
        .align_y(Alignment::Center)
        .push(container(field).width(Length::Fill).boxed());
    if let Some(unit) = unit {
        value = value.push(
            text(unit)
                .size(TS.caption)
                .color(r.ink4)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    }
    let line = Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .height(Length::Fixed(FIELD_ROW_HEIGHT))
        .push(label.boxed())
        .push(
            container(value)
                .width(Length::FillPortion(FIELD_ROW_VALUE_PORTION))
                .boxed(),
        );
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(line.boxed())
        .push(divider::horizontal(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The label column is 42% of the row and the value column starts after
    /// it; the row is 23px plus its 1px hairline.
    #[test]
    fn the_label_column_is_42_percent_and_the_row_23_high() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let field = text(UserText::new("12.5")).boxed();
            let row = field_row::<()>(
                &t,
                UserText::new("Width"),
                field,
                Some(UserText::new("mm").into()),
            );
            let window = iced::Size::new(300.0, 200.0);
            let laid = lay_out_texts(row, window);
            let value = find(&laid, "12.5");
            assert!(
                (value.bounds.x - 300.0 * 0.42).abs() < 1.0,
                "{id:?} {value:?}"
            );
            let label = find(&laid, "Width");
            assert!(label.bounds.height <= 23.0, "{id:?}");
            let again = field_row::<()>(
                &t,
                UserText::new("Width"),
                text(UserText::new("x")).boxed(),
                None,
            );
            let size = crate::layout_probe::root_size(again, window);
            assert!((size.height - 24.0).abs() < 0.5, "{id:?} {size:?}");
        }
    }
}
