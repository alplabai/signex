//! The 3D view's floating toolbar (mockup rows 109 and 175), at the top centre of the
//! view: the "3D View" title; 2D | 3D with the cube; Top, Angled, Front, Side,
//! Back, Reset and Fit; Flip; Explode as an inline slider with the button of
//! its two tick boxes; the lighting preset; the screenshot button and its
//! menu chevron. A tinted button is the active viewpoint, a flipped board,
//! an explode in use or an open popover. The Explode popover and the
//! screenshot menu hang under their own buttons. Bottom, Left, Right and
//! Angled stay in the View menu and the palette (D18, Caner 2026-12-03).

use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::button::{Status, Style as ButtonStyle};
use iced::widget::text::Wrapping;
use iced::widget::{Space, container, mouse_area, row, slider};
use iced::{Alignment, Background, Border, Element, Font, Length, Padding, Theme, Widget as _};
use signex_gfx::camera3d::{ViewPreset, ViewSide};
use signex_i18n::{I18n, Localized, MessageId, Translatable, ids, t};
use signex_widgets::active_bar_dropdown::tooltip_style;
use signex_widgets::{button, text, theme_ext, tooltip};

use iced_aw::DropDown;
use iced_aw::drop_down::Alignment as DropAlignment;

use super::icons::{Icon, icon};
use super::overlays::{explode_popover, shot_menu};
use super::{
    Board3dKeys, Look, M, TS, backdrop_fill, card_style, event, lighting_name, preset_name, shadow,
};
use crate::app::state::Board3dSession;
use crate::app::{Board3dMsg, Message};
use crate::styles::{Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// The viewpoint buttons, in the mockup's order (D18, Caner 2026-12-03):
/// Side looks from the right edge; Iso reads Angled (Caner, 2026-12-01).
/// Bottom and Left are the View menu's and the palette's.
const TOOLBAR_PRESETS: [ViewPreset; 5] = [
    ViewPreset::Top,
    ViewPreset::Iso,
    ViewPreset::Front,
    ViewPreset::Right,
    ViewPreset::Back,
];

/// What a viewpoint button reads: the right edge is "Side" on the bar.
fn button_name(preset: ViewPreset) -> MessageId {
    match preset {
        ViewPreset::Right => ids::PCB_3D_SIDE,
        other => preset_name(other),
    }
}

/// The toolbar of `session`'s view; its tooltips and the screenshot menu
/// name the `keys` bound to Flip, the lighting and the copy.
pub(super) fn toolbar<'a>(
    i18n: &I18n,
    session: &Board3dSession,
    keys: &Board3dKeys,
    look: &Look,
) -> Element<'a, Message> {
    let active = session.active_preset;
    let preset = |p: ViewPreset| {
        let on = active == Some(p);
        let button = tool_button(
            label(t!(i18n, button_name(p)), on, look),
            on,
            Board3dMsg::PresetPicked(p),
            look,
        );
        if p == ViewPreset::Right {
            with_tip(button, t!(i18n, ids::PCB_3D_SIDE_TOOLTIP), look)
        } else {
            button
        }
    };
    let presets = row(TOOLBAR_PRESETS.iter().map(|p| preset(*p))).spacing(M.bar_gap);
    let reset = tool_button(
        icon(Icon::Reset, M.icon, look.ink2).boxed(),
        false,
        Board3dMsg::ResetRequested,
        look,
    );
    let fit = tool_button(
        icon(Icon::Fit, M.icon, look.ink2).boxed(),
        false,
        Board3dMsg::FitRequested,
        look,
    );
    // The title stays (Caner, 2026-11-20).
    let title = container(
        text(t!(i18n, ids::PCB_3D_TITLE))
            .size(TS.body)
            .color(look.text)
            .wrapping(Wrapping::None),
    )
    .padding(Padding::from([0.0, M.button_pad]));
    let bar = row![
        title,
        separator(look),
        mode_switch(i18n, look),
        separator(look),
        presets,
        with_tip(reset, t!(i18n, ids::PCB_3D_RESET), look),
        with_tip(fit, t!(i18n, ids::PCB_3D_FIT), look),
        separator(look),
        flip_button(i18n, session, &keys.flip, look),
        explode_control(i18n, session, look),
        separator(look),
        lighting_button(i18n, session, &keys.lighting, look),
        separator(look),
        screenshot_buttons(i18n, session, &keys.copy, look),
    ]
    .spacing(M.bar_gap)
    .align_y(Alignment::Center);
    let card = container(bar).padding(M.bar_pad).style(card_style(
        look,
        Radii::GRAPHITE.button,
        shadow(look, M.bar_shadow),
    ));
    // Presses on the card's padding stay off the scene under it.
    mouse_area(card)
        .interaction(iced::mouse::Interaction::Idle)
        .boxed()
}

