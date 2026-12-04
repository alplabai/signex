//! The Channel naming section of a repeated sheet symbol and its format
//! menus (#1279): Designators and Local nets each open a menu floating over
//! the dock right under the field, right-aligned to it (#2674), with the
//! preset formats, a Custom format… field checked by `check_format`, and
//! the token help line. A press outside the menu and its field closes it,
//! and so does Esc (`Signex::naming_menu_escape`).
//! The choice is a project setting (`app/compiled_design/naming.rs`).

use iced::widget::{Column, column, container, row};
use iced::{Alignment, Background, Border, Element, Length, Shadow, Theme, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_types::schematic::{ChannelFormatError, ChannelOccurrence};
use signex_widgets::{text, text_input};

use super::super::compiled_design::{NamingTarget, SheetSymbolRepeatView, msg};
use super::super::field_dropdown::FieldDropdown;
use super::super::{PROPERTY_LABEL_WIDTH, PanelContext, PanelMsg};
use crate::app::CompiledDesignMsg;
use crate::app::compiled_design::{DESIGNATOR_PRESETS, NET_PRESETS};
use crate::styles::{Radii, Spacing, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Width of the open menu: 340 px at the 12 px body.
const MENU_W: f32 = TS.body * 340.0 / 12.0;

/// The example the preview line and the menus spell out.
const EXAMPLE_DESIGNATOR: &str = "R5";
const EXAMPLE_NET: &str = "VOUT_3V3";

/// The first channel of a repeat, for the previews.
fn first_channel(view: &SheetSymbolRepeatView) -> ChannelOccurrence {
    view.repeat
        .as_ref()
        .and_then(|r| r.occurrences().into_iter().next())
        .unwrap_or(ChannelOccurrence {
            name: "CH1".to_string(),
            index: 1,
            number: 1,
            of: 1,
        })
}

/// Designators and Local nets fields, the open menu and the live preview.
pub(super) fn naming_section<'a>(
    ctx: &'a PanelContext,
    view: &'a SheetSymbolRepeatView,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let ch = first_channel(view);
    let preview = t!(
        i18n,
        ids::PROPERTIES_SHEET_SYMBOL_NAMING_PREVIEW,
        "designator" => EXAMPLE_DESIGNATOR,
        "channel-designator" => view.naming.designator(EXAMPLE_DESIGNATOR, &ch),
        "net" => EXAMPLE_NET,
        "channel-net" => view.naming.net(EXAMPLE_NET, &ch)
    );
    let mut body: Column<Element<'a, PanelMsg>> = column![].width(Length::Fill);
    if view.is_naming_locked {
        body = body.push(
            container(
                text(t!(i18n, ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE))
                    .size(TS.caption)
                    .color(ti(ctx.tokens.warning)),
            )
            .padding(crate::kit::inset::vertical(SP.xs))
            .boxed(),
        );
    }
    for target in [NamingTarget::Designators, NamingTarget::Nets] {
        body = body.push(format_field(ctx, view, target, &ch));
    }
    body = body.push(
        container(
            text(preview)
                .size(TS.caption)
                .color(resolve(&ctx.tokens).ink3),
        )
        .padding(crate::kit::inset::vertical(SP.xs))
        .boxed(),
    );
    ctx.collapsible(
        "sel_child_sheet_channel_naming",
        ids::PROPERTIES_SHEET_SYMBOL_CHANNEL_NAMING,
        &ctx.collapsed_sections,
        move || body,
    )
    .boxed()
}

/// A dropdown field showing the format in mono; it opens its menu, which
/// floats under it while open.
fn format_field<'a>(
    ctx: &'a PanelContext,
    view: &'a SheetSymbolRepeatView,
    target: NamingTarget,
    ch: &ChannelOccurrence,
) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let res = resolve(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let format = match target {
        NamingTarget::Designators => view.naming.designator_format.as_str(),
        NamingTarget::Nets => view.naming.net_format.as_str(),
    };
    let is_open = view.menu.target == Some(target);
    let look = format_field_look(tokens, is_open);
    let field = signex_widgets::button(
        row![
            text(UserText::new(format))
                .size(TS.body)
                .font(mono)
                .width(Length::Fill)
                .wrapping(iced::widget::text::Wrapping::None),
            signex_widgets::chevron::chevron(is_open, TS.body, res.ink3),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([SP.xs, SP.s])
    .on_press(msg(CompiledDesignMsg::NamingMenuToggled(target)))
    .style(move |_: &Theme, _| look);
    let field: Element<'a, PanelMsg> = if is_open {
        FieldDropdown::new(field.boxed(), menu(ctx, view, target, ch), SP.xs)
            .on_outside_press(msg(CompiledDesignMsg::NamingMenuClosed))
            .boxed()
    } else {
        field.boxed()
    };
    container(
        row![
            text(t!(
                ctx.i18n,
                super::child_sheet_repeat::target_label(target)
            ))
            .size(TS.body)
            .color(res.ink3)
            .width(PROPERTY_LABEL_WIDTH),
            field,
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center),
    )
    .padding(crate::kit::inset::vertical(SP.s))
    .width(Length::Fill)
    .boxed()
}

/// The face of a format field: the field fill, the text ink on it (the
/// button default is black, unreadable on the dark field, #2846) and an
/// accent edge while its menu is open.
fn format_field_look(
    tokens: &signex_types::theme::ThemeTokens,
    is_open: bool,
) -> iced::widget::button::Style {
    let res = resolve(tokens);
    let edge = if is_open {
        ti(tokens.accent)
    } else {
        res.line_soft
    };
    iced::widget::button::Style {
        background: Some(Background::Color(res.field)),
        text_color: ti(tokens.text),
        border: Border {
            color: edge,
            width: 1.0,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    }
}

/// The open menu: title, a radio row per preset with its example, Custom
/// format… and the token help line, as the card `FieldDropdown` floats.
fn menu<'a>(
    ctx: &'a PanelContext,
    view: &'a SheetSymbolRepeatView,
    target: NamingTarget,
    ch: &ChannelOccurrence,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let res = resolve(tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let (presets, current, title, base) = match target {
        NamingTarget::Designators => (
            DESIGNATOR_PRESETS,
            view.naming.designator_format.as_str(),
            ids::PROPERTIES_CHANNEL_NAMING_DESIGNATOR_FORMAT,
            "${Designator}",
        ),
        NamingTarget::Nets => (
            NET_PRESETS,
            view.naming.net_format.as_str(),
            ids::PROPERTIES_CHANNEL_NAMING_NET_FORMAT,
            "${Net}",
        ),
    };
    let mut rows: Column<Element<'a, PanelMsg>> =
        column![text(t!(i18n, title)).size(TS.caption).color(res.ink3)].spacing(SP.xs);
    for preset in presets {
        let example = match target {
            NamingTarget::Designators => view
                .naming_with(target, preset)
                .designator(EXAMPLE_DESIGNATOR, ch),
            NamingTarget::Nets => view.naming_with(target, preset).net(EXAMPLE_NET, ch),
        };
        let mark = if preset == current { "●" } else { "○" };
        rows = rows.push(
            signex_widgets::button(
                row![
                    text(UserText::new(mark))
                        .size(TS.caption)
                        .color(ti(tokens.accent)),
                    text(UserText::new(preset))
                        .size(TS.body)
                        .font(mono)
                        .width(Length::Fill),
                    text(UserText::new(example))
                        .size(TS.caption)
                        .font(mono)
                        .color(res.ink3),
                ]
                .spacing(SP.s)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([SP.xs, SP.s])
            .on_press(msg(CompiledDesignMsg::NamingPicked {
                target,
                format: preset.to_string(),
            }))
            .style(crate::styles::menu_item(tokens))
            .boxed(),
        );
    }
    rows = rows.push(rule(res.line_soft));
    rows = rows.push(
        text_input(
            t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_CUSTOM),
            &view.menu.custom,
        )
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .on_input(|s| msg(CompiledDesignMsg::NamingCustomTyped(s)))
        .on_submit(msg(CompiledDesignMsg::NamingCustomSubmitted))
        .style(super::super::form_look::text_input_style)
        .boxed(),
    );
    if let Some(error) = &view.menu.error {
        rows = rows.push(
            text(format_error(ctx, error))
                .size(TS.caption)
                .color(ti(tokens.error))
                .boxed(),
        );
    }
    rows = rows.push(
        text(t!(
            i18n,
            ids::PROPERTIES_CHANNEL_NAMING_TOKENS,
            "channel" => "${Channel}",
            "index" => "${Index}",
            "alpha" => "${ChannelAlpha}",
            "base" => base,
            "example" => match target {
                NamingTarget::Designators => EXAMPLE_DESIGNATOR,
                NamingTarget::Nets => EXAMPLE_NET,
            }
        ))
        .size(TS.caption)
        .color(res.ink3)
        .boxed(),
    );
    let (fill, edge, shadow) = (res.raised, res.line_soft, res.shadow);
    let card = container(rows)
        .padding(SP.s)
        .width(MENU_W)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: 1.0,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            shadow: Shadow {
                color: shadow,
                blur_radius: SP.m,
                ..Shadow::default()
            },
            ..container::Style::default()
        });
    card.boxed()
}

