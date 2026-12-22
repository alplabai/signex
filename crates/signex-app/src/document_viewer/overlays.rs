//! The extension overlays of a viewer (`ViewerState::set_overlay`): the same
//! shapes the editor canvases draw, placed with the viewer's own camera and
//! drawn above the document and its highlights. Their text is English: a
//! viewer holds no language.

use signex_i18n::I18n;
use signex_types::theme::{CanvasColors, ThemeId, theme_tokens};

use super::ViewedDocument;
use super::highlight::highlight_boxes;
use super::program::ViewCamera;
use crate::canvas_overlays::{OverlayLayer, ScreenOverlay};
use crate::extension::points::CanvasOverlay;
use crate::styles::ti;
use crate::styles::tokens::relative_luminance;

/// Relative luminance (WCAG) under which a canvas paper is dark: the
/// light / dark split the app's other luminance checks use
/// (`styles::dialog_parts::violet_pair`, the schematic marker stroke).
const DARK_PAPER_LUMINANCE: f32 = 0.5;

/// `overlays` on the screen under `camera`. An object ghost sits on the box
/// the highlight of that object has.
pub(super) fn placed(
    document: ViewedDocument<'_>,
    overlays: &[CanvasOverlay],
    camera: ViewCamera,
    colors: &CanvasColors,
) -> Vec<ScreenOverlay> {
    let theme = theme_of(colors);
    let Some(layer) = OverlayLayer::of(overlays, &I18n::en_us(), &theme_tokens(theme)) else {
        return Vec::new();
    };
    let object_box = |id: uuid::Uuid| highlight_boxes(document, &[id]).into_iter().next();
    let to_screen = |x: f64, y: f64| camera.to_screen(x, y);
    crate::canvas_overlays::place(&layer.inputs, object_box, to_screen, &layer.ink)
}

/// The theme the canvas `colors` belong to: the dark one when its paper is
/// dark (relative luminance under [`DARK_PAPER_LUMINANCE`]), whatever theme
/// the paper comes from, else the light one.
pub(super) fn theme_of(colors: &CanvasColors) -> ThemeId {
    if relative_luminance(ti(colors.paper)) < DARK_PAPER_LUMINANCE {
        ThemeId::GraphiteDark
    } else {
        ThemeId::GraphiteLight
    }
}