/// 2D | 3D (mockup row 175): the 3D segment, with the cube icon, is the one
/// shown; 2D leaves the view.
fn mode_switch<'a>(i18n: &I18n, look: &Look) -> Element<'a, Message> {
    let flat = tool_button_with(
        label(t!(i18n, ids::PCB_3D_FLAT), false, look),
        false,
        event(Board3dMsg::LeaveRequested),
        look,
    );
    let solid = tool_button_with(
        icon_label(Icon::Cube, t!(i18n, ids::PCB_3D_SOLID), true, look),
        true,
        Message::noop(),
        look,
    );
    row![flat, solid].align_y(Alignment::Center).boxed()
}

/// Flip: reads Bottom and is tinted while the bottom shows; its tooltip
/// names `key`.
fn flip_button<'a>(
    i18n: &I18n,
    session: &Board3dSession,
    key: &str,
    look: &Look,
) -> Element<'a, Message> {
    let flipped = session.side == ViewSide::Bottom;
    let (name, tip) = if flipped {
        (ids::PCB_3D_FLIPPED, ids::PCB_3D_FLIP_BACK_TOOLTIP)
    } else {
        (ids::PCB_3D_FLIP, ids::PCB_3D_FLIP_TOOLTIP)
    };
    let content = icon_label(Icon::Flip, t!(i18n, name), flipped, look);
    let button = tool_button(content, flipped, Board3dMsg::FlipRequested, look);
    with_tip(button, keyed_tip(i18n, tip, key), look)
}

/// `tip` with `key` after it, as the mockup writes "Flip board (F)"; `tip`
/// alone when the command has no key.
fn keyed_tip(i18n: &I18n, tip: MessageId, key: &str) -> Localized {
    if key.is_empty() {
        return t!(i18n, tip);
    }
    t!(i18n, ids::PCB_3D_TOOLTIP_KEYED, "tip" => Translatable::new(tip), "key" => key)
}

/// Explode, inline: the slider from assembled to layers apart (every
/// whole percent, as the popover's slider was) with its readout, and the
/// button of the two tick boxes, which is tinted while its popover is open
/// or the board stands apart.
fn explode_control<'a>(i18n: &I18n, session: &Board3dSession, look: &Look) -> Element<'a, Message> {
    let on = session.explode_open || !session.explode.is_assembled();
    let ink = if on { look.r.selected_ink } else { look.ink2 };
    let tip = if session.explode_open {
        ids::PCB_3D_EXPLODE_CLOSE
    } else {
        ids::PCB_3D_EXPLODE_OPTIONS_TOOLTIP
    };
    let content = row![
        icon(Icon::Explode, M.icon, ink),
        signex_widgets::chevron::chevron(true, chevron_font(), ink),
    ]
    .spacing(M.button_gap)
    .align_y(Alignment::Center)
    .boxed();
    let button = tool_button(content, on, Board3dMsg::ExplodePopoverToggled, look);
    let button = with_tip(button, t!(i18n, tip), look);
    let popover = explode_popover(i18n, session, look);
    let button = anchored(button, popover, session.explode_open);
    let percent = explode_percent(session);
    let value = u8::try_from(percent.min(100)).unwrap_or(100);
    let amount = slider(0..=100u8, value, |p| {
        event(Board3dMsg::ExplodeAmountChanged(p))
    })
    .width(M.explode_slider)
    .boxed();
    let amount = with_tip(amount, t!(i18n, ids::PCB_3D_EXPLODE_SLIDER_TOOLTIP), look);
    let readout = container(
        text(t!(i18n, ids::PCB_3D_EXPLODE_READOUT, "percent" => percent))
            .size(TS.body)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .width(M.explode_readout)
    .align_x(Horizontal::Right);
    row![button, amount, readout]
        .spacing(M.button_gap)
        .align_y(Alignment::Center)
        .boxed()
}

/// `popover` hanging under `button` while `open`, centred on it. Esc
/// closes it through the app's Esc rung (`board_3d_popover_escape`).
fn anchored<'a>(
    button: Element<'a, Message>,
    popover: Element<'a, Message>,
    open: bool,
) -> Element<'a, Message> {
    DropDown::new(button, popover, open)
        .width(Length::Shrink)
        .alignment(DropAlignment::Bottom)
        .offset(M.popover_gap + M.bar_pad)
        .boxed()
}

