//! BOM dialog — computed columns on the Columns tab (mockup row 218,
//! #3164): a computed row's fx tag and row menu, the Add computed column…
//! button, and the inline form with its field list and preview.

use super::super::*;
use iced::widget::{Column, Space, container, row};
use iced::{Background, Border, Color, Element, Length, Theme, Widget};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_output::ComputedCell;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text, text_input};

use crate::app::state::{BomColumnSet, ComputedForm, NameProblem, name_problem};
use crate::styles::tokens::resolve;
use crate::styles::{DialogButtonKind, HAIRLINE, Radii, Spacing, TypeScale, dialog_button, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Width of the form's key column, as drawn.
const FORM_KEY_W: f32 = 72.0;
/// Padding of the form card, as drawn.
const FORM_PAD: f32 = 10.0;

fn msg(m: BomColumnSetMsg) -> Message {
    Message::BomPreview(BomPreviewMsg::ColumnSet(m))
}

/// The end of a computed column's row: the fx tag, which opens the form on
/// it, and the row-menu button.
pub(super) fn trail<'a>(name: &str, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = resolve(tokens);
    // A kind chip: the neutral chip tokens, never the copper wash (#3245).
    let tag = button(
        container(
            text(t!(i18n, ids::BOM_COMPUTED_TAG))
                .size(TS.caption)
                .color(r.chip_neutral_ink),
        )
        .padding(crate::kit::inset::horizontal(SP.s))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(r.chip_neutral)),
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }),
    )
    .on_press(msg(BomColumnSetMsg::EditFormOpened(name.to_string())))
    .padding(iced::Padding::ZERO)
    .style(super::super::graphite_annotate::bare_button_style);
    let ink4 = r.ink4;
    let menu = button(
        text(t!(i18n, ids::BOM_COMPUTED_MORE))
            .size(TS.body)
            .color(ink4),
    )
    .on_press(msg(BomColumnSetMsg::RowMenuToggled(name.to_string())))
    .padding(crate::kit::inset::horizontal(SP.xs))
    .style(super::super::graphite_annotate::bare_button_style);
    let menu = signex_widgets::tooltip(
        menu,
        text(t!(i18n, ids::BOM_COMPUTED_ROW_MENU)).size(TS.caption),
        iced::widget::tooltip::Position::Bottom,
    );
    row![tag, menu]
        .spacing(SP.xs)
        .align_y(iced::Alignment::Center)
        .boxed()
}

/// The row menu under a computed column's row: Edit and Remove.
pub(super) fn row_menu<'a>(name: &str, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = resolve(tokens);
    container(
        row![
            Space::new().width(Length::Fill),
            dialog_button(
                t!(i18n, ids::BOM_COMPUTED_EDIT),
                DialogButtonKind::Secondary,
                Some(msg(BomColumnSetMsg::EditFormOpened(name.to_string()))),
                tokens,
            ),
            dialog_button(
                t!(i18n, ids::BOM_COMPUTED_REMOVE),
                DialogButtonKind::Danger,
                Some(msg(BomColumnSetMsg::ComputedRemoved(name.to_string()))),
                tokens,
            ),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(r.sunken)),
        ..container::Style::default()
    })
    .boxed()
}

/// Under the column list: the form while it is open, else the Add computed
/// column… button.
pub(super) fn below_list<'a>(
    set: &'a BomColumnSet,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    match set.form.as_ref() {
        Some(form) => form_card(set, form, i18n, tokens),
        // `btn sm` at its content width, with the plus (mockup row 112).
        None => crate::kit::glyph_button(
            tokens,
            crate::kit::GlyphButtonKind::Small,
            Some(crate::icons::icon_menu_plus(
                signex_types::theme::ThemeId::GraphiteDark,
            )),
            t!(i18n, ids::BOM_COMPUTED_ADD),
            Some(msg(BomColumnSetMsg::AddFormOpened)),
        ),
    }
}

