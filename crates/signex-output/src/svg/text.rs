//! Text rasterization — glyph outlining, markup runs, and fonts.
//!
//! Rasterizes an `SvgElement::Text` into `tiny_skia` glyph paths:
//! markup-run splitting (sub/superscript, overbar), advance measuring,
//! the embedded font faces, and the rotation-aware outline builder.
//!
//! Extracted verbatim from the SVG exporter (`svg/mod.rs`); pure code
//! motion, zero behaviour change.

use super::*;
use signex_types::markup::runs::{OVERBAR_RISE_EM, OVERBAR_STROKE_EM, ShownText, lower_markup};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// How a text run is placed and painted — everything `draw_text_outline`
/// needs besides the render target (`pixmap`) and the string content
/// (`text`). Built once per `SvgElement::Text` in `document.rs` and
/// passed by reference since the drawing routine only reads it.
pub(super) struct TextStyle<'a> {
    pub x: f32,
    pub y: f32,
    pub size_pt: f32,
    pub align: SvgTextAlign,
    pub v_align: SvgTextVAlign,
    pub rotation_deg: f32,
    pub fill_rgb: (f32, f32, f32),
    pub font_alias: &'a str,
}

/// The outline points a raster page may still walk from project faces, and
/// how many texts it drew in the bundled default once they ran out (#4480).
/// Unbounded, as a PNG export draws, unless made [`Self::within`] a budget.
#[derive(Debug, Default)]
pub(super) struct PagePoints {
    /// What is left; `None`: no budget.
    left: Option<usize>,
    /// Whether the budget ran out: every later project text falls back.
    spent: bool,
    /// The texts drawn in the bundled default for it.
    pub(super) fell_back: usize,
}

impl PagePoints {
    /// At most `points` outline points from project faces.
    pub(super) fn within(points: usize) -> Self {
        Self {
            left: Some(points),
            ..Self::default()
        }
    }

    /// Whether `shown` is drawn from the project face `face`, its glyphs
    /// charged if so. The first text past what is left spends the budget:
    /// it and every later project text fall back, costed no more. Costing
    /// stops at the first glyph past what is left, so a page costs at most
    /// as many glyphs as it has points.
    fn admits(&mut self, face: &Face<'_>, shown: &ShownText) -> bool {
        let Some(left) = self.left.as_mut() else {
            return true;
        };
        if !self.spent {
            let mut cost = 0usize;
            let mut costs = glyph_costs(face, shown);
            if costs.all(|glyph| {
                cost = cost.saturating_add(glyph);
                cost <= *left
            }) {
                *left -= cost;
                return true;
            }
        }
        self.spent = true;
        self.fell_back += 1;
        false
    }
}

/// What each character of `shown` costs in the project face `face`: its
/// glyph's cost as `pcb_geom::glyph_cost_within_bounds` counts it, and at
/// least one point, so a text of empty or missing glyphs still uses up the
/// budget. A glyph past the per-glyph bounds is not drawn, but costing it
/// was work: it is charged the whole per-glyph bound.
fn glyph_costs<'a>(face: &'a Face<'a>, shown: &'a ShownText) -> impl Iterator<Item = usize> + 'a {
    (shown.runs.iter())
        .flat_map(|run| shown.run_text(run).chars())
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .map(|ch| preview_char_cost(face, ch))
}

/// What character `ch` costs a print preview page in the project face
/// `face`, by the rule of [`glyph_costs`].
pub(crate) fn preview_char_cost(face: &Face<'_>, ch: char) -> usize {
    match face.glyph_index(ch) {
        Some(id) => pcb_geom::glyph_cost_within_bounds(face, id)
            .unwrap_or(pcb_geom::MAX_GLYPH_POINTS)
            .max(1),
        None => 1,
    }
}

