use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErcSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy)]
pub struct ErcMarker {
    pub x_mm: f64,
    pub y_mm: f64,
    pub severity: ErcSeverity,
    /// Net-level finding: drawn as a ring-and-diamond in the theme's net
    /// colour, unlike the filled severity disc of a point finding.
    pub net_level: bool,
}

/// How much of the part under a point marker still shows through its disc and
/// its halo. The outline carries the severity; the fills stay faint so the
/// symbol the finding points at is never hidden (#1768).
const MARKER_DISC_ALPHA: f32 = 0.22;
const MARKER_HALO_ALPHA: f32 = 0.08;
const _: () = assert!(MARKER_DISC_ALPHA <= 0.3 && MARKER_HALO_ALPHA <= MARKER_DISC_ALPHA);

/// Point-marker sizes: a world size in mm that grows with zoom, floored in
/// screen px so the marker stays readable zoomed out (as the No-Connect cross
/// is). The cross reads at normal zoom, and its corners stay inside the ring
/// at both sizes. The mm sizes alone stay under half the 2.54 mm pin pitch,
/// so the markers of neighbouring pins stop overlapping only at high zoom,
/// once the mm size beats the px floor; zoomed out they overlap.
const MARKER_HALO_RADIUS_MM: f32 = 1.2;
const MARKER_HALO_RADIUS_MIN_PX: f32 = 18.0;
const MARKER_RING_RADIUS_MM: f32 = 1.0;
const MARKER_RING_RADIUS_MIN_PX: f32 = 10.0;
const MARKER_CROSS_HALF_LEN_MM: f32 = 0.7;
const MARKER_CROSS_HALF_LEN_MIN_PX: f32 = 6.0;
const MARKER_STROKE_MM: f32 = 0.2;
const MARKER_STROKE_MIN_PX: f32 = 2.0;
const _: () = assert!(
    MARKER_CROSS_HALF_LEN_MIN_PX * std::f32::consts::SQRT_2 < MARKER_RING_RADIUS_MIN_PX
        && MARKER_CROSS_HALF_LEN_MM * std::f32::consts::SQRT_2 < MARKER_RING_RADIUS_MM
        && MARKER_RING_RADIUS_MIN_PX < MARKER_HALO_RADIUS_MIN_PX
        && MARKER_RING_RADIUS_MM < MARKER_HALO_RADIUS_MM
);

/// A warning's point marker (#3493, Caner 2026-12-03): a thin X about the
/// size of the pin end's dot (the 3.5 px focused-pin tip, the 0.35 mm
/// junction), with no ring, disc or halo, so it never reads as part of the
/// symbol. Errors keep the full marker above.
const WARNING_CROSS_HALF_LEN_MM: f32 = 0.35;
const WARNING_CROSS_HALF_LEN_MIN_PX: f32 = 3.5;
const WARNING_STROKE_MM: f32 = 0.1;
const WARNING_STROKE_MIN_PX: f32 = 1.0;
/// Space between a warning's X and its caption, in screen px.
const WARNING_CAPTION_GAP_PX: f32 = 3.0;
const _: () = assert!(
    WARNING_CROSS_HALF_LEN_MIN_PX < MARKER_CROSS_HALF_LEN_MIN_PX
        && WARNING_STROKE_MIN_PX < MARKER_STROKE_MIN_PX
);

/// Least contrast (WCAG ratio) a marker's ring and cross keep against the sheet.
const MARKER_MIN_CONTRAST: f32 = 3.0;

/// The ring and cross colour from `base` on a sheet of `paper` and
/// `background`: `base` pulled toward black on a light sheet and toward white
/// on a dark one until it reads against both (#1768).
fn marker_stroke_from(base: Color, paper: Color, background: Color) -> Color {
    use crate::styles::tokens::{contrast_ratio, relative_luminance};
    // Pull toward whichever pole sits farther from both sheet colours.
    let toward = if relative_luminance(paper).min(relative_luminance(background)) > 0.5 {
        0.0
    } else if relative_luminance(paper).max(relative_luminance(background)) < 0.5 {
        1.0
    } else if relative_luminance(paper) > 0.5 {
        0.0
    } else {
        1.0
    };
    let mut color = base;
    for _ in 0..20 {
        if contrast_ratio(color, paper).min(contrast_ratio(color, background))
            >= MARKER_MIN_CONTRAST
        {
            break;
        }
        color = Color::from_rgb(
            color.r + (toward - color.r) * 0.1,
            color.g + (toward - color.g) * 0.1,
            color.b + (toward - color.b) * 0.1,
        );
    }
    color
}

