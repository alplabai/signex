//! #3569 (#3147 follow-up): the window's board and `render_view`'s image of
//! it carry the same ink, colour by colour, with the text masked. Catches a
//! layer or object kind missing from one of them, which the scene tests
//! (`pcb::still::tests`) miss when both share a lowering bug.
//!
//! The window side is the default board path only, the CPU mount
//! (`feature_flags::PCB_GPU_RENDER_DEFAULT` is off): the background canvas,
//! the board content layer and the footprint text layer that
//! `app/view/mod.rs` stacks, drawn by iced's software renderer
//! (`layout_probe::headless_renderer`, vello_cpu), so CI needs no GPU. The
//! GPU mount (Preferences, GPU Render) is not covered here. The selection,
//! extension marks and variant tag layers above take input or show state;
//! they are left out.
//!
//! Both are drawn 300 x 300 px over the 12 mm square round the origin that
//! `render_view_board_tests` frames, 25 px per mm. Pixels are not compared
//! one by one, because the two rasterisers anti-alias edges differently.
//! Each colour the render's scene paints is an ink. Each image is drawn a
//! second time with nothing on the board, which gives the ground under
//! every pixel (the window's workspace, sheet and board area; the render's
//! background and board area). A pixel counts for the ink whose mix with
//! that ground it lies on, within `MATCH`, by how much of the ink it shows.
//! The ink of a colour is that coverage summed, so an anti-aliased edge
//! counts the same over the window's workspace as over the render's darker
//! background, and the two sums must agree within `allowed`.
//!
//! Text is masked: the window's text layer is drawn once with and once
//! without, and the pixels it changes, grown by `MASK_GROW_PX`, are left
//! out of both images. The render leaves board text out, and the faces are
//! hinted differently. The window's grid, origin marker, ratsnest and DRC
//! markers are switched off, because the render leaves them out by decision
//! (`docs/DECISIONS.md`, 2026-12-05, `render_view` on a board). Board views
//! keep the dark board canvas in both themes (`Signex::sync_theme`), so the
//! window is drawn once and the render in Light and in Dark.

use std::path::Path;

use iced::advanced::renderer::Headless as _;
use iced::widget::{canvas, stack};
use iced::{Color, Element, Length, Rectangle, Size, Theme, Widget as _};
use iced_runtime::UserInterface;
use iced_runtime::user_interface::Cache;
use serde_json::json;
use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::scene::Scene;
use signex_gfx::style::ColorSlot;
use signex_output::view_raster::{ViewRect, image_bounds};
use signex_renderer::pcb::{PcbSnapshot, still_scene};
use signex_renderer::theme::ResolvedTheme;
use signex_types::pcb::{Footprint, PcbBoard, Point, Segment, Via, Zone};
use signex_types::pcb_layer::{BOARD_OUTLINE, CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbKeepout};
use signex_types::sketch::attr::KeepoutKinds;
use uuid::Uuid;

use super::render_raster::scene_png;
use super::render_view_board_tests::{HALF_MM, SIDE, board_app, silk_line, square_round_zero};
use super::render_view_tests::{answer, document, image_of};
use crate::app::{Message, Signex};
use crate::pcb_canvas::{BoardContentLayer, BoardTextLayer, PcbCanvas};

