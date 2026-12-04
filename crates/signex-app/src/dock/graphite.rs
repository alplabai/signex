//! Graphite dock chrome that is not a panel: the rail, its tabs and the
//! floating card. The title bar, tab strip and icon buttons are `kit::panel`.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Shadow, Theme, border};
use signex_types::theme::ThemeTokens;

use super::types::PanelPosition;
use crate::styles::tokens::{hover_overlay, resolve};
use crate::styles::{ChromeMetrics, Radii, floating_shadow, ti};

/// Height of the title bar and of the tab strip (`kit::panel` draws both).
pub(super) const TITLE_H: f32 = ChromeMetrics::DEFAULT.dock_title;
pub(super) const TAB_STRIP_H: f32 = ChromeMetrics::DEFAULT.dock_tab_strip;
/// Collapsed rail width.
pub(super) const RAIL_W: f32 = ChromeMetrics::DEFAULT.rail;
/// Width of the accent line on the inner edge of the active rail tab.
const RAIL_ACCENT: f32 = 2.0;

fn side(color: Color, width: f32) -> border::Side {
    border::Side::default().color(color).width(width)
}

/// Collapsed rail strip: `panel` fill and a hairline on the inner edge.
pub(super) fn rail(
    tokens: &ThemeTokens,
    position: PanelPosition,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let (bg, line) = (ti(tokens.panel_bg), ti(tokens.border));
    move |_| {
        let mut border = Border::default();
        match position {
            PanelPosition::Left => border.right = side(line, 1.0),
            PanelPosition::Right => border.left = side(line, 1.0),
            PanelPosition::Bottom => border.top = side(line, 1.0),
        }
        container::Style {
            background: Some(Background::Color(bg)),
            border,
            ..container::Style::default()
        }
    }
}

/// Rail tab: the active one shows the accent on the edge facing the canvas.
pub(super) fn rail_tab(
    tokens: &ThemeTokens,
    position: PanelPosition,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let hover = hover_overlay(tokens);
    let accent = ti(tokens.accent);
    let soft = resolve(tokens).selected;
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if is_active {
            Some(Background::Color(soft))
        } else if hovered {
            Some(Background::Color(hover))
        } else {
            None
        };
        let mut border = Border::default();
        if is_active {
            match position {
                PanelPosition::Left => border.right = side(accent, RAIL_ACCENT),
                PanelPosition::Right => border.left = side(accent, RAIL_ACCENT),
                PanelPosition::Bottom => border.top = side(accent, RAIL_ACCENT),
            }
        }
        button::Style {
            background,
            border,
            ..button::Style::default()
        }
    }
}

/// Floating panel: one card (radius 10, hairline, themed shadow).
pub(super) fn floating_card(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (bg, ink, line) = (ti(tokens.panel_bg), ti(tokens.text), ti(tokens.border));
    let shadow: Shadow = floating_shadow(tokens);
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// Side padding of a dock tab label; in a strip too narrow for every tab the
/// wider labels end in an ellipsis (`tab_fit`), the label size never shrinks.
pub(super) const TAB_PAD: f32 = 10.0;

/// The 2 px marker over the active dock tab: the ink (mockup `--sel-ink`),
/// not the copper accent.
pub(super) fn tab_marker(tokens: &ThemeTokens) -> Color {
    ti(tokens.text)
}

/// The count chip after a dock tab label, from the panel's own data: messages
/// logged, ERC diagnostics (a warning tone) and history entries. `None` when
/// the panel has nothing to count.
pub(super) fn tab_badge(
    kind: crate::panels::PanelKind,
    ctx: &crate::panels::PanelContext,
) -> Option<(usize, crate::styles::PillTone)> {
    use crate::panels::PanelKind;
    use crate::styles::PillTone;
    let (count, tone) = match kind {
        PanelKind::Messages => (ctx.diagnostics.len(), PillTone::Neutral),
        PanelKind::Erc => (ctx.erc_diagnostics.len(), PillTone::Warn),
        PanelKind::History => (ctx.history.entries.len(), PillTone::Neutral),
        _ => return None,
    };
    (count > 0).then_some((count, tone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The dock's bar heights are the kit panel's, so the floating card's
    /// body height and the rail's strip height stay equal to what
    /// `kit::panel` draws.
    #[test]
    fn the_dock_bar_heights_are_the_kit_panels() {
        assert_eq!(TITLE_H, crate::kit::metrics::PANEL_TITLE_HEIGHT);
        assert_eq!(TAB_STRIP_H, crate::kit::metrics::PANEL_TABS_HEIGHT);
    }

    /// The active dock tab's marker is the ink in Graphite Light and Dark.
    #[test]
    fn the_active_tab_marker_is_ink_not_accent() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            assert_eq!(tab_marker(&t), ti(t.text), "{id:?}");
            assert_ne!(tab_marker(&t), ti(t.accent), "{id:?}");
        }
    }
}