pub fn draw_erc_markers(
    frame: &mut canvas::Frame,
    markers: &[ErcMarker],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) {
    if markers.is_empty() {
        return;
    }

    let snapshot = RendererSnapshot {
        overlays: erc_markers_overlay(markers, transform, colors, graphite),
        ..Default::default()
    };

    draw_renderer_snapshot(
        frame,
        &snapshot,
        &ResolvedTheme::from_canvas_colors(*colors),
        DirtyFlags::OVERLAY,
        transform,
    );
}

/// The overlay primitives of `markers`: a net marker for a net finding, the
/// small X for a warning, the full marker otherwise.
fn erc_markers_overlay(
    markers: &[ErcMarker],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) -> OverlayInputs {
    let mut overlays = OverlayInputs::default();
    for marker in markers {
        if marker.net_level {
            push_net_marker(&mut overlays, marker, transform, colors);
            continue;
        }
        let stroke = point_marker_stroke(marker.severity, colors, graphite);
        if marker.severity == ErcSeverity::Warning {
            push_warning_cross(&mut overlays, marker, transform, stroke);
            continue;
        }
        let fill = Color {
            a: MARKER_DISC_ALPHA,
            ..stroke
        };
        push_point_marker(&mut overlays, marker, transform, stroke, fill);
    }
    overlays
}

/// The ring and cross ink of a point marker. Graphite: errors in the theme's
/// err, warnings in its warn.
fn point_marker_stroke(
    severity: ErcSeverity,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) -> Color {
    let (paper, background) = (to_iced(&colors.paper), to_iced(&colors.background));
    match severity {
        ErcSeverity::Error => marker_stroke_from(graphite.err, paper, background),
        ErcSeverity::Warning => marker_stroke_from(graphite.warn, paper, background),
        ErcSeverity::Info => marker_stroke_from(graphite.info, paper, background),
    }
}

/// The text size of a marker caption, in screen px whatever the zoom.
const CAPTION_PX: f32 = crate::styles::TypeScale::DEFAULT.caption;

/// A finding's caption: the short line under its point marker, such as
/// `expects CS_ADC` by a mismatched harness entry (mockup row 152).
#[derive(Debug, Clone, Copy)]
pub struct ErcCaption<'a> {
    pub marker: ErcMarker,
    pub text: &'a str,
}

/// Draw each caption centred under its marker's halo, in the marker's ink.
/// Editor-only, like the markers: no print or export draws it.
pub fn draw_erc_captions(
    frame: &mut canvas::Frame,
    captions: &[ErcCaption<'_>],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) {
    let font = crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT);
    for caption in captions {
        frame.fill_text(canvas::Text {
            content: caption.text.to_string(),
            position: caption_top_centre(&caption.marker, transform),
            color: point_marker_stroke(caption.marker.severity, colors, graphite),
            size: iced::Pixels(CAPTION_PX),
            font,
            align_x: iced::alignment::Horizontal::Center.into(),
            ..canvas::Text::default()
        });
    }
}

/// A harness entry the far side expects under another name: its tab, and the
/// severity of the finding that marks it (mockup row 152).
#[derive(Debug, Clone)]
pub struct MismatchedEntry {
    pub tab: Vec<Point>,
    /// The body outline of the connector the entry is on.
    pub connector_outline: Vec<Point>,
    /// The entry's name as the connector draws it, and where.
    pub name: String,
    pub name_at: Point,
    pub family: Option<std::sync::Arc<str>>,
    pub severity: ErcSeverity,
}

impl MismatchedEntry {
    /// The harness entry `entry` of a connector on `snapshot`, flagged by a
    /// finding of `severity`; `None` when no connector there holds it.
    pub fn on(
        snapshot: &SchematicRenderSnapshot,
        entry: uuid::Uuid,
        severity: ErcSeverity,
    ) -> Option<Self> {
        let (c, index) = snapshot.harness.entry(entry)?;
        Some(Self {
            tab: c.entry_tab(index),
            connector_outline: c.outline(),
            name: c.entries[index].name.clone(),
            name_at: c.entry_label_point(index),
            family: resolve_family(None, snapshot.font_family.as_deref()),
            severity,
        })
    }
}