/// A pixel shows an ink when no channel is further than this, out of 255,
/// from the ink's mix with the ground under it: the per-channel match
/// `content_pixel_tests` uses.
const MATCH: u8 = 24;
/// The least coverage a pixel counts for an ink with: below it a pixel is
/// ground with noise.
const MIN_COVERAGE: f32 = 0.05;
/// How far the text mask is grown round the pixels the text layer changes:
/// the anti-aliased fringe the two rasterisers place differently.
const MASK_GROW_PX: usize = 2;
/// The bound: a colour's two ink totals may differ by the larger of this
/// share of the render's total and [`EDGE_SLACK`] times the colour's edge
/// pixels, since the rasterisers differ only in how they cover an edge.
/// 2 % covers a fill with a short edge.
///
/// Measured 2026-12-05 on gw2 (vello_cpu) at 2ca7d3f18, Light and Dark
/// identical, text mask 468 px (render / window / edge px):
///
/// | ink                  | render | window | edge |
/// |----------------------|--------|--------|------|
/// | top copper           | 2109.8 | 2110.0 | 1086 |
/// | top copper a=0.38    | 6984.0 | 6984.3 |  334 |
/// | bottom copper a=0.35 |  375.2 |  375.2 |   78 |
/// | keepout              |  765.7 |  804.6 |  446 |
/// | keepout a=0.50       |  331.4 |  268.1 |  338 |
/// | board edge           | 3626.4 | 3745.7 | 1996 |
/// | top silkscreen       | 2627.0 | 2623.8 |  460 |
///
/// The worst margin, keepout a=0.50, is 63.3, or 0.187 per edge pixel. It
/// is anti-aliasing of the 2 px, half-alpha diagonal hatch line, which both
/// sides draw the same way. [`EDGE_SLACK`] allows about twice that margin:
/// 126.75 there, 167.25 for keepout (38.9 measured), 748.5 for the board
/// edge (119.3 measured).
const RELATIVE_SLACK: f64 = 0.02;
/// See [`RELATIVE_SLACK`]: about twice the worst measured difference per
/// edge pixel (0.187).
const EDGE_SLACK: f64 = 0.375;
/// The window's camera for the render's region: the origin at the centre
/// of the image, 25 px per mm.
const CAMERA: (f32, f32, f32) = (
    SIDE as f32 / 2.0,
    SIDE as f32 / 2.0,
    SIDE as f32 / (2.0 * HALF_MM as f32),
);

/// One colour's ink in both images.
#[derive(Debug, Clone)]
struct InkRow {
    name: String,
    /// Ink of the colour in the render, in whole pixels of coverage.
    render: f64,
    /// Ink of the colour in the window, in whole pixels of coverage.
    window: f64,
    /// Render pixels showing the colour beside a pixel that does not.
    edge: usize,
}

impl InkRow {
    fn allowed(&self) -> f64 {
        let relative = RELATIVE_SLACK * self.render;
        let edge = EDGE_SLACK * self.edge as f64;
        relative.max(edge)
    }

    fn holds(&self) -> bool {
        (self.render - self.window).abs() <= self.allowed()
    }
}

