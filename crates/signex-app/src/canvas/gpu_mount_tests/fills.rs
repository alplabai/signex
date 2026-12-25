//! Fills and outlines on the real mount with the antialiasing preference on
//! and off (#199), against the CPU canvas; and the board, which stays as it is.

mod shared_target;

use std::collections::HashSet;
use std::sync::Arc;

use iced::advanced::graphics::Antialiasing;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_gfx::scene::Scene;
use signex_types::schematic::{Graphic, StrokeColor};

use super::*;
use crate::canvas::render_bench_tests::{Variant, generate};
use crate::canvas::rotated_text_reuse_tests::zoom_criterion;
use crate::scene_shader::{PcbSurface, SceneShaderProgram};

/// The per-pixel limit of the approved zoom pixel criterion, for two frames
/// that differ only in what rounding does.
const ROUNDING: u8 = 2;

fn gpu_antialiased() -> Gpu {
    gpu_with(Some(Antialiasing::MSAAx4))
}

/// How a canvas is shot.
#[derive(Clone, Copy)]
struct Shot {
    antialiasing: bool,
    dpi: f32,
    /// Logical, left and top.
    padding: f32,
}

const OFF: Shot = Shot {
    antialiasing: false,
    dpi: 1.0,
    padding: 0.0,
};
const ON: Shot = Shot {
    antialiasing: true,
    ..OFF
};

impl Shot {
    fn with_prefs<R>(self, f: impl FnOnce(CanvasViewPrefs<'_>) -> R) -> R {
        let (overrides, filters) = (Default::default(), Default::default());
        let mut prefs = test_prefs(&overrides, &filters);
        prefs.grid_visible = false;
        prefs.device_px_per_logical_px = self.dpi;
        prefs.antialiasing = self.antialiasing;
        f(prefs)
    }

    fn padded<'a>(
        self,
        element: Element<'a, crate::app::Message>,
    ) -> Element<'a, crate::app::Message> {
        iced::widget::container(element)
            .padding(iced::Padding {
                left: self.padding,
                top: self.padding,
                ..iced::Padding::ZERO
            })
            .boxed()
    }

    /// The backdrop and the two shaders.
    fn mount(self, gpu: &mut Gpu, slot: &CanvasSlot) -> Frame {
        self.with_prefs(|prefs| render_at(gpu, self.padded(shaders(slot, prefs)), self.dpi))
    }

    /// The whole mount, as the app stacks it.
    fn stack(self, gpu: &mut Gpu, slot: &CanvasSlot) -> Frame {
        self.with_prefs(|prefs| {
            let stack = gpu_mount::view(slot, prefs, None, None);
            render_at(gpu, self.padded(stack), self.dpi)
        })
    }

    fn cpu(self, gpu: &mut Gpu, slot: &CanvasSlot) -> Frame {
        self.with_prefs(|prefs| {
            let canvas = fill(SchematicCanvas::new(slot, prefs));
            render_at(gpu, self.padded(canvas), self.dpi)
        })
    }
}

fn polygon(points: &[(f64, f64)], fill: FillType) -> SchDrawing {
    SchDrawing::Polyline {
        uuid: uuid::Uuid::now_v7(),
        points: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        width: 0.25,
        fill,
        stroke_color: None,
        locked: false,
    }
}

/// A turned rectangle, a thin triangle and a concave polygon over the first,
/// all of them slanted, filled and outlined.
fn filled_sheet() -> SchematicSheet {
    SchematicSheet {
        drawings: vec![
            polygon(
                &[(6.0, 3.0), (14.0, 6.1), (11.7, 12.0), (3.7, 8.9)],
                FillType::Background,
            ),
            polygon(
                &[(17.0, 3.0), (26.0, 9.2), (25.6, 9.9)],
                FillType::Background,
            ),
            polygon(
                &[(8.0, 9.0), (21.0, 12.3), (14.6, 14.9), (16.1, 20.0)],
                FillType::Outline,
            ),
        ],
        ..SchematicSheet::default()
    }
}

fn blank() -> CanvasSlot {
    slot_with(&SchematicSheet::default())
}