fn rule<'a>(color: iced::Color) -> Element<'a, PanelMsg> {
    container(iced::widget::Space::new())
        .width(Length::Fill)
        .height(1)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .boxed()
}

/// Why a custom format is refused, from the catalog.
fn format_error(ctx: &PanelContext, error: &ChannelFormatError) -> signex_i18n::Localized {
    let i18n = &*ctx.i18n;
    match error {
        ChannelFormatError::Empty => t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_ERROR_EMPTY),
        ChannelFormatError::Whitespace => {
            t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_ERROR_WHITESPACE)
        }
        ChannelFormatError::Unclosed => t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_ERROR_UNCLOSED),
        ChannelFormatError::UnknownToken(token) => t!(
            i18n,
            ids::PROPERTIES_CHANNEL_NAMING_ERROR_UNKNOWN,
            "token" => token.as_str()
        ),
        ChannelFormatError::NoChannelToken => {
            t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_ERROR_NO_CHANNEL)
        }
        ChannelFormatError::NoBaseToken => t!(i18n, ids::PROPERTIES_CHANNEL_NAMING_ERROR_NO_BASE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::tokens::contrast_ratio;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// #2846, mockup row 151: the Designators and Local nets values read on
    /// their field in both themes, closed and open.
    #[test]
    fn the_format_values_read_on_their_field_in_both_themes() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            for is_open in [false, true] {
                let look = format_field_look(&tokens, is_open);
                let Some(Background::Color(fill)) = look.background else {
                    panic!("{id:?}: the field has a solid fill");
                };
                let ratio = contrast_ratio(look.text_color, fill);
                assert!(ratio >= 4.5, "{id:?} open={is_open}: contrast {ratio}");
            }
        }
    }
}
