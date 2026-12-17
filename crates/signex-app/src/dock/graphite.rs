//! Graphite dock chrome that is not a panel: the rail, its tabs and the
//! floating card. The title bar, tab strip and icon buttons are `kit::panel`.
//! The faces are built in [`crate::kit::chrome_faces::dock_faces`].

use iced::widget::{button, container};
use iced::{Color, Theme};
use signex_types::theme::ThemeTokens;

use super::types::PanelPosition;
use crate::kit::bar_faces;
use crate::kit::chrome_faces::dock_faces::{self, Edge};
use crate::styles::tokens::{hover_overlay, resolve};
use crate::styles::{ChromeMetrics, Radii, floating_shadow, ti};

/// Height of the title bar and of the tab strip (`kit::panel` draws both).
pub(super) const TITLE_H: f32 = ChromeMetrics::DEFAULT.dock_title;
pub(super) const TAB_STRIP_H: f32 = ChromeMetrics::DEFAULT.dock_tab_strip;
/// Collapsed rail width.
pub(super) const RAIL_W: f32 = ChromeMetrics::DEFAULT.rail;

/// The edge of a rail on `position` that faces the canvas.
fn inner_edge(position: PanelPosition) -> Edge {
    match position {
        PanelPosition::Left => Edge::Right,
        PanelPosition::Right => Edge::Left,
        PanelPosition::Bottom => Edge::Top,
    }
}

/// Collapsed rail strip: `panel` fill and a hairline on the inner edge.
pub(super) fn rail(
    tokens: &ThemeTokens,
    position: PanelPosition,
) -> impl Fn(&Theme) -> container::Style + 'static {
    dock_faces::ruled_fill(ti(tokens.panel_bg), ti(tokens.border), inner_edge(position))
}

/// Rail tab: the active one shows the accent on the edge facing the canvas.
pub(super) fn rail_tab(
    tokens: &ThemeTokens,
    position: PanelPosition,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    dock_faces::accent_rail_tab(
        hover_overlay(tokens),
        ti(tokens.accent),
        resolve(tokens).selected,
        inner_edge(position),
        is_active,
    )
}

/// Floating panel: one card (radius 10, hairline, themed shadow).
pub(super) fn floating_card(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    bar_faces::popover(
        ti(tokens.panel_bg),
        ti(tokens.text),
        ti(tokens.border),
        (Radii::GRAPHITE.card, floating_shadow(tokens)),
    )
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