/// The bundled default's cut of the weight and slant of `face`: what a
/// project text past the page's budget is drawn in.
fn fallback_alias(face: &Face<'_>) -> &'static str {
    let style = signex_types::font::FaceStyle {
        bold: face.is_bold(),
        italic: face.is_italic(),
    };
    super::family::styled_alias(super::family::IOSEVKA_REGULAR, style)
}

/// Outline `text` into `pixmap` in the face `style` names: a bundled one,
/// or the project face `faces` draws under that alias (#4410), charged to
/// the page's `points`; past them, in [`fallback_alias`] (#4480).
pub(super) fn draw_text_outline(
    pixmap: &mut Pixmap,
    style: &TextStyle,
    text: &str,
    faces: &crate::ProjectFaces,
    points: &mut PagePoints,
) {
    let shown = lower_markup(&normalize_standard_text(text));
    // A project file is untrusted: each of its glyphs is outlined only
    // within the bounds board strings keep to, and a page's texts only
    // within its points.
    let project = faces.parsed(style.font_alias);
    if let Some(face) = &project
        && !points.admits(face, &shown)
    {
        let fallback = TextStyle {
            font_alias: fallback_alias(face),
            ..*style
        };
        return draw_text_outline(pixmap, &fallback, text, faces, points);
    }
    let TextStyle {
        x,
        y,
        size_pt,
        align,
        v_align,
        rotation_deg,
        fill_rgb,
        font_alias,
    } = *style;
    let bounded = project.is_some();
    let Some(face) = project.or_else(|| face_for_alias(font_alias)) else {
        return;
    };
    let units_per_em = face.units_per_em() as f32;
    if units_per_em <= 0.0 {
        return;
    }
    let base_size = size_pt.max(1.0);
    let advance = measure_text_advance_runs(&face, &shown, base_size, units_per_em);

    let start_x = match align {
        SvgTextAlign::Left => x,
        SvgTextAlign::Center => x - advance * 0.5,
        SvgTextAlign::Right => x - advance,
    };

    let base_scale = base_size / units_per_em;
    let asc = face.ascender() as f32 * base_scale;
    let desc = face.descender() as f32 * base_scale;
    let baseline_y = match v_align {
        SvgTextVAlign::Top => y + asc,
        SvgTextVAlign::Center => y + (asc + desc) * 0.5,
        SvgTextVAlign::Bottom => y + desc,
    };

    let mut pen_x = start_x;
    let mut paint = Paint::default();
    paint.set_color(rgb_to_color(fill_rgb.0, fill_rgb.1, fill_rgb.2));

    for run in &shown.runs {
        let run_start = pen_x;
        let run_size = base_size * run.scale;
        let run_scale = run_size / units_per_em;
        let run_baseline = baseline_y + base_size * run.baseline_offset;

        for ch in shown.run_text(run).chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }

            if let Some(gid) = face.glyph_index(ch) {
                let mut builder =
                    TinyPathOutlineBuilder::new(pen_x, run_baseline, run_scale, x, y, rotation_deg);
                let outlined = match bounded {
                    true => pcb_geom::outline_glyph_within_bounds(&face, gid, &mut builder),
                    false => face.outline_glyph(gid, &mut builder).is_some(),
                };
                if outlined && let Some(path) = builder.finish() {
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Default::default(), None);
                }
                pen_x += glyph_advance(&face, gid, run_scale);
            } else {
                pen_x += run_size * 0.5;
            }
        }

        if run.overbar && pen_x > run_start {
            let overbar_y = run_baseline - run_size * OVERBAR_RISE_EM;
            let (x1, y1) = rotate_about(run_start, overbar_y, x, y, rotation_deg);
            let (x2, y2) = rotate_about(pen_x, overbar_y, x, y, rotation_deg);
            let mut pb = PathBuilder::new();
            pb.move_to(x1, y1);
            pb.line_to(x2, y2);
            if let Some(path) = pb.finish() {
                let stroke = Stroke {
                    width: (run_size * OVERBAR_STROKE_EM).max(0.5),
                    ..Stroke::default()
                };
                pixmap.stroke_path(&path, &paint, &stroke, Default::default(), None);
            }
        }
    }
}

fn measure_text_advance_runs(
    face: &Face<'_>,
    shown: &ShownText,
    base_size: f32,
    units_per_em: f32,
) -> f32 {
    let mut advance = 0.0_f32;
    for run in &shown.runs {
        let run_scale = (base_size * run.scale) / units_per_em;
        for ch in shown.run_text(run).chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            if let Some(gid) = face.glyph_index(ch) {
                advance += glyph_advance(face, gid, run_scale);
            } else {
                advance += 0.5 * run_scale * face.units_per_em() as f32;
            }
        }
    }
    advance
}

