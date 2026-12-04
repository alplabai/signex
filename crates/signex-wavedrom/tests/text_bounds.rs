//! Every text lies inside the SVG's width, measured with the theme font's
//! metrics the way the layout measures it. Rotated text (group names) is
//! skipped: its width runs up the page.

mod common;

use common::{inputs, read_input, style_for};
use roxmltree::Node;
use signex_wavedrom::{FontMetrics, RenderOptions, Theme, render, templates};

/// A drawn text's left and right edge in SVG units, and its characters.
#[derive(Debug)]
struct TextBox {
    left: f64,
    right: f64,
    text: String,
}

fn advance_em(theme: &Theme) -> f64 {
    match theme.font.metrics {
        FontMetrics::Monospace { advance_em } => advance_em,
        _ => panic!("the bounds test measures monospace metrics only"),
    }
}

fn translate_x(node: Node) -> f64 {
    node.attribute("transform")
        .and_then(|transform| transform.strip_prefix("translate("))
        .and_then(|rest| rest.split([',', ')']).next())
        .and_then(|x| x.trim().parse().ok())
        .unwrap_or(0.0)
}

fn is_rotated(node: Node) -> bool {
    node.attribute("transform")
        .is_some_and(|transform| transform.contains("rotate"))
}

fn font_size(node: Node, inherited: f64) -> f64 {
    node.attribute("font-size")
        .and_then(|size| size.parse().ok())
        .unwrap_or(inherited)
}

/// The width of a `<text>`: each text node at the size of its element.
fn text_width(node: Node, size: f64, advance: f64, text: &mut String) -> f64 {
    let mut width = 0.0;
    for child in node.children() {
        if let Some(leaf) = child.text().filter(|_| child.is_text()) {
            text.push_str(leaf);
            width += leaf.chars().count() as f64 * advance * size;
        } else if child.is_element() {
            width += text_width(child, font_size(child, size), advance, text);
        }
    }
    width
}

fn collect(node: Node, x: f64, size: f64, anchor: &str, advance: f64, out: &mut Vec<TextBox>) {
    if is_rotated(node) {
        return;
    }
    let x = x + translate_x(node);
    let size = font_size(node, size);
    let anchor = node.attribute("text-anchor").unwrap_or(anchor);
    if node.tag_name().name() == "text" {
        let at = x + node
            .attribute("x")
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(0.0);
        let mut text = String::new();
        let width = text_width(node, size, advance, &mut text);
        let left = match anchor {
            "middle" => at - width / 2.0,
            "end" => at - width,
            _ => at,
        };
        out.push(TextBox {
            left,
            right: left + width,
            text,
        });
        return;
    }
    for child in node.children().filter(Node::is_element) {
        collect(child, x, size, anchor, advance, out);
    }
}

/// The SVG width and every unrotated text box of `svg`.
fn text_boxes(svg: &str, theme: &Theme) -> (f64, Vec<TextBox>) {
    let document = roxmltree::Document::parse(svg).expect("well-formed SVG");
    let root = document.root_element();
    let width = root
        .attribute("width")
        .and_then(|width| width.parse().ok())
        .expect("an SVG width");
    let size = font_size(root, 0.0);
    let mut boxes = Vec::new();
    collect(root, 0.0, size, "start", advance_em(theme), &mut boxes);
    (width, boxes)
}

/// Every text of `svg` inside `0..=width`; `what` names it in the message.
fn assert_inside(what: &str, svg: &str, theme: &Theme) {
    let (width, boxes) = text_boxes(svg, theme);
    for text in boxes {
        assert!(
            text.left >= -0.01 && text.right <= width + 0.01,
            "{what}: {text:?} is outside 0..{width}"
        );
    }
}

fn draw(source: &str) -> String {
    match render(source, &Theme::light(), &RenderOptions::default()) {
        Ok(rendered) => rendered.svg,
        Err(error) => panic!("{error}"),
    }
}

const LONG: &str = "A caption much longer than the two cycles of waves under it";

