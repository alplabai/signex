//! The page map of a compiled notebook (#3101, #3094): which source line a
//! point on a page comes from, which page a source line prints on, where
//! the references lie on a page, and the area a run of source lines prints
//! in. A point to its source and a line to its page are typst-ide's jump
//! functions; the reference areas are the links the preview style draws
//! round every reference (`typst/notebook/lib.typ`, `_reference`). Pages
//! are 0-based and lengths are typographic points from the page's top
//! left. Contract: `docs/DESIGN_NOTEBOOK_TAB.md`, "The page map".

use std::num::NonZeroUsize;

use typst::World;
use typst::WorldExt as _;
use typst::foundations::{Content, NativeElement as _, Smart, StyleChain, Value};
use typst::introspection::{Introspector as _, MetadataElem, PagedPosition};
use typst::layout::{Abs, Frame, FrameItem, Point, Size, Transform};
use typst::model::{Destination, FigureElem, FigureKind};
use typst::syntax::{FileId, LinkedNode, Side, SyntaxKind, VirtualRoot};
use typst::visualize::ImageElem;
use typst_ide::{IdeWorld, Jump};

use crate::compile::CompiledNotebook;
use crate::reference::Reference;
use crate::world::{NotebookWorld, project_id};

/// The link target the preview style gives a reference:
/// `signex-ref:<kind>:<name>`, kind `component`, `pin` or `net`.
pub const REFERENCE_LINK_PREFIX: &str = "signex-ref:";

/// The link target the preview style gives a timing block's drawing:
/// `signex-timing:<label>`.
pub const TIMING_LINK_PREFIX: &str = "signex-timing:";

/// The prefix of the `metadata` value the bundled package's `attachment`
/// puts in its figure (`typst/notebook/measure.typ`), then the file.
const ATTACHMENT_MARKER: &str = "signex-attachment:";

/// How many source leaves [`CompiledNotebook::page_of`] looks at on each
/// side of the line for printed text.
const LEAF_SEARCH: usize = 256;

/// A point on a page: `page` 0-based, `x` and `y` in points from the
/// page's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePoint {
    pub page: usize,
    pub x: f64,
    pub y: f64,
}

/// An area on a page, in points from the page's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageRect {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl PageRect {
    /// True when `at` is on this page and inside the area, edges included.
    pub fn contains(&self, at: PagePoint) -> bool {
        at.page == self.page
            && (self.x..=self.x + self.width).contains(&at.x)
            && (self.y..=self.y + self.height).contains(&at.y)
    }

    /// True when `other` lies wholly inside this area, on its page.
    fn holds(&self, other: &PageRect) -> bool {
        const SLACK: f64 = 0.01;
        other.page == self.page
            && other.x >= self.x - SLACK
            && other.y >= self.y - SLACK
            && other.x + other.width <= self.x + self.width + SLACK
            && other.y + other.height <= self.y + self.height + SLACK
    }

    /// The smallest area holding both; on this one's page.
    pub(crate) fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        PageRect {
            page: self.page,
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

/// A place in a notebook file: its path inside the notebook folder, the
/// 1-based line (the file's own line: the header's lines are counted) and
/// the 1-based column in characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpot {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// A reference printed on a page and the area it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct PageReference {
    pub reference: Reference,
    pub rect: PageRect,
}

/// What a point on a page shows.
#[derive(Debug, Clone, PartialEq)]
pub enum PageHit {
    /// A reference, in a compile with the preview style.
    Reference(PageReference),
    /// The drawing of the timing block labelled `label`, in a compile with
    /// the preview style.
    Timing { label: String },
    /// Text, a shape or an image written at this place in a notebook file.
    Source(SourceSpot),
}

impl IdeWorld for NotebookWorld {
    fn upcast(&self) -> &dyn World {
        self
    }
}