fn rotate_about(px: f32, py: f32, ox: f32, oy: f32, rotation_deg: f32) -> (f32, f32) {
    let rad = rotation_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();
    let dx = px - ox;
    let dy = py - oy;
    (ox + dx * cos - dy * sin, oy + dx * sin + dy * cos)
}

fn glyph_advance(face: &Face<'_>, gid: GlyphId, scale: f32) -> f32 {
    face.glyph_hor_advance(gid)
        .map(|v| v as f32 * scale)
        .unwrap_or(0.5 * face.units_per_em() as f32 * scale)
}

/// The em size, in the same unit, at which the capitals of text drawn in
/// `alias` measure `glyph_height` (#1229).
///
/// A schematic text's stored size is the height its glyphs should have on the
/// sheet, not an em: the canvas converts it through the face's cap height, so
/// the export must too or a printed label is shorter than the one on screen
/// and a Roboto label differs from an Iosevka one.
pub(super) fn em_for_glyph_height(alias: &str, glyph_height: f32) -> f32 {
    let ratio = match alias {
        "F1" | "F2" => signex_types::font::mm_per_em(Some("Roboto")),
        "F3" | "F4" | "F5" | "F6" => signex_types::font::mm_per_em(Some("Iosevka")),
        _ => signex_types::font::FALLBACK_MM_PER_EM,
    };
    glyph_height / ratio
}

/// [`em_for_glyph_height`] for a glyph height in millimetres.
pub(super) fn glyph_em_pt(alias: &str, glyph_height_mm: f64, mm_to_unit: f64) -> f32 {
    em_for_glyph_height(alias, (glyph_height_mm * mm_to_unit) as f32)
}

/// [`em_for_glyph_height`] for an alias that may name a project face
/// (#4410), sized by that face's own cap height.
pub(super) fn face_em(faces: &crate::ProjectFaces, alias: &str, glyph_height: f32) -> f32 {
    match faces.mm_per_em(alias) {
        Some(ratio) => glyph_height / ratio,
        None => em_for_glyph_height(alias, glyph_height),
    }
}

/// [`face_em`] for a glyph height in millimetres.
pub(super) fn face_em_pt(
    faces: &crate::ProjectFaces,
    alias: &str,
    glyph_height_mm: f64,
    mm_to_unit: f64,
) -> f32 {
    face_em(faces, alias, (glyph_height_mm * mm_to_unit) as f32)
}

fn face_for_alias(alias: &str) -> Option<Face<'static>> {
    match alias {
        "F1" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Roboto-Regular.ttf"),
            0,
        )
        .ok(),
        "F2" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Roboto-Bold.ttf"),
            0,
        )
        .ok(),
        "F3" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Iosevka-Regular.ttf"),
            0,
        )
        .ok(),
        "F4" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Iosevka-Bold.ttf"),
            0,
        )
        .ok(),
        "F5" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Iosevka-Italic.ttf"),
            0,
        )
        .ok(),
        "F6" => Face::parse(
            include_bytes!("../../../signex-app/assets/fonts/Iosevka-BoldItalic.ttf"),
            0,
        )
        .ok(),
        _ => None,
    }
}

struct TinyPathOutlineBuilder {
    pb: PathBuilder,
    pen_x: f32,
    baseline_y: f32,
    scale: f32,
    anchor_x: f32,
    anchor_y: f32,
    rot_cos: f32,
    rot_sin: f32,
}

impl TinyPathOutlineBuilder {
    fn new(
        pen_x: f32,
        baseline_y: f32,
        scale: f32,
        anchor_x: f32,
        anchor_y: f32,
        rotation_deg: f32,
    ) -> Self {
        let rad = rotation_deg.to_radians();
        Self {
            pb: PathBuilder::new(),
            pen_x,
            baseline_y,
            scale,
            anchor_x,
            anchor_y,
            rot_cos: rad.cos(),
            rot_sin: rad.sin(),
        }
    }

    fn finish(self) -> Option<tiny_skia::Path> {
        self.pb.finish()
    }

