//! Bars, gap marks and piece-wise paths sit in one group clipped to the
//! wave area: the clip starts at the waves' left edge (never over the name
//! column) and stays inside the SVG, and nothing in the group lies wholly
//! outside it. Vertical fit of piece-wise paths is checked in
//! `layout::tests`, where their boxes are known.

mod common;

use common::{inputs, read_input, style_for};
use roxmltree::{Document, Node};
use signex_wavedrom::{RenderOptions, Theme, render, templates};

/// Half the width of the break-mark shape.
const BREAK_HALF_WIDTH: f64 = 7.0;
const EPSILON: f64 = 0.01;

fn number(node: Node, name: &str) -> f64 {
    node.attribute(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0)
}

fn translate(node: Node) -> (f64, f64) {
    let Some(inner) = node
        .attribute("transform")
        .and_then(|transform| transform.strip_prefix("translate("))
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return (0.0, 0.0);
    };
    let mut parts = inner
        .split(',')
        .map(|part| part.trim().parse().unwrap_or(0.0));
    (parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
}

/// The sum of the `translate`s of `node` and its ancestors.
fn offset(node: Node) -> (f64, f64) {
    node.ancestors().fold((0.0, 0.0), |(x, y), ancestor| {
        let (dx, dy) = translate(ancestor);
        (x + dx, y + dy)
    })
}

/// A drawn element's x and y spans in SVG coordinates, when the test can
/// read them (a `path` is left to the layout tests).
fn spans(node: Node) -> Option<((f64, f64), (f64, f64))> {
    let (x, y) = offset(node);
    match node.tag_name().name() {
        "line" => {
            let (x1, x2) = (number(node, "x1"), number(node, "x2"));
            let (y1, y2) = (number(node, "y1"), number(node, "y2"));
            Some((
                (x + x1.min(x2), x + x1.max(x2)),
                (y + y1.min(y2), y + y1.max(y2)),
            ))
        }
        "use" => Some(((x - BREAK_HALF_WIDTH, x + BREAK_HALF_WIDTH), (y, y))),
        "rect" => {
            let (left, top) = (x + number(node, "x"), y + number(node, "y"));
            Some((
                (left, left + number(node, "width")),
                (top, top + number(node, "height")),
            ))
        }
        _ => None,
    }
}

/// Checks the clipped group of `svg`; `what` names it in messages.
fn check(what: &str, svg: &str) {
    let document = Document::parse(svg).unwrap_or_else(|e| panic!("{what}: {e}"));
    let root = document.root_element();
    let (width, height) = (number(root, "width"), number(root, "height"));
    let clipped = root
        .descendants()
        .find(|node| node.attribute("clip-path").is_some());
    let clip = root
        .descendants()
        .find(|node| node.tag_name().name() == "clipPath");
    let (Some(clipped), Some(clip)) = (clipped, clip) else {
        assert!(
            clipped.is_none() && clip.is_none(),
            "{what}: a clip without its group"
        );
        return;
    };
    let rect = clip
        .children()
        .find(|node| node.tag_name().name() == "rect")
        .unwrap_or_else(|| panic!("{what}: the clip has no rect"));
    // The clipped group's parent is the waves group.
    let (waves_x, waves_y) = offset(clipped);
    let left = waves_x + number(rect, "x");
    let right = left + number(rect, "width");
    assert!(
        (number(rect, "x")).abs() < EPSILON,
        "{what}: the clip does not start at the waves' left edge"
    );
    assert!(
        left >= -EPSILON && right <= width + EPSILON,
        "{what}: clip {left}..{right} outside 0..{width}"
    );
    let top = waves_y + number(rect, "y");
    assert!(top.abs() < EPSILON, "{what}: the clip starts at y {top}");
    assert!(
        (top + number(rect, "height") - height).abs() < EPSILON,
        "{what}: the clip ends at the SVG height"
    );
    for node in clipped.descendants().filter(Node::is_element) {
        let Some(((x0, x1), (y0, y1))) = spans(node) else {
            continue;
        };
        assert!(
            x1 > left - EPSILON && x0 < right + EPSILON,
            "{what}: {:?} at {x0}..{x1} lies wholly outside the wave area {left}..{right}",
            node.tag_name().name()
        );
        assert!(
            y0 >= -EPSILON && y1 <= height + EPSILON,
            "{what}: {:?} at y {y0}..{y1} outside 0..{height}",
            node.tag_name().name()
        );
    }
}