impl CompiledNotebook {
    /// What the point `at` shows: a reference first, then a timing block's
    /// drawing, else the place in a notebook file it was written at. `None`
    /// off the pages, on empty paper, and on what the bundled package
    /// prints by itself (a block's header, a page number).
    pub fn hit(&self, at: PagePoint) -> Option<PageHit> {
        if let Some(found) = self
            .references_on(at.page)
            .into_iter()
            .find(|found| found.rect.contains(at))
        {
            return Some(PageHit::Reference(found));
        }
        if let Some(label) = self.timing_at(at) {
            return Some(PageHit::Timing { label });
        }
        let position = PagedPosition {
            page: NonZeroUsize::new(at.page.checked_add(1)?)?,
            point: Point::new(Abs::pt(at.x), Abs::pt(at.y)),
        };
        let world: &dyn IdeWorld = self.world.as_ref();
        match typst_ide::jump_from_click(world, &self.document, &position)? {
            Jump::File(id, offset) => self.spot(id, offset).map(PageHit::Source),
            Jump::Url(_) | Jump::Position(_) => None,
        }
    }

    /// Where the text written at `spot` prints: the first printed text at
    /// or after it, else the last before it, within a few hundred source
    /// leaves. `None` when the file is not in the notebook or nothing near
    /// the line prints.
    pub fn page_of(&self, spot: &SourceSpot) -> Option<PagePoint> {
        let source = self.world.source(project_id(&spot.file)?).ok()?;
        let lines = source.lines();
        let line = usize::try_from(spot.line.checked_sub(1)?).ok()?;
        let column = usize::try_from(spot.column.saturating_sub(1)).ok()?;
        let cursor = lines
            .line_column_to_byte(line, column)
            .or_else(|| lines.line_to_range(line).map(|range| range.end))?;
        let root = LinkedNode::new(source.root());
        let start = root
            .leaf_at(cursor, Side::After)
            .or_else(|| root.leaf_at(cursor, Side::Before))?;
        let after = std::iter::successors(Some(start.clone()), LinkedNode::next_leaf);
        let before = std::iter::successors(start.prev_leaf(), LinkedNode::prev_leaf);
        after
            .take(LEAF_SEARCH)
            .chain(before.take(LEAF_SEARCH))
            .filter(|leaf| matches!(leaf.kind(), SyntaxKind::Text | SyntaxKind::MathText))
            .find_map(|leaf| {
                // The leaf's end: typst-ide reads the leaf before it.
                let end = leaf.offset() + leaf.len();
                let found = typst_ide::jump_from_cursor(&self.document, &source, end);
                found.first().map(|position| PagePoint {
                    page: position.page.get() - 1,
                    x: position.point.x.to_pt(),
                    y: position.point.y.to_pt(),
                })
            })
    }

    /// The page (0-based) figure `number` prints on, counting the numbered
    /// `kind: image` figures in document order as Typst numbers them; for
    /// an `#attachment`, whose figure the bundled package builds, so its
    /// line holds no text `page_of` can follow (#3469). `None` when there
    /// is no such figure or its caption is not `caption`: a plot of a
    /// Python cell counts too, and a wrong page is worse than none.
    pub fn page_of_figure(&self, number: u32, caption: &str) -> Option<usize> {
        let styles = StyleChain::default();
        let introspector = self.document.introspector();
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        let figures = introspector.query(&FigureElem::ELEM.select());
        let numbered_image = |content: &&Content| {
            content.to_packed::<FigureElem>().is_some_and(|figure| {
                figure.numbering.get_ref(styles).is_some()
                    && matches!(
                        figure.kind.get_ref(styles),
                        Smart::Custom(FigureKind::Elem(kind)) if *kind == ImageElem::ELEM
                    )
            })
        };
        let content = figures.iter().filter(numbered_image).nth(index)?;
        let figure = content.to_packed::<FigureElem>()?;
        let printed = figure
            .caption
            .get_ref(styles)
            .as_ref()
            .map(|shown| shown.body.plain_text())
            .unwrap_or_default();
        if caption_key(&printed) != caption_key(caption) {
            return None;
        }
        let page = introspector.page(content.location()?)?;
        Some(page.get() - 1)
    }

