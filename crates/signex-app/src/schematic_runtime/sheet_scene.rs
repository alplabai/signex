//! A sheet's scene with its overbar lines (#4317), and its one-shot replay.
//!
//! A caller that draws the same sheet again (the content scene cache, a drag,
//! a ghost on the cursor) passes the canvas's [`OverbarLayouts`], so its
//! bars are laid out once; a one-shot caller lets a fresh one go.

use iced::Rectangle;
use iced::widget::canvas;
use signex_gfx::scene::Scene;
use signex_types::theme::CanvasColors;

use super::{
    FocusSet, SceneOverrides, SchematicRenderSnapshot, ScreenTransform, build_bare_schematic_scene,
    draw_built_scene, frame_local_bounds,
};
use crate::text_overbar::OverbarLayouts;

/// Lower `snapshot` to a world-space [`Scene`] with its overbar lines;
/// `None` when nothing is drawn. Items outside `bounds` (screen space under
/// `transform`) are culled.
pub fn build_schematic_scene(
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    overrides: SceneOverrides<'_>,
) -> Option<Scene> {
    let mut overbars = OverbarLayouts::default();
    build_schematic_scene_with(
        snapshot,
        transform,
        colors,
        bounds,
        focus_set,
        overrides,
        &mut overbars,
    )
}

/// [`build_schematic_scene`], its bars from `overbars`.
pub(crate) fn build_schematic_scene_with(
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    overrides: SceneOverrides<'_>,
    overbars: &mut OverbarLayouts,
) -> Option<Scene> {
    build_bare_schematic_scene(snapshot, transform, colors, bounds, focus_set, overrides)
        .map(|scene| overbars.sheet_lines(scene))
}

/// Build `snapshot`'s scene and draw it into `frame` at `transform`.
pub fn render_schematic(
    frame: &mut canvas::Frame,
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    overrides: SceneOverrides<'_>,
) {
    let mut overbars = OverbarLayouts::default();
    render_schematic_with(
        frame,
        snapshot,
        transform,
        colors,
        bounds,
        focus_set,
        overrides,
        &mut overbars,
    );
}

/// [`render_schematic`], its bars from `overbars`.
#[expect(
    clippy::too_many_arguments,
    reason = "render_schematic's view of the sheet plus the canvas's bar layouts"
)]
pub(crate) fn render_schematic_with(
    frame: &mut canvas::Frame,
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    overrides: SceneOverrides<'_>,
    overbars: &mut OverbarLayouts,
) {
    let bounds = frame_local_bounds(bounds);
    if let Some(scene) = build_schematic_scene_with(
        snapshot, transform, colors, bounds, focus_set, overrides, overbars,
    ) {
        draw_built_scene(frame, &scene, transform, iced::Point::ORIGIN);
    }
}