/// Redraw each mismatched entry over the sheet in its marker's ink: its tab a
/// heavier outline on a faint fill, its connector's body outlined and its
/// name bold (decision of 2026-11-25), so the entry reads as the one the
/// caption names. Editor-only, like the markers.
pub fn draw_mismatched_entries(
    frame: &mut canvas::Frame,
    entries: &[MismatchedEntry],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) {
    if entries.is_empty() {
        return;
    }
    draw_renderer_snapshot(
        frame,
        &mismatched_entries_scene(entries, transform, colors, graphite),
        &ResolvedTheme::from_canvas_colors(*colors),
        DirtyFlags::OVERLAY | DirtyFlags::TEXT,
        transform,
    );
}

/// What [`draw_mismatched_entries`] draws.
fn mismatched_entries_scene(
    entries: &[MismatchedEntry],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) -> RendererSnapshot {
    let mut snapshot = RendererSnapshot::default();
    for entry in entries {
        let stroke = point_marker_stroke(entry.severity, colors, graphite);
        push_entry_tint(&mut snapshot.overlays, &entry.tab, transform, stroke);
        push_outline(
            &mut snapshot.overlays,
            &entry.connector_outline,
            transform,
            stroke,
        );
        snapshot.labels.push(TextInput {
            content: entry.name.clone(),
            position: [entry.name_at.x as f32, entry.name_at.y as f32],
            size_mm: signex_types::schematic::SCHEMATIC_TEXT_MM as f32,
            color: to_rgba(stroke),
            bold: true,
            italic: false,
            family: entry.family.clone(),
            rotation_rad: 0.0,
            h_align: HAlign::Left,
            v_align: VAlign::Center,
        });
    }
    snapshot
}

/// A harness-typed sheet entry the far side disagrees with: where it sits
/// and the severity of the finding (decision of 2026-11-25).
#[derive(Debug, Clone, Copy)]
pub struct BadgedSheetEntry {
    pub at: Point,
    pub severity: ErcSeverity,
}

impl BadgedSheetEntry {
    /// The sheet entry `pin` of a sheet symbol on `snapshot`, flagged by a
    /// finding of `severity`; `None` when no sheet symbol there holds it.
    pub fn on(
        snapshot: &SchematicRenderSnapshot,
        pin: uuid::Uuid,
        severity: ErcSeverity,
    ) -> Option<Self> {
        let at = snapshot
            .child_sheets
            .iter()
            .flat_map(|cs| &cs.pins)
            .find(|p| p.uuid == pin)?
            .position;
        Some(Self { at, severity })
    }
}

/// The badge's radius: a world size that grows with zoom, floored in screen
/// px so the "!" stays readable zoomed out.
const BADGE_RADIUS_MM: f32 = 0.9;
const BADGE_RADIUS_MIN_PX: f32 = 7.0;

/// Draw a "!" badge in the marker's ink just above each sheet entry's tab.
/// Editor-only, like the markers.
pub fn draw_sheet_entry_badges(
    frame: &mut canvas::Frame,
    badges: &[BadgedSheetEntry],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) {
    if badges.is_empty() {
        return;
    }
    draw_renderer_snapshot(
        frame,
        &sheet_entry_badges_scene(badges, transform, colors, graphite),
        &ResolvedTheme::from_canvas_colors(*colors),
        DirtyFlags::POLYGONS | DirtyFlags::TEXT,
        transform,
    );
}

/// What [`draw_sheet_entry_badges`] draws.
fn sheet_entry_badges_scene(
    badges: &[BadgedSheetEntry],
    transform: &ScreenTransform,
    colors: &CanvasColors,
    graphite: &crate::canvas::GraphiteCanvasInk,
) -> RendererSnapshot {
    let floor = screen_px_to_world_mm(BADGE_RADIUS_MIN_PX, transform.scale) as f32;
    let radius = BADGE_RADIUS_MM.max(floor);
    let mut snapshot = RendererSnapshot::default();
    for badge in badges {
        let ink = point_marker_stroke(badge.severity, colors, graphite);
        let above = super::harness::SHEET_ENTRY_TAB_HALF_HEIGHT_MM + f64::from(radius);
        let centre = Point::new(badge.at.x, badge.at.y - above);
        // A scene polygon, not an overlay one: those paint after the text
        // and would hide the "!".
        snapshot.polygons.push(PolygonInput {
            vertices: circle_vertices([centre.x, centre.y], radius, 24),
            fill_color: to_rgba(ink),
            stroke_color: None,
            stroke_width_mm: 0.0,
        });
        snapshot.labels.push(TextInput {
            content: "!".to_string(),
            position: [centre.x as f32, centre.y as f32],
            size_mm: radius * 1.5,
            color: to_rgba(to_iced(&colors.paper)),
            bold: true,
            italic: false,
            family: None,
            rotation_rad: 0.0,
            h_align: HAlign::Center,
            v_align: VAlign::Center,
        });
    }
    snapshot
}

