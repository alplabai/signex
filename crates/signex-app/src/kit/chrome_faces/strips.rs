//! The container and button faces of the app shell: the dock regions, the
//! toolbar and status strips, the modal card, the dock tabs and the menu
//! rows. Each takes the theme tokens and returns the style closure.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Shadow, Theme};
use signex_types::theme::ThemeTokens;

use crate::styles::radii::Radii;
use crate::styles::{MODAL_CORNER_RADIUS, floating_shadow, is_dialog_window, ti, tokens};

/// A signex-types colour as an iced colour (8-bit channels, 0..=1 alpha).
#[inline]
pub fn theme_color(c: signex_types::theme::Color) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a as f32 / 255.0)
}

/// Panel region (left/right/bottom docks).
pub fn panel_region(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.panel_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 1.0,
            radius: 0.0.into(),
            color: border,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// 1 px divider between two strips of chrome.
pub fn chrome_separator(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let border = ti(tokens.border);
    move |_| container::Style {
        background: Some(Background::Color(border)),
        ..container::Style::default()
    }
}

/// Toolbar / menu bar strip.
pub fn toolbar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.toolbar_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 0.0,
            radius: 0.0.into(),
            color: border,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Modal header strip: the toolbar fill with the top corners rounded to the
/// modal's radius (a clip is to the rectangle, not the rounded path).
pub fn modal_header_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.toolbar_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |theme| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 0.0,
            radius: if is_dialog_window(theme) {
                iced::border::Radius::default()
            } else {
                iced::border::Radius::default()
                    .top_left(MODAL_CORNER_RADIUS)
                    .top_right(MODAL_CORNER_RADIUS)
            },
            color: border,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Modal footer strip: [`modal_header_strip`] for the bottom of a modal.
pub fn modal_footer_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.toolbar_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |theme| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 0.0,
            radius: if is_dialog_window(theme) {
                iced::border::Radius::default()
            } else {
                iced::border::Radius::default()
                    .bottom_left(MODAL_CORNER_RADIUS)
                    .bottom_right(MODAL_CORNER_RADIUS)
            },
            color: border,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Active Bar strip (centered toolbar above the canvas).
pub fn active_bar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.statusbar_bg);
    let shadow = floating_shadow(tokens);
    move |_| container::Style {
        background: Some(bg.into()),
        shadow,
        ..container::Style::default()
    }
}

/// Status bar at the bottom: a 1 px line along its top edge only.
pub fn status_bar(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.statusbar_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 0.0,
            radius: 0.0.into(),
            color: border,
            top: iced::border::Side::default().width(1.0),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Tab bar background (dock region header).
pub fn tab_bar_strip(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.toolbar_bg);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 1.0,
            radius: 0.0.into(),
            color: border,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Resize handle between panels (thin draggable border).
pub fn resize_handle(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.border);
    move |_| container::Style {
        background: Some(bg.into()),
        ..container::Style::default()
    }
}

/// Panel content area (inside the dock).
pub fn panel_content(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.panel_bg);
    let text = ti(tokens.text);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border::default(),
        ..container::Style::default()
    }
}

/// Context menu / popup container (right-click menu, panel list).
pub fn context_menu(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.paper);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    let shadow = floating_shadow(tokens);
    move |_| container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 1.0,
            radius: 4.0.into(),
            color: border,
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A dialog's surface: the rounded, bordered, shadowed card in the main
/// window, and a flat fill of the same colour inside its own OS window.
pub fn modal_card(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let bg = ti(tokens.paper);
    let text = ti(tokens.text);
    let border = ti(tokens.border);
    let radius = Radii::GRAPHITE.dialog;
    let shadow = floating_shadow(tokens);
    move |theme| {
        if is_dialog_window(theme) {
            return container::Style {
                background: Some(bg.into()),
                text_color: Some(text),
                ..container::Style::default()
            };
        }
        card_style(bg, text, border, shadow, radius)
    }
}