/// The rows as a table, one colour a line, failures marked.
fn table(rows: &[InkRow]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "{} {}: render {:.1} window {:.1} edge {} allowed {:.1}",
                if row.holds() { "  " } else { "!!" },
                row.name,
                row.render,
                row.window,
                row.edge,
                row.allowed(),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A colour the render's scene paints, RGBA 0..=1, and what it is called.
#[derive(Debug, Clone)]
struct Ink {
    name: String,
    rgba: [f32; 4],
}

/// The 8-bit RGB of an RGBA colour, 0..=1.
fn rgb8(rgba: [f32; 4]) -> [u8; 3] {
    [rgba[0], rgba[1], rgba[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn matches(a: [u8; 3], b: [u8; 3], within: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= within)
}

/// `rgba` drawn over the opaque `ground`.
fn over(rgba: [f32; 4], ground: [u8; 3]) -> [u8; 3] {
    let a = rgba[3].clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        let g = f32::from(ground[i]) / 255.0;
        let c = rgba[i].clamp(0.0, 1.0) * a + g * (1.0 - a);
        (c * 255.0).round() as u8
    })
}

/// The 8-bit alpha of an RGBA colour, 0..=1.
fn alpha8(rgba: [f32; 4]) -> u8 {
    (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The layer colours a scene colour is named by.
fn names(theme: &ResolvedTheme) -> Vec<(&'static str, [u8; 3])> {
    let layer = |l: PcbLayer| rgb8(theme.board_layer_color(l));
    let multi = crate::styles::board_canvas_colors()
        .board_layer_colors()
        .multi_layer;
    vec![
        ("top copper", layer(PcbLayer::Copper(CopperLayer::Top))),
        (
            "bottom copper",
            layer(PcbLayer::Copper(CopperLayer::Bottom)),
        ),
        ("multi-layer", [multi.r, multi.g, multi.b]),
        (
            "top silkscreen",
            layer(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)),
        ),
        ("board edge", layer(BOARD_OUTLINE)),
        ("keepout", rgb8(theme.color(ColorSlot::Keepout))),
        ("board opening", rgb8(theme.color(ColorSlot::BoardOpening))),
    ]
}

/// The colours `item` paints, pushed onto `out`.
fn item_colours(item: &OrderedItem, out: &mut Vec<[f32; 4]>) {
    match item {
        OrderedItem::Line(l) => out.push(l.color),
        OrderedItem::Circle(c) => out.push(c.color),
        OrderedItem::Arc(a) => out.push(a.color),
        OrderedItem::Polygon(p) => {
            out.push(p.fill_color);
            out.extend(p.stroke_color);
        }
    }
}

/// Every colour the buckets of `scene` paint, repeats included.
fn scene_colours(scene: &Scene) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = Vec::new();
    for l in scene.lines.iter().chain(&scene.overlay_lines) {
        out.push(l.color);
    }
    for c in scene.circles.iter().chain(&scene.overlay_circles) {
        out.push(c.color);
    }
    for a in &scene.arcs {
        out.push(a.color);
    }
    let polygons = (scene.polygons.iter())
        .chain(&scene.top_polygons)
        .chain(&scene.overlay_polygons);
    for p in polygons {
        out.push(p.fill_color);
        out.extend(p.stroke_color);
    }
    for item in scene.drawings.iter().chain(&scene.drawings_front) {
        item_colours(item, &mut out);
    }
    out
}

/// Every distinct colour `scene` paints, named by its layer colour and its
/// alpha (a via shows the active copper, top copper, so it counts there).
fn inks(scene: &Scene, theme: &ResolvedTheme) -> Vec<Ink> {
    let colours = scene_colours(scene);
    let named = names(theme);
    let mut out: Vec<Ink> = Vec::new();
    for rgba in colours {
        let alpha = alpha8(rgba);
        if alpha == 0 {
            continue;
        }
        let key = (rgb8(rgba), alpha);
        let seen = |ink: &Ink| (rgb8(ink.rgba), alpha8(ink.rgba)) == key;
        if out.iter().any(seen) {
            continue;
        }
        let [r, g, b] = rgb8(rgba);
        let base = named
            .iter()
            .find(|(_, c)| matches(*c, [r, g, b], 1))
            .map_or_else(
                || format!("#{r:02x}{g:02x}{b:02x}"),
                |(n, _)| (*n).to_string(),
            );
        let name = if alpha == 255 {
            base
        } else {
            format!("{base} a={:.2}", rgba[3])
        };
        out.push(Ink { name, rgba });
    }
    out
}

/// How much of ink `rgba` covers the pixel `px` drawn over `ground`, 0..=1,
/// and how far `px` is from that mix on its worst channel; `None` when the
/// ink cannot be told from the ground there.
fn coverage(px: [u8; 3], ground: [u8; 3], rgba: [f32; 4]) -> Option<(f32, f32)> {
    let full = over(rgba, ground);
    if matches(full, ground, MATCH) {
        return None;
    }
    let d: [f32; 3] = std::array::from_fn(|i| f32::from(full[i]) - f32::from(ground[i]));
    let v: [f32; 3] = std::array::from_fn(|i| f32::from(px[i]) - f32::from(ground[i]));
    let along = (0..3).map(|i| v[i] * d[i]).sum::<f32>() / (0..3).map(|i| d[i] * d[i]).sum::<f32>();
    let c = along.clamp(0.0, 1.0);
    let off = (0..3)
        .map(|i| (v[i] - c * d[i]).abs())
        .fold(0.0_f32, f32::max);
    Some((c, off))
}

/// The ink each pixel of `pixels` shows and how much of it, over the same
/// pixel of `ground` (the image drawn with nothing on the board): the ink
/// whose ground-to-ink mix the pixel lies nearest, within `MATCH`, with at
/// least `MIN_COVERAGE`. `None` for a masked pixel, the ground or no ink.
fn classify(
    pixels: &[u8],
    ground: &[u8],
    mask: &[bool],
    inks: &[Ink],
) -> Vec<Option<(usize, f32)>> {
    let rgb = |p: &[u8]| [p[0], p[1], p[2]];
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ground.as_chunks::<4>().0)
        .zip(mask)
        .map(|((px, under), masked)| {
            if *masked {
                return None;
            }
            (inks.iter().enumerate())
                .filter_map(|(k, ink)| {
                    let (c, off) = coverage(rgb(px), rgb(under), ink.rgba)?;
                    (c >= MIN_COVERAGE && off <= f32::from(MATCH)).then_some((k, c, off))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(k, c, _)| (k, c))
        })
        .collect()
}

/// Whether a pixel shows ink `k` at all.
fn shows(class: Option<(usize, f32)>, k: usize) -> bool {
    class.is_some_and(|(i, _)| i == k)
}

/// Pixels showing ink `k` with a 4-neighbour that does not.
fn edge_len(classes: &[Option<(usize, f32)>], k: usize) -> usize {
    let side = SIDE as usize;
    let mut n = 0;
    for y in 0..side {
        for x in 0..side {
            if !shows(classes[y * side + x], k) {
                continue;
            }
            let other = |nx: usize, ny: usize| !shows(classes[ny * side + nx], k);
            let beside = (x > 0 && other(x - 1, y))
                || (x + 1 < side && other(x + 1, y))
                || (y > 0 && other(x, y - 1))
                || (y + 1 < side && other(x, y + 1));
            if beside {
                n += 1;
            }
        }
    }
    n
}

/// One image and the same image with nothing drawn on the board, RGBA.
struct Drawn<'a> {
    pixels: &'a [u8],
    ground: &'a [u8],
}

