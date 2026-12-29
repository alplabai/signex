//! A group mark's wash lies under the drawing, and groups of one ink that
//! meet are washed once, on the GPU stack and the CPU canvas alike (#4189).

use signex_types::schematic::StrokeColor;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind, MarkLayer};
use crate::extension::points::{MarkAnchor, MarkTone};
use crate::styles::TextScale;

/// An opaque red rectangle over `[x0, x1] x [y0, y1]`.
fn red_rect(x0: f64, y0: f64, x1: f64, y1: f64) -> SchDrawing {
    SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(x0, y0),
        end: Point::new(x1, y1),
        width: 0.25,
        fill: FillType::Outline,
        stroke_color: Some(StrokeColor {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        }),
        locked: false,
    }
}

fn uuid_of(drawing: &SchDrawing) -> uuid::Uuid {
    match drawing {
        SchDrawing::Rect { uuid, .. } => *uuid,
        _ => unreachable!("built as a rect above"),
    }
}

/// An info group mark on each of `objects`, at the default text size.
fn groups_on(objects: &[uuid::Uuid]) -> MarkLayer {
    let inputs = objects.iter().map(|id| MarkInput {
        anchor: MarkAnchor::Object(*id),
        kind: MarkKind::Group,
        tone: MarkTone::Info,
    });
    MarkLayer {
        inputs: inputs.collect(),
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight))
            .at_scale(TextScale::DEFAULT),
        pending: None,
    }
}

/// `sheet` with `marks`, on the GPU stack and on the CPU canvas.
fn frames(
    gpu: &mut Gpu,
    sheet: &SchematicSheet,
    marks: Option<MarkLayer>,
) -> [(&'static str, Frame); 2] {
    let slot = slot_with(sheet);
    let overrides = Default::default();
    let filters = Default::default();
    let mut prefs = test_prefs(&overrides, &filters);
    prefs.grid_visible = false;
    let stack = gpu_mount::view(&slot, prefs, marks.clone(), None);
    let cpu = fill(SchematicCanvas::new(&slot, prefs).with_marks(marks));
    [("GPU", render(gpu, stack)), ("CPU", render(gpu, cpu))]
}

fn near(a: [u8; 4], b: [u8; 4], by: u8) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= by)
}

/// #4189: a group over a filled drawing leaves the drawing's own colour
/// inside the group box, where the wash used to tint it; the group's dashed
/// line still draws over the drawing.
#[test]
fn a_group_wash_lies_under_the_drawing_and_its_line_over_it() {
    let mut gpu = gpu();
    let marked = red_rect(13.0, 9.0, 17.0, 12.0);
    let id = uuid_of(&marked);
    let sheet = SchematicSheet {
        drawings: vec![red_rect(3.0, 3.0, 27.0, 20.0), marked],
        ..SchematicSheet::default()
    };
    // Inside the group box, below the marked rect; and far from the box.
    let in_box = world(15.0, 13.25);
    let away = world(5.0, 18.0);
    for (name, frame) in frames(&mut gpu, &sheet, Some(groups_on(&[id]))) {
        let (got, red) = (frame.px(in_box.0, in_box.1), frame.px(away.0, away.1));
        assert!(
            near(got, red, 2),
            "{name}: the drawing inside the group box is {got:?}, its own colour is {red:?}"
        );
        let (top, bottom) = (world(15.0, 12.9).1, world(15.0, 14.6).1);
        let (left, right) = (world(13.0, 0.0).0, world(17.0, 0.0).0);
        let line = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| (x, y)))
            .filter(|&(x, y)| !near(frame.px(x, y), red, 60))
            .count();
        assert!(
            line >= 5,
            "{name}: the group's line is not over the drawing"
        );
    }
}

/// #4189: two groups of one ink whose boxes overlap wash the overlap as the
/// rest of the joined area, and no box edge runs inside it.
#[test]
fn groups_of_one_ink_that_meet_wash_one_area() {
    let mut gpu = gpu();
    let (a, b) = (
        red_rect(12.0, 13.0, 14.0, 15.0),
        red_rect(17.0, 13.0, 19.0, 15.0),
    );
    let ids = [uuid_of(&a), uuid_of(&b)];
    let sheet = SchematicSheet {
        drawings: vec![a, b],
        ..SchematicSheet::default()
    };
    // The window holds the overlap of the two boxes and each box's inner
    // edge; the samples lie in one box only.
    let (x0, x1) = (world(14.25, 0.0).0, world(16.75, 0.0).0);
    let (y0, y1) = (world(0.0, 13.6).1, world(0.0, 14.4).1);
    let window = move || (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)));
    let samples = [world(11.0, 14.0), world(20.0, 14.0)];

    let [(_, plain), _] = frames(&mut gpu, &sheet, None);
    let paper = plain.px(samples[0].0, samples[0].1);
    assert!(
        window().all(|(x, y)| near(plain.px(x, y), paper, 2)),
        "the case: the window is plain paper without marks"
    );
    for (name, frame) in frames(&mut gpu, &sheet, Some(groups_on(&ids))) {
        let washed = frame.px(samples[0].0, samples[0].1);
        assert!(
            !near(washed, paper, 2),
            "{name}: the wash shows on the paper"
        );
        assert!(near(frame.px(samples[1].0, samples[1].1), washed, 2));
        for (x, y) in window() {
            let got = frame.px(x, y);
            assert!(
                near(got, washed, 3),
                "{name}: ({x}, {y}) is {got:?} inside the joined area washed {washed:?}"
            );
        }
    }
}