fn card_style(
    bg: Color,
    text: Color,
    border: Color,
    shadow: Shadow,
    radius: f32,
) -> container::Style {
    container::Style {
        background: Some(bg.into()),
        text_color: Some(text),
        border: Border {
            width: 1.0,
            radius: radius.into(),
            color: border,
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// The dock region a dragged floating panel would dock into if released now:
/// `accent-soft` fill, a 2 px accent border, card corners.
pub fn dock_zone_highlight(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let accent = ti(tokens.accent);
    // A dock drop zone keeps the copper wash (#3245 ruling 3).
    // ast-grep-ignore: no-copper-wash
    let soft = tokens::resolve(tokens).accent_soft;
    move |_| container::Style {
        background: Some(Background::Color(soft)),
        border: Border {
            width: 2.0,
            radius: Radii::GRAPHITE.card.into(),
            color: accent,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A dock tab: the hover fill when active, a fainter one otherwise, a thin
/// border on all sides so adjacent tabs have a divider between them.
pub fn dock_tab_container(
    tokens: &ThemeTokens,
    is_active: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let tab_active = ti(tokens.hover);
    let border_c = ti(tokens.border);
    let inactive_fill = Color {
        a: tab_active.a * 0.35,
        ..tab_active
    };
    move |_: &Theme| container::Style {
        background: Some(Background::Color(if is_active {
            tab_active
        } else {
            inactive_fill
        })),
        border: Border {
            width: 1.0,
            radius: 0.0.into(),
            color: border_c,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Rail tab button (collapsed dock), rounded corners.
pub fn rail_tab(
    tokens: &ThemeTokens,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let tab_active = ti(tokens.hover);
    let border = ti(tokens.border);
    move |_: &Theme, status: button::Status| {
        let bg = match (is_active, status) {
            (true, _) => Some(Background::Color(tab_active)),
            (false, button::Status::Hovered) => Some(Background::Color(tab_active)),
            _ => None,
        };
        button::Style {
            background: bg,
            border: Border {
                width: 1.0,
                radius: 3.0.into(),
                color: border,
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Menu item / popup list button: a full-width hover highlight.
pub fn menu_item(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let hover = ti(tokens.hover);
    let text = ti(tokens.text);
    move |_: &Theme, status: button::Status| {
        let bg = match status {
            button::Status::Hovered => Some(Background::Color(hover)),
            _ => None,
        };
        button::Style {
            background: bg,
            border: Border::default(),
            text_color: text,
            ..button::Style::default()
        }
    }
}

/// A container style with a 1 px hairline in `rule` on its lower edge only.
pub fn bottom_rule(rule: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| {
        let mut border = Border {
            color: rule,
            ..Border::default()
        };
        border.bottom = iced::border::Side::default().width(1.0);
        container::Style {
            border,
            ..container::Style::default()
        }
    }
}

/// `base`, with its edge colour swapped for `edge` while `flagged` (an
/// invalid field draws its frame in the error colour).
pub fn edged(
    base: impl Fn(&Theme) -> container::Style + 'static,
    flagged: bool,
    edge: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let mut style = base(theme);
        if flagged {
            style.border.color = edge;
        }
        style
    }
}

/// `base`, and while `hit` its edge in `edge` and its text in `ink` (a key
/// cap that matches the filter).
pub fn marked(
    base: impl Fn(&Theme) -> container::Style + 'static,
    hit: bool,
    edge: Color,
    ink: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let mut style = base(theme);
        if hit {
            style.border.color = edge;
            style.text_color = Some(ink);
        }
        style
    }
}

/// A dialog's footer band: `fill` under a 1 px `rule` along its top edge.
/// In the main window its lower corners follow the card's (`corner`); in a
/// dialog's own window it is flat.
pub fn band_footer_face(
    fill: Color,
    rule: Color,
    corner: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let radius = if is_dialog_window(theme) {
            iced::border::Radius::default()
        } else {
            iced::border::Radius::default()
                .bottom_left(corner)
                .bottom_right(corner)
        };
        let mut border = Border {
            color: rule,
            radius,
            ..Border::default()
        };
        border.top = iced::border::Side::default().width(1.0);
        container::Style {
            background: Some(Background::Color(fill)),
            border,
            ..container::Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// A bottom rule draws its line on the lower edge only.
    #[test]
    fn a_bottom_rule_is_on_the_lower_edge_only() {
        let s = bottom_rule(Color::WHITE)(&Theme::Dark);
        assert_eq!(s.border.bottom.width, 1.0);
        assert_eq!(s.border.top.width, 0.0);
        assert_eq!(s.background, None);
    }

    /// An edged face swaps only its edge colour, and only when flagged.
    #[test]
    fn an_edged_face_swaps_only_the_edge() {
        let base = |_: &Theme| container::Style::default();
        let on = edged(base, true, Color::WHITE)(&Theme::Dark);
        assert_eq!(on.border.color, Color::WHITE);
        assert_eq!(on.text_color, None);
        let off = edged(base, false, Color::WHITE)(&Theme::Dark);
        assert_eq!(off.border.color, Border::default().color);
    }

    /// A marked face changes only when it is a hit.
    #[test]
    fn a_marked_face_changes_only_on_a_hit() {
        let base = |_: &Theme| container::Style::default();
        let on = marked(base, true, Color::WHITE, Color::BLACK)(&Theme::Dark);
        assert_eq!(on.border.color, Color::WHITE);
        assert_eq!(on.text_color, Some(Color::BLACK));
        let off = marked(base, false, Color::WHITE, Color::BLACK)(&Theme::Dark);
        assert_eq!(off.text_color, None);
    }

    /// The footer band rounds its lower corners in the main window only.
    #[test]
    fn the_footer_band_is_flat_in_a_dialog_window() {
        let face = band_footer_face(Color::BLACK, Color::WHITE, 8.0);
        let main = face(&Theme::Dark);
        assert_eq!(main.border.radius.bottom_left, 8.0);
        assert_eq!(main.border.top.width, 1.0);
        let window = crate::styles::dialog_window_theme(&Theme::Dark, Color::BLACK);
        assert_eq!(face(&window).border.radius.bottom_left, 0.0);
    }

    /// The status bar draws a line on its top edge only.
    #[test]
    fn the_status_bar_has_a_top_rule_only() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let s = status_bar(&t)(&Theme::Dark);
        assert_eq!(s.border.width, 0.0);
        assert_eq!(s.border.top.width, 1.0);
    }

    /// The modal card is flat inside a dialog's own window.
    #[test]
    fn the_modal_card_is_flat_in_a_dialog_window() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let theme = crate::styles::dialog_window_theme(&Theme::Dark, Color::BLACK);
        let s = modal_card(&t)(&theme);
        assert_eq!(s.border.width, 0.0);
        let main = modal_card(&t)(&Theme::Dark);
        assert_eq!(main.border.width, 1.0);
    }

    /// An inactive dock tab is a fainter fill than the active one.
    #[test]
    fn an_inactive_dock_tab_is_fainter() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let on = dock_tab_container(&t, true)(&Theme::Dark);
        let off = dock_tab_container(&t, false)(&Theme::Dark);
        let alpha = |s: &container::Style| match s.background {
            Some(Background::Color(c)) => c.a,
            _ => 0.0,
        };
        assert!(alpha(&off) <= alpha(&on));
    }
}