/// The ink rows of `window` against `render`, `mask` left out; `Err` with
/// the table when a colour's ink differs by more than allowed.
fn compare(
    window: Drawn<'_>,
    render: Drawn<'_>,
    mask: &[bool],
    inks: &[Ink],
) -> Result<Vec<InkRow>, String> {
    let in_render = classify(render.pixels, render.ground, mask, inks);
    let in_window = classify(window.pixels, window.ground, mask, inks);
    let ink = |classes: &[Option<(usize, f32)>], k: usize| -> f64 {
        (classes.iter().flatten())
            .filter(|(i, _)| *i == k)
            .map(|(_, c)| f64::from(*c))
            .sum()
    };
    let rows: Vec<InkRow> = (inks.iter().enumerate())
        .map(|(k, colour)| InkRow {
            name: colour.name.clone(),
            render: ink(&in_render, k),
            window: ink(&in_window, k),
            edge: edge_len(&in_render, k),
        })
        .filter(|row| row.render > 0.0 || row.window > 0.0)
        .collect();
    if rows.iter().all(InkRow::holds) {
        Ok(rows)
    } else {
        Err(table(&rows))
    }
}

/// Which layers of the window's stack are drawn.
#[derive(Clone, Copy, PartialEq)]
enum Layers {
    /// The background canvas alone: the ground under the board.
    Ground,
    /// The background and the board content.
    Board,
    /// The background, the board content and the text: the window.
    All,
}

