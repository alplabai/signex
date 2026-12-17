//! A world-space [`Scene`] as an SVG document, headless (#3116).
//!
//! The editors fill a `Scene` through the renderer's own builders and replay
//! it onto a canvas; this replays the same buckets, in the same shared order
//! ([`GPU_SCENE_DRAW_ORDER`]), as SVG elements, one user unit per millimetre,
//! y down as the editors' canvases map it. Output is deterministic: every
//! number is printed with four decimals, trailing zeros trimmed.

use std::fmt::Write as _;

use signex_gfx::primitive::arc::Arc;
use signex_gfx::primitive::arc::{arc_is_full_turn_rad, ccw_wrapped_sweep_rad};
use signex_gfx::primitive::circle::Circle;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_gfx::primitive::text::{TextHAlign, TextItem, TextVAlign};
use signex_gfx::scene::{GPU_SCENE_DRAW_ORDER, Scene, SceneBucket};

/// How a scene is framed.
#[derive(Debug, Clone, Copy)]
pub struct SceneSvgOptions {
    /// Page colour, RGBA 0..=1.
    pub background: [f32; 4],
    /// Free margin around the drawn extent, mm.
    pub margin_mm: f32,
    /// Narrowest stroke drawn, mm: the canvases floor a hairline in pixels.
    pub min_stroke_mm: f32,
    /// The world rectangle `[x0, y0, x1, y1]`, mm, the page shows, instead
    /// of the drawn extent plus margin; the page is then returned even when
    /// the scene draws nothing in it.
    pub frame_mm: Option<[f32; 4]>,
}

impl SceneSvgOptions {
    /// The default framing on a page of the given colour; the caller picks it
    /// from its theme.
    pub fn new(background: [f32; 4]) -> Self {
        Self {
            background,
            margin_mm: 1.0,
            min_stroke_mm: 0.05,
            frame_mm: None,
        }
    }
}

/// Number text: four decimals, trailing zeros trimmed, no `-0`.
fn num(v: f32) -> String {
    let mut s = format!("{v:.4}");
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    if s == "-0" { "0".into() } else { s }
}

fn rgb(c: [f32; 4]) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

/// ` <attr>="#rrggbb"` plus `<attr>-opacity` when not opaque.
fn paint(attr: &str, c: [f32; 4]) -> String {
    if c[3] >= 0.999 {
        format!(" {attr}=\"{}\"", rgb(c))
    } else {
        format!(" {attr}=\"{}\" {attr}-opacity=\"{}\"", rgb(c), num(c[3]))
    }
}

/// The board width of one pixel of a screen-width line in a picture: the
/// ratsnest's 0.12 mm before it took a width on screen (#3983).
const SCREEN_PX_MM: f32 = 0.12;

#[derive(Default)]
struct Extent(Option<[f32; 4]>);

impl Extent {
    fn grow(&mut self, x: f32, y: f32, pad: f32) {
        if !(x.is_finite() && y.is_finite()) {
            return;
        }
        let e = self.0.get_or_insert([x, y, x, y]);
        *e = [
            e[0].min(x - pad),
            e[1].min(y - pad),
            e[2].max(x + pad),
            e[3].max(y + pad),
        ];
    }
}

/// Whether a replay writes SVG elements or only measures the extent.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Emit {
    Elements,
    ExtentOnly,
}

struct Writer<'a> {
    out: String,
    extent: Extent,
    opts: &'a SceneSvgOptions,
    emit: Emit,
}

