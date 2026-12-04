//! A labelled value row, as mockup v16's `.prm`: the label in a 42% column
//! in muted ink, the field in the rest, an optional unit after the field,
//! 23px high, a `line-soft` hairline under it.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{
    FIELD_ROW_HEIGHT, FIELD_ROW_LABEL_PORTION, FIELD_ROW_UNIT_GAP, FIELD_ROW_VALUE_PORTION,
    PROPERTY_CONTROL_PORTION, PROPERTY_LABEL_WIDTH, PROPERTY_ROW_PAD_Y,
};
use super::{divider, inset};
use crate::styles::TypeScale;
use crate::styles::tokens::resolve;

const TS: TypeScale = TypeScale::DEFAULT;

/// How a row divides its width between the label and the value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelColumn {
    /// The label takes 42% of the row (the mockup `.prm`).
    Proportional,
    /// The label takes this many px and the value the rest, as the
    /// Properties panels lay their rows out ([`PROPERTY_LABEL_WIDTH`]).
    Fixed(f32),
    /// The label and the value share the row in these portions.
    Portions(u16, u16),
}

impl LabelColumn {
    /// The label and the value column widths.
    fn widths(self) -> (Length, Length) {
        match self {
            Self::Proportional => (
                Length::FillPortion(FIELD_ROW_LABEL_PORTION),
                Length::FillPortion(FIELD_ROW_VALUE_PORTION),
            ),
            Self::Fixed(px) => (
                Length::Fixed(px),
                Length::FillPortion(PROPERTY_CONTROL_PORTION),
            ),
            Self::Portions(label, value) => {
                (Length::FillPortion(label), Length::FillPortion(value))
            }
        }
    }
}

/// A Properties row as those panels draw it: `label` in a fixed
/// [`PROPERTY_LABEL_WIDTH`], `control` in the rest by
/// [`PROPERTY_CONTROL_PORTION`], `gap` between them, `align` on the cross
/// axis, `PROPERTY_ROW_PAD_Y` above and below. No fixed height, no hairline.
/// The caller styles the label and the control.
pub fn property_row<'a, M: 'a>(
    label: Element<'a, M>,
    control: Element<'a, M>,
    align: Alignment,
    gap: f32,
) -> Element<'a, M> {
    property_row_padded(label, control, align, gap, PROPERTY_ROW_PAD_Y)
}

/// [`property_row`] with `pad_y` above and below instead of the default.
pub fn property_row_padded<'a, M: 'a>(
    label: Element<'a, M>,
    control: Element<'a, M>,
    align: Alignment,
    gap: f32,
    pad_y: f32,
) -> Element<'a, M> {
    property_row_in(
        label,
        control,
        align,
        gap,
        pad_y,
        LabelColumn::Fixed(PROPERTY_LABEL_WIDTH),
    )
}

/// [`property_row_padded`] with the label column set by `column`.
pub fn property_row_in<'a, M: 'a>(
    label: Element<'a, M>,
    control: Element<'a, M>,
    align: Alignment,
    gap: f32,
    pad_y: f32,
    column: LabelColumn,
) -> Element<'a, M> {
    let (label_width, control_width) = column.widths();
    container(
        Row::<Element<'a, M>>::new()
            .spacing(gap)
            .align_y(align)
            .push(container(label).width(label_width).clip(true).boxed())
            .push(container(control).width(control_width).boxed()),
    )
    .padding(inset::vertical(pad_y))
    .width(Length::Fill)
    .boxed()
}

/// One row: `label`, then `field`, then the `unit` when there is one, with
/// the hairline under it.
pub fn field_row<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    field: Element<'a, M>,
    unit: Option<Label<'a>>,
) -> Element<'a, M> {
    Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .push(field_line(tokens, label, field, unit))
        .push(divider::horizontal(tokens))
        .boxed()
}

/// [`field_row`] without the hairline, for a row that carries a note under
/// its value.
pub fn field_line<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    field: Element<'a, M>,
    unit: Option<Label<'a>>,
) -> Element<'a, M> {
    field_line_in(tokens, label, field, unit, LabelColumn::Proportional)
}

/// [`field_line`] with the label column set by `column`.
pub fn field_line_in<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    field: Element<'a, M>,
    unit: Option<Label<'a>>,
    column: LabelColumn,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (label_width, value_width) = column.widths();
    let label = container(
        text(label)
            .size(TS.body)
            .color(r.ink3)
            .wrapping(Wrapping::None),
    )
    .width(label_width);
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
    Row::<Element<'a, M>>::new()
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(FIELD_ROW_HEIGHT))
        .push(label.boxed())
        .push(container(value).width(value_width).boxed())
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

    /// A fixed label column puts the value at the Properties 92 px.
    #[test]
    fn a_fixed_label_column_starts_the_value_at_92_px() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let row = field_line_in::<()>(
                &t,
                UserText::new("Width"),
                text(UserText::new("12.5")).boxed(),
                None,
                LabelColumn::Fixed(super::super::metrics::PROPERTY_LABEL_WIDTH),
            );
            let laid = lay_out_texts(row, iced::Size::new(300.0, 200.0));
            let x = find(&laid, "12.5").bounds.x;
            assert!((x - 92.0).abs() < 1.0, "{id:?} {x}");
        }
    }

    /// A Properties row keeps its 92 px label column, the gap, and 2 px above
    /// and below the control, with no fixed height and no hairline.
    #[test]
    fn a_property_row_is_the_properties_geometry() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let _ = theme_tokens(id);
            let row = property_row::<()>(
                text(UserText::new("Width")).boxed(),
                text(UserText::new("12.5")).boxed(),
                Alignment::Center,
                8.0,
            );
            let window = iced::Size::new(300.0, 200.0);
            let laid = lay_out_texts(row, window);
            let x = find(&laid, "12.5").bounds.x;
            assert!((x - 100.0).abs() < 1.0, "{id:?} {x}");
            let again = property_row::<()>(
                text(UserText::new("W")).boxed(),
                text(UserText::new("x")).boxed(),
                Alignment::Center,
                8.0,
            );
            let size = crate::layout_probe::root_size(again, window);
            let line = find(
                &lay_out_texts(
                    property_row::<()>(
                        text(UserText::new("W")).boxed(),
                        text(UserText::new("x")).boxed(),
                        Alignment::Center,
                        8.0,
                    ),
                    window,
                ),
                "x",
            )
            .bounds
            .height;
            assert!((size.height - (line + 4.0)).abs() < 0.5, "{id:?} {size:?}");
        }
    }
}
