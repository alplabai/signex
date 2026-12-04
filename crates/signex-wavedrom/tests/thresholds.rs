//! Threshold labels, measured in the drawn SVG of every feature input and
//! every timing template: no two label boxes overlap, none overlaps a node
//! letter or edge label box, and each lies inside the SVG.

mod common;

use common::{inputs, read_input, style_for};
use signex_wavedrom::{FontMetrics, RenderOptions, Theme, render, templates};

/// A box in SVG user units.
#[derive(Debug, Clone, Copy)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Area {
    fn overlaps(&self, other: &Area) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

fn number(node: roxmltree::Node<'_, '_>, name: &str) -> f64 {
    node.attribute(name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0)
}

/// The sum of the `translate(x,y)` transforms around `node`.
fn offset(node: roxmltree::Node<'_, '_>) -> (f64, f64) {
    let mut total = (0.0, 0.0);
    for ancestor in node.ancestors().skip(1) {
        let Some(inner) = ancestor
            .attribute("transform")
            .and_then(|t| t.strip_prefix("translate("))
            .and_then(|t| t.strip_suffix(')'))
        else {
            continue;
        };
        let mut parts = inner.split(',').map(|part| part.trim().parse::<f64>());
        if let (Some(Ok(x)), Some(Ok(y))) = (parts.next(), parts.next()) {
            total.0 += x;
            total.1 += y;
        }
    }
    total
}

fn advance_em(theme: &Theme) -> f64 {
    match theme.font.metrics {
        FontMetrics::Monospace { advance_em } => advance_em,
        _ => panic!("the threshold checks know monospace metrics only"),
    }
}

/// The threshold label boxes: as wide as the text in the theme font and
/// 1.2 label sizes tall, centred on the line (baseline 0.3 size below it).
fn threshold_boxes(svg: &roxmltree::Document<'_>, theme: &Theme) -> Vec<Area> {
    svg.descendants()
        .filter(|node| node.has_tag_name("text"))
        .filter_map(|node| {
            let text = node.text()?;
            if !(text.starts_with("TH↑") || text.starts_with("TH↓")) {
                return None;
            }
            let (dx, dy) = offset(node);
            let size = number(node, "font-size");
            let left = dx + number(node, "x");
            let centre = dy + number(node, "y") - (0.3 * size).round();
            let width = text.chars().count() as f64 * advance_em(theme) * size;
            Some(Area {
                left,
                top: centre - 0.6 * size,
                right: left + width,
                bottom: centre + 0.6 * size,
            })
        })
        .collect()
}

/// The boxes behind node letters and edge labels: a `rect` followed by its
/// `text` inside a translated group.
fn label_boxes(svg: &roxmltree::Document<'_>) -> Vec<Area> {
    svg.descendants()
        .filter(|node| node.has_tag_name("rect"))
        .filter(|node| {
            node.next_sibling_element()
                .is_some_and(|next| next.has_tag_name("text"))
        })
        .map(|node| {
            let (dx, dy) = offset(node);
            let left = dx + number(node, "x");
            let top = dy + number(node, "y");
            Area {
                left,
                top,
                right: left + number(node, "width"),
                bottom: top + number(node, "height"),
            }
        })
        .collect()
}

fn check(name: &str, svg_text: &str, theme: &Theme) -> usize {
    let svg = match roxmltree::Document::parse(svg_text) {
        Ok(svg) => svg,
        Err(error) => panic!("{name}: {error}"),
    };
    let width = number(svg.root_element(), "width");
    let thresholds = threshold_boxes(&svg, theme);
    let labels = label_boxes(&svg);
    for (i, a) in thresholds.iter().enumerate() {
        assert!(
            a.left >= 0.0 && a.right <= width,
            "{name}: threshold label {a:?} outside the width {width}"
        );
        for b in thresholds.iter().skip(i + 1) {
            assert!(
                !a.overlaps(b),
                "{name}: threshold labels {a:?} and {b:?} overlap"
            );
        }
        for b in &labels {
            assert!(
                !a.overlaps(b),
                "{name}: threshold label {a:?} overlaps label box {b:?}"
            );
        }
    }
    thresholds.len()
}

#[test]
fn feature_threshold_labels_never_overlap_and_fit() {
    let mut labels = 0;
    for (name, _) in inputs("features") {
        let (theme, options) = style_for(&name);
        let source = read_input("features", &name);
        match render(&source, &theme, &options) {
            Ok(rendered) => labels += check(&name, &rendered.svg, &theme),
            Err(error) => panic!("features/{name}: {error}"),
        }
    }
    assert!(labels > 0, "no feature input drew a threshold label");
}

#[test]
fn template_threshold_labels_never_overlap_and_fit() {
    let mut labels = 0;
    for template in templates() {
        for theme in [Theme::light(), Theme::dark()] {
            match render(template.source, &theme, &RenderOptions::default()) {
                Ok(rendered) => labels += check(template.id, &rendered.svg, &theme),
                Err(error) => panic!("template {}: {error}", template.id),
            }
        }
    }
    assert!(labels > 0, "no template drew a threshold label");
}
