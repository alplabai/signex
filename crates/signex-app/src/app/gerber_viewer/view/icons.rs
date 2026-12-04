//! The Gerber Viewer's line icons (mockup rows 193c and 193d): the ruler on
//! Measure, refresh on Compare again, copy and the row's trash. They come
//! from the central registry (`crate::icons`) and are tinted whole with an
//! ink, so the theme the handle is fetched for does not show.

use iced::widget::svg;
use iced::{Color, Element, Theme, Widget as _};
use signex_types::theme::ThemeId;

/// The theme the monochrome glyphs are fetched for; the ink tints them.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteLight;

/// Which icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::gerber_viewer) enum Icon {
    Ruler,
    Refresh,
    Copy,
    Trash,
}

impl Icon {
    fn handle(self) -> svg::Handle {
        match self {
            Icon::Ruler => crate::icons::icon_chrome_ruler(GLYPH_THEME),
            Icon::Refresh => crate::icons::icon_chrome_refresh(GLYPH_THEME),
            Icon::Copy => crate::icons::icon_chrome_copy(GLYPH_THEME),
            Icon::Trash => crate::icons::icon_log_trash(GLYPH_THEME),
        }
    }
}

/// `icon`, `side` pixels square, drawn in `ink`.
pub(in crate::app::gerber_viewer) fn icon<'a, M: 'a>(
    icon: Icon,
    side: f32,
    ink: Color,
) -> Element<'a, M> {
    svg(icon.handle())
        .width(side)
        .height(side)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed()
}