fn whole(frame: &Frame) -> (u32, u32, u32, u32) {
    (0, 0, frame.width, frame.height)
}

/// The colours `frame` has where it differs from `blank`.
fn colours(frame: &Frame, blank: &Frame) -> HashSet<[u8; 4]> {
    let pixels = (0..frame.height).flat_map(|y| (0..frame.width).map(move |x| (x, y)));
    pixels
        .filter(|&(x, y)| frame.px(x, y) != blank.px(x, y))
        .map(|(x, y)| frame.px(x, y))
        .collect()
}

/// The sum of the channel differences of two frames.
fn distance(a: &Frame, b: &Frame) -> u64 {
    let channels = a.data.iter().zip(&b.data);
    channels.map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
}

fn largest_difference(a: &Frame, b: &Frame) -> u8 {
    let channels = a.data.iter().zip(&b.data);
    channels.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}

#[test]
fn only_the_preference_smooths_the_edges_of_a_fill() {
    let mut gpu = gpu();
    let slot = slot_with(&filled_sheet());
    for dpi in [1.0, 1.5, 2.0] {
        let nothing = Shot { dpi, ..OFF }.mount(&mut gpu, &blank());
        let off = colours(&Shot { dpi, ..OFF }.mount(&mut gpu, &slot), &nothing);
        let on = colours(&Shot { dpi, ..ON }.mount(&mut gpu, &slot), &nothing);
        // Two fills, the outline, and no shade between them.
        assert!((1..=4).contains(&off.len()), "{dpi}x: {off:?}");
        assert!(
            on.len() > off.len(),
            "{dpi}x: {} colours with antialiasing, {} without",
            on.len(),
            off.len()
        );
    }
}

/// Without antialiasing both shaders are on the GPU state they always were;
/// with it, on state of their own canvas.
#[test]
fn only_the_preference_moves_the_shaders_off_the_shared_gpu_state() {
    use iced::widget::shader::{Primitive as _, Program as _};
    let keys = |shot: Shot, slot: &CanvasSlot| {
        shot.with_prefs(|prefs| {
            let bounds = Rectangle::new(
                iced::Point::ORIGIN,
                iced::Size::new(WIDTH as f32, HEIGHT as f32),
            );
            let cursor = iced::mouse::Cursor::Unavailable;
            let content = gpu_mount::SchematicShaderProgram::new(slot, prefs);
            let drag = gpu_drag::SchematicDragShaderProgram::new(slot, prefs);
            [
                content.draw(&(), cursor, bounds).pipeline_key(),
                drag.draw(&(), cursor, bounds).pipeline_key(),
            ]
        })
    };
    let (one, other) = (slot_with(&filled_sheet()), blank());
    assert_eq!(keys(OFF, &one), [0, 0]);
    let [content, drag] = keys(ON, &one);
    assert!(content != 0 && drag != 0);
    assert_eq!(keys(ON, &one), [content, drag], "the same every frame");
    assert_ne!(keys(ON, &other)[0], content);
    assert_ne!(keys(ON, &other)[1], drag);

    let board = SceneShaderProgram::<PcbSurface>::new(Arc::default(), None, [0.0; 2], SCALE);
    let bounds = Rectangle::with_size(iced::Size::new(10.0, 10.0));
    let primitive = board.draw(&(), iced::mouse::Cursor::Unavailable, bounds);
    assert_eq!(primitive.pipeline_key(), 0, "the board");
}