    /// The page (0-based) the `ordinal`-th `#attachment` (0-based, in
    /// document order) prints on, found by the marker the bundled package
    /// puts in each attachment's figure, so a plot or another figure the
    /// Outline does not count never shifts it (#4016). `None` when there
    /// is no such attachment or it names a file other than `file`.
    pub fn page_of_attachment(&self, ordinal: usize, file: &str) -> Option<usize> {
        let introspector = self.document.introspector();
        let markers = introspector.query(&MetadataElem::ELEM.select());
        let content = markers
            .iter()
            .filter(|content| attachment_marker(content).is_some())
            .nth(ordinal)?;
        if attachment_marker(content)?.trim() != file.trim() {
            return None;
        }
        let page = introspector.page(content.location()?)?;
        Some(page.get() - 1)
    }

    /// Every reference printed on page `page` (0-based), in drawing order.
    /// Empty for a compile without the preview style, which draws no
    /// reference links.
    pub fn references_on(&self, page: usize) -> Vec<PageReference> {
        let Some(shown) = self.document.pages().get(page) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        walk(&shown.frame, Transform::identity(), &mut |ts, item| {
            let FrameItem::Link(Destination::Url(url), size) = item else {
                return;
            };
            if let Some(reference) = reference_of_link(url.as_str()) {
                found.push(PageReference {
                    reference,
                    rect: bounds(page, ts, Point::zero(), *size),
                });
            }
        });
        // A link inside a link of the same reference (its text, inside its
        // box) is one reference: keep the outer area.
        let outer: Vec<bool> = found
            .iter()
            .enumerate()
            .map(|(index, inner)| {
                !found.iter().enumerate().any(|(other, outer)| {
                    other != index
                        && outer.reference == inner.reference
                        && outer.rect.holds(&inner.rect)
                        && (outer.rect != inner.rect || other < index)
                })
            })
            .collect();
        found
            .into_iter()
            .zip(outer)
            .filter_map(|(found, outer)| outer.then_some(found))
            .collect()
    }

    /// Every timing block drawing on page `page` (0-based) and its label,
    /// in drawing order. Empty for a compile without the preview style,
    /// which draws no such link.
    pub fn timings_on(&self, page: usize) -> Vec<(String, PageRect)> {
        let Some(shown) = self.document.pages().get(page) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        walk(&shown.frame, Transform::identity(), &mut |ts, item| {
            let FrameItem::Link(Destination::Url(url), size) = item else {
                return;
            };
            if let Some(label) = url.as_str().strip_prefix(TIMING_LINK_PREFIX)
                && !label.is_empty()
            {
                found.push((label.to_string(), bounds(page, ts, Point::zero(), *size)));
            }
        });
        found
    }

    /// The label of the timing block whose drawing is under `at`.
    fn timing_at(&self, at: PagePoint) -> Option<String> {
        self.timings_on(at.page)
            .into_iter()
            .find(|(_, rect)| rect.contains(at))
            .map(|(label, _)| label)
    }