#[test]
fn every_feature_and_upstream_input_clips_bars_gaps_and_paths() {
    let mut clipped = 0;
    for suite in ["features", "upstream"] {
        for (name, _) in inputs(suite) {
            let (theme, options) = style_for(&name);
            let source = read_input(suite, &name);
            let svg = match render(&source, &theme, &options) {
                Ok(rendered) => rendered.svg,
                Err(error) => panic!("{suite}/{name}: {error}"),
            };
            if svg.contains("clip-path") {
                clipped += 1;
            }
            check(&format!("{suite}/{name}"), &svg);
        }
    }
    assert!(clipped > 0, "no input drew bars, gap marks or paths");
}

#[test]
fn every_template_clips_bars_gaps_and_paths() {
    for template in templates() {
        for theme in [Theme::light(), Theme::dark()] {
            let svg = match render(template.source, &theme, &RenderOptions::default()) {
                Ok(rendered) => rendered.svg,
                Err(error) => panic!("template {}: {error}", template.id),
            };
            check(&format!("template {}", template.id), &svg);
        }
    }
}

fn draw(source: &str) -> String {
    match render(source, &Theme::light(), &RenderOptions::default()) {
        Ok(rendered) => rendered.svg,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn bars_and_marks_wholly_before_hbounds_are_left_out() {
    // hbounds [4, 8]: the bar over cycles 0..2 and the gap mark in cycle 1
    // lie wholly left of the waves.
    let svg = draw(
        "{signal: [{name: 'clk', wave: 'p.........', over: '1.0.......'}],
          gaps: '. 1', config: {hbounds: [4, 8]}}",
    );
    assert!(
        !svg.contains("clip-path"),
        "nothing shows, so no clipped group"
    );
    check("hbounds", &svg);
}

#[test]
fn a_path_shifted_left_is_clipped_at_the_waves_left_edge() {
    let svg = draw("{signal: [{name: 'late', wave: ['pw', {d: 'm 0 0 l 4 1'}], phase: 1}]}");
    assert!(svg.contains("clip-path"));
    check("late path", &svg);
}

#[test]
fn an_s_mark_that_reaches_no_lane_writes_nothing() {
    // The wave is 2 characters (16 bricks wide at period 4); `s` sits in
    // cycle 3, inside the waves but past the wave's characters.
    let svg = draw("{signal: [{wave: '01', period: 4}], gaps: '. . . s'}");
    assert!(!svg.contains("clipPath"), "an empty mark wrote a clip");
    assert!(
        !svg.contains("-gap\""),
        "an empty mark used the break shape"
    );
}

#[test]
fn many_s_marks_past_the_waves_stay_fast_and_mark_each_lane_once() {
    // A wide path makes room; 1000 lanes of 901 characters; 900 skipped
    // cycles, then 7300 `s` marks of which only the first reaches the lanes.
    let wide = "{wave: ['pw', {d: 'm 0 0 l 8192 0'}]}";
    let lane = format!("{{wave: '0{}', period: 0.001}}", ".".repeat(900));
    let lanes = vec![lane; 1000].join(", ");
    let gaps = format!("{}{}", ". ".repeat(900), "s ".repeat(7300));
    let source = format!("{{signal: [{wide}, {lanes}], gaps: '{gaps}'}}");
    let started = std::time::Instant::now();
    let svg = draw(&source);
    let elapsed = started.elapsed();
    assert_eq!(svg.matches("xlink:href=\"#wd-gap\"").count(), 1000);
    assert!(
        elapsed.as_secs() < 30,
        "rendering took {elapsed:?}: the marks are not linear"
    );
}
