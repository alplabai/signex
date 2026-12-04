//! BOM dialog footer — the Template button and its menu (mockup row 218,
//! #3164): the template in use, Load…, Save as… and Reset to the default
//! columns; Load… with unsaved changes asks first.

use super::super::*;
use iced::widget::{Column, Space, container, row};
use iced::{Background, Border, Element, Length, Theme, Widget};
use iced_aw::DropDown;
use iced_aw::drop_down::Alignment as DropAlignment;
use signex_i18n::{I18n, Localized, Translatable, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use crate::app::state::{BomColumnSet, TemplateMenu};
use crate::styles::tokens::resolve;
use crate::styles::{DialogButtonKind, HAIRLINE, Radii, Spacing, TypeScale, dialog_button, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Width of the open menu, as drawn.
const MENU_W: f32 = 224.0;
/// Height of a menu item, as drawn.
const ITEM_H: f32 = 26.0;
/// Gap between the button and the menu above it.
const MENU_GAP: f32 = 4.0;

fn msg(m: BomColumnSetMsg) -> Message {
    Message::BomPreview(BomPreviewMsg::ColumnSet(m))
}

/// The Template button, with its menu above it while open. A press outside
/// the menu closes it.
pub(super) fn template_button<'a>(
    set: &BomColumnSet,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let open = set.template_menu.is_some();
    let ink = ti(tokens.text);
    let edge = if open {
        ti(tokens.accent)
    } else {
        ti(tokens.border)
    };
    let face = row![
        text(t!(i18n, ids::BOM_TEMPLATE)).size(TS.body).color(ink),
        text(t!(i18n, ids::BOM_TEMPLATE_CARET))
            .size(TS.caption)
            .color(r.ink4),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    let toggle = button(face)
        .on_press(msg(BomColumnSetMsg::TemplateMenuToggled))
        .padding([4.0, SP.m])
        .style(move |_: &Theme, status: button::Status| button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered => r.raised,
                _ => r.field,
            })),
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .boxed();
    let menu = match set.template_menu {
        Some(mode) => menu_card(set, mode, i18n, tokens),
        None => Space::new().boxed(),
    };
    DropDown::new(toggle, menu, open)
        .width(Length::Shrink)
        .alignment(DropAlignment::Top)
        .offset(MENU_GAP)
        .on_dismiss(msg(BomColumnSetMsg::TemplateMenuToggled))
        .boxed()
}

/// The name the menu gives the template in use.
pub(super) fn template_in_use(set: &BomColumnSet, i18n: &I18n) -> Localized {
    match &set.template_name {
        Some(name) => t!(i18n, ids::BOM_TEMPLATE_IN_USE, "name" => name.clone()),
        None => t!(
            i18n,
            ids::BOM_TEMPLATE_IN_USE,
            "name" => Translatable::new(ids::BOM_TEMPLATE_DEFAULT)
        ),
    }
}

fn menu_card<'a>(
    set: &BomColumnSet,
    mode: TemplateMenu,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let mut items: Vec<Element<'a, Message>> = vec![
        container(
            text(template_in_use(set, i18n))
                .size(TS.caption)
                .color(r.ink4),
        )
        .padding([2.0, SP.m])
        .boxed(),
    ];
    match mode {
        TemplateMenu::Actions => {
            items.push(item(
                t!(i18n, ids::BOM_TEMPLATE_LOAD),
                BomColumnSetMsg::TemplateLoadChosen,
                ti(tokens.text),
                tokens,
            ));
            items.push(item(
                t!(i18n, ids::BOM_TEMPLATE_SAVE_AS),
                BomColumnSetMsg::TemplateSaveAsChosen,
                ti(tokens.text),
                tokens,
            ));
            let line = r.line_soft;
            items.push(
                container(Space::new())
                    .width(Length::Fill)
                    .height(HAIRLINE)
                    .style(move |_: &Theme| container::Style {
                        background: Some(Background::Color(line)),
                        ..container::Style::default()
                    })
                    .boxed(),
            );
            items.push(item(
                t!(i18n, ids::BOM_TEMPLATE_RESET),
                BomColumnSetMsg::TemplateReset,
                r.ink3,
                tokens,
            ));
        }
        TemplateMenu::ConfirmLoad => {
            items.push(
                container(
                    text(t!(i18n, ids::BOM_TEMPLATE_UNSAVED))
                        .size(TS.caption)
                        .color(ti(tokens.warning)),
                )
                .padding([2.0, SP.m])
                .boxed(),
            );
            items.push(
                row![
                    Space::new().width(Length::Fill),
                    dialog_button(
                        t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                        DialogButtonKind::Cancel,
                        Some(msg(BomColumnSetMsg::TemplateMenuToggled)),
                        tokens,
                    ),
                    dialog_button(
                        t!(i18n, ids::BOM_TEMPLATE_LOAD_ANYWAY),
                        DialogButtonKind::Primary,
                        Some(msg(BomColumnSetMsg::TemplateLoadConfirmed)),
                        tokens,
                    ),
                ]
                .spacing(SP.s)
                .padding([SP.xs, SP.m])
                .boxed(),
            );
        }
    }
    let edge = ti(tokens.border);
    let shadow = r.shadow;
    container(Column::with_children(items).spacing(2.0))
        .padding(SP.xs)
        .width(MENU_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(r.raised)),
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            shadow: iced::Shadow {
                color: shadow,
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        })
        .boxed()
}

/// One menu item: its words in `ink`, a hover fill.
fn item<'a>(
    words: Localized,
    on_press: BomColumnSetMsg,
    ink: iced::Color,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let hover = ti(tokens.hover);
    button(
        container(text(words).size(TS.body).color(ink))
            .height(ITEM_H)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(msg(on_press))
    .padding(crate::kit::inset::horizontal(SP.m))
    .width(Length::Fill)
    .style(move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered).then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .boxed()
}