    /// The area the text written on lines `first..=last` (1-based) of
    /// `file` prints in, one per page it reaches, in page order: the area
    /// a block's ring is drawn round. Text the bundled package prints by
    /// itself (a block's header) is not counted.
    pub fn bounds_of(&self, file: &str, first: u32, last: u32) -> Vec<PageRect> {
        let Some(id) = project_id(file) else {
            return Vec::new();
        };
        let Ok(source) = self.world.source(id) else {
            return Vec::new();
        };
        let lines = source.lines();
        let line_start = |line: u32| {
            usize::try_from(line.checked_sub(1)?)
                .ok()
                .and_then(|line| lines.line_to_range(line))
        };
        let (Some(start), Some(end)) = (line_start(first), line_start(last)) else {
            return Vec::new();
        };
        let bytes = start.start..end.end;
        let mut areas: Vec<PageRect> = Vec::new();
        for (page, shown) in self.document.pages().iter().enumerate() {
            let mut area: Option<PageRect> = None;
            walk(&shown.frame, Transform::identity(), &mut |ts, item| {
                let FrameItem::Text(run) = item else {
                    return;
                };
                let mut x = Abs::zero();
                for glyph in &run.glyphs {
                    let width = glyph.x_advance.at(run.size);
                    let (span, offset) = glyph.span;
                    let inside = span.id() == Some(id)
                        && self.world.range(span).is_some_and(|range| {
                            bytes.contains(&(range.start + usize::from(offset)))
                        });
                    if inside {
                        let top_left = Point::new(x, -run.size);
                        let rect = bounds(page, ts, top_left, Size::new(width, run.size));
                        area = Some(area.map_or(rect, |area| area.union(rect)));
                    }
                    x += width;
                }
            });
            areas.extend(area);
        }
        areas
    }

    /// The place `offset` of file `id` is, when `id` is a notebook file.
    fn spot(&self, id: FileId, offset: usize) -> Option<SourceSpot> {
        if !matches!(id.root(), VirtualRoot::Project) {
            return None;
        }
        let source = self.world.source(id).ok()?;
        let (line, column) = source.lines().byte_to_line_column(offset)?;
        Some(SourceSpot {
            file: NotebookWorld::path_of(id),
            line: u32::try_from(line + 1).ok()?,
            column: u32::try_from(column + 1).ok()?,
        })
    }
}

/// The reference a preview link names: `signex-ref:pin:U3.3`.
pub fn reference_of_link(url: &str) -> Option<Reference> {
    let (kind, name) = url.strip_prefix(REFERENCE_LINK_PREFIX)?.split_once(':')?;
    if name.is_empty() {
        return None;
    }
    match kind {
        "component" => Some(Reference::Component(name.to_string())),
        "net" => Some(Reference::Net(name.to_string())),
        "pin" => Reference::dotted_pin(name),
        _ => None,
    }
}

/// The file an attachment marker names, when `content` is one.
fn attachment_marker(content: &Content) -> Option<&str> {
    let marker = content.to_packed::<MetadataElem>()?;
    let Value::Str(text) = &marker.value else {
        return None;
    };
    text.as_str().strip_prefix(ATTACHMENT_MARKER)
}

/// A caption's letters and digits: the source text and the printed text
/// of a markup caption differ in markup only.
fn caption_key(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Call `visit` with every item of `frame` and its sub-frames and the
/// transform from the item's own origin to the page.
fn walk(frame: &Frame, ts: Transform, visit: &mut dyn FnMut(Transform, &FrameItem)) {
    for (at, item) in frame.items() {
        let here = ts.pre_concat(Transform::translate(at.x, at.y));
        if let FrameItem::Group(group) = item {
            walk(&group.frame, here.pre_concat(group.transform), visit);
        } else {
            visit(here, item);
        }
    }
}

/// The page area of the box `size` at `top_left` under `ts`.
pub(crate) fn bounds(page: usize, ts: Transform, top_left: Point, size: Size) -> PageRect {
    let corners = [
        top_left,
        Point::new(top_left.x + size.x, top_left.y),
        Point::new(top_left.x, top_left.y + size.y),
        Point::new(top_left.x + size.x, top_left.y + size.y),
    ]
    .map(|corner| corner.transform(ts));
    let xs = corners.map(|corner| corner.x.to_pt());
    let ys = corners.map(|corner| corner.y.to_pt());
    let low = |values: [f64; 4]| values.into_iter().fold(f64::INFINITY, f64::min);
    let high = |values: [f64; 4]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    PageRect {
        page,
        x: low(xs),
        y: low(ys),
        width: high(xs) - low(xs),
        height: high(ys) - low(ys),
    }
}
