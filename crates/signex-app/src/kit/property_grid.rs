//! A grid of label, value and unit rows with one label-column width (the
//! mockup `.prm`, built on [`super::field_row`]). A row can be disabled with
//! its reason, shown as a muted caption under the value (the mockup's
//! `.v.miss`), or carry an inline error under the value.
//!
//! The surface lists its rows as data; the kit draws them.

use iced::widget::text::Wrapping;
use iced::widget::{Column, container};
use iced::{Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::divider;
use super::field_row::{LabelColumn, field_line_in};
use super::metrics::PROPERTY_NOTE_GAP;
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// The value cell of a row.
pub enum PropertyValue<'a, M> {
    /// A live field.
    Field(Element<'a, M>),
    /// The row cannot be edited now: `shown` is its value in muted ink and
    /// `reason` says why, in a caption under it.
    Disabled { shown: Label<'a>, reason: Label<'a> },
}

/// One row of a grid.
pub struct PropertyRow<'a, M> {
    pub label: Label<'a>,
    pub value: PropertyValue<'a, M>,
    /// A unit after the value.
    pub unit: Option<Label<'a>>,
    /// An inline error under the value, in the error ink.
    pub error: Option<Label<'a>>,
}

impl<'a, M> PropertyRow<'a, M> {
    /// A live row of `label` and `field`.
    pub fn field(label: Label<'a>, field: Element<'a, M>) -> Self {
        Self {
            label,
            value: PropertyValue::Field(field),
            unit: None,
            error: None,
        }
    }

    /// A disabled row showing `shown`, with its `reason`.
    pub fn disabled(label: Label<'a>, shown: Label<'a>, reason: Label<'a>) -> Self {
        Self {
            label,
            value: PropertyValue::Disabled { shown, reason },
            unit: None,
            error: None,
        }
    }

    /// The row with `unit` after its value.
    pub fn with_unit(mut self, unit: Label<'a>) -> Self {
        self.unit = Some(unit);
        self
    }

    /// The row with an inline `error`.
    pub fn with_error(mut self, error: Label<'a>) -> Self {
        self.error = Some(error);
        self
    }
}

/// A caption of the given colour under a value.
fn note<'a, M: 'a>(label: Label<'a>, ink: iced::Color) -> Element<'a, M> {
    container(text(label).size(TS.caption).color(ink))
        .padding(Padding {
            top: PROPERTY_NOTE_GAP,
            ..Padding::ZERO
        })
        .boxed()
}

/// The rows as one grid, each with its hairline.
pub fn property_grid<'a, M: 'a>(
    tokens: &ThemeTokens,
    rows: Vec<PropertyRow<'a, M>>,
) -> Element<'a, M> {
    property_grid_in(tokens, LabelColumn::Proportional, rows)
}

/// [`property_grid`] with the label column set by `column`.
pub fn property_grid_in<'a, M: 'a>(
    tokens: &ThemeTokens,
    column: LabelColumn,
    rows: Vec<PropertyRow<'a, M>>,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let mut grid = Column::<Element<'a, M>>::new().width(Length::Fill);
    for row in rows {
        let mut notes = Vec::new();
        let value = match row.value {
            PropertyValue::Field(field) => field,
            PropertyValue::Disabled { shown, reason } => {
                notes.push(note(reason, r.ink4));
                text(shown)
                    .size(TS.body)
                    .color(r.ink4)
                    .wrapping(Wrapping::None)
                    .boxed()
            }
        };
        if let Some(error) = row.error {
            notes.push(note(error, ti(tokens.error)));
        }
        grid = grid.push(field_line_in(tokens, row.label, value, row.unit, column));
        for n in notes {
            grid = grid.push(n);
        }
        grid = grid.push(divider::horizontal(tokens));
    }
    grid.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
    const WINDOW: iced::Size = iced::Size::new(300.0, 300.0);

    fn rows<'a>() -> Vec<PropertyRow<'a, ()>> {
        let u = |s: &'static str| -> Label<'static> { UserText::new(s).into() };
        vec![
            PropertyRow::field(u("Width"), text(u("12.5")).boxed()).with_unit(u("mm")),
            PropertyRow::disabled(u("Layer"), u("Top"), u("Set by the stack-up")),
            PropertyRow::field(u("Height"), text(u("oops")).boxed()).with_error(u("Not a length")),
        ]
    }

    /// Every row's value starts at the same x, 42% across the grid.
    #[test]
    fn the_rows_share_one_label_column() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(property_grid(&t, rows()), WINDOW);
            let x = |s: &str| find(&laid, s).bounds.x;
            let want = WINDOW.width * 0.42;
            for value in ["12.5", "Top", "oops"] {
                assert!((x(value) - want).abs() < 1.0, "{id:?} {value}");
            }
        }
    }

    /// A disabled row shows its reason under the value, and a row with an
    /// error shows it under its own value.
    #[test]
    fn a_disabled_reason_and_an_error_are_shown_under_the_value() {
        for id in THEMES {
            let t = theme_tokens(id);
            let laid = lay_out_texts(property_grid(&t, rows()), WINDOW);
            let y = |s: &str| find(&laid, s).bounds.y;
            assert!(y("Set by the stack-up") > y("Top"), "{id:?}");
            assert!(y("Not a length") > y("oops"), "{id:?}");
            assert!(y("Height") > y("Set by the stack-up"), "{id:?}");
        }
    }
}