/// The explode amount in whole percent.
pub(super) fn explode_percent(session: &Board3dSession) -> u32 {
    (session.explode.amount.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// The lighting preset: its swatch, its name and a chevron; a click moves
/// to the next one. Tinted while its toast shows; its tooltip names `key`.
fn lighting_button<'a>(
    i18n: &I18n,
    session: &Board3dSession,
    key: &str,
    look: &Look,
) -> Element<'a, Message> {
    let on = session.lighting_toast.is_some();
    let ink = if on { look.r.selected_ink } else { look.ink2 };
    let content = row![
        swatch(session.lighting, M.swatch, 1.0, look),
        label(t!(i18n, lighting_name(session.lighting)), on, look),
        signex_widgets::chevron::chevron(false, chevron_font(), ink),
    ]
    .spacing(M.button_gap)
    .align_y(Alignment::Center)
    .boxed();
    let button = tool_button(content, on, Board3dMsg::LightingCycled, look);
    let tip = keyed_tip(i18n, ids::PCB_3D_LIGHTING_TOOLTIP, key);
    with_tip(button, tip, look)
}

/// The screenshot button (a click copies) and its menu chevron; `copy_key`
/// is the copy command's key, named in the tooltip and on the menu's Copy
/// row (mockup row 175), empty when unbound.
fn screenshot_buttons<'a>(
    i18n: &I18n,
    session: &Board3dSession,
    copy_key: &str,
    look: &Look,
) -> Element<'a, Message> {
    let copy = tool_button(
        icon(Icon::Camera, M.icon, look.ink2).boxed(),
        false,
        Board3dMsg::ScreenshotCopyRequested,
        look,
    );
    let open = session.shot_menu_open;
    let ink = if open { look.r.selected_ink } else { look.ink2 };
    let menu = tool_button(
        signex_widgets::chevron::chevron(true, chevron_font(), ink).boxed(),
        open,
        Board3dMsg::ScreenshotMenuToggled,
        look,
    );
    let shots = shot_menu(i18n, copy_key, session.shot_transparent, look);
    let menu = anchored(menu, shots, open);
    let tip = keyed_tip(i18n, ids::PCB_3D_SHOT_TOOLTIP, copy_key);
    row![with_tip(copy, tip, look), menu]
        .align_y(Alignment::Center)
        .boxed()
}

/// The font size whose chevron box is the mockup's 12 px glyph.
fn chevron_font() -> f32 {
    M.chevron / signex_widgets::chevron::SIDE_EM
}

/// A lighting swatch: the preset's backdrop in a circle of `size` px, at
/// `alpha`.
pub(super) fn swatch<'a>(
    preset: signex_gfx::camera3d::LightingPreset,
    size: f32,
    alpha: f32,
    look: &Look,
) -> Element<'a, Message> {
    let fill = backdrop_fill(preset, alpha);
    let line = look.r.line_strong.scale_alpha(alpha);
    container(Space::new())
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(fill),
            border: Border {
                width: theme_ext::HAIRLINE,
                color: line,
                radius: (size / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A button label: the button's ink, medium weight while it is on.
fn label<'a>(text_: Localized, on: bool, look: &Look) -> Element<'a, Message> {
    let ink = if on { look.r.selected_ink } else { look.ink2 };
    let mut label = text(text_)
        .size(TS.body)
        .color(ink)
        .wrapping(Wrapping::None);
    if on {
        label = label.font(Font {
            weight: Weight::Medium,
            ..signex_widgets::ui_font::regular()
        });
    }
    label.boxed()
}

/// An icon and a label, in the button's ink.
fn icon_label<'a>(glyph: Icon, name: Localized, on: bool, look: &Look) -> Element<'a, Message> {
    let ink = if on { look.r.selected_ink } else { look.ink2 };
    row![icon(glyph, M.icon, ink), label(name, on, look)]
        .spacing(M.button_gap)
        .align_y(Alignment::Center)
        .boxed()
}

/// One toolbar button around `content`: no fill at rest, the hover wash,
/// the `selected` fill while `on`.
fn tool_button<'a>(
    content: Element<'a, Message>,
    on: bool,
    press: Board3dMsg,
    look: &Look,
) -> Element<'a, Message> {
    tool_button_with(content, on, event(press), look)
}