/// The inline form: heading, Name and Expression, Insert field with its
/// list, the preview, then Cancel and Add column (Save column when editing).
fn form_card<'a>(
    set: &'a BomColumnSet,
    form: &'a ComputedForm,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let editing = form.editing.is_some();
    let heading = if editing {
        ids::BOM_COMPUTED_FORM_EDIT
    } else {
        ids::BOM_COMPUTED_FORM_NEW
    };
    let words = t!(i18n, heading).into_string();
    let mut body: Vec<Element<'a, Message>> = vec![
        // Catalog text already rendered, then upper-cased for the locale.
        text(UserText::new(i18n.upper_for_display(&words)))
            .size(TS.section)
            .style(crate::styles::section_label(tokens))
            .boxed(),
        field_row(
            t!(i18n, ids::BOM_COMPUTED_NAME),
            text_input(t!(i18n, ids::BOM_COMPUTED_NAME), form.name.as_str())
                .on_input(|name| msg(BomColumnSetMsg::FormNameChanged(name)))
                .on_submit(msg(BomColumnSetMsg::FormSubmitted))
                .style(crate::panels::form_look::text_input_style)
                .padding([4, 6])
                .size(TS.body)
                .width(Length::Fill)
                .boxed(),
            tokens,
        ),
        field_row(
            t!(i18n, ids::BOM_COMPUTED_EXPRESSION),
            text_input(
                t!(i18n, ids::BOM_COMPUTED_EXPRESSION),
                form.expression.as_str(),
            )
            .on_input(|e| msg(BomColumnSetMsg::FormExpressionChanged(e)))
            .on_submit(msg(BomColumnSetMsg::FormSubmitted))
            .style(crate::panels::form_look::text_input_style)
            .font(super::super::graphite::mono())
            .padding([4, 6])
            .size(TS.body)
            .width(Length::Fill)
            .boxed(),
            tokens,
        ),
    ];
    let problem = name_problem(set, form);
    if let Some(words) = name_words(problem.as_ref(), form, i18n) {
        body.push(
            text(words)
                .size(TS.caption)
                .color(ti(tokens.warning))
                .boxed(),
        );
    }
    body.push(
        row![
            dialog_button(
                t!(i18n, ids::BOM_COMPUTED_INSERT_FIELD),
                DialogButtonKind::Secondary,
                Some(msg(BomColumnSetMsg::FieldListToggled)),
                tokens,
            ),
            text(t!(i18n, ids::BOM_COMPUTED_HINT))
                .size(TS.caption)
                .color(r.ink4)
                .width(Length::Fill),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .boxed(),
    );
    if form.fields_open {
        body.push(field_list(form, i18n, tokens));
    }
    if let Some(preview) = preview_box(form, i18n, tokens) {
        body.push(preview);
    }
    let can_submit =
        problem.is_none() && !form.expression.trim().is_empty() && form.preview.refused.is_none();
    let submit = if editing {
        ids::BOM_COMPUTED_SUBMIT_SAVE
    } else {
        ids::BOM_COMPUTED_SUBMIT_ADD
    };
    body.push(
        row![
            Space::new().width(Length::Fill),
            dialog_button(
                t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                DialogButtonKind::Cancel,
                Some(msg(BomColumnSetMsg::FormCancelled)),
                tokens,
            ),
            dialog_button(
                t!(i18n, submit),
                DialogButtonKind::Primary,
                can_submit.then_some(msg(BomColumnSetMsg::FormSubmitted)),
                tokens,
            ),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center)
        .boxed(),
    );
    let edge = ti(tokens.accent);
    container(Column::with_children(body).spacing(SP.m))
        .padding(FORM_PAD)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(r.raised)),
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A form row: the key, then its field.
fn field_row<'a>(
    key: Localized,
    field: Element<'a, Message>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    row![
        text(key)
            .size(TS.body)
            .color(resolve(tokens).ink3)
            .width(FORM_KEY_W),
        field,
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center)
    .boxed()
}

/// Why the name is refused, in words. A blank name says so only once an
/// expression is typed, so an empty form opens quiet.
fn name_words(
    problem: Option<&NameProblem>,
    form: &ComputedForm,
    i18n: &I18n,
) -> Option<Localized> {
    match problem? {
        NameProblem::Blank if form.expression.trim().is_empty() => None,
        NameProblem::Blank => Some(t!(i18n, ids::BOM_COMPUTED_NAME_BLANK)),
        NameProblem::Taken => Some(t!(
            i18n,
            ids::BOM_COMPUTED_NAME_TAKEN,
            "name" => form.name.trim().to_string()
        )),
    }
}

