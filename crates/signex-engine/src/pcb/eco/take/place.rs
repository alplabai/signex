//! Where a board-only part goes on the root sheet (Caner, 2026-12-03,
//! #3509): down the page's right edge inside the frame, on the grid, clear
//! of what the sheet holds. Rule and limits: `docs/UPDATE_PCB.md`, "Update
//! schematic on parts and pins".

use std::collections::HashMap;

use signex_types::schematic::{Aabb, Point, SchematicSheet, body_bounds};

use super::part_symbol::part_bounds;

const GRID: f64 = 2.54;
/// Inset of the frame from the page edge: the border and its zone band.
pub(super) const FRAME_INSET: f64 = 5.0 * GRID;
/// Height kept free above the frame's bottom for the title block.
pub(super) const TITLE_BLOCK: f64 = 12.0 * GRID;
/// Room above and below a part for its designator and value.
const FIELD_ROOM: f64 = 2.0 * GRID;
/// Gap kept between a new part and anything else.
pub(super) const CLEARANCE: f64 = GRID;
/// Room round a symbol's body for its pins and fields.
const SYMBOL_ROOM: f64 = 2.0 * GRID;
/// Room round an item drawn at a point (a junction, a no-connect mark).
const POINT_ROOM: f64 = GRID;
/// Width of one character of a label or note, generous for any font.
const CHAR_WIDTH: f64 = GRID / 2.0;
/// Rows tried in one column before giving up on it; bounds a hostile sheet.
const MAX_STEPS: usize = 100_000;

/// The places taken on one sheet and the frame new parts go inside.
pub(super) struct EdgePlacer {
    taken: Vec<Aabb>,
    frame: Aabb,
    page_width: f64,
    /// Per pad count, the first spot not yet found taken (#3909).
    resume: HashMap<usize, Resume>,
    /// Spots tested, for the tests that pin the resume.
    #[cfg(test)]
    pub(super) probes: usize,
}

/// Where the next search for one pad count starts. Boxes are only ever
/// added, so a spot found taken stays taken and is never tested again.
#[derive(Clone, Copy)]
struct Resume {
    x: f64,
    y: f64,
    off_page: Point,
    off_page_steps: usize,
}

impl EdgePlacer {
    pub(super) fn new(sheet: &SchematicSheet) -> Self {
        let (width, height) = sheet.paper_mm();
        let mut bottom = height - FRAME_INSET;
        if sheet.frame.show_title_block {
            bottom -= TITLE_BLOCK;
        }
        Self {
            taken: taken_boxes(sheet),
            frame: Aabb {
                min_x: FRAME_INSET,
                min_y: FRAME_INSET,
                max_x: width - FRAME_INSET,
                max_y: bottom,
            },
            page_width: width,
            resume: HashMap::new(),
            #[cfg(test)]
            probes: 0,
        }
    }

    /// The origin of the next part with `pads` pads, and its box taken: the
    /// first free spot down the rightmost column inside the frame, then
    /// down each column one part width to the left, as far as the page's
    /// middle; when the right half has no room, a column right of the page.
    pub(super) fn place(&mut self, pads: usize) -> Point {
        let shape = room(Point::ZERO, pads);
        let step = snap_up(shape.max_x - shape.min_x + CLEARANCE);
        let left_limit = self.frame.min_x.max(self.page_width / 2.0);
        let top = snap_up(self.frame.min_y - shape.min_y);
        let mut resume = self.resume_for(pads, shape, top);
        while resume.x + shape.min_x >= left_limit {
            while resume.y + shape.max_y <= self.frame.max_y {
                let at = Point::new(resume.x, resume.y);
                if self.is_free(at, pads) {
                    self.resume.insert(pads, resume);
                    return self.take(at, pads);
                }
                resume.y += GRID;
            }
            resume.x -= step;
            resume.y = top;
        }
        self.off_page(pads, resume)
    }

    /// Where the search for `pads` pads starts: where the last one stopped,
    /// else the top of the rightmost column.
    fn resume_for(&self, pads: usize, shape: Aabb, top: f64) -> Resume {
        self.resume.get(&pads).copied().unwrap_or_else(|| Resume {
            x: snap_down(self.frame.max_x - shape.max_x),
            y: top,
            off_page: Point::new(
                snap_up(self.page_width + FRAME_INSET - shape.min_x),
                snap_up(FRAME_INSET - shape.min_y),
            ),
            off_page_steps: 0,
        })
    }