    fn map_point(&self, x: f32, y: f32) -> (f32, f32) {
        let px = self.pen_x + x * self.scale;
        let py = self.baseline_y - y * self.scale;
        let dx = px - self.anchor_x;
        let dy = py - self.anchor_y;
        let rx = self.anchor_x + dx * self.rot_cos - dy * self.rot_sin;
        let ry = self.anchor_y + dx * self.rot_sin + dy * self.rot_cos;
        (rx, ry)
    }
}

impl OutlineBuilder for TinyPathOutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        let (mx, my) = self.map_point(x, y);
        self.pb.move_to(mx, my);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (lx, ly) = self.map_point(x, y);
        self.pb.line_to(lx, ly);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (cx, cy) = self.map_point(x1, y1);
        let (px, py) = self.map_point(x, y);
        self.pb.quad_to(cx, cy, px, py);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1x, c1y) = self.map_point(x1, y1);
        let (c2x, c2y) = self.map_point(x2, y2);
        let (px, py) = self.map_point(x, y);
        self.pb.cubic_to(c1x, c1y, c2x, c2y, px, py);
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

#[cfg(test)]
mod overbar_tests {
    use super::*;

    /// `(left, right, top)` of the ink `text` leaves, in pixels.
    fn ink_box(text: &str) -> (u32, u32, u32) {
        let mut pixmap = Pixmap::new(400, 120).expect("pixmap");
        let style = TextStyle {
            x: 20.0,
            y: 20.0,
            size_pt: 60.0,
            align: SvgTextAlign::Left,
            v_align: SvgTextVAlign::Top,
            rotation_deg: 0.0,
            fill_rgb: (0.0, 0.0, 0.0),
            font_alias: "F3",
        };
        draw_text_outline(
            &mut pixmap,
            &style,
            text,
            &Default::default(),
            &mut Default::default(),
        );
        let width = pixmap.width();
        let inked: Vec<(u32, u32)> = pixmap
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, px)| px.alpha() > 0)
            .map(|(i, _)| (i as u32 % width, i as u32 / width))
            .collect();
        let left = inked.iter().map(|p| p.0).min().expect("ink");
        let right = inked.iter().map(|p| p.0).max().expect("ink");
        let top = inked.iter().map(|p| p.1).min().expect("ink");
        (left, right, top)
    }

    #[test]
    fn an_overbar_draws_its_letters_without_sigils_under_one_bar() {
        let (plain_left, plain_right, plain_top) = ink_box("EN");
        let (_, literal_right, _) = ink_box("\\_\\~EN\\~\\_");
        let (left, right, top) = ink_box("_~EN~_");
        // Two letters, not six: the sigils are not drawn.
        assert!(right + 60 < literal_right, "{right} vs {literal_right}");
        // One bar over both letters, above them.
        assert!(
            left <= plain_left && right >= plain_right,
            "{left}..{right}"
        );
        assert!(
            top + 2 < plain_top,
            "bar at {top}, letters from {plain_top}"
        );
    }
}

#[cfg(test)]
mod cap_height_tests {
    use super::*;

    /// The table the canvas converts with (`signex_types::font`) must be the
    /// bundled faces' own OS/2 numbers, or the canvas and the export disagree.
    #[test]
    fn the_canvas_cap_height_table_matches_the_bundled_font_files() {
        for (alias, family, upm, cap) in [
            ("F3", "Iosevka", 1000.0, 735.0),
            ("F1", "Roboto", 2048.0, 1456.0),
        ] {
            let face = face_for_alias(alias).expect("bundled face");
            assert_eq!(f32::from(face.units_per_em()), upm, "{family}");
            assert_eq!(f32::from(face.capital_height().unwrap()), cap, "{family}");
            let table = signex_types::font::bundled_cap_height_per_em(family).unwrap();
            assert!((table - cap / upm).abs() < 1e-6, "{family}: {table}");
            assert!((em_for_glyph_height(alias, 1.27) - 1.27 / table).abs() < 1e-5);
        }
    }

    #[test]
    fn an_unknown_alias_keeps_the_fallback_ratio() {
        let em = em_for_glyph_height("F9", 1.0);
        assert!((em - 1.0 / signex_types::font::FALLBACK_MM_PER_EM).abs() < 1e-6);
    }
}