/// The Insert field list: each field an expression reads, in braces as it
/// is written, with the first line's value; a click adds it to the
/// expression (#3463).
fn field_list<'a>(
    form: &'a ComputedForm,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let hover = ti(tokens.hover);
    let mut rows: Vec<Element<'a, Message>> = vec![
        text(t!(i18n, ids::BOM_COMPUTED_FIELDS))
            .size(TS.caption)
            .color(r.ink4)
            .boxed(),
    ];
    for (name, value) in &form.fields {
        let line = row![
            text(UserText::new(format!("{{{name}}}")))
                .size(TS.body)
                .font(super::super::graphite::mono())
                .color(ink)
                .width(Length::Fill),
            text(UserText::new(value.clone()))
                .size(TS.caption)
                .color(r.ink4),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center);
        rows.push(
            button(line)
                .on_press(msg(BomColumnSetMsg::FieldInserted(name.clone())))
                .padding([2.0, SP.s])
                .width(Length::Fill)
                .style(move |_: &Theme, status: button::Status| button::Style {
                    background: matches!(status, button::Status::Hovered)
                        .then_some(Background::Color(hover)),
                    text_color: ink,
                    border: Border {
                        radius: Radii::GRAPHITE.small.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .boxed(),
        );
    }
    let edge = ti(tokens.border);
    container(Column::with_children(rows))
        .padding(SP.xs)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(r.raised)),
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The preview: the first line's cell, then each line that cannot be worked
/// out with the reason and an em dash, as its cell exports empty. The
/// reason alone for an expression that does not parse; nothing while the
/// expression is blank.
fn preview_box<'a>(
    form: &ComputedForm,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Option<Element<'a, Message>> {
    if form.expression.trim().is_empty() {
        return None;
    }
    let r = resolve(tokens);
    let warn = ti(tokens.warning);
    let mut lines: Vec<Element<'a, Message>> = Vec::new();
    if let Some(why) = &form.preview.refused {
        lines.push(
            text(UserText::new(why.clone()))
                .size(TS.caption)
                .color(warn)
                .boxed(),
        );
    } else {
        match &form.preview.first {
            Some((designators, cell)) => {
                let caption = t!(
                    i18n,
                    ids::BOM_COMPUTED_PREVIEW,
                    "line" => 1,
                    "designators" => designators.join(", ")
                );
                lines.push(preview_line(
                    caption,
                    cell_words(cell, i18n),
                    r.ink4,
                    tokens,
                ));
            }
            None => lines.push(
                text(t!(i18n, ids::BOM_COMPUTED_NO_LINE))
                    .size(TS.caption)
                    .color(r.ink4)
                    .boxed(),
            ),
        }
        for failure in &form.preview.failures {
            let caption = t!(
                i18n,
                ids::BOM_COMPUTED_FAILED_LINE,
                "line" => failure.line,
                "designators" => failure.references.join(", "),
                "why" => failure.error.clone()
            );
            let empty = t!(i18n, ids::BOM_COMPUTED_NO_VALUE).into();
            lines.push(preview_line(caption, empty, warn, tokens));
        }
    }
    Some(
        container(Column::with_children(lines).spacing(SP.xs))
            .padding([6.0, 8.0])
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(r.sunken)),
                border: Border {
                    radius: Radii::GRAPHITE.small.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .boxed(),
    )
}

/// One preview line: its caption in `ink`, then the cell in mono.
fn preview_line<'a>(
    caption: Localized,
    cell: signex_widgets::Label<'static>,
    ink: Color,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    row![
        text(caption)
            .size(TS.caption)
            .color(ink)
            .width(Length::Fill),
        text(cell)
            .size(TS.body)
            .font(super::super::graphite::mono())
            .color(ti(tokens.text)),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center)
    .boxed()
}

/// A preview cell in the dialog's words: the result, "Members differ", or
/// the em dash of a cell that exports empty.
fn cell_words(cell: &ComputedCell, i18n: &I18n) -> signex_widgets::Label<'static> {
    match cell {
        ComputedCell::Value { text } => UserText::new(text.clone()).into(),
        ComputedCell::Differs => t!(i18n, ids::BOM_COMPUTED_DIFFERS).into(),
        ComputedCell::Error { .. } => t!(i18n, ids::BOM_COMPUTED_NO_VALUE).into(),
    }
}