/// A closed outline in `stroke` with no fill, at the harness outline weight
/// floored in screen px like the marker strokes.
fn push_outline(
    overlays: &mut OverlayInputs,
    outline: &[Point],
    transform: &ScreenTransform,
    stroke: Color,
) {
    let floor = screen_px_to_world_mm(MARKER_STROKE_MIN_PX, transform.scale) as f32;
    let weight = signex_types::schematic::SCHEMATIC_HARNESS_NESTED_OUTLINE_MM as f32;
    overlays.ghost_polygons.push(OverlayPolygonInput {
        vertices: outline.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
        fill_color: [0.0; 4],
        stroke_color: Some(to_rgba(stroke)),
        stroke_width_mm: weight.max(floor),
    });
}

/// The tint of one entry tab: the harness's nested-entry outline weight,
/// floored in screen px like the marker strokes.
fn push_entry_tint(
    overlays: &mut OverlayInputs,
    tab: &[Point],
    transform: &ScreenTransform,
    stroke: Color,
) {
    let floor = screen_px_to_world_mm(MARKER_STROKE_MIN_PX, transform.scale) as f32;
    let weight = signex_types::schematic::SCHEMATIC_HARNESS_NESTED_OUTLINE_MM as f32;
    overlays.ghost_polygons.push(OverlayPolygonInput {
        vertices: tab.iter().map(|p| [p.x as f32, p.y as f32]).collect(),
        fill_color: to_rgba(Color {
            a: MARKER_DISC_ALPHA,
            ..stroke
        }),
        stroke_color: Some(to_rgba(stroke)),
        stroke_width_mm: weight.max(floor),
    });
}

/// The top centre of a marker's caption in screen px: right under the halo,
/// which keeps its px floor zoomed out; under a warning's small X, which has
/// no halo, just below the X.
fn caption_top_centre(marker: &ErcMarker, transform: &ScreenTransform) -> iced::Point {
    let at = transform.world_to_screen((marker.x_mm, marker.y_mm));
    let below_px = if marker.severity == ErcSeverity::Warning && !marker.net_level {
        (WARNING_CROSS_HALF_LEN_MM * transform.scale).max(WARNING_CROSS_HALF_LEN_MIN_PX)
            + WARNING_CAPTION_GAP_PX
    } else {
        (MARKER_HALO_RADIUS_MM * transform.scale).max(MARKER_HALO_RADIUS_MIN_PX)
    };
    iced::Point::new(at.x, at.y + below_px)
}

/// A warning's point finding: a thin X at the point, no ring, disc or halo
/// (#3493), sized like the full marker in mm with its own px floors.
fn push_warning_cross(
    overlays: &mut OverlayInputs,
    marker: &ErcMarker,
    transform: &ScreenTransform,
    stroke: Color,
) {
    let size = |mm: f32, min_px: f32| mm.max(screen_px_to_world_mm(min_px, transform.scale) as f32);
    let arm = size(WARNING_CROSS_HALF_LEN_MM, WARNING_CROSS_HALF_LEN_MIN_PX);
    let width_mm = size(WARNING_STROKE_MM, WARNING_STROKE_MIN_PX);
    let (cx, cy) = (marker.x_mm as f32, marker.y_mm as f32);
    for (p0, p1) in [
        ([cx - arm, cy - arm], [cx + arm, cy + arm]),
        ([cx - arm, cy + arm], [cx + arm, cy - arm]),
    ] {
        overlays.preview_lines.push(OverlayLineInput {
            p0,
            p1,
            width_mm,
            color: to_rgba(stroke),
        });
    }
}