    /// A column right of the page, below anything already there.
    fn off_page(&mut self, pads: usize, mut resume: Resume) -> Point {
        while resume.off_page_steps < MAX_STEPS {
            if self.is_free(resume.off_page, pads) {
                break;
            }
            resume.off_page.y += GRID;
            resume.off_page_steps += 1;
        }
        self.resume.insert(pads, resume);
        self.take(resume.off_page, pads)
    }

    fn is_free(&mut self, at: Point, pads: usize) -> bool {
        #[cfg(test)]
        {
            self.probes += 1;
        }
        let wanted = room(at, pads).expand(CLEARANCE);
        !self.taken.iter().any(|b| b.overlaps_interior(&wanted))
    }

    /// Searches from the top again, as before the resume.
    #[cfg(test)]
    pub(super) fn forget_resume(&mut self) {
        self.resume.clear();
    }

    fn take(&mut self, at: Point, pads: usize) -> Point {
        self.taken.push(room(at, pads));
        at
    }
}

/// The part's box with room for its fields above and below.
pub(super) fn room(at: Point, pads: usize) -> Aabb {
    let body = part_bounds(at, pads);
    Aabb {
        min_y: body.min_y - FIELD_ROOM,
        max_y: body.max_y + FIELD_ROOM,
        ..body
    }
}

fn snap_up(v: f64) -> f64 {
    (v / GRID).ceil() * GRID
}

fn snap_down(v: f64) -> f64 {
    (v / GRID).floor() * GRID
}

fn point_box(at: Point, reach: f64) -> Aabb {
    Aabb::new(at.x - reach, at.y - reach, at.x + reach, at.y + reach)
}

/// A label's or note's box, whatever its justification or rotation: its
/// longest line's width each way from the anchor, its lines each way down.
fn text_box(at: Point, text: &str) -> Aabb {
    let lines = text.lines().count().max(1) as f64;
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    let reach = longest.max(1) as f64 * CHAR_WIDTH + GRID;
    let down = lines * GRID;
    Aabb::new(at.x - reach, at.y - down, at.x + reach, at.y + down)
}

/// What the sheet holds, one box each: symbols (body, pins and fields),
/// wires and buses, labels, notes, junctions, no-connect marks and sheet
/// symbols. A box with a value that is not finite is left out.
fn taken_boxes(sheet: &SchematicSheet) -> Vec<Aabb> {
    let symbols = sheet.symbols.iter().map(|s| {
        match sheet
            .resolve_lib_symbol(s)
            .and_then(|lib| body_bounds(&lib, s))
        {
            Some(body) => body.expand(SYMBOL_ROOM),
            None => point_box(s.position, SYMBOL_ROOM),
        }
    });
    let wires = sheet
        .wires
        .iter()
        .map(|w| Aabb::new(w.start.x, w.start.y, w.end.x, w.end.y));
    let buses = sheet
        .buses
        .iter()
        .map(|b| Aabb::new(b.start.x, b.start.y, b.end.x, b.end.y));
    let labels = sheet.labels.iter().map(|l| text_box(l.position, &l.text));
    let notes = sheet
        .text_notes
        .iter()
        .map(|n| text_box(n.position, &n.text));
    let points = sheet
        .junctions
        .iter()
        .map(|j| j.position)
        .chain(sheet.no_connects.iter().map(|n| n.position))
        .map(|p| point_box(p, POINT_ROOM));
    let child_sheets = sheet.child_sheets.iter().map(|c| {
        Aabb::new(
            c.position.x,
            c.position.y,
            c.position.x + c.size.0,
            c.position.y + c.size.1,
        )
    });
    symbols
        .chain(wires)
        .chain(buses)
        .chain(labels)
        .chain(notes)
        .chain(points)
        .chain(child_sheets)
        .filter(|b| {
            [b.min_x, b.min_y, b.max_x, b.max_y]
                .iter()
                .all(|v| v.is_finite())
        })
        .collect()
}
