// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/render-marks.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! The dotted cycle marks, the head and foot text, and the tick and tock
//! labels. A caption's trailing muted part is a line of its own (see
//! `render::text`).

use super::text::caption;
use crate::document::Document;
use crate::layout::Layout;
use crate::source::text::{js_number, js_to_number};
use crate::source::{Caption, Ticks};
use crate::svg::Element;
use crate::theme::Theme;
use crate::wave::brick::loops;

/// Labels for one tick or tock row, and the offset `every` counts from.
struct Labels {
    labels: Vec<String>,
    offset: f64,
}

pub(super) fn marks(document: &Document, layout: &Layout, theme: &Theme) -> Element {
    let step = 2.0 * layout.hscale * layout.xs;
    let count = layout.xmax / (2.0 * layout.hscale);
    let bottom = layout.lanes_height();
    let mut group = Element::new("g");
    if document.source.config.marks {
        let mut lines = Element::new("g")
            .paint("stroke", theme.grid)
            .num("stroke-width", 0.5 * theme.stroke_width)
            .attr("stroke-dasharray", "1,3");
        for i in 0..loops(count + 1.0) {
            let x = i as f64 * step;
            lines.push(
                Element::new("line")
                    .num("x1", x)
                    .num("y1", 0.0)
                    .num("x2", x)
                    .num("y2", bottom),
            );
        }
        group.push(lines);
    }
    let head = &document.source.head;
    let foot = &document.source.foot;
    let head_y = if layout.yh0 > 0.0 { -33.0 } else { -13.0 };
    let foot_y = bottom + if layout.yf0 > 0.0 { 45.0 } else { 25.0 };
    let captions = [
        (head, layout.head_x, head_y, true),
        (foot, layout.foot_x, foot_y, false),
    ];
    for (side, x, y, is_head) in captions {
        if let Some(content) = side.text.as_ref().filter(|text| !text.is_empty()) {
            for line in caption(content, x, y, is_head, theme) {
                group.push(line);
            }
        }
    }
    let xmin_shift = layout.xmin / 2.0;
    let rows = [
        (head, true, 0.0, -5.0, count + 1.0),
        (head, false, step / 2.0, -5.0, count),
        (foot, true, 0.0, bottom + 15.0, count + 1.0),
        (foot, false, step / 2.0, bottom + 15.0, count),
    ];
    for (caption, is_tick, x0, y, len) in rows {
        let ticks = if is_tick {
            &caption.tick
        } else {
            &caption.tock
        };
        let Some(ticks) = ticks else { continue };
        let row = tick_row(caption, ticks, xmin_shift, loops(len), (x0, step, y), theme);
        if let Some(row) = row {
            group.push(row);
        }
    }
    group
}

/// The labels a tick or tock value gives for `count` positions.
fn labels(ticks: &Ticks, xmin_shift: f64, count: usize) -> Labels {
    let counting = |offset: f64| Labels {
        labels: (0..count).map(|i| js_number(i as f64 + offset)).collect(),
        offset,
    };
    match ticks {
        Ticks::Offset(offset) => counting(offset + xmin_shift),
        Ticks::Words(words) => match words.as_slice() {
            [] => Labels {
                labels: Vec::new(),
                offset: 0.0,
            },
            [first] => {
                let offset = js_to_number(first);
                if offset.is_nan() {
                    Labels {
                        labels: words.clone(),
                        offset: 0.0,
                    }
                } else {
                    counting(offset)
                }
            }
            [first, second] => stepped(first, second, count).unwrap_or_else(|| Labels {
                labels: words.clone(),
                offset: 0.0,
            }),
            _ => Labels {
                labels: words.clone(),
                offset: 0.0,
            },
        },
    }
}

/// `"offset step"`: labels `offset·step + i·step`, with as many decimals as
/// the step is written with.
fn stepped(first: &str, second: &str, count: usize) -> Option<Labels> {
    let offset = js_to_number(first);
    let step = js_to_number(second);
    if !offset.is_finite() || !step.is_finite() {
        return None;
    }
    let mut parts = second.split('.');
    let decimals = match (parts.next(), parts.next(), parts.next()) {
        (Some(_), Some(fraction), None) => fraction.len().min(20),
        _ => 0,
    };
    let offset = step * offset;
    Some(Labels {
        labels: (0..count)
            .map(|i| format!("{:.*}", decimals, step * i as f64 + offset))
            .collect(),
        offset,
    })
}

fn tick_row(
    caption: &Caption,
    ticks: &Ticks,
    xmin_shift: f64,
    count: usize,
    (x0, dx, y): (f64, f64, f64),
    theme: &Theme,
) -> Option<Element> {
    let Labels { labels, offset } = labels(ticks, xmin_shift, count);
    if labels.is_empty() {
        return None;
    }
    let mut row = Element::new("g")
        .paint("fill", theme.muted)
        .attr("text-anchor", "middle")
        .attr("xml:space", "preserve");
    for (i, label) in labels.iter().enumerate().take(count) {
        let skipped = caption
            .every
            .is_some_and(|every| (i as f64 + offset) % every != 0.0);
        if skipped {
            continue;
        }
        row.push(
            Element::new("text")
                .num("x", i as f64 * dx + x0)
                .num("y", y)
                .text(label.as_str()),
        );
    }
    Some(row)
}