#[test]
fn a_long_head_on_a_short_diagram_fits() {
    let source = format!("{{signal: [{{name: 'a', wave: '01'}}], head: {{text: '{LONG}'}}}}");
    let svg = draw(&source);
    let (width, boxes) = text_boxes(&svg, &Theme::light());
    let head = boxes.iter().find(|text| text.text == LONG);
    assert!(head.is_some_and(|head| head.left >= 0.0 && head.right <= width));
    assert!(
        head.is_some_and(|head| head.left >= 3.99),
        "the head keeps a margin"
    );
}

#[test]
fn a_long_foot_on_a_short_diagram_fits() {
    let source =
        format!("{{signal: [{{name: 'a', wave: '01'}}], foot: {{text: '{LONG}', tock: 1}}}}");
    let svg = draw(&source);
    let (width, boxes) = text_boxes(&svg, &Theme::light());
    let foot = boxes.iter().find(|text| text.text == LONG);
    assert!(foot.is_some_and(|foot| foot.left >= 0.0 && foot.right <= width));
}

#[test]
fn a_short_caption_stays_centred_over_the_waves() {
    let svg = draw("{signal: [{name: 'clk', wave: 'p.......'}], head: {text: 'Hi'}}");
    assert!(svg.contains("<text x=\"160\" y=\"-13\""));
}

#[test]
fn every_feature_and_upstream_text_is_inside_the_svg() {
    for suite in ["features", "upstream"] {
        for (name, _) in inputs(suite) {
            let (theme, options) = style_for(&name);
            let source = read_input(suite, &name);
            let svg = match render(&source, &theme, &options) {
                Ok(rendered) => rendered.svg,
                Err(error) => panic!("{suite}/{name}: {error}"),
            };
            assert_inside(&format!("{suite}/{name}"), &svg, &theme);
        }
    }
}

#[test]
fn every_template_text_is_inside_the_svg() {
    for template in templates() {
        for theme in [Theme::light(), Theme::dark()] {
            let svg = match render(template.source, &theme, &RenderOptions::default()) {
                Ok(rendered) => rendered.svg,
                Err(error) => panic!("template {}: {error}", template.id),
            };
            assert_inside(&format!("template {}", template.id), &svg, &theme);
        }
    }
}

#[test]
fn a_rich_caption_and_its_long_subtitle_fit() {
    let subtitle = "a muted subtitle line much longer than its title";
    for side in ["head", "foot"] {
        let source = format!(
            "{{signal: [{{name: 'a', wave: '01'}}], {side}: {{text: ['tspan', \
             ['tspan', {{class: 'h3'}}, 'Title'], ['tspan', {{class: 'muted'}}, ' {subtitle}']]}}}}"
        );
        let svg = draw(&source);
        let (width, boxes) = text_boxes(&svg, &Theme::light());
        for line in ["Title", subtitle] {
            let found = boxes.iter().find(|text| text.text == line);
            assert!(
                found.is_some_and(|text| text.left >= 3.99 && text.right <= width - 3.99),
                "{side} line {line:?}: {found:?} in 0..{width}"
            );
        }
    }
}

/// The SVG width of `source`.
fn svg_width(source: &str) -> f64 {
    let svg = draw(source);
    text_boxes(&svg, &Theme::light()).0
}

#[test]
fn a_piece_wise_lane_widens_the_diagram_to_its_path() {
    // Waves start at 40.5 (one name character); the path reaches 4 cycles.
    let source = "{signal: [{name: 'a', wave: ['pw', {d: 'm 0 0 l 4 1'}]}]}";
    assert!(svg_width(source) >= 40.5 + 4.0 * 40.0);
    let short = "{signal: [{name: 'a', wave: ['pw', {d: 'm 0 0 l 1 1'}]}]}";
    assert!(svg_width(short) < svg_width(source));
}

#[test]
fn bars_gap_marks_and_paths_keep_every_text_inside() {
    let source = "{signal: [
        {name: 'a long lane name', wave: '01.0', over: '1.2.0', under: '3..'},
        {name: 'b', wave: ['pw', {d: 'm 0 0 l 3 1 l 2 -1'}]},
      ], gaps: '. ( 1 ) s', head: {text: 'Bars, gaps and paths', tick: 0},
      foot: {text: 'every mark', tock: 1}}";
    let theme = Theme::light();
    assert_inside("bars, gaps and paths", &draw(source), &theme);
}