/// [`tool_button`] sending any `message`.
fn tool_button_with<'a>(
    content: Element<'a, Message>,
    on: bool,
    message: Message,
    look: &Look,
) -> Element<'a, Message> {
    let (fill, hover, ink) = (look.r.selected, look.hover, look.ink2);
    let content = container(content)
        .height(Length::Fill)
        .align_y(Vertical::Center);
    button(content)
        .height(M.button)
        .padding(Padding::from([0.0, M.button_pad]))
        .on_press(message)
        .style(move |_: &Theme, status| ButtonStyle {
            background: if on {
                Some(Background::Color(fill))
            } else {
                matches!(status, Status::Hovered | Status::Pressed)
                    .then_some(Background::Color(hover))
            },
            text_color: ink,
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..ButtonStyle::default()
        })
        .boxed()
}

/// `button` with a hover tip under it.
fn with_tip<'a>(button: Element<'a, Message>, tip: Localized, look: &Look) -> Element<'a, Message> {
    let hint = container(text(tip).size(TS.caption).color(look.text))
        .padding([SP.xs, SP.m])
        .style(tooltip_style(look.r.raised, look.r.line_strong));
    tooltip(button, hint, tooltip::Position::Bottom)
        .gap(SP.xs)
        .boxed()
}

/// A short vertical rule between the toolbar's groups.
fn separator<'a>(look: &Look) -> Element<'a, Message> {
    let line = look.r.line_soft;
    let rule = container(Space::new())
        .width(theme_ext::HAIRLINE)
        .height(M.sep)
        .style(move |_| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        });
    container(rule)
        .padding(Padding::from([0.0, M.sep_margin]))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(tip: Localized) -> String {
        tip.into_string().replace(['\u{2068}', '\u{2069}'], "")
    }

    /// D18 (Caner 2026-12-03): the viewpoint buttons read Top, Angled,
    /// Front, Side, Back; Reset and Fit follow them.
    #[test]
    fn the_viewpoint_buttons_follow_the_mockup() {
        let i18n = I18n::en_us_ref();
        let names: Vec<String> = TOOLBAR_PRESETS
            .iter()
            .map(|p| plain(t!(i18n, button_name(*p))))
            .collect();
        assert_eq!(names, ["Top", "Angled", "Front", "Side", "Back"]);
        assert_eq!(plain(t!(i18n, ids::PCB_3D_SIDE_TOOLTIP)), "Right side");
    }

    /// Every viewpoint the bar dropped is a command of the View menu and
    /// the palette, so none is lost (D18, Caner 2026-12-03).
    #[test]
    fn every_viewpoint_is_on_the_bar_or_a_command() {
        use crate::command::catalog::all_command_ids;

        let ids: Vec<&str> = all_command_ids().collect();
        for preset in ViewPreset::ALL {
            let on_bar = TOOLBAR_PRESETS.contains(&preset);
            let command = match preset {
                ViewPreset::Bottom => "view_board_3d_bottom",
                ViewPreset::Left => "view_board_3d_left",
                ViewPreset::Right => "view_board_3d_right",
                ViewPreset::Iso => "view_board_3d_angled",
                ViewPreset::Top | ViewPreset::Front | ViewPreset::Back => continue,
            };
            assert!(ids.contains(&command), "{preset:?}: {command}");
            // Left and Bottom are off the bar; Right and Iso are on it and
            // also commands.
            assert_eq!(
                on_bar,
                matches!(preset, ViewPreset::Right | ViewPreset::Iso),
                "{preset:?}"
            );
        }
        assert!(ids.contains(&"cycle_board_3d_lighting"));
    }

    /// Mockup row 175: "Flip board (F)", "Next lighting preset (H)" and
    /// "Copy a screenshot (Ctrl+Shift+C)"; a command with no key keeps its
    /// plain tooltip.
    #[test]
    fn a_tooltip_names_its_key_when_the_command_has_one() {
        let i18n = I18n::en_us_ref();
        assert_eq!(
            plain(keyed_tip(i18n, ids::PCB_3D_FLIP_TOOLTIP, "F")),
            "Flip board (F)"
        );
        assert_eq!(
            plain(keyed_tip(i18n, ids::PCB_3D_LIGHTING_TOOLTIP, "H")),
            "Next lighting preset (H)"
        );
        assert_eq!(
            plain(keyed_tip(i18n, ids::PCB_3D_SHOT_TOOLTIP, "Ctrl+Shift+C")),
            "Copy a screenshot (Ctrl+Shift+C)"
        );
        assert_eq!(
            plain(keyed_tip(i18n, ids::PCB_3D_FLIP_TOOLTIP, "")),
            "Flip board"
        );
    }
}
