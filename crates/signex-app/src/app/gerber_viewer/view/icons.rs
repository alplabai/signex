//! The Gerber Viewer's line icons (mockup rows 193, 193c and 193d): the
//! toolbar's folder, flip, drill, net and compare glyphs, the ruler on
//! Measure, refresh on Compare again, copy and the row's trash. Most come
//! from the central registry (`crate::icons`); the toolbar glyphs the
//! registry has no line art for are the mockup's own. Each is tinted whole
//! with an ink, so the theme a handle is fetched for does not show.

use iced::widget::svg;
use iced::{Color, Element};
use signex_types::theme::ThemeId;

use crate::kit::svg_glyph::svg_glyph;

/// The theme the monochrome glyphs are fetched for; the ink tints them.
const GLYPH_THEME: ThemeId = ThemeId::GraphiteLight;

/// The mockup's toolbar glyphs (`i-cmp`, `i-flip`, `i-drill`, `i-net`).
const COMPARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3"><rect x="2" y="3" width="5" height="10" rx="1"/><rect x="9" y="3" width="5" height="10" rx="1"/></svg>"##;
const FLIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linejoin="round"><path d="M8 1.8v12.4" stroke-width="1.2" stroke-dasharray="1.6 1.4"/><path d="M6 4.5L2.5 11.5H6zM10 4.5l3.5 7H10z"/></svg>"##;
const DRILL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="5" fill="none" stroke="#000" stroke-width="1.3"/><circle cx="8" cy="8" r="1.8" fill="#000"/></svg>"##;
const NET: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.3" stroke-linecap="round"><circle cx="8" cy="8" r="2.4"/><path d="M1.8 8h3.8M10.4 8h3.8"/></svg>"##;

/// Which icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::gerber_viewer) enum Icon {
    Ruler,
    Refresh,
    Copy,
    Trash,
    Folder,
    Compare,
    Flip,
    Drill,
    Net,
    Chevron,
}

impl Icon {
    fn handle(self) -> svg::Handle {
        match self {
            Icon::Ruler => crate::icons::icon_chrome_ruler(GLYPH_THEME),
            Icon::Refresh => crate::icons::icon_chrome_refresh(GLYPH_THEME),
            Icon::Copy => crate::icons::icon_chrome_copy(GLYPH_THEME),
            Icon::Trash => crate::icons::icon_log_trash(GLYPH_THEME),
            Icon::Folder => crate::icons::icon_menu_folder(GLYPH_THEME),
            Icon::Chevron => crate::icons::icon_chrome_chevron_down(GLYPH_THEME),
            Icon::Compare => crate::icons::static_glyph(COMPARE),
            Icon::Flip => crate::icons::static_glyph(FLIP),
            Icon::Drill => crate::icons::static_glyph(DRILL),
            Icon::Net => crate::icons::static_glyph(NET),
        }
    }
}

/// `icon`, `side` pixels square, drawn in `ink`.
pub(in crate::app::gerber_viewer) fn icon<'a, M: 'a>(
    icon: Icon,
    side: f32,
    ink: Color,
) -> Element<'a, M> {
    svg_glyph(icon.handle(), side, Some(ink))
}