impl Writer<'_> {
    fn width(&self, w: f32) -> f32 {
        w.max(self.opts.min_stroke_mm)
    }

    fn emits(&self) -> bool {
        self.emit == Emit::Elements
    }

    fn line(&mut self, l: &LineSegment) {
        // A picture has no screen: a screen-width line (the ratsnest, #3983)
        // is drawn SCREEN_PX_MM per pixel, the width it had on the board.
        let mm = if l.is_screen_width() {
            l.width * SCREEN_PX_MM
        } else {
            l.width
        };
        let w = self.width(mm);
        self.extent.grow(l.p0[0], l.p0[1], w / 2.0);
        self.extent.grow(l.p1[0], l.p1[1], w / 2.0);
        if !self.emits() {
            return;
        }
        let dash = if l.is_dashed() {
            format!(" stroke-dasharray=\"{} {}\"", num(w * 4.0), num(w * 3.0))
        } else if l.is_dotted() {
            // Round caps add w/2 at each end: a dot 2w long, then a 2w gap.
            format!(" stroke-dasharray=\"{} {}\"", num(w), num(w * 3.0))
        } else {
            String::new()
        };
        // A Square or Flat track end (#2575) is cut at the points; a dot is
        // always round.
        let cap = if l.is_flat_ended() && !l.is_dotted() {
            "butt"
        } else {
            "round"
        };
        let _ = writeln!(
            self.out,
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke-width=\"{}\" stroke-linecap=\"{cap}\"{}{dash}/>",
            num(l.p0[0]),
            num(l.p0[1]),
            num(l.p1[0]),
            num(l.p1[1]),
            num(w),
            paint("stroke", l.color)
        );
    }

    fn circle(&mut self, c: &Circle) {
        let r = c.radius.max(0.0);
        self.extent
            .grow(c.center[0], c.center[1], r + c.stroke_width.max(0.0) / 2.0);
        if !self.emits() {
            return;
        }
        let look = if c.is_filled() {
            paint("fill", c.color)
        } else {
            format!(
                " fill=\"none\" stroke-width=\"{}\"{}",
                num(self.width(c.stroke_width)),
                paint("stroke", c.color)
            )
        };
        let _ = writeln!(
            self.out,
            "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{look}/>",
            num(c.center[0]),
            num(c.center[1]),
            num(r)
        );
    }

    fn arc(&mut self, a: &Arc) {
        let w = self.width(a.width);
        self.extent
            .grow(a.center[0], a.center[1], a.radius + w / 2.0);
        if !self.emits() {
            return;
        }
        let at = |t: f32| {
            (
                a.center[0] + a.radius * t.cos(),
                a.center[1] + a.radius * t.sin(),
            )
        };
        let (x0, y0) = at(a.start_angle);
        let look = format!(
            " fill=\"none\" stroke-width=\"{}\"{}",
            num(w),
            paint("stroke", a.color)
        );
        if arc_is_full_turn_rad(a.start_angle, a.end_angle) {
            let _ = writeln!(
                self.out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"{look}/>",
                num(a.center[0]),
                num(a.center[1]),
                num(a.radius)
            );
            return;
        }
        let sweep = ccw_wrapped_sweep_rad(a.start_angle, a.end_angle);
        let (x1, y1) = at(a.start_angle + sweep);
        let large = u8::from(sweep > std::f32::consts::PI);
        let _ = writeln!(
            self.out,
            "<path d=\"M{} {} A{r} {r} 0 {large} 1 {} {}\"{look}/>",
            num(x0),
            num(y0),
            num(x1),
            num(y1),
            r = num(a.radius)
        );
    }

    fn polygon(&mut self, p: &GpuPolygon) {
        if p.vertices.len() < 2 {
            return;
        }
        let contours =
            || std::iter::once(&p.vertices).chain(p.holes.iter().filter(|h| h.len() >= 3));
        for v in contours().flatten() {
            self.extent.grow(v[0], v[1], 0.0);
        }
        if !self.emits() {
            return;
        }
        let mut d = String::new();
        for contour in contours() {
            for (i, v) in contour.iter().enumerate() {
                let _ = write!(
                    d,
                    "{}{} {}",
                    if i == 0 { 'M' } else { 'L' },
                    num(v[0]),
                    num(v[1])
                );
            }
            d.push('Z');
        }
        let fill = if p.fill_color[3] > 0.0 {
            paint("fill", p.fill_color)
        } else {
            " fill=\"none\"".into()
        };
        let stroke = p.stroke_color.map_or(String::new(), |c| {
            format!(
                " stroke-width=\"{}\" stroke-linejoin=\"round\"{}",
                num(self.width(p.stroke_width)),
                paint("stroke", c)
            )
        });
        let _ = writeln!(
            self.out,
            "<path d=\"{d}\" fill-rule=\"evenodd\"{fill}{stroke}/>"
        );
    }

    fn text(&mut self, t: &TextItem) {
        if t.content.is_empty() {
            return;
        }
        let em = t.size_mm / signex_types::font::mm_per_em(t.family.as_deref());
        let lines = text_lines(&t.content);
        let line_h = em * signex_types::font::TEXT_LINE_HEIGHT_EM;
        let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        self.grow_text_box(t, [em * 0.6 * widest as f32, line_h * lines.len() as f32]);
        if !self.emits() {
            return;
        }
        let anchor = match t.h_align {
            TextHAlign::Left => "start",
            TextHAlign::Center => "middle",
            TextHAlign::Right => "end",
        };
        // The line box is `TEXT_LINE_HEIGHT_EM` tall; the baseline sits in it.
        // A block of n lines moves up by the share of its n - 1 extra lines
        // that its vertical alignment puts above the anchor.
        let (baseline, above) = match t.v_align {
            TextVAlign::Top => (em * 0.9, 0.0),
            TextVAlign::Center => (em * 0.35, 0.5),
            TextVAlign::Bottom => (-em * 0.2, 1.0),
        };
        let first_y =
            t.position[1] + baseline - above * line_h * lines.len().saturating_sub(1) as f32;
        let turn = if t.rotation.abs() > 1e-6 {
            format!(
                " transform=\"rotate({} {} {})\"",
                num(t.rotation.to_degrees()),
                num(t.position[0]),
                num(t.position[1])
            )
        } else {
            String::new()
        };
        let weight = if t.bold { " font-weight=\"bold\"" } else { "" };
        let style = if t.italic {
            " font-style=\"italic\""
        } else {
            ""
        };
        let family = t
            .family
            .as_deref()
            .unwrap_or(signex_types::font::BUNDLED_DEFAULT_FAMILY);
        let x = num(t.position[0]);
        let body = if let [line] = lines.as_slice() {
            escape(line)
        } else {
            // One tspan per line at an absolute baseline: an empty line has no
            // glyph a relative `dy` could move, so it is left out.
            let mut body = String::new();
            for (i, line) in lines.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                let y = num(first_y + line_h * i as f32);
                let _ = write!(body, "<tspan x=\"{x}\" y=\"{y}\">{}</tspan>", escape(line));
            }
            body
        };
        let _ = writeln!(
            self.out,
            "<text x=\"{x}\" y=\"{}\" font-size=\"{}\" font-family=\"{}, sans-serif\" text-anchor=\"{anchor}\"{weight}{style}{}{turn}>{body}</text>",
            num(first_y),
            num(em),
            escape(family),
            paint("fill", t.color),
        );
    }

    /// Grow the extent by the `size` box `t` is aligned to at its position,
    /// turned by its rotation about that position. A box that does not
    /// resolve to finite corners grows the extent by the anchor alone.
    fn grow_text_box(&mut self, t: &TextItem, size: [f32; 2]) {
        if !(t.rotation.is_finite() && size[0].is_finite() && size[1].is_finite()) {
            self.extent.grow(t.position[0], t.position[1], 0.0);
            return;
        }
        let left = match t.h_align {
            TextHAlign::Left => 0.0,
            TextHAlign::Center => -0.5 * size[0],
            TextHAlign::Right => -size[0],
        };
        let top = match t.v_align {
            TextVAlign::Top => 0.0,
            TextVAlign::Center => -0.5 * size[1],
            TextVAlign::Bottom => -size[1],
        };
        let (sin, cos) = t.rotation.sin_cos();
        for (dx, dy) in [
            (left, top),
            (left + size[0], top),
            (left, top + size[1]),
            (left + size[0], top + size[1]),
        ] {
            self.extent.grow(
                t.position[0] + dx * cos - dy * sin,
                t.position[1] + dx * sin + dy * cos,
                0.0,
            );
        }
    }

    fn ordered(&mut self, items: &[OrderedItem]) {
        for item in items {
            match item {
                OrderedItem::Line(l) => self.line(l),
                OrderedItem::Circle(c) => self.circle(c),
                OrderedItem::Arc(a) => self.arc(a),
                OrderedItem::Polygon(p) => self.polygon(p),
            }
        }
    }
}