/// A point finding: a faint halo and disc, a severity ring and a cross, all
/// sized in screen px so they stay readable at any zoom.
fn push_point_marker(
    overlays: &mut OverlayInputs,
    marker: &ErcMarker,
    transform: &ScreenTransform,
    stroke: Color,
    fill: Color,
) {
    let size = |mm: f32, min_px: f32| mm.max(screen_px_to_world_mm(min_px, transform.scale) as f32);
    let center = [marker.x_mm as f32, marker.y_mm as f32];
    overlays.snap_circles.push(OverlayCircleInput {
        center,
        radius_mm: size(MARKER_HALO_RADIUS_MM, MARKER_HALO_RADIUS_MIN_PX),
        stroke_width_mm: 0.0,
        color: [fill.r, fill.g, fill.b, MARKER_HALO_ALPHA],
    });
    overlays.snap_circles.push(OverlayCircleInput {
        center,
        radius_mm: size(MARKER_RING_RADIUS_MM, MARKER_RING_RADIUS_MIN_PX),
        stroke_width_mm: 0.0,
        color: to_rgba(fill),
    });
    overlays.snap_circles.push(OverlayCircleInput {
        center,
        radius_mm: size(MARKER_RING_RADIUS_MM, MARKER_RING_RADIUS_MIN_PX),
        stroke_width_mm: size(MARKER_STROKE_MM, MARKER_STROKE_MIN_PX),
        color: to_rgba(stroke),
    });

    let arm = size(MARKER_CROSS_HALF_LEN_MM, MARKER_CROSS_HALF_LEN_MIN_PX);
    let (cx, cy) = (center[0], center[1]);
    for (p0, p1) in [
        ([cx - arm, cy - arm], [cx + arm, cy + arm]),
        ([cx - arm, cy + arm], [cx + arm, cy - arm]),
    ] {
        overlays.preview_lines.push(OverlayLineInput {
            p0,
            p1,
            width_mm: size(MARKER_STROKE_MM, MARKER_STROKE_MIN_PX),
            color: to_rgba(stroke),
        });
    }
}

