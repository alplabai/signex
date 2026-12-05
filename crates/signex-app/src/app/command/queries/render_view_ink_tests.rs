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
//! Each colour the render's scene paints is composited over the board
//! ground, the pixels within `MATCH` of it are counted in each image, and
//! the two counts must agree within `allowed`.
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
use signex_renderer::pcb::{PcbSnapshot, still_scene};
use signex_renderer::theme::ResolvedTheme;
use signex_types::pcb::{Footprint, PcbBoard, Point, Segment, Via, Zone};
use signex_types::pcb_layer::{BOARD_OUTLINE, CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbKeepout};
use signex_types::sketch::attr::KeepoutKinds;
use uuid::Uuid;

use super::render_view_board_tests::{HALF_MM, SIDE, board_app, silk_line};
use super::render_view_tests::{answer, document, image_of};
use crate::app::{Message, Signex};
use crate::pcb_canvas::{BoardContentLayer, PcbCanvas};

/// A pixel shows a colour when no channel is further than this from it,
/// out of 255: the per-channel match `content_pixel_tests` uses.
const MATCH: u8 = 24;
/// How far the text mask is grown round the pixels the text layer changes:
/// the anti-aliased fringe the two rasterisers place differently.
const MASK_GROW_PX: usize = 2;
/// Placeholder bound, to be set from a measured run: a colour's two counts
/// may differ by the larger of this share of the render's count and
/// `EDGE_SLACK` times the colour's edge length. Each rasteriser decides an
/// edge pixel on its own coverage rule, so up to about half of the edge
/// pixels can land on either side; 2 % covers a fill with a short edge.
const RELATIVE_SLACK: f64 = 0.02;
/// See [`RELATIVE_SLACK`]: the share of a colour's edge pixels the two
/// images may disagree on.
const EDGE_SLACK: f64 = 0.5;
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
    /// Pixels of the colour in the render.
    render: usize,
    /// Pixels of the colour in the window.
    window: usize,
    /// Render pixels of the colour beside a pixel of another class.
    edge: usize,
}

impl InkRow {
    fn allowed(&self) -> usize {
        let relative = RELATIVE_SLACK * self.render as f64;
        let edge = EDGE_SLACK * self.edge as f64;
        relative.max(edge).ceil() as usize
    }

    fn holds(&self) -> bool {
        self.render.abs_diff(self.window) <= self.allowed()
    }
}