/// The lines of a text item, split where the shaper breaks: `\n`, `\r\n`
/// and a lone `\r`.
fn text_lines(content: &str) -> Vec<&str> {
    content
        .split("\r\n")
        .flat_map(|l| l.split(['\n', '\r']))
        .collect()
}

/// `s` as XML character data: markup escaped, and characters XML 1.0 does
/// not allow (C0 controls other than tab, newline and carriage return, and
/// U+FFFE / U+FFFF) dropped.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(ch),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => out.push(ch),
        }
    }
    out
}

/// `scene`'s base buckets as an SVG document sized to its drawn extent, or
/// `None` when it draws nothing. Overlay and marker buckets are editing aids
/// and are left out.
pub fn scene_to_svg(scene: &Scene, opts: &SceneSvgOptions) -> Option<String> {
    let w = replay(scene, opts, Emit::Elements);
    let ([x0, y0, x1, y1], m) = match opts.frame_mm {
        Some(frame) => (frame, 0.0),
        None => (w.extent.0?, opts.margin_mm),
    };
    let (x, y, width, height) = (x0 - m, y0 - m, (x1 - x0) + 2.0 * m, (y1 - y0) + 2.0 * m);
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}mm\" height=\"{}mm\">\n<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}/>\n{}</svg>\n",
        num(x),
        num(y),
        num(width),
        num(height),
        num(width),
        num(height),
        num(x),
        num(y),
        num(width),
        num(height),
        paint("fill", opts.background),
        w.out
    ))
}