/// The net-level marker: an open ring with a diamond around it, in the
/// theme's net-label colour. Severity does not recolour it, so it reads as
/// "this whole net" and cannot be mistaken for a point marker.
fn push_net_marker(
    overlays: &mut OverlayInputs,
    marker: &ErcMarker,
    transform: &ScreenTransform,
    colors: &CanvasColors,
) {
    let color = to_rgba(to_iced(&colors.net_label));
    let (cx, cy) = (marker.x_mm as f32, marker.y_mm as f32);
    overlays.snap_circles.push(OverlayCircleInput {
        center: [cx, cy],
        radius_mm: screen_px_to_world_mm(9.0, transform.scale) as f32,
        stroke_width_mm: screen_px_to_world_mm(2.0, transform.scale) as f32,
        color,
    });
    let r = screen_px_to_world_mm(14.0, transform.scale) as f32;
    let width_mm = screen_px_to_world_mm(2.0, transform.scale) as f32;
    let corners = [[cx, cy - r], [cx + r, cy], [cx, cy + r], [cx - r, cy]];
    for i in 0..4 {
        overlays.preview_lines.push(OverlayLineInput {
            p0: corners[i],
            p1: corners[(i + 1) % 4],
            width_mm,
            color,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::tokens::contrast_ratio;
    use signex_types::theme::{ThemeId, canvas_colors};

    /// The stroke the canvas draws for `severity` with `id`'s own Graphite
    /// inks, on `colors` (the theme's sheet unless a test swaps it).
    fn marker_stroke(id: ThemeId, severity: ErcSeverity, colors: &CanvasColors) -> Color {
        let tokens = signex_types::theme::theme_tokens(id);
        let graphite = crate::canvas::GraphiteCanvasInk::from_tokens(&tokens);
        point_marker_stroke(severity, colors, &graphite)
    }

    #[test]
    fn the_cross_keeps_a_screen_px_floor_and_grows_with_zoom_beyond_it() {
        let marker = ErcMarker {
            x_mm: 10.0,
            y_mm: 10.0,
            severity: ErcSeverity::Error,
            net_level: false,
        };
        // 3 px/mm is 100 % zoom (`zoom_pct` = scale / 3 * 100).
        for scale in [1.5_f32, 3.0, 12.0] {
            let transform = ScreenTransform {
                offset_x: 0.0,
                offset_y: 0.0,
                scale,
                device_px_per_logical_px: 1.0,
            };
            let mut overlays = OverlayInputs::default();
            push_point_marker(
                &mut overlays,
                &marker,
                &transform,
                Color::WHITE,
                Color::WHITE,
            );
            assert_eq!(overlays.preview_lines.len(), 2);
            for line in &overlays.preview_lines {
                let half_px = ((line.p1[0] - line.p0[0]) * 0.5 * scale).abs();
                // Never under the px floor; past it, the mm size on screen.
                let want = MARKER_CROSS_HALF_LEN_MIN_PX.max(MARKER_CROSS_HALF_LEN_MM * scale);
                assert!((half_px - want).abs() < 1e-3, "@{scale}: arm {half_px} px");
                assert!(half_px >= MARKER_CROSS_HALF_LEN_MIN_PX - 1e-3);
                assert!(
                    line.width_mm * scale >= MARKER_STROKE_MIN_PX - 1e-3,
                    "@{scale}: thin cross"
                );
            }
        }
    }

    /// Mockup row 152: a caption sits centred right under its marker's halo
    /// at every zoom, so the marker never covers it. An error's marker has
    /// the halo; a warning's small X has none (#3493, below).
    #[test]
    fn a_caption_sits_under_the_halo_at_every_zoom() {
        let marker = ErcMarker {
            x_mm: 10.0,
            y_mm: 20.0,
            severity: ErcSeverity::Error,
            net_level: false,
        };
        for scale in [1.5_f32, 3.0, 12.0, 40.0] {
            let transform = ScreenTransform {
                offset_x: 5.0,
                offset_y: 7.0,
                scale,
                device_px_per_logical_px: 1.0,
            };
            let centre = transform.world_to_screen((marker.x_mm, marker.y_mm));
            let top = caption_top_centre(&marker, &transform);
            assert_eq!(top.x, centre.x, "@{scale}: centred");
            let halo_px = (MARKER_HALO_RADIUS_MM * scale).max(MARKER_HALO_RADIUS_MIN_PX);
            assert!((top.y - centre.y - halo_px).abs() < 1e-3, "@{scale}");
            assert!(top.y - centre.y >= MARKER_HALO_RADIUS_MIN_PX - 1e-3);
        }
    }

    /// #3493 (Caner 2026-12-03): a warning, such as an unused pin, draws a
    /// thin X about the pin end's size and nothing else; an error keeps the
    /// halo, the disc, the ring and the cross. A warning's caption sits just
    /// under its X.
    #[test]
    fn a_warning_draws_a_small_x_only_and_an_error_the_full_marker() {
        let (colors, graphite) = graphite_light();
        let at = |severity| ErcMarker {
            x_mm: 10.0,
            y_mm: 20.0,
            severity,
            net_level: false,
        };
        for scale in [1.5_f32, 3.0, 12.0, 40.0] {
            let transform = at_scale(scale);
            let warning =
                erc_markers_overlay(&[at(ErcSeverity::Warning)], &transform, &colors, &graphite);
            assert!(
                warning.snap_circles.is_empty(),
                "@{scale}: no ring, disc or halo"
            );
            assert!(warning.ghost_polygons.is_empty());
            assert_eq!(warning.preview_lines.len(), 2, "@{scale}: an X");
            let warn = point_marker_stroke(ErcSeverity::Warning, &colors, &graphite);
            for line in &warning.preview_lines {
                let half_px = ((line.p1[0] - line.p0[0]) * 0.5 * scale).abs();
                let want = WARNING_CROSS_HALF_LEN_MIN_PX.max(WARNING_CROSS_HALF_LEN_MM * scale);
                assert!((half_px - want).abs() < 1e-3, "@{scale}: arm {half_px} px");
                assert!(
                    half_px < MARKER_CROSS_HALF_LEN_MIN_PX.max(MARKER_CROSS_HALF_LEN_MM * scale)
                );
                let width_px = line.width_mm * scale;
                let want = WARNING_STROKE_MIN_PX.max(WARNING_STROKE_MM * scale);
                assert!(
                    (width_px - want).abs() < 1e-3,
                    "@{scale}: thin {width_px} px"
                );
                assert_eq!(line.color, to_rgba(warn));
            }

            let error =
                erc_markers_overlay(&[at(ErcSeverity::Error)], &transform, &colors, &graphite);
            assert_eq!(error.snap_circles.len(), 3, "@{scale}: halo, disc and ring");
            let halo = &error.snap_circles[0];
            let want = MARKER_HALO_RADIUS_MIN_PX.max(MARKER_HALO_RADIUS_MM * scale);
            assert!(
                (halo.radius_mm * scale - want).abs() < 1e-3,
                "@{scale}: halo"
            );
            assert!(
                error.snap_circles.iter().any(|c| c.stroke_width_mm > 0.0),
                "@{scale}: the ring"
            );
            assert_eq!(error.preview_lines.len(), 2, "@{scale}: the cross");

            let marker = at(ErcSeverity::Warning);
            let centre = transform.world_to_screen((marker.x_mm, marker.y_mm));
            let top = caption_top_centre(&marker, &transform);
            let arm_px = WARNING_CROSS_HALF_LEN_MIN_PX.max(WARNING_CROSS_HALF_LEN_MM * scale);
            assert!((top.y - centre.y - arm_px - WARNING_CAPTION_GAP_PX).abs() < 1e-3);
        }
    }

    /// Mockup row 152, Entry mismatch: the mismatched entry's tab is
    /// redrawn in the marker's ink, outlined over a faint fill, never thinner
    /// than the marker strokes on screen.
    #[test]
    fn a_mismatched_entry_tab_is_outlined_in_the_marker_ink() {
        let tab = vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.5, 0.5),
            Point::new(1.0, 1.0),
            Point::new(0.0, 1.0),
        ];
        let ink = Color::from_rgb(0.6, 0.4, 0.1);
        for scale in [1.5_f32, 3.0, 40.0] {
            let transform = ScreenTransform {
                offset_x: 0.0,
                offset_y: 0.0,
                scale,
                device_px_per_logical_px: 1.0,
            };
            let mut overlays = OverlayInputs::default();
            push_entry_tint(&mut overlays, &tab, &transform, ink);
            let [poly] = overlays.ghost_polygons.as_slice() else {
                panic!("one tint per entry");
            };
            assert_eq!(poly.vertices.len(), tab.len());
            assert_eq!(poly.vertices[2], [1.5, 0.5]);
            assert_eq!(poly.stroke_color, Some(to_rgba(ink)));
            assert!(poly.fill_color[3] <= MARKER_DISC_ALPHA + 1e-6, "faint fill");
            assert!(
                poly.stroke_width_mm * scale >= MARKER_STROKE_MIN_PX - 1e-3,
                "@{scale}: thin outline"
            );
            assert!(
                poly.stroke_width_mm
                    >= signex_types::schematic::SCHEMATIC_HARNESS_NESTED_OUTLINE_MM as f32 - 1e-6
            );
        }
    }

    fn graphite_light() -> (CanvasColors, crate::canvas::GraphiteCanvasInk) {
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        (
            canvas_colors(ThemeId::GraphiteLight),
            crate::canvas::GraphiteCanvasInk::from_tokens(&tokens),
        )
    }

    fn at_scale(scale: f32) -> ScreenTransform {
        ScreenTransform {
            offset_x: 0.0,
            offset_y: 0.0,
            scale,
            device_px_per_logical_px: 1.0,
        }
    }

    /// A mismatched harness entry also outlines its connector's body and
    /// redraws its name bold, both in the warning ink of its finding (Caner,
    /// 2026-11-25).
    #[test]
    fn a_mismatched_entry_outlines_its_connector_and_names_itself_bold_in_the_warn_ink() {
        let (colors, graphite) = graphite_light();
        let mut sheet = SchematicRenderSnapshot::default();
        let entry = |n: u128, name: &str| signex_types::schematic::HarnessEntry {
            uuid: uuid::Uuid::from_u128(n),
            name: name.into(),
        };
        let connector = signex_types::schematic::HarnessConnector {
            uuid: uuid::Uuid::from_u128(1),
            harness_type: "SPI_BUS".into(),
            position: Point::new(20.0, 20.0),
            width: 10.16,
            entry_pitch: 2.54,
            rotation: 0.0,
            entries: vec![entry(2, "SCK"), entry(3, "CS")],
            locked: false,
        };
        let cs = connector.entries[1].uuid;
        sheet.harness.connectors.push(connector.clone());
        let entry = MismatchedEntry::on(&sheet, cs, ErcSeverity::Warning).expect("on the sheet");
        assert_eq!(entry.name, "CS");
        assert_eq!(entry.name_at, connector.entry_label_point(1));
        let warn = point_marker_stroke(ErcSeverity::Warning, &colors, &graphite);
        let scene = mismatched_entries_scene(&[entry], &at_scale(3.0), &colors, &graphite);
        let outline = scene
            .overlays
            .ghost_polygons
            .iter()
            .find(|p| p.vertices.len() == connector.outline().len() && p.fill_color[3] == 0.0)
            .expect("the connector outline");
        assert_eq!(outline.stroke_color, Some(to_rgba(warn)));
        let [name] = scene.labels.as_slice() else {
            panic!("one name");
        };
        assert_eq!(name.content, "CS");
        assert!(name.bold);
        assert_eq!(name.color, to_rgba(warn));
        assert!(
            MismatchedEntry::on(&sheet, uuid::Uuid::from_u128(99), ErcSeverity::Warning).is_none()
        );
    }

    /// The sheet entry a far-side mismatch leaves through gets a "!" badge in
    /// the finding's ink, just above its tab, never smaller on screen than its
    /// px floor (Caner, 2026-11-25).
    #[test]
    fn a_badged_sheet_entry_draws_a_bang_above_its_tab() {
        let (colors, graphite) = graphite_light();
        let warn = point_marker_stroke(ErcSeverity::Warning, &colors, &graphite);
        let at = Point::new(40.0, 20.0);
        let badge = BadgedSheetEntry {
            at,
            severity: ErcSeverity::Warning,
        };
        for scale in [1.5_f32, 3.0, 40.0] {
            let scene = sheet_entry_badges_scene(&[badge], &at_scale(scale), &colors, &graphite);
            let [disc] = scene.polygons.as_slice() else {
                panic!("one disc");
            };
            assert_eq!(disc.fill_color, to_rgba(warn));
            let lowest = disc.vertices.iter().map(|v| v[1]).fold(f32::MIN, f32::max);
            let tab_top = (at.y - super::super::harness::SHEET_ENTRY_TAB_HALF_HEIGHT_MM) as f32;
            assert!(
                (lowest - tab_top).abs() < 0.05,
                "@{scale}: just above the tab"
            );
            let top = disc.vertices.iter().map(|v| v[1]).fold(f32::MAX, f32::min);
            assert!(
                (lowest - top) * 0.5 * scale >= BADGE_RADIUS_MIN_PX - 0.1,
                "@{scale}"
            );
            let [bang] = scene.labels.as_slice() else {
                panic!("one mark");
            };
            assert_eq!(bang.content, "!");
            assert_eq!(bang.color, to_rgba(to_iced(&colors.paper)));
        }
    }

    #[test]
    fn a_light_paper_on_a_dark_background_still_reads_on_the_paper() {
        let light = iced::Color::WHITE;
        for &id in ThemeId::BUILTINS {
            let colors = CanvasColors {
                paper: signex_types::theme::Color::new(0xFF, 0xFF, 0xFF, 0xFF),
                background: signex_types::theme::Color::new(0, 0, 0, 0xFF),
                ..canvas_colors(id)
            };
            for severity in [ErcSeverity::Error, ErcSeverity::Warning, ErcSeverity::Info] {
                let stroke = marker_stroke(id, severity, &colors);
                assert!(
                    contrast_ratio(stroke, light) >= MARKER_MIN_CONTRAST,
                    "{severity:?} on {id:?}"
                );
            }
        }
    }

    #[test]
    fn ring_and_cross_read_on_every_built_in_sheet() {
        let severities = [ErcSeverity::Error, ErcSeverity::Warning, ErcSeverity::Info];
        for &id in ThemeId::BUILTINS {
            let colors = canvas_colors(id);
            let (paper, background) = (to_iced(&colors.paper), to_iced(&colors.background));
            for severity in severities {
                let stroke = marker_stroke(id, severity, &colors);
                for sheet in [paper, background] {
                    let ratio = contrast_ratio(stroke, sheet);
                    assert!(
                        ratio >= MARKER_MIN_CONTRAST,
                        "{severity:?} on {id:?}: {ratio:.2}:1"
                    );
                }
            }
        }
    }
}
