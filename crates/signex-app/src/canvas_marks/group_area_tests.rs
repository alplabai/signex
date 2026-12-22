//! #4189: the dashed lines of group boxes near the frame and off it.

use super::*;

/// The canvas the lines are built for, px.
const FRAME: Size = Size {
    width: 200.0,
    height: 100.0,
};

const RADIUS: f32 = 6.0;

fn red() -> Color {
    Color::from_rgb(1.0, 0.0, 0.0)
}

/// A red group box at `x`, `y` of `w` by `h` px.
fn group(x: f32, y: f32, w: f32, h: f32) -> GroupBox {
    GroupBox {
        rect: Rectangle::new(Point::new(x, y), Size::new(w, h)),
        ink: red(),
        radius: RADIUS,
    }
}

/// A box reaching far past the frame joins a box on it as the part near
/// the frame: the area's rings stay within the frame grown by the radius
/// and the line width, and its top edge runs on past the frame's left side.
#[test]
fn a_joined_area_is_built_from_the_boxes_cut_near_the_frame() {
    let groups = [
        group(-5_000.0, 20.0, 5_100.0, 40.0),
        group(80.0, 30.0, 60.0, 40.0),
    ];
    let lines = group_lines(&groups, FRAME);
    let [
        GroupLine {
            last: 1,
            shape: LineShape::Joined(rings),
            ..
        },
    ] = lines.as_slice()
    else {
        panic!("one joined line, stroked at the second box: {lines:?}");
    };
    let margin = RADIUS + GROUP_LINE_PX + 0.01;
    let near = |p: &Point| {
        (-margin..=FRAME.width + margin).contains(&p.x)
            && (-margin..=FRAME.height + margin).contains(&p.y)
    };
    let far: Vec<Point> = rings
        .iter()
        .flatten()
        .copied()
        .filter(|p| !near(p))
        .collect();
    assert!(far.is_empty(), "ring points far off the frame: {far:?}");
    let top_edge = |p: &&Point| (p.y - 20.0).abs() < 0.01;
    assert!(
        rings.iter().flatten().filter(top_edge).any(|p| p.x < 0.0),
        "the top edge reaches past the frame's left side"
    );
}

/// A box wholly off the frame has no line, and does not pull a box on the
/// frame it meets into an area: that box keeps its own whole line.
#[test]
fn a_box_off_the_frame_has_no_line_and_joins_no_area() {
    let off = group(240.0, 10.0, 100.0, 20.0);
    assert_eq!(group_lines(&[off], FRAME), Vec::new());

    let on = group(150.0, 10.0, 100.0, 20.0);
    let lone = GroupLine {
        last: 0,
        ink: red(),
        shape: LineShape::Lone {
            rect: on.rect,
            radius: RADIUS,
        },
    };
    assert_eq!(group_lines(&[on, off], FRAME), vec![lone]);
}

/// Each set of boxes that meet is one line, stroked at its last box; a
/// lone box is its own line at its own index.
#[test]
fn each_joined_area_takes_the_index_of_its_last_box() {
    let groups = [
        group(10.0, 10.0, 40.0, 30.0),
        group(120.0, 10.0, 40.0, 30.0),
        group(30.0, 20.0, 40.0, 30.0),
    ];
    let lines = group_lines(&groups, FRAME);
    let last: Vec<usize> = lines.iter().map(|line| line.last).collect();
    assert_eq!(
        last,
        [2, 1],
        "the joined pair at its second box, the lone one at its own"
    );
}
