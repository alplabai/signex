//! #3845: the power-port ghost and the label-tool ghost partly outside the
//! sheet's inner border get the warning look, by the test ERC uses; fully
//! inside, neither. And the placement ghost's warning outline reaches the
//! pixels.

use iced::widget::Widget as _;
use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer, Theme, mouse};
use signex_types::schematic::{Label, LabelType, Point, Symbol};
use signex_types::theme::ThemeId;

use super::tests::{BORDER, boxed_ghost};
use super::{OffSheetView, ghost_outline_ink, label_ghost_objects, power_port_ghost_objects};
use crate::canvas::gpu_mount_tests::{Frame, gpu, render};
use crate::canvas::tests::test_prefs;
use crate::canvas::{CanvasSlot, CanvasViewPrefs, PlacementGhost, SchematicCanvas};
use crate::kit::off_sheet_ink::OffSheetInk;
use signex_output::erc_layout::BorderObject;

/// A ground port at `at`, as the Active Bar arms its ghost.
fn ground_port(at: Point) -> Symbol {
    Symbol {
        lib_id: "power:GND".into(),
        value: "GND".into(),
        position: at,
        ..Symbol::default()
    }
}

fn outside(objects: &[BorderObject]) -> bool {
    objects.iter().any(|object| object.is_outside(&BORDER))
}

#[test]
fn a_power_port_ghost_partly_outside_the_border_gets_the_warning_look() {
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteLight);
    let objects = power_port_ghost_objects(&ground_port(Point::new(BORDER.min_x, 80.0)));

    assert!(!objects.is_empty(), "the port has a body");
    assert!(outside(&objects), "the body crosses the left edge");
    assert_eq!(ghost_outline_ink(outside(&objects), &ink), Some(ink.ghost));
}

#[test]
fn a_power_port_ghost_fully_inside_the_border_keeps_its_normal_look() {
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteDark);
    let objects = power_port_ghost_objects(&ground_port(Point::new(100.0, 80.0)));

    assert!(!objects.is_empty(), "the port has a body");
    assert!(!outside(&objects));
    assert_eq!(ghost_outline_ink(outside(&objects), &ink), None);
}

#[test]
fn a_label_tool_ghost_whose_text_runs_past_the_border_gets_the_warning_look() {
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteDark);
    // The text starts half a millimetre inside the right edge.
    let at = Point::new(BORDER.max_x - 0.5, 50.0);
    let objects = label_ghost_objects(&Label::new("SDA", at, LabelType::Net), None);

    assert!(!objects.is_empty(), "the label has a text box");
    assert!(outside(&objects));
    assert_eq!(ghost_outline_ink(outside(&objects), &ink), Some(ink.ghost));
}

#[test]
fn a_label_tool_ghost_fully_inside_the_border_keeps_its_normal_look() {
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteLight);
    let at = Point::new(100.0, 50.0);
    let objects = label_ghost_objects(&Label::new("SDA", at, LabelType::Net), None);

    assert!(!objects.is_empty(), "the label has a text box");
    assert!(!outside(&objects));
    assert_eq!(ghost_outline_ink(outside(&objects), &ink), None);
}

/// A stand-out ink no theme or ghost draws with, so its pixels can only be
/// the off-sheet outline.
const PROBE: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};

/// The placement ghost on `slot`'s canvas at the cursor `at`, drawn by the
/// canvas's own ghost path with the cue of `border` on.
struct GhostOverlay<'a> {
    slot: &'a CanvasSlot,
    ghost: &'a PlacementGhost,
    border: signex_types::schematic::Aabb,
    at: iced::Point,
}

impl canvas::Program<crate::app::Message> for GhostOverlay<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let overrides = std::collections::HashMap::new();
        let filters = std::collections::HashSet::new();
        let prefs = CanvasViewPrefs {
            placement: Some(self.ghost),
            off_sheet: OffSheetView {
                border: Some(self.border),
                objects: &[],
                outside: &[],
                ink: OffSheetInk {
                    ghost: PROBE,
                    placed: PROBE,
                },
            },
            ..test_prefs(&overrides, &filters)
        };
        let view = SchematicCanvas::new(self.slot, prefs);
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        view.draw_placement_ghost(&mut frame, bounds, self.at);
        vec![frame.into_geometry()]
    }
}

/// Pixels of `frame` within a few steps of the probe ink.
fn probe_pixels(frame: &Frame) -> usize {
    let mut count = 0;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let [r, g, b, _] = frame.px(x, y);
            if r > 200 && g < 60 && b > 200 {
                count += 1;
            }
        }
    }
    count
}

/// The ghost drawn with the cue of `border`, the cursor mid-canvas.
fn drawn(border: signex_types::schematic::Aabb) -> usize {
    let mut gpu = gpu();
    let slot = CanvasSlot::new();
    let ghost = boxed_ghost();
    let program = GhostOverlay {
        slot: &slot,
        ghost: &ghost,
        border,
        at: iced::Point::new(130.0, 100.0),
    };
    let element = canvas(program)
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .boxed();
    probe_pixels(&render(&mut gpu, element))
}

/// The fresh canvas maps the cursor (130, 100) to about (26.7, 16.5) mm, so
/// the body spans x 21.7..31.7: a border from x 25 cuts it, one from x 0
/// holds it.
#[test]
fn the_canvas_strokes_a_ghost_outside_the_border_in_the_warning_ink() {
    let cut = signex_types::schematic::Aabb::new(25.0, 0.0, 400.0, 300.0);
    let holds = signex_types::schematic::Aabb::new(0.0, 0.0, 400.0, 300.0);

    let outlined = drawn(cut);
    let plain = drawn(holds);

    assert!(outlined > 20, "no warning outline drawn: {outlined} px");
    assert_eq!(plain, 0, "a ghost inside the border is not outlined");
}
