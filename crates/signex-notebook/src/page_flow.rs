//! What a page holds besides its references' areas (#3212, #3218, mockup
//! row 196): the boxes of its display equations, which a card opened over
//! the page keeps clear of, and every reference of the notebook in reading
//! order, which Tab steps through. Lengths are points from the page's top
//! left, pages 0-based, as in `page_map`.

use typst::foundations::Value;
use typst::introspection::{Location, Tag};
use typst::layout::{Abs, Frame, FrameItem, Point, Size, Transform};
use typst::math::EquationElem;

use crate::compile::CompiledNotebook;
use crate::page_map::{PageRect, PageReference, bounds};

/// How far below the font size a run of text reaches, as a share of it:
/// the descenders, and the lower half of a fraction set as text.
const DESCENT: f64 = 0.3;

impl CompiledNotebook {
    /// The box of every display equation printed on page `page`, its
    /// number included, in drawing order. An equation in a line of text
    /// is not one: it is read with its line.
    pub fn equations_on(&self, page: usize) -> Vec<PageRect> {
        let Some(shown) = self.document.pages().get(page) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut open: Option<(Location, Option<PageRect>)> = None;
        visit_all(&shown.frame, Transform::identity(), &mut |ts, item| {
            if let FrameItem::Tag(tag) = item {
                match tag {
                    Tag::Start(elem, _) if open.is_none() && is_display_equation(elem) => {
                        open = elem.location().map(|at| (at, None));
                    }
                    Tag::End(at, ..) if open.as_ref().is_some_and(|(started, _)| started == at) => {
                        if let Some((_, Some(area))) = open.take() {
                            found.push(area);
                        }
                    }
                    _ => {}
                }
                return;
            }
            let Some((_, area)) = &mut open else {
                return;
            };
            if let Some(rect) = item_area(page, ts, item) {
                *area = Some(area.map_or(rect, |area| area.union(rect)));
            }
        });
        found
    }

    /// Every reference the notebook prints, page by page, each page in
    /// reading order: line by line from the top, left to right on a line.
    pub fn references_in_order(&self) -> Vec<PageReference> {
        (0..self.document.pages().len())
            .flat_map(|page| reading_order(self.references_on(page)))
            .collect()
    }
}

/// The references of one page in reading order. A reference starts a new
/// line when its top is below the middle of the line's first reference.
fn reading_order(mut found: Vec<PageReference>) -> Vec<PageReference> {
    found.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let mut lines: Vec<Vec<PageReference>> = Vec::new();
    for reference in found {
        let same_line = lines
            .last()
            .and_then(|line| line.first())
            .is_some_and(|first| reference.rect.y < first.rect.y + first.rect.height / 2.0);
        match lines.last_mut() {
            Some(line) if same_line => line.push(reference),
            _ => lines.push(vec![reference]),
        }
    }
    lines
        .into_iter()
        .flat_map(|mut line| {
            line.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
            line
        })
        .collect()
}

/// The next reference after `from` in `order` (`forward`), or the one
/// before; past either end it wraps round. With no reference focused, or
/// one no longer printed, Tab starts at the first reference on `shown` or
/// after it, Shift+Tab at the last on `shown` or before it. `None` when
/// the notebook prints no reference.
pub fn step_reference(
    order: &[PageReference],
    from: Option<&PageReference>,
    shown: usize,
    forward: bool,
) -> Option<usize> {
    if order.is_empty() {
        return None;
    }
    let last = order.len() - 1;
    if let Some(at) = from.and_then(|from| order.iter().position(|found| found == from)) {
        return Some(match (forward, at) {
            (true, at) if at == last => 0,
            (true, at) => at + 1,
            (false, 0) => last,
            (false, at) => at - 1,
        });
    }
    let start = if forward {
        order.iter().position(|found| found.rect.page >= shown)
    } else {
        order.iter().rposition(|found| found.rect.page <= shown)
    };
    Some(start.unwrap_or(if forward { 0 } else { last }))
}

/// True for a display equation's start: an equation set as its own block.
fn is_display_equation(elem: &typst::foundations::Content) -> bool {
    elem.is::<EquationElem>() && matches!(elem.get_by_name("block"), Ok(Value::Bool(true)))
}

/// The page area `item` covers under `ts`, for what an equation draws.
fn item_area(page: usize, ts: Transform, item: &FrameItem) -> Option<PageRect> {
    match item {
        FrameItem::Group(group) => {
            let ts = ts.pre_concat(group.transform);
            Some(bounds(page, ts, Point::zero(), group.frame.size()))
        }
        FrameItem::Text(run) => {
            let below = run.size * DESCENT;
            let size = Size::new(run.width(), run.size + below);
            Some(bounds(page, ts, Point::new(Abs::zero(), -run.size), size))
        }
        FrameItem::Shape(shape, _) => {
            let rect = shape.bbox(true);
            let size = Size::new(rect.max.x - rect.min.x, rect.max.y - rect.min.y);
            Some(bounds(page, ts, rect.min, size))
        }
        FrameItem::Image(_, size, _) => Some(bounds(page, ts, Point::zero(), *size)),
        FrameItem::Link(..) | FrameItem::Tag(_) => None,
    }
}

/// Call `visit` with every item of `frame` in drawing order, groups as
/// well as what they hold, and the transform from the item's own origin
/// to the page.
fn visit_all(frame: &Frame, ts: Transform, visit: &mut dyn FnMut(Transform, &FrameItem)) {
    for (at, item) in frame.items() {
        let here = ts.pre_concat(Transform::translate(at.x, at.y));
        visit(here, item);
        if let FrameItem::Group(group) = item {
            visit_all(&group.frame, here.pre_concat(group.transform), visit);
        }
    }
}