/// The window's CPU mount stack for `pcb`, up to `layers`, drawn by the
/// software renderer as RGBA pixels.
fn window_pixels(pcb: &PcbCanvas, layers_drawn: Layers) -> Vec<u8> {
    let base = canvas(pcb).width(Length::Fill).height(Length::Fill);
    let mut layers = stack![base];
    if layers_drawn != Layers::Ground {
        layers = layers.push(BoardContentLayer::new(pcb, 1.0).into());
    }
    if layers_drawn == Layers::All {
        layers = layers.push(BoardTextLayer::new(pcb, 1.0).into());
    }
    let element: Element<'_, Message> = layers.width(Length::Fill).height(Length::Fill).boxed();
    let window = Size::new(SIDE as f32, SIDE as f32);
    let mut renderer = crate::layout_probe::headless_renderer();
    let mut ui = UserInterface::build(element, window, Cache::default(), &mut renderer);
    iced::advanced::Renderer::reset(&mut renderer, Rectangle::with_size(window));
    ui.draw(
        &mut renderer,
        &Theme::Dark,
        &iced::advanced::renderer::Style {
            text_color: Color::WHITE,
        },
        iced::mouse::Cursor::Unavailable,
    );
    let iced::Renderer::Secondary(software) = &mut renderer else {
        panic!("the probe renderer is the software one");
    };
    software.screenshot(Size::new(SIDE, SIDE), 1.0, Color::BLACK)
}

/// The pixels the text layer changes, grown by `MASK_GROW_PX`.
fn text_mask(with_text: &[u8], without: &[u8]) -> Vec<bool> {
    let side = SIDE as usize;
    let changed: Vec<bool> = with_text
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without.as_chunks::<4>().0)
        .map(|(a, b)| a[..3] != b[..3])
        .collect();
    let mut mask = vec![false; changed.len()];
    for y in 0..side {
        for x in 0..side {
            if !changed[y * side + x] {
                continue;
            }
            let (y0, y1) = (
                y.saturating_sub(MASK_GROW_PX),
                (y + MASK_GROW_PX).min(side - 1),
            );
            let (x0, x1) = (
                x.saturating_sub(MASK_GROW_PX),
                (x + MASK_GROW_PX).min(side - 1),
            );
            for my in y0..=y1 {
                for mx in x0..=x1 {
                    mask[my * side + mx] = true;
                }
            }
        }
    }
    mask
}

/// A board 10 mm square round the origin, so its edge is in the frame,
/// with a top track ending on a via, a top and a bottom SMD pad of J1 with
/// its designator on the top silkscreen, a net-1 pour, the silkscreen line
/// of `render_view_board_tests` and a routing keepout. Nothing overlaps,
/// so each colour's ink is its own.
fn board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline = [(-5.0, -5.0), (5.0, -5.0), (5.0, 5.0), (-5.0, 5.0)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    let footprint: Footprint = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(), "reference": "J1", "value": "CONN",
        "position": { "x": -2.5, "y": 2.5 }, "rotation": 0.0, "layer": "TopCopper",
        "pads": [
            { "uuid": Uuid::now_v7(), "number": "1", "pad_type": "smd", "shape": "rect",
              "position": { "x": 0.0, "y": 0.0 }, "size": { "x": 1.0, "y": 0.6 },
              "drill": null, "layers": ["TopCopper"], "net": null },
            { "uuid": Uuid::now_v7(), "number": "2", "pad_type": "smd", "shape": "rect",
              "position": { "x": 1.5, "y": 0.0 }, "size": { "x": 1.0, "y": 0.6 },
              "drill": null, "layers": ["BottomCopper"], "net": null },
        ],
        "properties": [
            { "key": "Reference", "value": "J1", "position": { "x": 0.0, "y": 1.5 },
              "rotation": 0.0, "layer": "TopSilkscreen", "font_size": 0.8 },
        ],
    }))
    .expect("a footprint");
    board.footprints.push(footprint);
    let track: Segment = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(), "start": { "x": -4.5, "y": 0.5 }, "end": { "x": 0.5, "y": 0.5 },
        "width": 0.3, "layer": "TopCopper", "net": 2,
    }))
    .expect("a track");
    board.segments.push(track);
    let via: Via = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(), "position": { "x": 0.5, "y": 0.5 },
        "diameter": 0.8, "drill": 0.4, "layers": ["TopCopper", "BottomCopper"], "net": 2,
    }))
    .expect("a via");
    board.vias.push(via);
    let pour: Zone = serde_json::from_value(json!({
        "uuid": Uuid::now_v7(), "net": 1, "layer": "TopCopper", "fill_type": "pour",
        "clearance": 0.3,
        "outline": [
            { "x": 1.5, "y": 0.5 }, { "x": 4.5, "y": 0.5 },
            { "x": 4.5, "y": 4.5 }, { "x": 1.5, "y": 4.5 },
        ],
    }))
    .expect("a pour");
    board.zones.push(pour);
    board.graphics.push(silk_line());
    let keepout = PcbKeepout {
        uuid: Uuid::now_v7(),
        boundary: [(-4.5, -2.3), (-1.5, -2.3), (-1.5, -0.8), (-4.5, -0.8)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: KeepoutKinds {
            no_routing: true,
            ..Default::default()
        },
    };
    board.sketch = Some(BoardSketch {
        keepouts: vec![keepout],
        ..BoardSketch::default()
    });
    board
}