/// With the preference on the GPU meets the approved zoom pixel criterion
/// against the antialiased canvas. The numbers are printed.
#[test]
fn the_preference_brings_the_gpu_fills_to_the_cpu_canvas() {
    let report = |what: &str, gpu: &Frame, cpu: &Frame, blank: &Frame| {
        let (measured, is_met) = match zoom_criterion(gpu, cpu, blank) {
            Ok(measured) => (measured.summary(), true),
            Err(tripped) => (tripped, false),
        };
        let distance = distance(gpu, cpu);
        eprintln!("{what}: distance {distance}; {measured}");
        (distance, is_met)
    };
    let sheet = filled_sheet();
    {
        let mut gpu = gpu();
        let frame = OFF.stack(&mut gpu, &slot_with(&sheet));
        let cpu = OFF.cpu(&mut gpu, &slot_with(&sheet));
        let nothing = OFF.cpu(&mut gpu, &blank());
        report("both off", &frame, &cpu, &nothing);
    }
    let mut gpu = gpu_antialiased();
    for dpi in [1.0, 1.5, 2.0] {
        let shot = Shot { dpi, ..ON };
        let cpu = shot.cpu(&mut gpu, &slot_with(&sheet));
        let nothing = shot.cpu(&mut gpu, &blank());
        let off = Shot { dpi, ..OFF }.stack(&mut gpu, &slot_with(&sheet));
        let on = shot.stack(&mut gpu, &slot_with(&sheet));
        let (off, off_is_met) = report(&format!("{dpi}x, GPU off"), &off, &cpu, &nothing);
        let (on, is_met) = report(&format!("{dpi}x, GPU on"), &on, &cpu, &nothing);
        assert!(on < off, "{dpi}x: {on} with antialiasing, {off} without");
        assert!(is_met, "{dpi}x: the criterion tripped, see the output");
        assert!(!off_is_met, "{dpi}x: hard edges must not meet it");
    }
}

/// A rectangle's outline is whole pixels on the CPU canvas (#1888), and so it
/// must be where its edges could be smoothed. Not at the corners, where the
/// canvas rounds the join.
#[test]
fn a_smooth_mount_keeps_the_outline_of_a_rectangle_sharp() {
    let mut gpu = gpu_antialiased();
    let (from, to) = ((3.0, 3.0), (15.0, 12.0));
    let sheet = SchematicSheet {
        drawings: vec![SchDrawing::Rect {
            uuid: uuid::Uuid::now_v7(),
            start: Point::new(from.0, from.1),
            end: Point::new(to.0, to.1),
            width: 0.25,
            fill: FillType::None,
            stroke_color: None,
            locked: false,
        }],
        ..SchematicSheet::default()
    };
    // One, two and three pixels wide.
    for (scale, offset) in [(4.3, 20.37), (8.3, 20.37), (8.3, 20.81), (11.3, 20.62)] {
        let slot = slot_with(&sheet);
        *slot.camera_mut() = Camera {
            offset: iced::Point::new(offset, offset),
            scale,
        };
        let frame = ON.mount(&mut gpu, &slot);
        let cpu = ON.cpu(&mut gpu, &slot);
        let at = |mm: f64| (mm as f32 * scale + offset) as u32;
        let near = |px: u32, a: f64, b: f64| [a, b].iter().any(|&mm| px.abs_diff(at(mm)) <= 4);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if near(x, from.0, to.0) && near(y, from.1, to.1) {
                    continue;
                }
                let (got, want) = (frame.px(x, y), cpu.px(x, y));
                assert!(
                    (0..4).all(|c| got[c].abs_diff(want[c]) <= ROUNDING),
                    "{scale} px/mm, {offset}: ({x}, {y}) is {got:?}, {want:?} on the CPU canvas"
                );
            }
        }
    }
}

/// The middle of each shape, and of the overlap of two, is the one colour it
/// is without antialiasing: no seam between triangles, and no alpha twice.
#[test]
fn the_inside_of_a_fill_keeps_its_colour() {
    let mut gpu = gpu();
    let mut translucent = filled_sheet();
    for drawing in &mut translucent.drawings {
        if let SchDrawing::Polyline {
            fill, stroke_color, ..
        } = drawing
        {
            *fill = FillType::Outline;
            *stroke_color = Some(StrokeColor {
                r: 200,
                g: 40,
                b: 90,
                a: 110,
            });
        }
    }
    for sheet in [filled_sheet(), translucent] {
        let slot = slot_with(&sheet);
        let off = OFF.mount(&mut gpu, &slot);
        let on = ON.mount(&mut gpu, &slot);
        for (x, y) in [(7.0, 6.5), (10.0, 7.0), (10.2, 10.1), (14.0, 12.5)] {
            let (px, py) = world(x, y);
            for (px, py) in [(px, py), (px + 1, py), (px, py + 1)] {
                let (got, want) = (on.px(px, py), off.px(px, py));
                assert!(
                    (0..4).all(|c| got[c].abs_diff(want[c]) <= ROUNDING),
                    "({x}, {y}) mm is {got:?}, {want:?} without antialiasing"
                );
            }
        }
    }
}