/// The rows as a table, one colour a line, failures marked.
fn table(rows: &[InkRow]) -> String {
    rows.iter()
        .map(|row| {
            format!(
                "{} {}: render {} window {} edge {} allowed {}",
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

/// The commonest unmasked colour of an RGBA image: the board ground, which
/// covers most of the framed square.
fn ground_of(pixels: &[u8], mask: &[bool]) -> [u8; 3] {
    let mut counts: std::collections::HashMap<[u8; 3], usize> = Default::default();
    for (px, masked) in pixels.chunks_exact(4).zip(mask) {
        if !masked {
            *counts.entry([px[0], px[1], px[2]]).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(rgb, n)| (*n, *rgb))
        .map(|(rgb, _)| rgb)
        .expect("an image with pixels")
}

/// Which ink each pixel shows (the nearest within `MATCH`), `None` for the
/// ground, a masked pixel or no ink.
fn classify(pixels: &[u8], mask: &[bool], inks: &[Ink]) -> Vec<Option<usize>> {
    let ground = ground_of(pixels, mask);
    let shown: Vec<Option<[u8; 3]>> = inks
        .iter()
        .map(|ink| Some(over(ink.rgba, ground)).filter(|c| !matches(*c, ground, MATCH)))
        .collect();
    pixels
        .chunks_exact(4)
        .zip(mask)
        .map(|(px, masked)| {
            if *masked {
                return None;
            }
            let px = [px[0], px[1], px[2]];
            (shown.iter().enumerate())
                .filter_map(|(i, c)| c.filter(|c| matches(*c, px, MATCH)).map(|c| (i, c)))
                .min_by_key(|(_, c)| (0..3).map(|k| u32::from(c[k].abs_diff(px[k]))).sum::<u32>())
                .map(|(i, _)| i)
        })
        .collect()
}

/// Pixels of class `k` with a 4-neighbour of another class.
fn edge_len(classes: &[Option<usize>], k: usize) -> usize {
    let side = SIDE as usize;
    let mut n = 0;
    for y in 0..side {
        for x in 0..side {
            if classes[y * side + x] != Some(k) {
                continue;
            }
            let other = |nx: usize, ny: usize| classes[ny * side + nx] != Some(k);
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

/// The ink rows of `window` against `render`, both RGBA, `mask` left out;
/// `Err` with the table when a colour's counts differ by more than allowed.
fn compare(
    window: &[u8],
    render: &[u8],
    mask: &[bool],
    inks: &[Ink],
) -> Result<Vec<InkRow>, String> {
    let in_render = classify(render, mask, inks);
    let in_window = classify(window, mask, inks);
    let count =
        |classes: &[Option<usize>], k: usize| classes.iter().filter(|c| **c == Some(k)).count();
    let rows: Vec<InkRow> = (inks.iter().enumerate())
        .map(|(k, ink)| InkRow {
            name: ink.name.clone(),
            render: count(&in_render, k),
            window: count(&in_window, k),
            edge: edge_len(&in_render, k),
        })
        .filter(|row| row.render > 0 || row.window > 0)
        .collect();
    if rows.iter().all(InkRow::holds) {
        Ok(rows)
    } else {
        Err(table(&rows))
    }
}

/// The window's CPU mount stack for `pcb`, with or without its text layer,
/// drawn by the software renderer as RGBA pixels.
fn window_pixels(pcb: &PcbCanvas, with_text: bool) -> Vec<u8> {
    let base = canvas(pcb).width(Length::Fill).height(Length::Fill);
    let mut layers = stack![base, BoardContentLayer::new(pcb, 1.0)];
    if with_text {
        let texts = canvas(pcb.text_layer())
            .width(Length::Fill)
            .height(Length::Fill);
        layers = layers.push(texts.boxed());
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
        .chunks_exact(4)
        .zip(without.chunks_exact(4))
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
    let region = format!("region={0},{0},{1},{1}", -HALF_MM, HALF_MM);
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

/// The colours the render draws `path` with: its own scene, built as
/// `render_view` builds it.
fn render_inks(app: &Signex, path: &Path) -> Vec<Ink> {
    let board = (app.document_state.pcb_board(path))
        .expect("the board is open")
        .clone();
    let fills = pcb_geom::zone_fills(&board);
    let snapshot = app
        .pcb_document_snapshot_for(path, &board)
        .with_zone_fills(&fills);
    let theme = ResolvedTheme::from_canvas_colors(crate::styles::board_canvas_colors());
    inks(&still_scene(snapshot, &theme), &theme)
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

/// The fixture board open in an app, the colours its render draws and the
/// text mask measured on the unedited window.
struct Fixture {
    _dir: tempfile::TempDir,
    app: Signex,
    path: std::path::PathBuf,
    inks: Vec<Ink>,
    mask: Vec<bool>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = board_app(&dir, board());
        let inks = render_inks(&app, &path);
        let pcb = frame_window(&mut app, |_| {});
        let mask = text_mask(&window_pixels(pcb, true), &window_pixels(pcb, false));
        Self {
            _dir: dir,
            app,
            path,
            inks,
            mask,
        }
    }

    fn window(&mut self, edit: impl FnOnce(&mut PcbSnapshot)) -> Vec<u8> {
        window_pixels(frame_window(&mut self.app, edit), true)
    }

    fn render(&mut self, theme: &str) -> Vec<u8> {
        render_pixels(&mut self.app, &self.path, theme)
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
        let outcome = compare(&window, &render, &fixture.mask, &fixture.inks);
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
    let outcome = compare(&window, &render, &fixture.mask, &fixture.inks);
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
    let outcome = compare(&window, &render, &fixture.mask, &fixture.inks);
    assert!(
        outcome.is_err(),
        "a recoloured silkscreen passed: {outcome:?}"
    );
}