/// The render of the framed square in `theme`, as RGBA pixels.
fn render_pixels(app: &mut Signex, path: &Path, theme: &str) -> Vec<u8> {
    // The square round the model's zero, in the board's edit frame (#4103).
    let region = square_round_zero(app, path);
    let size = SIDE.to_string();
    let rendered = answer(
        app,
        &[
            &document(path),
            &region,
            &format!("width={size}"),
            &format!("height={size}"),
            &format!("theme={theme}"),
        ],
    );
    image_of(&rendered).into_raw()
}

/// The colours the render draws `path` with, from its own scene built as
/// `render_view` builds it, and the render's ground: that scene's board
/// area alone, rasterised as `render_view` rasterises (`scene_png`), RGBA.
fn render_side(app: &Signex, path: &Path) -> (Vec<Ink>, Vec<u8>) {
    let board = (app.document_state.pcb_board(path))
        .expect("the board is open")
        .clone();
    let fills = pcb_geom::zone_fills(&board);
    let snapshot = app
        .pcb_document_snapshot_for(path, &board)
        .with_zone_fills(&fills);
    let colors = crate::styles::board_canvas_colors();
    let theme = ResolvedTheme::from_canvas_colors(colors);
    let scene = still_scene(snapshot, &theme);
    let area = theme.color(ColorSlot::BoardArea);
    let ground_scene = Scene {
        polygons: (scene.polygons.iter())
            .filter(|p| p.fill_color == area && p.stroke_color.is_none())
            .cloned()
            .collect(),
        ..Scene::default()
    };
    let region = ViewRect::from_corners([-HALF_MM, -HALF_MM], [HALF_MM, HALF_MM]);
    let shown = image_bounds(region, SIDE, SIDE).expect("the region has an area");
    let bg = colors.background;
    let bg = [bg.r, bg.g, bg.b, bg.a].map(|v| f32::from(v) / 255.0);
    let png = scene_png(&ground_scene, shown, SIDE, SIDE, bg).expect("the ground renders");
    let ground = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .expect("a PNG")
        .to_rgba8()
        .into_raw();
    (inks(&scene, &theme), ground)
}

/// Point the window's board canvas at the render's region, with the
/// window-only marks off and `edit` applied to the board it shows.
fn frame_window(app: &mut Signex, edit: impl FnOnce(&mut PcbSnapshot)) -> &PcbCanvas {
    let pcb = &mut app.interaction_state.pcb_canvas;
    assert!(!pcb.gpu_render, "the default board path is the CPU mount");
    let mut snapshot = (pcb.renderer_snapshot.clone()).expect("the window shows the board");
    snapshot.ratsnest_lines.clear();
    snapshot.drc_markers.clear();
    edit(&mut snapshot);
    pcb.set_renderer_snapshot(Some(snapshot));
    let grid_mm = pcb.visible_grid_mm;
    pcb.set_grid(false, grid_mm);
    pcb.set_origin_marker_visible(false);
    pcb.set_pane_camera(CAMERA);
    pcb
}