/// Lines, circles, arcs and atlas text have edges of their own, which are not
/// this preference's.
#[test]
fn the_preference_leaves_lines_circles_arcs_and_text_alone() {
    let mut gpu = gpu();
    let mut sheet = fixture();
    sheet
        .drawings
        .retain(|drawing| !matches!(drawing, SchDrawing::Rect { .. }));
    let mut slanted = sheet.wires[0].clone();
    slanted.uuid = uuid::Uuid::now_v7();
    slanted.end.y = 12.3;
    sheet.wires.push(slanted);
    for (dpi, scale, offset) in [(1.0, 8.0, 20.0), (1.0, 8.3, 20.37), (1.5, 5.1, 13.21)] {
        let slot = slot_with(&sheet);
        *slot.camera_mut() = Camera {
            offset: iced::Point::new(offset, offset),
            scale,
        };
        let off = Shot { dpi, ..OFF }.mount(&mut gpu, &slot);
        let on = Shot { dpi, ..ON }.mount(&mut gpu, &slot);
        let largest = largest_difference(&on, &off);
        assert!(largest <= ROUNDING, "{scale} px/mm, {dpi}x: {largest}");
    }
}

/// A canvas that starts on no whole pixel of a scaled window, and one with no
/// width.
#[test]
fn the_smooth_fills_stay_in_their_canvas() {
    let mut gpu = gpu();
    let slot = slot_with(&filled_sheet());
    let shot = |antialiasing| Shot {
        antialiasing,
        dpi: 1.5,
        padding: 10.3,
    };
    let nothing = shot(false).mount(&mut gpu, &blank());
    let off = shot(false).mount(&mut gpu, &slot);
    let on = shot(true).mount(&mut gpu, &slot);
    let boxed = |frame: &Frame| bbox(&frame.changed_vs(&nothing, whole(frame)));
    let (off_box, on_box) = (boxed(&off), boxed(&on));
    assert!(
        off_box.iter().zip(on_box).all(|(a, b)| a.abs_diff(b) <= 2),
        "{on_box:?} with antialiasing, {off_box:?} without"
    );
    // Scrolled up so far that the shapes run out of the canvas.
    slot.camera_mut().offset = iced::Point::new(-40.0, -60.0);
    let cut = shot(true).mount(&mut gpu, &slot);
    let margin = cut.changed_vs(&nothing, (0, 0, cut.width, 15));
    assert!(margin.is_empty(), "{} pixels in the padding", margin.len());

    ON.with_prefs(|prefs| {
        let flat = iced::widget::container(shaders(&slot, prefs)).width(0.0);
        let frame = render(&mut gpu, flat.boxed());
        assert!(frame.data.chunks(4).all(|px| px[..3] == [0, 0, 0]));
    });
}

/// Two canvases keep their own drawings, of whatever size.
#[test]
fn two_smooth_mounts_do_not_share_their_fills() {
    let mut gpu = gpu();
    let side_by_side = |gpu: &mut Gpu, left: &CanvasSlot, right: &CanvasSlot| {
        ON.with_prefs(|prefs| {
            let part = |slot, portion| {
                iced::widget::container(shaders(slot, prefs))
                    .width(iced::Length::FillPortion(portion))
                    .height(iced::Length::Fill)
            };
            render(
                gpu,
                iced::widget::row![part(left, 3), part(right, 1)].boxed(),
            )
        })
    };
    let nothing = side_by_side(&mut gpu, &blank(), &blank());
    let frame = side_by_side(&mut gpu, &slot_with(&filled_sheet()), &blank());
    let (left, right): (Vec<_>, Vec<_>) = frame
        .changed_vs(&nothing, whole(&frame))
        .into_iter()
        .partition(|&(x, _)| x < WIDTH * 3 / 4);
    assert!(left.len() > 500, "{} pixels on the left", left.len());
    assert!(right.is_empty(), "{} pixels on the right", right.len());
}

