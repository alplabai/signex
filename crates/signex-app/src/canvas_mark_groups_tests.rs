use iced::advanced::graphics::Mesh;
use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size};

use super::*;
use crate::canvas::grid_order_tests::MeshOnly;

const INFO: Color = Color::from_rgb(0.2, 0.4, 0.9);
const WARN: Color = Color::from_rgb(0.9, 0.6, 0.1);

fn group(x: f32, y: f32, w: f32, h: f32, ink: Color) -> ScreenMark {
    ScreenMark::Group {
        rect: Rectangle::new(Point::new(x, y), Size::new(w, h)),
        ink,
        radius: 0.0,
    }
}

/// Two boxes of one ink that overlap: [20, 80] and [60, 120] across, both
/// [20, 60] down. Their union is 100 x 40 px; the boxes add to 120 x 40.
fn overlapping() -> [ScreenMark; 2] {
    [
        group(20.0, 20.0, 60.0, 40.0, INFO),
        group(60.0, 20.0, 60.0, 40.0, INFO),
    ]
}

/// Whether `p` lies strictly inside `rect`, more than `by` px from its edges.
fn deep_inside(rect: Rectangle, p: Point, by: f32) -> bool {
    p.x > rect.x + by
        && p.x < rect.x + rect.width - by
        && p.y > rect.y + by
        && p.y < rect.y + rect.height - by
}

/// The triangles `paint` records, each as its three corners.
fn triangles(paint: impl FnOnce(&mut canvas::Frame<MeshOnly>)) -> Vec<[Point; 3]> {
    let mut frame = canvas::Frame::<MeshOnly>::new(&MeshOnly, Size::new(200.0, 200.0));
    paint(&mut frame);
    let iced_wgpu::Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    let mut found = Vec::new();
    for mesh in sections.iter().flat_map(|s| s.meshes.iter()) {
        let Mesh::Solid { buffers, .. } = mesh else {
            continue;
        };
        let at = |i: u32| {
            let [x, y] = buffers.vertices[i as usize].position;
            Point::new(x, y)
        };
        for corner in buffers.indices.as_chunks::<3>().0 {
            found.push([at(corner[0]), at(corner[1]), at(corner[2])]);
        }
    }
    found
}

fn area(triangles: &[[Point; 3]]) -> f32 {
    triangles
        .iter()
        .map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0)
        .sum()
}

/// #4189: two groups of one ink that overlap are one area holding both
/// boxes, outlined by one ring around the whole; no point of that ring lies
/// inside either box.
#[test]
fn groups_of_one_ink_that_meet_are_one_area_with_one_outline() {
    let marks = overlapping();
    let areas = group_areas(&marks);
    assert_eq!(areas.len(), 1, "one area: {areas:?}");
    assert_eq!(areas[0].boxes.len(), 2);
    assert_eq!(areas[0].rings.len(), 1, "one ring, no hole");
    let boxes: Vec<Rectangle> = areas[0].boxes.iter().map(|(r, _)| *r).collect();
    for point in &areas[0].rings[0] {
        assert!(
            !boxes.iter().any(|b| deep_inside(*b, *point, 0.01)),
            "{point:?} runs inside the joined area"
        );
    }
    let xs = areas[0].rings[0].iter().map(|p| p.x);
    let (left, right) = xs.fold((f32::MAX, f32::MIN), |(l, r), x| (l.min(x), r.max(x)));
    assert_eq!((left, right), (20.0, 120.0), "the ring spans both boxes");
}

/// #4189: groups of different inks keep their own areas even where they
/// overlap, and groups of one ink that do not meet stay apart.
#[test]
fn groups_of_different_inks_or_apart_keep_separate_areas() {
    let inks = [
        group(20.0, 20.0, 60.0, 40.0, INFO),
        group(60.0, 20.0, 60.0, 40.0, WARN),
    ];
    let areas = group_areas(&inks);
    assert_eq!(areas.len(), 2, "one area per ink: {areas:?}");
    assert!(
        areas
            .iter()
            .all(|a| a.boxes.len() == 1 && a.rings.is_empty())
    );
    assert_eq!((areas[0].ink, areas[1].ink), (INFO, WARN));

    let apart = [
        group(10.0, 10.0, 30.0, 30.0, INFO),
        group(100.0, 10.0, 30.0, 30.0, INFO),
    ];
    assert_eq!(group_areas(&apart).len(), 2);
}

/// #4189: a box that meets two areas of its ink joins them into one, at
/// the first area's place.
#[test]
fn a_box_meeting_two_areas_joins_them() {
    let marks = [
        group(0.0, 0.0, 30.0, 30.0, INFO),
        group(10.0, 100.0, 30.0, 30.0, WARN),
        group(100.0, 0.0, 30.0, 30.0, INFO),
        group(20.0, 10.0, 90.0, 10.0, INFO),
    ];
    let areas = group_areas(&marks);
    assert_eq!(areas.len(), 2, "{areas:?}");
    assert_eq!(areas[0].ink, INFO);
    assert_eq!(areas[0].boxes.len(), 3);
    assert_eq!(areas[1].ink, WARN);
}

/// #4189: the washes of two overlapping groups of one ink cover their union
/// once: the wash's triangles add up to the union's area, not to the two
/// boxes' (which a wash per group lays, twice over the overlap).
#[test]
fn overlapping_washes_are_laid_once() {
    let washed = triangles(|frame| draw_group_washes(frame, &overlapping()));
    let covered = area(&washed);
    assert!(
        (covered - 100.0 * 40.0).abs() < 1.0,
        "the wash covers {covered} square px, the union is 4000 and the boxes add to 4800"
    );
}

/// #4189: the joined outline of two overlapping groups has no line inside
/// the area: every corner of its stroke lies within a line's width of the
/// union's edge, where a box per group strokes each box's edge across the
/// other box.
#[test]
fn the_joined_outline_runs_only_around_the_area() {
    let marks = overlapping();
    let boxes = marks.iter().filter_map(|m| match m {
        ScreenMark::Group { rect, .. } => Some(*rect),
        _ => None,
    });
    let boxes: Vec<Rectangle> = boxes.collect();
    let stroked = triangles(|frame| draw_group_outlines(frame, &marks));
    assert!(!stroked.is_empty(), "the outline is drawn");
    let line = crate::canvas_marks::GROUP_LINE_PX;
    for corner in stroked.iter().flatten() {
        assert!(
            !boxes.iter().any(|b| deep_inside(*b, *corner, line)),
            "{corner:?} is a line inside the joined area"
        );
    }
}

/// A lone group is outlined as its own rounded box, as before #4189.
#[test]
fn a_lone_group_keeps_its_rounded_box() {
    let lone = [ScreenMark::Group {
        rect: Rectangle::new(Point::new(20.0, 20.0), Size::new(120.0, 80.0)),
        ink: INFO,
        radius: 8.0,
    }];
    let areas = group_areas(&lone);
    assert_eq!(areas.len(), 1);
    assert!(areas[0].rings.is_empty(), "no union is run for one box");
}