/// The extent `[x0, y0, x1, y1]`, mm, of what `scene` draws as
/// [`scene_to_svg`] would, with no margin; `None` when it draws nothing.
pub fn scene_extent_mm(scene: &Scene, opts: &SceneSvgOptions) -> Option<[f32; 4]> {
    replay(scene, opts, Emit::ExtentOnly).extent.0
}

fn replay<'a>(scene: &Scene, opts: &'a SceneSvgOptions, emit: Emit) -> Writer<'a> {
    let mut w = Writer {
        out: String::new(),
        extent: Extent::default(),
        opts,
        emit,
    };
    for bucket in GPU_SCENE_DRAW_ORDER {
        match bucket {
            SceneBucket::Drawings => w.ordered(&scene.drawings),
            SceneBucket::DrawingsFront => w.ordered(&scene.drawings_front),
            SceneBucket::Polygons => scene.polygons.iter().for_each(|p| w.polygon(p)),
            SceneBucket::TopPolygons => scene.top_polygons.iter().for_each(|p| w.polygon(p)),
            SceneBucket::Lines => scene.lines.iter().for_each(|l| w.line(l)),
            SceneBucket::Arcs => scene.arcs.iter().for_each(|a| w.arc(a)),
            SceneBucket::Circles => scene.circles.iter().for_each(|c| w.circle(c)),
            SceneBucket::Texts => scene.texts.iter().for_each(|t| w.text(t)),
            _ => {}
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_trimmed_and_never_negative_zero() {
        assert_eq!(num(1.5), "1.5");
        assert_eq!(num(2.0), "2");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(0.12345), "0.1235");
    }

    #[test]
    fn an_empty_scene_draws_nothing() {
        assert!(
            scene_to_svg(
                &Scene::default(),
                &SceneSvgOptions::new([1.0, 1.0, 1.0, 1.0])
            )
            .is_none()
        );
    }

    #[test]
    fn a_frame_sets_the_page_even_for_an_empty_scene() {
        let mut opts = SceneSvgOptions::new([1.0, 1.0, 1.0, 1.0]);
        opts.frame_mm = Some([2.0, 3.0, 12.0, 8.0]);
        let svg = scene_to_svg(&Scene::default(), &opts).expect("the frame is the page");
        assert!(svg.contains("viewBox=\"2 3 10 5\""), "{svg}");
        assert_eq!(scene_extent_mm(&Scene::default(), &opts), None);
    }

    #[test]
    fn a_line_and_a_half_turn_arc_are_emitted() {
        let mut scene = Scene::default();
        scene.lines.push(LineSegment {
            p0: [0.0, 0.0],
            p1: [2.0, 0.0],
            width: 0.2,
            color: [1.0, 0.0, 0.0, 1.0],
            style: 0,
            _pad: 0,
        });
        scene.arcs.push(Arc {
            center: [0.0, 0.0],
            radius: 1.0,
            start_angle: 0.0,
            end_angle: std::f32::consts::PI,
            width: 0.1,
            color: [0.0, 0.0, 1.0, 1.0],
            _pad: [0.0; 3],
        });
        let svg = scene_to_svg(&scene, &SceneSvgOptions::new([1.0, 1.0, 1.0, 1.0])).unwrap();
        assert!(
            svg.contains("<line x1=\"0\" y1=\"0\" x2=\"2\" y2=\"0\""),
            "{svg}"
        );
        assert!(svg.contains("A1 1 0 0 1 -1 0"), "{svg}");
        assert!(svg.contains("stroke=\"#ff0000\""), "{svg}");
    }

    #[test]
    fn a_dotted_line_is_written_dotted_with_round_caps() {
        let mut scene = Scene::default();
        scene.lines.push(LineSegment {
            p0: [0.0, 0.0],
            p1: [5.0, 0.0],
            width: 0.2,
            color: [0.0, 0.0, 0.0, 1.0],
            style: LineSegment::STYLE_DOTTED | LineSegment::STYLE_FLAT_ENDS,
            _pad: 0,
        });
        let svg = scene_to_svg(&scene, &SceneSvgOptions::new([1.0; 4])).unwrap();
        assert!(svg.contains("stroke-dasharray=\"0.2 0.6\""), "{svg}");
        assert!(svg.contains("stroke-linecap=\"round\""), "{svg}");
    }

    #[test]
    fn measuring_the_extent_writes_no_elements() {
        let mut scene = text_scene(label("NET\nA", TextHAlign::Right, TextVAlign::Center));
        scene.circles.push(Circle {
            center: [4.0, 4.0],
            radius: 1.0,
            stroke_width: 0.1,
            color: [0.0, 0.0, 0.0, 1.0],
        });
        scene.polygons.push(GpuPolygon {
            vertices: vec![[-3.0, 0.0], [-2.0, 0.0], [-2.0, 6.0]],
            fill_color: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        });
        let opts = SceneSvgOptions::new([1.0; 4]);
        let measured = replay(&scene, &opts, Emit::ExtentOnly);
        assert!(measured.out.is_empty(), "{}", measured.out);
        let written = replay(&scene, &opts, Emit::Elements);
        assert!(!written.out.is_empty());
        assert_eq!(measured.extent.0, written.extent.0);
        assert_eq!(scene_extent_mm(&scene, &opts), written.extent.0);
    }

    fn text_scene(t: TextItem) -> Scene {
        let mut scene = Scene::default();
        scene.texts.push(t);
        scene
    }

    fn label(content: &str, h_align: TextHAlign, v_align: TextVAlign) -> TextItem {
        TextItem {
            content: content.into(),
            size_mm: 1.0,
            color: [0.0, 0.0, 0.0, 1.0],
            h_align,
            v_align,
            ..Default::default()
        }
    }

    #[test]
    fn aligned_text_grows_the_extent_by_its_aligned_box() {
        let opts = SceneSvgOptions::new([1.0; 4]);
        let em = 1.0 / signex_types::font::mm_per_em(None);
        let width = em * 0.6 * 10.0;
        let left = label("ABCDEFGHIJ", TextHAlign::Left, TextVAlign::Top);
        let [x0, y0, x1, y1] = scene_extent_mm(&text_scene(left), &opts).unwrap();
        assert!(x0.abs() < 1e-4 && (x1 - width).abs() < 1e-4, "{x0}..{x1}");
        let height = em * signex_types::font::TEXT_LINE_HEIGHT_EM;
        assert!(y0.abs() < 1e-4 && (y1 - height).abs() < 1e-4, "{y0}..{y1}");

        let right = label("ABCDEFGHIJ", TextHAlign::Right, TextVAlign::Bottom);
        let [x0, y0, x1, y1] = scene_extent_mm(&text_scene(right), &opts).unwrap();
        assert!((x0 + width).abs() < 1e-4 && x1.abs() < 1e-4, "{x0}..{x1}");
        assert!((y0 + height).abs() < 1e-4 && y1.abs() < 1e-4, "{y0}..{y1}");

        // Three lines are three line boxes tall.
        let block = label("a\nb\nc", TextHAlign::Left, TextVAlign::Top);
        let [_, _, _, y1] = scene_extent_mm(&text_scene(block), &opts).unwrap();
        assert!((y1 - 3.0 * height).abs() < 1e-4, "{y1}");

        // Turned a quarter, a left-aligned label runs down from its anchor.
        let mut turned = label("ABCDEFGHIJ", TextHAlign::Left, TextVAlign::Top);
        turned.rotation = std::f32::consts::FRAC_PI_2;
        let [_, y0, _, y1] = scene_extent_mm(&text_scene(turned), &opts).unwrap();
        assert!(y0.abs() < 1e-4 && (y1 - width).abs() < 1e-4, "{y0}..{y1}");
    }

    #[test]
    fn text_with_a_non_finite_rotation_still_frames_its_anchor() {
        let opts = SceneSvgOptions::new([1.0; 4]);
        let mut lost = label("ABC", TextHAlign::Left, TextVAlign::Top);
        lost.position = [3.0, 4.0];
        lost.rotation = f32::NAN;
        assert_eq!(
            scene_extent_mm(&text_scene(lost), &opts),
            Some([3.0, 4.0, 3.0, 4.0])
        );
    }

    #[test]
    fn multi_line_text_writes_one_tspan_per_line() {
        let opts = SceneSvgOptions::new([1.0; 4]);
        let note = label("one\ntwo\r\nthree", TextHAlign::Left, TextVAlign::Top);
        let svg = scene_to_svg(&text_scene(note), &opts).unwrap();
        assert_eq!(svg.matches("<tspan ").count(), 3, "{svg}");
        let em = 1.0 / signex_types::font::mm_per_em(None);
        let line_h = em * signex_types::font::TEXT_LINE_HEIGHT_EM;
        for (i, word) in ["one", "two", "three"].iter().enumerate() {
            let y = num(em * 0.9 + line_h * i as f32);
            let tspan = format!("<tspan x=\"0\" y=\"{y}\">{word}</tspan>");
            assert!(svg.contains(&tspan), "{tspan} in {svg}");
        }
        // A bottom-aligned block ends on the anchor's line.
        let bottom = label("one\ntwo", TextHAlign::Left, TextVAlign::Bottom);
        let svg = scene_to_svg(&text_scene(bottom), &opts).unwrap();
        let last = format!("<tspan x=\"0\" y=\"{}\">two</tspan>", num(-em * 0.2));
        assert!(svg.contains(&last), "{last} in {svg}");
    }

    #[test]
    fn control_characters_are_dropped_from_svg_text() {
        assert_eq!(escape("a\u{1}b\u{1f}c\u{ffff}<&>\t"), "abc&lt;&amp;&gt;\t");
        let opts = SceneSvgOptions::new([1.0; 4]);
        let svg = scene_to_svg(
            &text_scene(label("R\u{7}1", TextHAlign::Left, TextVAlign::Top)),
            &opts,
        )
        .unwrap();
        assert!(svg.contains(">R1</text>"), "{svg}");
    }
}