/// One symbol, a filled triangle with no pins and no texts.
fn triangle_symbol() -> SchematicSheet {
    let text = Variant {
        rotated: false,
        text: false,
    };
    let made = generate(1, 1, text).sheet;
    let mut body = made.lib_symbols["IC"].clone();
    body.pins.clear();
    body.graphics[0].graphic = Graphic::Polyline {
        points: [(-3.0, -2.0), (3.0, 0.3), (-2.0, 3.0)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        width: 0.25,
        fill: FillType::Background,
    };
    let mut symbol = made.symbols[0].clone();
    symbol.position = Point::new(10.0, 12.0);
    let mut sheet = SchematicSheet::default();
    sheet.lib_symbols.insert("IC".into(), body);
    sheet.symbols.push(symbol);
    sheet
}

#[test]
fn a_dragged_symbol_is_as_smooth_as_one_at_rest() {
    let mut gpu = gpu();
    let sheet = triangle_symbol();
    let dragged = |gpu: &mut Gpu, shot: Shot| {
        let mut slot = slot_with(&sheet);
        slot.selected = vec![SelectedItem::new(
            sheet.symbols[0].uuid,
            SelectedKind::Symbol,
        )];
        shot.with_prefs(|prefs| publish_float_drag(&slot, prefs, 200.0));
        shot.mount(gpu, &slot)
    };
    let nothing = OFF.mount(&mut gpu, &blank());
    let off = dragged(&mut gpu, OFF);
    let on = dragged(&mut gpu, ON);
    let middle = |frame: &Frame| {
        let ink = frame.changed_vs(&nothing, whole(frame));
        assert!(ink.len() > 200, "only {} pixels of the symbol", ink.len());
        centroid(&ink).0
    };
    let (rest, _) = world(10.0, 12.0);
    assert!(middle(&on) > rest as f32 + 30.0, "the symbol did not move");
    assert!((middle(&on) - middle(&off)).abs() < 1.0);
    let (off, on) = (colours(&off, &nothing), colours(&on, &nothing));
    assert!(
        on.len() > off.len(),
        "{} colours with antialiasing, {} without",
        on.len(),
        off.len()
    );
}

/// A moving text draws above the sheet, though it is alone in the drag scene
/// and needs no antialiasing itself. What is above the drag shader decides
/// whether iced merges it into the content's layer: the overlay can keep the
/// two apart, so the shaders are drawn without it too.
#[test]
fn a_dragged_text_is_above_the_fill_it_passes_over() {
    use iced::widget::shader::Program as _;
    let mut gpu = gpu();
    let sheet = SchematicSheet {
        drawings: vec![SchDrawing::Rect {
            uuid: uuid::Uuid::now_v7(),
            start: Point::new(12.0, 8.0),
            end: Point::new(26.0, 15.0),
            width: 0.25,
            fill: FillType::Outline,
            stroke_color: Some(StrokeColor {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            }),
            locked: false,
        }],
        labels: vec![label("NETA", 4.0, 12.0, 0.0)],
        ..SchematicSheet::default()
    };
    type Draw = fn(Shot, &mut Gpu, &CanvasSlot) -> Frame;
    let dragged = |gpu: &mut Gpu, shot: Shot, draw: Draw| {
        let mut slot = slot_with(&sheet);
        slot.selected = vec![SelectedItem::new(sheet.labels[0].uuid, SelectedKind::Label)];
        shot.with_prefs(|prefs| {
            publish_float_drag(&slot, prefs, 200.0);
            let bounds = Rectangle::with_size(iced::Size::new(WIDTH as f32, HEIGHT as f32));
            let drag = gpu_drag::SchematicDragShaderProgram::new(&slot, prefs);
            let moving = drag.draw(&(), iced::mouse::Cursor::Unavailable, bounds);
            assert_eq!(moving.scene.texts.len(), 1, "the label moves");
            assert!(
                moving.scene.polygons.is_empty() && moving.scene.lines.is_empty(),
                "nothing but the text moves"
            );
        });
        draw(shot, gpu, &slot)
    };
    let draws: [(&str, Draw); 2] = [("mount", Shot::stack), ("shaders", Shot::mount)];
    let scales = [(1.0, 0.0), (1.5, 10.3)];
    for ((name, draw), (dpi, padding)) in draws
        .into_iter()
        .flat_map(|draw| scales.map(|scale| (draw, scale)))
    {
        let shot = |antialiasing| Shot {
            antialiasing,
            dpi,
            padding,
        };
        let off = dragged(&mut gpu, shot(false), draw);
        let on = dragged(&mut gpu, shot(true), draw);
        // Well inside the red fill, so that whatever is not red is the text.
        let at = |mm: f32| ((OFFSET + mm * SCALE + padding) * dpi) as u32;
        let columns = at(13.0)..at(25.0);
        let inside: Vec<(u32, u32)> = (at(9.0)..at(14.0))
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .collect();
        let ink = |frame: &Frame| {
            let blue = |&&(x, y): &&(u32, u32)| frame.px(x, y)[2] > 60;
            inside.iter().filter(blue).count()
        };
        let (off_ink, on_ink) = (ink(&off), ink(&on));
        assert!(
            off_ink > 20,
            "{name}, {dpi}x: no label over the fill: {off_ink}"
        );
        assert!(
            on_ink > 20,
            "{name}, {dpi}x: the fill covers the label: {on_ink} pixels of it, {off_ink} without \
             antialiasing"
        );
        for &(x, y) in &inside {
            let (got, want) = (on.px(x, y), off.px(x, y));
            assert!(
                (0..4).all(|c| got[c].abs_diff(want[c]) <= ROUNDING),
                "{name}, {dpi}x: ({x}, {y}) is {got:?}, {want:?} without antialiasing"
            );
        }
    }
}

/// The board's experimental GPU Render takes no notice of the preference,
/// which reaches it only through iced's engine (Caner, #199).
#[test]
fn the_board_is_drawn_as_before() {
    let mut scene = Scene::default();
    scene.polygons.push(GpuPolygon {
        vertices: vec![[2.0, 2.0], [12.0, 5.1], [9.3, 14.0]],
        holes: Vec::new(),
        fill_color: [1.0, 0.0, 0.0, 1.0],
        stroke_color: None,
        stroke_width: 0.0,
    });
    let fills = Arc::new(scene.clone());
    // An outline of a pixel or so, between two pixels.
    scene.polygons.push(GpuPolygon {
        vertices: vec![[14.06, 2.06], [20.06, 2.06], [20.06, 9.06], [14.06, 9.06]],
        holes: Vec::new(),
        fill_color: [0.0, 0.0, 1.0, 0.5],
        stroke_color: Some([0.0, 1.0, 0.0, 1.0]),
        stroke_width: 0.14,
    });
    scene.lines.push(LineSegment {
        p0: [2.0, 16.0],
        p1: [20.0, 17.3],
        width: 0.2,
        color: [0.0, 1.0, 0.0, 1.0],
        style: 0,
        _pad: 0,
    });
    let board = |gpu: &mut Gpu, scene: &Arc<Scene>| {
        let program =
            SceneShaderProgram::<PcbSurface>::new(Arc::clone(scene), None, [OFFSET, OFFSET], SCALE);
        let element = iced::widget::shader(program)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        render(gpu, element.boxed())
    };
    let scene = Arc::new(scene);
    let (plain, hard) = {
        let mut gpu = gpu();
        (board(&mut gpu, &scene), board(&mut gpu, &fills))
    };
    let antialiased = board(&mut gpu_antialiased(), &scene);
    assert!(plain.data == antialiased.data);

    let seen: HashSet<&[u8]> = hard.data.chunks(4).map(|px| &px[..3]).collect();
    let expected: [&[u8]; 2] = [&[0, 0, 0], &[255, 0, 0]];
    assert_eq!(seen, HashSet::from(expected), "a shade on a board edge");
}