/// The fixture board open in an app, the colours its render draws, the
/// ground under each image and the text mask measured on the unedited
/// window.
struct Fixture {
    _dir: tempfile::TempDir,
    app: Signex,
    path: std::path::PathBuf,
    inks: Vec<Ink>,
    render_ground: Vec<u8>,
    window_ground: Vec<u8>,
    mask: Vec<bool>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = board_app(&dir, board());
        // The window draws the pour's fill once the board job lands (#3984).
        crate::app::land_board_work(&mut app);
        let (inks, render_ground) = render_side(&app, &path);
        let pcb = frame_window(&mut app, |_| {});
        let window_ground = window_pixels(pcb, Layers::Ground);
        let mask = text_mask(
            &window_pixels(pcb, Layers::All),
            &window_pixels(pcb, Layers::Board),
        );
        Self {
            _dir: dir,
            app,
            path,
            inks,
            render_ground,
            window_ground,
            mask,
        }
    }

    fn window(&mut self, edit: impl FnOnce(&mut PcbSnapshot)) -> Vec<u8> {
        window_pixels(frame_window(&mut self.app, edit), Layers::All)
    }

    fn render(&mut self, theme: &str) -> Vec<u8> {
        render_pixels(&mut self.app, &self.path, theme)
    }

    /// [`compare`] of `window` against `render`, each over its ground.
    fn compare(&self, window: &[u8], render: &[u8]) -> Result<Vec<InkRow>, String> {
        compare(
            Drawn {
                pixels: window,
                ground: &self.window_ground,
            },
            Drawn {
                pixels: render,
                ground: &self.render_ground,
            },
            &self.mask,
            &self.inks,
        )
    }
}

/// The window's board and the render agree on every colour's ink, in
/// Light and Dark, and every layer of the fixture is in the comparison.
#[test]
fn the_window_and_the_render_carry_the_same_ink_per_colour() {
    let mut fixture = Fixture::new();
    let masked = fixture.mask.iter().filter(|m| **m).count();
    eprintln!("ink: text mask {masked} px");
    assert!(masked > 0, "the designator J1 is drawn in the window");
    let window = fixture.window(|_| {});
    let mut failures = Vec::new();
    for theme in ["light", "dark"] {
        let render = fixture.render(theme);
        let outcome = fixture.compare(&window, &render);
        let rows = match &outcome {
            Ok(rows) => table(rows),
            Err(table) => table.clone(),
        };
        eprintln!("ink {theme}:\n{rows}");
        for layer in [
            "top copper",
            "bottom copper",
            "top silkscreen",
            "board edge",
            "keepout",
        ] {
            assert!(
                rows.lines().any(|row| row[3..].starts_with(layer)),
                "{theme}: no {layer} ink in the comparison:\n{rows}"
            );
        }
        if let Err(table) = outcome {
            failures.push(format!("{theme}:\n{table}"));
        }
    }
    assert!(
        failures.is_empty(),
        "the window and the render differ in ink:\n{}",
        failures.join("\n")
    );
}

/// The comparison bites: a window that lost its pour fails it.
#[test]
fn a_window_missing_the_pour_fails_the_comparison() {
    let mut fixture = Fixture::new();
    let window = fixture.window(|snapshot| snapshot.zones.clear());
    let render = fixture.render("light");
    let outcome = fixture.compare(&window, &render);
    assert!(outcome.is_err(), "a missing pour passed: {outcome:?}");
}

/// The comparison bites: a window drawing the top silkscreen in another
/// colour fails it.
#[test]
fn a_window_with_a_layer_in_another_colour_fails_the_comparison() {
    let mut fixture = Fixture::new();
    let silk = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    let window = fixture.window(|snapshot| snapshot.paint.set_colour(silk, Some([0, 255, 0])));
    let render = fixture.render("light");
    let outcome = fixture.compare(&window, &render);
    assert!(
        outcome.is_err(),
        "a recoloured silkscreen passed: {outcome:?}"
    );
}
