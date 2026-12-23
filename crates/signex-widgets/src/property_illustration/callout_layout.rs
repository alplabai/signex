//! Keeps the labels of a drawing inside its bounds and clear of each other.
//!
//! The canvas does not measure text, so a label's box is estimated from its
//! character count with a slightly wide advance. A label moves as little as
//! it can; an object's own name (the monospace role) stays on its object
//! and the others make room for it, moving only off another name. A callout label
//! moved off its dimension line is tied back to it (`callout_tether`). The
//! other labels also keep off the dimension lines and object outlines
//! (`obstacles`), and a drawing with no free spot for a label grows taller
//! (`fitted_height`).

use std::collections::HashSet;

use iced::{Point, Rectangle, Size, Vector};

use super::draw::label_placement;
use super::geometry::{Baseline, Fit, LabelPlacement, callout_geometry, leader_label};
use super::illustration::{Illustration, Part};
use super::metrics::Metrics;
use super::obstacles::{Obstacle, obstacle_of};
use super::primitive::{Anchor, Primitive, TextRole};

/// Average advance of a character, in text sizes.
const ADVANCE_EM: f32 = 0.58;
const MONO_ADVANCE_EM: f32 = 0.62;
/// The canvas text's line height, in text sizes.
pub(super) const LINE_HEIGHT_EM: f32 = 1.3;
/// Free space kept between two labels, in captions.
pub(super) const CLEARANCE_EM: f32 = 0.2;
/// Free space kept beside an object's name on the line of another name, in
/// clearances: wider than a mono space, so two names never read as one
/// word ("C1+5V", #3459).
const NAME_GAP_CLEARANCES: f32 = 3.5;
/// Slack on the clearance test, so a box placed exactly at it counts as clear.
pub(super) const TOUCH_TOLERANCE: f32 = 1e-3;

/// Who keeps its place when two labels want the same spot: lower ranks are
/// placed first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LabelRank {
    /// An object's own name: moved only off another name.
    Pinned,
    /// A dimension or leader label.
    Callout,
    /// A free caption or note.
    Note,
}

/// One label's wanted box, in screen space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LabelSlot {
    pub rect: Rectangle,
    pub rank: LabelRank,
}

/// The shifts of a fit pass, and whether a label found no free spot.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fitted {
    pub shifts: Vec<Vector>,
    pub is_crowded: bool,
}

/// The shift of each slot that keeps it inside `bounds` and `clearance` away
/// from the others; two object names keep a wider gap side by side
/// (`NAME_GAP_CLEARANCES`). A label with no free spot stays inside the
/// bounds; one wider than them keeps its start visible.
#[cfg(test)]
pub(super) fn fit_labels(slots: &[LabelSlot], bounds: Size, clearance: f32) -> Vec<Vector> {
    fit_labels_around(slots, &[], bounds, clearance).shifts
}

/// `fit_labels` with every callout and note label also kept `clearance`
/// away from the drawn lines `obstacles` (#3347); an object's name stays on
/// its object.
pub(super) fn fit_labels_around(
    slots: &[LabelSlot],
    obstacles: &[Obstacle],
    bounds: Size,
    clearance: f32,
) -> Fitted {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| slots[i].rank);
    let mut shifts = vec![Vector::new(0.0, 0.0); slots.len()];
    let mut is_crowded = false;
    let mut placed: Vec<(Rectangle, LabelRank)> = Vec::with_capacity(slots.len());
    for i in order {
        let (wanted, rank) = (slots[i].rect, slots[i].rank);
        // A name keeps its place unless it sits on another name (pinned
        // labels are placed first, so only names are in `placed` then).
        let on_a_name = rank == LabelRank::Pinned
            && placed
                .iter()
                .any(|(p, r)| crowds_by(wanted, *p, gaps(rank, *r, clearance)));
        let spot = if rank == LabelRank::Pinned && !on_a_name {
            wanted.position()
        } else {
            let lines: &[Obstacle] = if rank == LabelRank::Pinned {
                &[]
            } else {
                obstacles
            };
            match free_spot(wanted, rank, &placed, lines, bounds, clearance) {
                Some(spot) => spot,
                None => {
                    is_crowded = true;
                    inside(wanted, bounds)
                }
            }
        };
        shifts[i] = spot - wanted.position();
        placed.push((Rectangle::new(spot, wanted.size()), rank));
    }
    Fitted { shifts, is_crowded }
}

/// The spot nearest to `wanted` inside `bounds`; a box wider or taller than
/// them keeps its start.
fn inside(wanted: Rectangle, bounds: Size) -> Point {
    let (max_x, max_y) = (bounds.width - wanted.width, bounds.height - wanted.height);
    Point::new(wanted.x.min(max_x).max(0.0), wanted.y.min(max_y).max(0.0))
}

/// The (across, down) space kept between a label of rank `a` and one of
/// rank `b`: two names keep the name gap side by side.
fn gaps(a: LabelRank, b: LabelRank, clearance: f32) -> (f32, f32) {
    if a == LabelRank::Pinned && b == LabelRank::Pinned {
        (clearance * NAME_GAP_CLEARANCES, clearance)
    } else {
        (clearance, clearance)
    }
}

/// The spot nearest to `wanted` that is inside `bounds` and clear of
/// `placed` and of the lines `obstacles`; `None` when there is none.
fn free_spot(
    wanted: Rectangle,
    rank: LabelRank,
    placed: &[(Rectangle, LabelRank)],
    obstacles: &[Obstacle],
    bounds: Size,
    clearance: f32,
) -> Option<Point> {
    let (max_x, max_y) = (bounds.width - wanted.width, bounds.height - wanted.height);
    let inside = inside(wanted, bounds);
    let mut xs = vec![inside.x];
    let mut ys = vec![inside.y];
    for (p, r) in placed {
        let (across, down) = gaps(rank, *r, clearance);
        xs.extend([p.x - wanted.width - across, p.x + p.width + across]);
        ys.extend([p.y - wanted.height - down, p.y + p.height + down]);
    }
    for line in obstacles.iter().map(Obstacle::bounds) {
        xs.extend([
            line.x - wanted.width - clearance,
            line.x + line.width + clearance,
        ]);
        ys.extend([
            line.y - wanted.height - clearance,
            line.y + line.height + clearance,
        ]);
    }
    xs.retain(|x| *x == inside.x || (*x >= 0.0 && *x <= max_x));
    ys.retain(|y| *y == inside.y || (*y >= 0.0 && *y <= max_y));

    nearest_free(inside, &distinct(&xs), &distinct(&ys), |spot| {
        let candidate = Rectangle::new(spot, wanted.size());
        !placed
            .iter()
            .any(|(p, r)| crowds_by(candidate, *p, gaps(rank, *r, clearance)))
            && !obstacles.iter().any(|o| o.crowds(candidate, clearance))
    })
}

/// `values` without repeats, each at its first place: the points of a grid
/// share their columns and rows.
fn distinct(values: &[f32]) -> Vec<f32> {
    let mut seen = HashSet::with_capacity(values.len());
    values
        .iter()
        .copied()
        .filter(|v| seen.insert(v.to_bits()))
        .collect()
}

/// The spot nearest to `from` among every x of `xs` with every y of `ys`
/// for which `is_free` holds; the first of equally near ones. `is_free` is
/// the costly part, so only a spot nearer than the best so far is asked.
fn nearest_free(
    from: Point,
    xs: &[f32],
    ys: &[f32],
    is_free: impl Fn(Point) -> bool,
) -> Option<Point> {
    let mut best: Option<(f32, Point)> = None;
    for &x in xs {
        for &y in ys {
            let (dx, dy) = (x - from.x, y - from.y);
            let cost = dx * dx + dy * dy;
            let spot = Point::new(x, y);
            if best.is_none_or(|(least, _)| cost < least) && is_free(spot) {
                best = Some((cost, spot));
            }
        }
    }
    best.map(|(_, spot)| spot)
}

/// True when `a` and `b` are closer than `clearance` on both axes.
#[cfg(test)]
fn crowds(a: Rectangle, b: Rectangle, clearance: f32) -> bool {
    crowds_by(a, b, (clearance, clearance))
}

/// True when `a` and `b` are closer than `across` side by side and closer
/// than `down` one above the other.
fn crowds_by(a: Rectangle, b: Rectangle, (across, down): (f32, f32)) -> bool {
    let (reach_x, reach_y) = (across - TOUCH_TOLERANCE, down - TOUCH_TOLERANCE);
    a.x < b.x + b.width + reach_x
        && b.x < a.x + a.width + reach_x
        && a.y < b.y + b.height + reach_y
        && b.y < a.y + a.height + reach_y
}

/// The thin line that ties a callout's moved label back to its dimension
/// line `line`, so a label the fit pass moved away still reads as that
/// dimension's: from the nearest point of the line to the nearest side of
/// the label's box `label`. `None` while the label moved by no more than a
/// label gap (`shift`) or still sits within a label gap of its line.
pub(super) fn callout_tether(
    line: (Point, Point),
    label: Rectangle,
    shift: Vector,
    metrics: &Metrics,
) -> Option<(Point, Point)> {
    let gap = metrics.label_gap();
    if shift.x.hypot(shift.y) <= gap {
        return None;
    }
    let (a, b) = line;
    let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let to = nearest_in(label, middle);
    let from = nearest_on(line, to);
    let reach = to - from;
    (reach.x.hypot(reach.y) > gap).then_some((from, to))
}

/// The point of `rect` nearest to `p`. `min` / `max` rather than `clamp`,
/// which panics on a NaN bound.
fn nearest_in(rect: Rectangle, p: Point) -> Point {
    Point::new(
        p.x.max(rect.x).min(rect.x + rect.width),
        p.y.max(rect.y).min(rect.y + rect.height),
    )
}

/// The point of the segment from `a` to `b` nearest to `p`.
fn nearest_on((a, b): (Point, Point), p: Point) -> Point {
    let d = b - a;
    let length_sq = d.x * d.x + d.y * d.y;
    if length_sq <= f32::EPSILON {
        return a;
    }
    let t = (((p.x - a.x) * d.x + (p.y - a.y) * d.y) / length_sq).clamp(0.0, 1.0);
    Point::new(a.x + d.x * t, a.y + d.y * t)
}

/// The estimated width of `text` drawn in `role`, in captions: the width of
/// the box the fit pass gives it, for a builder that lays its geometry out
/// around a label.
pub fn label_width_em(text: &str, role: TextRole) -> f32 {
    let advance = match role {
        TextRole::Mono => MONO_ADVANCE_EM,
        TextRole::Caption | TextRole::Note => ADVANCE_EM,
    };
    text.chars().count() as f32 * advance * Metrics::new(1.0).text(role)
}

/// The estimated box of `text` drawn at `placement`.
pub(super) fn label_box(
    placement: LabelPlacement,
    text: &str,
    role: TextRole,
    metrics: &Metrics,
) -> Rectangle {
    let width = label_width_em(text, role) * metrics.text_size;
    let height = metrics.text(role) * LINE_HEIGHT_EM;
    let x = match placement.anchor {
        Anchor::Start => placement.at.x,
        Anchor::Middle => placement.at.x - width / 2.0,
        Anchor::End => placement.at.x - width,
    };
    let y = match placement.baseline {
        Baseline::Above => placement.at.y - height,
        Baseline::Centre => placement.at.y - height / 2.0,
    };
    Rectangle::new(Point::new(x, y), Size::new(width, height))
}

/// The label slot of `part`, if it draws text.
fn part_slot(part: &Part, fit: &Fit, metrics: &Metrics) -> Option<LabelSlot> {
    let (placement, text, role, rank) = match &part.primitive {
        Primitive::Callout(callout) => {
            let text = callout.label.as_ref()?;
            let placement = callout_geometry(callout, fit, metrics).label?;
            (placement, text, TextRole::Caption, LabelRank::Callout)
        }
        Primitive::Leader(leader) => {
            let end = fit.point(leader.label_at);
            let placement = leader_label(end, leader.anchor, metrics);
            let role = TextRole::Caption;
            (placement, &leader.label, role, LabelRank::Callout)
        }
        Primitive::Label(label) => {
            let rank = match label.role {
                TextRole::Mono => LabelRank::Pinned,
                TextRole::Caption | TextRole::Note => LabelRank::Note,
            };
            (label_placement(label, fit), &label.text, label.role, rank)
        }
        _ => return None,
    };
    let text = text.as_str();
    (!text.is_empty()).then(|| LabelSlot {
        rect: label_box(placement, text, role, metrics),
        rank,
    })
}

/// The text and the fitted box (after the shift that keeps it clear of the
/// others) of every label of `illustration` drawn in `bounds` at caption
/// size `text_size`, in drawing order. Callout and leader labels included.
pub fn fitted_label_boxes(
    illustration: &Illustration,
    bounds: Size,
    text_size: f32,
) -> Vec<(String, Rectangle)> {
    let metrics = Metrics::new(text_size);
    let fit = Fit::new(illustration.view_size(), bounds);
    let shifts = label_shifts(illustration.visible_parts(), &fit, &metrics, bounds);
    illustration
        .visible_parts()
        .zip(shifts)
        .filter_map(|(part, shift)| {
            let slot = part_slot(part, &fit, &metrics)?;
            let text = match &part.primitive {
                Primitive::Callout(c) => c.label.as_ref()?.as_str().to_owned(),
                Primitive::Leader(l) => l.label.as_str().to_owned(),
                Primitive::Label(l) => l.text.as_str().to_owned(),
                _ => return None,
            };
            Some((
                text,
                Rectangle::new(slot.rect.position() + shift, slot.rect.size()),
            ))
        })
        .collect()
}

/// The height `illustration` is drawn at `width` wide: its own height,
/// grown a caption line at a time while a label finds no free spot (#3346),
/// by at most one line per label. Growth that frees no spot is not taken.
/// The view keeps the scale of the own height (`Fit::grown`), so the growth
/// is room above and below it.
pub(super) fn fitted_height(illustration: &Illustration, width: f32, metrics: &Metrics) -> f32 {
    let base = metrics.height(illustration.height_in_em());
    if !width.is_finite() || width <= 0.0 {
        return base;
    }
    let step = metrics.line_height(TextRole::Caption) + metrics.clearance();
    let labels = illustration
        .visible_parts()
        .filter(|p| p.primitive.is_annotation())
        .count();
    (0..=labels)
        .map(|lines| base + step * lines as f32)
        .find(|&height| {
            let bounds = Size::new(width, height);
            let fit = Fit::grown(illustration.view_size(), bounds, base);
            !fit_parts(illustration.visible_parts(), &fit, metrics, bounds).is_crowded
        })
        .unwrap_or(base)
}

/// The shift of each of `parts`' labels in a drawing of `bounds`; a part
/// without text gets none.
pub(super) fn label_shifts<'a>(
    parts: impl Iterator<Item = &'a Part>,
    fit: &Fit,
    metrics: &Metrics,
    bounds: Size,
) -> Vec<Vector> {
    fit_parts(parts, fit, metrics, bounds).shifts
}

/// The fit pass over `parts`' labels, kept off the parts' drawn lines, with
/// one shift per part.
fn fit_parts<'a>(
    parts: impl Iterator<Item = &'a Part>,
    fit: &Fit,
    metrics: &Metrics,
    bounds: Size,
) -> Fitted {
    let parts: Vec<&Part> = parts.collect();
    let slots: Vec<Option<LabelSlot>> = parts.iter().map(|p| part_slot(p, fit, metrics)).collect();
    let obstacles: Vec<Obstacle> = parts
        .iter()
        .filter_map(|p| obstacle_of(p, fit, metrics))
        .collect();
    let drawn: Vec<LabelSlot> = slots.iter().flatten().copied().collect();
    let clearance = metrics.text_size * CLEARANCE_EM;
    let fitted = fit_labels_around(&drawn, &obstacles, bounds, clearance);
    let mut shifts = fitted.shifts.into_iter();
    Fitted {
        shifts: slots
            .iter()
            .map(|slot| match slot {
                Some(_) => shifts.next().unwrap_or(Vector::new(0.0, 0.0)),
                None => Vector::new(0.0, 0.0),
            })
            .collect(),
        is_crowded: fitted.is_crowded,
    }
}

#[cfg(test)]
mod tests {
    use super::super::illustration::Illustration;
    use super::super::primitive::{Callout, Leader, Text, TextLabel};
    use super::super::style::Ink;
    use super::*;
    use signex_i18n::UserText;

    /// The dock widths the Properties drawings must hold up at.
    const DOCK_WIDTHS: [f32; 2] = [220.0, 300.0];
    const CAPTION: f32 = 11.0;
    const BOUNDS: Size = Size::new(100.0, 50.0);

    fn slot(x: f32, y: f32, w: f32, rank: LabelRank) -> LabelSlot {
        LabelSlot {
            rect: Rectangle::new(Point::new(x, y), Size::new(w, 10.0)),
            rank,
        }
    }

    fn moved(slot: &LabelSlot, shift: Vector) -> Rectangle {
        Rectangle::new(slot.rect.position() + shift, slot.rect.size())
    }

    fn text(s: &str) -> Text {
        UserText::new(s.to_owned()).into()
    }

    #[test]
    fn a_label_that_fits_stays_where_it_is() {
        let slots = [
            slot(10.0, 10.0, 20.0, LabelRank::Callout),
            slot(50.0, 10.0, 20.0, LabelRank::Note),
        ];
        let shifts = fit_labels(&slots, BOUNDS, 2.0);
        assert_eq!(shifts, vec![Vector::new(0.0, 0.0); 2]);
    }

    #[test]
    fn a_label_past_an_edge_moves_just_inside() {
        let left = [slot(-8.0, 10.0, 20.0, LabelRank::Callout)];
        assert_eq!(fit_labels(&left, BOUNDS, 2.0)[0], Vector::new(8.0, 0.0));
        let right = [slot(90.0, 45.0, 20.0, LabelRank::Callout)];
        assert_eq!(fit_labels(&right, BOUNDS, 2.0)[0], Vector::new(-10.0, -5.0));
    }

    #[test]
    fn a_label_wider_than_the_drawing_keeps_its_start_visible() {
        let wide = [slot(30.0, 10.0, 140.0, LabelRank::Callout)];
        assert_eq!(fit_labels(&wide, BOUNDS, 2.0)[0], Vector::new(-30.0, 0.0));
    }

    #[test]
    fn two_labels_on_one_spot_end_up_clear_of_each_other() {
        let slots = [
            slot(10.0, 20.0, 30.0, LabelRank::Callout),
            slot(15.0, 22.0, 30.0, LabelRank::Callout),
        ];
        let shifts = fit_labels(&slots, BOUNDS, 2.0);
        assert_eq!(shifts[0], Vector::new(0.0, 0.0), "the first keeps its spot");
        let (a, b) = (moved(&slots[0], shifts[0]), moved(&slots[1], shifts[1]));
        assert!(!crowds(a, b, 2.0), "{a:?} and {b:?}");
    }

    #[test]
    fn two_object_names_on_one_spot_end_up_clear_of_each_other() {
        let slots = [
            slot(10.0, 20.0, 30.0, LabelRank::Pinned),
            slot(15.0, 20.0, 30.0, LabelRank::Pinned),
        ];
        let shifts = fit_labels(&slots, BOUNDS, 2.0);
        assert_eq!(shifts[0], Vector::new(0.0, 0.0), "the first keeps its spot");
        let (a, b) = (moved(&slots[0], shifts[0]), moved(&slots[1], shifts[1]));
        assert!(!crowds(a, b, 2.0), "{a:?} and {b:?}");
    }

    /// #3459 (mockup row 66): two names that do not overlap but sit closer
    /// than the name gap on one line read as one word ("C1+5V"); the second
    /// steps along the line to the name gap. A callout keeps the plain
    /// clearance from a name.
    #[test]
    fn two_object_names_on_one_line_keep_the_name_gap() {
        let names = [
            slot(10.0, 20.0, 10.0, LabelRank::Pinned),
            slot(21.0, 20.0, 10.0, LabelRank::Pinned),
        ];
        let shifts = fit_labels(&names, BOUNDS, 2.0);
        assert_eq!(shifts[0], Vector::new(0.0, 0.0), "the first keeps its spot");
        assert_eq!(shifts[1], Vector::new(6.0, 0.0), "the second steps along");
        let (a, b) = (moved(&names[0], shifts[0]), moved(&names[1], shifts[1]));
        assert!(b.x - (a.x + a.width) >= 2.0 * NAME_GAP_CLEARANCES - TOUCH_TOLERANCE);

        let callout = [
            slot(10.0, 20.0, 10.0, LabelRank::Pinned),
            slot(23.0, 20.0, 10.0, LabelRank::Callout),
        ];
        assert_eq!(
            fit_labels(&callout, BOUNDS, 2.0),
            vec![Vector::new(0.0, 0.0); 2],
            "a callout a clearance away stays"
        );
    }

    #[test]
    fn an_object_name_never_moves_and_a_callout_makes_room() {
        let slots = [
            slot(20.0, 20.0, 30.0, LabelRank::Callout),
            slot(20.0, 20.0, 30.0, LabelRank::Pinned),
        ];
        let shifts = fit_labels(&slots, BOUNDS, 2.0);
        assert_eq!(shifts[1], Vector::new(0.0, 0.0));
        assert!(!crowds(
            moved(&slots[0], shifts[0]),
            moved(&slots[1], shifts[1]),
            2.0
        ));
    }

    #[test]
    fn a_note_gives_way_to_a_callout_whatever_the_drawing_order() {
        let slots = [
            slot(10.0, 20.0, 30.0, LabelRank::Note),
            slot(10.0, 20.0, 30.0, LabelRank::Callout),
        ];
        let shifts = fit_labels(&slots, BOUNDS, 2.0);
        assert_eq!(shifts[1], Vector::new(0.0, 0.0));
        assert_ne!(shifts[0], Vector::new(0.0, 0.0));
    }

    #[test]
    fn a_full_drawing_keeps_every_label_inside() {
        let slots: Vec<_> = (0..12)
            .map(|_| slot(40.0, 20.0, 60.0, LabelRank::Callout))
            .collect();
        for (s, shift) in slots.iter().zip(fit_labels(&slots, BOUNDS, 2.0)) {
            let r = moved(s, shift);
            assert!(r.x >= 0.0 && r.x + r.width <= BOUNDS.width, "{r:?}");
            assert!(r.y >= 0.0 && r.y + r.height <= BOUNDS.height, "{r:?}");
        }
    }

    /// Every spot asked, farther ones and repeats too: the search
    /// `nearest_free` must agree with.
    fn full_search(
        from: Point,
        xs: &[f32],
        ys: &[f32],
        is_free: impl Fn(Point) -> bool,
    ) -> Option<Point> {
        let mut best: Option<(f32, Point)> = None;
        for &x in xs {
            for &y in ys {
                let spot = Point::new(x, y);
                let cost = (x - from.x).powi(2) + (y - from.y).powi(2);
                if is_free(spot) && best.is_none_or(|(least, _)| cost < least) {
                    best = Some((cost, spot));
                }
            }
        }
        best.map(|(_, spot)| spot)
    }

    /// The columns and rows of a `n` x `n` grid as its points give them:
    /// each column once per row and each row once per column.
    fn grid_candidates(n: u16) -> (Vec<f32>, Vec<f32>) {
        (0..n)
            .flat_map(|row| (0..n).map(move |column| (column, row)))
            .map(|(column, row)| (f32::from(column) * 6.0, f32::from(row) * 6.0))
            .unzip()
    }

    #[test]
    fn the_short_search_finds_the_spot_of_the_full_search() {
        let (xs, ys) = grid_candidates(9);
        // Off-grid starts, and one amid four equally near spots.
        for from in [(0.0, 0.0), (21.0, 21.0), (17.3, 40.9), (48.0, 5.0)] {
            let from = Point::new(from.0, from.1);
            for blocked in [0.0, 5.0, 13.0, 29.0, 100.0] {
                let is_free = |p: Point| from.distance(p) >= blocked;
                assert_eq!(
                    nearest_free(from, &distinct(&xs), &distinct(&ys), is_free),
                    full_search(from, &xs, &ys, is_free),
                    "from {from:?}, blocked within {blocked}"
                );
            }
        }
    }

    /// A label over a dense grid asked every pair of candidates, repeats
    /// included, against every grid point: the Grid popover took minutes in
    /// a debug build.
    #[test]
    fn a_dense_grid_asks_few_spots() {
        let (xs, ys) = grid_candidates(30);
        let asked = std::cell::Cell::new(0_usize);
        let found = nearest_free(Point::ORIGIN, &distinct(&xs), &distinct(&ys), |spot| {
            asked.set(asked.get() + 1);
            spot.x >= 12.0
        });
        assert_eq!(found, Some(Point::new(12.0, 0.0)));
        // Two blocked columns of 30, then the spot itself; the full search
        // asks 900 x 900.
        assert_eq!(asked.get(), 61);
    }

    /// The labels of the pad drawing (mockup row 125) on its 264 x 140 view.
    fn pad_drawing() -> Illustration {
        let leader = |at: (f32, f32), end: (f32, f32), label: &str, anchor| {
            Part::leader(Leader {
                at: Point::new(at.0, at.1),
                label_at: Point::new(end.0, end.1),
                label: text(label),
                anchor,
            })
        };
        Illustration::new(264.0, 140.0)
            .part(Part::callout(
                Callout::new(Point::new(49.0, 37.0), Point::new(159.0, 37.0))
                    .label(text("Size X 1.550")),
            ))
            .part(Part::callout(
                Callout::new(Point::new(172.0, 58.0), Point::new(172.0, 102.0))
                    .label(text("Size Y 0.600"))
                    .label_at(Point::new(177.0, 83.0), Anchor::Start),
            ))
            .part(leader(
                (150.0, 60.0),
                (168.0, 30.0),
                "Corner radius 25%",
                Anchor::Start,
            ))
            .part(leader(
                (76.0, 100.0),
                (58.0, 126.0),
                "Top Paste",
                Anchor::End,
            ))
            .part(leader(
                (161.0, 104.0),
                (168.0, 112.0),
                "Top Solder mask",
                Anchor::Start,
            ))
            .part(Part::label(
                TextLabel {
                    at: Point::new(4.0, 12.0),
                    text: text("Pad 1 \u{b7} Top Layer"),
                    anchor: Anchor::Start,
                    role: TextRole::Note,
                },
                Ink::Faint,
            ))
    }

    #[test]
    fn the_pad_labels_fit_and_stay_clear_at_both_dock_widths() {
        let drawing = pad_drawing();
        let metrics = Metrics::new(CAPTION);
        for width in DOCK_WIDTHS {
            let bounds = Size::new(width, metrics.height(drawing.height_in_em()));
            let fit = Fit::new(drawing.view_size(), bounds);
            let shifts = label_shifts(drawing.visible_parts(), &fit, &metrics, bounds);
            let boxes: Vec<Rectangle> = drawing
                .visible_parts()
                .zip(&shifts)
                .filter_map(|(p, s)| Some(moved(&part_slot(p, &fit, &metrics)?, *s)))
                .collect();
            assert_eq!(boxes.len(), 6, "every label has a box");
            for (i, a) in boxes.iter().enumerate() {
                assert!(
                    a.x >= 0.0 && a.x + a.width <= bounds.width,
                    "{width}: {a:?}"
                );
                assert!(
                    a.y >= 0.0 && a.y + a.height <= bounds.height,
                    "{width}: {a:?}"
                );
                for b in &boxes[i + 1..] {
                    let clearance = CAPTION * CLEARANCE_EM;
                    assert!(!crowds(*a, *b, clearance), "{width}: {a:?} and {b:?}");
                }
            }
        }
    }

    /// Narrower than the drawing in the narrowest side dock (about 167 px
    /// once the dock's padding is taken off).
    const NARROW_WIDTH: f32 = 160.0;
    /// Float slack on the inside-the-bounds test.
    const EDGE_SLACK: f32 = 1e-3;

    /// The fitted label box of every part of `drawing` at `width`, with the
    /// part's shift, and the drawing's bounds.
    fn fitted(drawing: &Illustration, width: f32) -> (Size, Vec<(Rectangle, Vector)>) {
        let metrics = Metrics::new(CAPTION);
        let bounds = Size::new(width, metrics.height(drawing.height_in_em()));
        let fit = Fit::new(drawing.view_size(), bounds);
        let shifts = label_shifts(drawing.visible_parts(), &fit, &metrics, bounds);
        let boxes = drawing
            .visible_parts()
            .zip(&shifts)
            .filter_map(|(p, s)| Some((moved(&part_slot(p, &fit, &metrics)?, *s), *s)))
            .collect();
        (bounds, boxes)
    }

    /// Mockup row 125 in a column narrower than any side dock: no two labels
    /// touch and every label lies inside the drawing.
    #[test]
    fn the_pad_labels_fit_and_stay_clear_in_a_narrow_column() {
        let (bounds, boxes) = fitted(&pad_drawing(), NARROW_WIDTH);
        assert_eq!(boxes.len(), 6, "every label has a box");
        for (i, (a, _)) in boxes.iter().enumerate() {
            assert!(a.x >= -EDGE_SLACK, "{a:?}");
            assert!(a.x + a.width <= bounds.width + EDGE_SLACK, "{a:?}");
            assert!(a.y >= -EDGE_SLACK, "{a:?}");
            assert!(a.y + a.height <= bounds.height + EDGE_SLACK, "{a:?}");
            for (b, _) in &boxes[i + 1..] {
                assert!(!a.intersects(b), "{a:?} and {b:?}");
                assert!(!crowds(*a, *b, CAPTION * CLEARANCE_EM), "{a:?} and {b:?}");
            }
        }
    }

    /// At the default dock width no label moves more than a label gap, so no
    /// callout draws a tether.
    #[test]
    fn the_default_width_moves_no_label_far_enough_for_a_tether() {
        let (_, boxes) = fitted(&pad_drawing(), DOCK_WIDTHS[1]);
        let gap = Metrics::new(CAPTION).label_gap();
        for (rect, shift) in boxes {
            assert!(shift.x.hypot(shift.y) <= gap, "{rect:?} moved {shift:?}");
        }
    }

    /// The widths the illustration layout is checked at: the narrow column
    /// and the default dock.
    const LAYOUT_WIDTHS: [f32; 2] = [NARROW_WIDTH, 300.0];

    /// The pad drawing with the pad's outline drawn under its callouts.
    fn outlined_pad_drawing() -> Illustration {
        pad_drawing().part(Part::new(
            Primitive::RoundedRect {
                rect: Rectangle::new(Point::new(49.0, 58.0), Size::new(110.0, 44.0)),
                radius: 11.0,
            },
            crate::property_illustration::Style::edge(),
        ))
    }

    /// The fitted label boxes of `drawing` at `width` in a drawing as tall
    /// as `fitted_height` says, and its bounds. The test drawings are width
    /// limited, so the plain fit of the grown bounds is the one drawn.
    fn laid_out(drawing: &Illustration, width: f32) -> (Size, Vec<Rectangle>) {
        let metrics = Metrics::new(CAPTION);
        let bounds = Size::new(width, fitted_height(drawing, width, &metrics));
        let fit = Fit::new(drawing.view_size(), bounds);
        let shifts = label_shifts(drawing.visible_parts(), &fit, &metrics, bounds);
        let boxes = drawing
            .visible_parts()
            .zip(&shifts)
            .filter_map(|(p, s)| Some(moved(&part_slot(p, &fit, &metrics)?, *s)))
            .collect();
        (bounds, boxes)
    }

    /// Each callout's dimension line and each rounded rectangle's edges, in
    /// a drawing of `bounds`.
    fn drawn_lines(drawing: &Illustration, bounds: Size) -> Vec<(Point, Point)> {
        let metrics = Metrics::new(CAPTION);
        let fit = Fit::new(drawing.view_size(), bounds);
        drawing
            .visible_parts()
            .flat_map(|p| match &p.primitive {
                Primitive::Callout(c) => vec![callout_geometry(c, &fit, &metrics).line],
                Primitive::RoundedRect { rect, .. } => {
                    let r = fit.rect(*rect);
                    let (left, top) = (r.x, r.y);
                    let (right, bottom) = (r.x + r.width, r.y + r.height);
                    vec![
                        (Point::new(left, top), Point::new(right, top)),
                        (Point::new(right, top), Point::new(right, bottom)),
                        (Point::new(right, bottom), Point::new(left, bottom)),
                        (Point::new(left, bottom), Point::new(left, top)),
                    ]
                }
                _ => Vec::new(),
            })
            .collect()
    }

    /// True when the segment from `a` to `b` runs through `rect`, sampled
    /// every quarter pixel.
    fn covers(rect: &Rectangle, (a, b): (Point, Point)) -> bool {
        let steps = ((b.x - a.x).hypot(b.y - a.y) * 4.0).ceil().max(1.0) as usize;
        (0..=steps).any(|i| {
            let t = i as f32 / steps as f32;
            rect.contains(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))
        })
    }

    /// #3347 (mockup row 125): at 160 px and at the default 300 px no label
    /// covers a dimension line or the pad's outline. At 160 px "Size Y"
    /// was pushed in from the right edge onto its own line and the pad.
    #[test]
    fn no_label_covers_a_dimension_line_or_the_pad_outline() {
        let drawing = outlined_pad_drawing();
        for width in LAYOUT_WIDTHS {
            let (bounds, boxes) = laid_out(&drawing, width);
            assert_eq!(boxes.len(), 6, "every label has a box");
            let lines = drawn_lines(&drawing, bounds);
            assert_eq!(lines.len(), 6, "two dimension lines and four edges");
            for label in &boxes {
                for line in &lines {
                    assert!(!covers(label, *line), "{width}: {label:?} covers {line:?}");
                }
            }
        }
    }

    /// A snap-grid sample: five by five small filled dots, with a note set
    /// down on the patch.
    fn dotted_drawing() -> Illustration {
        use crate::property_illustration::{Paint, Style, Tint};
        let dot = Style::filled(Paint::Ink(Ink::Faint), Tint::Solid);
        let dots = (0..25).map(|k| {
            let center = Point::new(30.0 + 4.0 * (k % 5) as f32, 40.0 + 4.0 * (k / 5) as f32);
            Part::new(
                Primitive::Circle {
                    center,
                    radius: 0.9,
                },
                dot,
            )
        });
        dots.fold(Illustration::new(264.0, 120.0), |d, p| d.part(p))
            .part(Part::label(
                TextLabel {
                    at: Point::new(30.0, 44.0),
                    text: text("0, 0"),
                    anchor: Anchor::Start,
                    role: TextRole::Note,
                },
                Ink::Faint,
            ))
    }

    /// A label next to a patch of small filled marks keeps off them, at
    /// 160 px and at 300 px.
    #[test]
    fn a_label_by_a_patch_of_small_dots_keeps_off_them() {
        let drawing = dotted_drawing();
        for width in LAYOUT_WIDTHS {
            let (bounds, boxes) = laid_out(&drawing, width);
            assert_eq!(boxes.len(), 1, "the note has a box");
            let fit = Fit::new(drawing.view_size(), bounds);
            for part in drawing.visible_parts() {
                if let Primitive::Circle { center, radius } = &part.primitive {
                    let (c, r) = (fit.point(*center), fit.length(*radius));
                    let dot =
                        Rectangle::new(Point::new(c.x - r, c.y - r), Size::new(2.0 * r, 2.0 * r));
                    assert!(
                        boxes[0].intersection(&dot).is_none(),
                        "{width}: {:?} covers the dot at {c:?}",
                        boxes[0]
                    );
                }
            }
        }
    }

    /// Ten notes that all want the middle of a drawing four captions tall:
    /// no row of it holds them all at 160 px or at 300 px.
    fn crowded_drawing() -> Illustration {
        (0..10).fold(
            Illustration::new(200.0, 20.0).height_em(4.0),
            |drawing, i| {
                drawing.part(Part::label(
                    TextLabel {
                        at: Point::new(100.0, 10.0),
                        text: text(&format!("Note {i:02} mm")),
                        anchor: Anchor::Middle,
                        role: TextRole::Note,
                    },
                    Ink::Faint,
                ))
            },
        )
    }

    /// #3346: a drawing with no free spot for a label grows taller instead
    /// of drawing it over another, at 160 px and at 300 px.
    #[test]
    fn a_crowded_drawing_grows_until_no_label_overlaps() {
        let drawing = crowded_drawing();
        let base = Metrics::new(CAPTION).height(drawing.height_in_em());
        for width in LAYOUT_WIDTHS {
            let (bounds, boxes) = laid_out(&drawing, width);
            assert!(
                bounds.height > base,
                "{width}: the drawing stays {base} tall"
            );
            assert_eq!(boxes.len(), 10, "every label has a box");
            for (i, a) in boxes.iter().enumerate() {
                assert!(a.x >= -EDGE_SLACK, "{width}: {a:?}");
                assert!(a.x + a.width <= bounds.width + EDGE_SLACK, "{width}: {a:?}");
                assert!(a.y >= -EDGE_SLACK, "{width}: {a:?}");
                assert!(
                    a.y + a.height <= bounds.height + EDGE_SLACK,
                    "{width}: {a:?}"
                );
                for b in &boxes[i + 1..] {
                    let clearance = CAPTION * CLEARANCE_EM;
                    assert!(!crowds(*a, *b, clearance), "{width}: {a:?} and {b:?}");
                }
            }
        }
    }

    /// A drawing with a free spot for every label keeps its own height.
    #[test]
    fn a_drawing_with_room_for_its_labels_keeps_its_height() {
        let metrics = Metrics::new(CAPTION);
        let drawing = outlined_pad_drawing();
        let base = metrics.height(drawing.height_in_em());
        assert_eq!(fitted_height(&drawing, 300.0, &metrics), base);
    }

    #[test]
    fn a_callout_label_moved_off_its_line_is_tied_back_to_it() {
        let metrics = Metrics::new(CAPTION);
        let line = (Point::new(0.0, 50.0), Point::new(100.0, 50.0));
        let above = Rectangle::new(Point::new(40.0, 0.0), Size::new(30.0, 14.0));
        let tether = callout_tether(line, above, Vector::new(0.0, -30.0), &metrics);
        assert_eq!(
            tether,
            Some((Point::new(50.0, 50.0), Point::new(50.0, 14.0)))
        );
    }

    #[test]
    fn a_callout_label_nudged_or_still_beside_its_line_gets_no_tether() {
        let metrics = Metrics::new(CAPTION);
        let line = (Point::new(0.0, 50.0), Point::new(100.0, 50.0));
        let far = Rectangle::new(Point::new(40.0, 0.0), Size::new(30.0, 14.0));
        let nudge = Vector::new(0.0, -metrics.label_gap());
        assert_eq!(callout_tether(line, far, nudge, &metrics), None);
        // Slid along the line but still a label gap above it.
        let beside = Rectangle::new(Point::new(60.0, 30.0), Size::new(30.0, 14.5));
        let slid = Vector::new(30.0, 0.0);
        assert_eq!(callout_tether(line, beside, slid, &metrics), None);
    }

    /// A builder reading `label_width_em` lays out against the box the fit
    /// pass uses, in every role.
    #[test]
    fn a_label_box_is_as_wide_as_label_width_em_says() {
        let metrics = Metrics::new(CAPTION);
        let placement = LabelPlacement {
            at: Point::new(0.0, 0.0),
            anchor: Anchor::Start,
            baseline: Baseline::Centre,
        };
        for role in [TextRole::Caption, TextRole::Note, TextRole::Mono] {
            let rect = label_box(placement, "ENTRY_1", role, &metrics);
            let wanted = label_width_em("ENTRY_1", role) * CAPTION;
            assert!((rect.width - wanted).abs() < 1e-3, "{role:?}: {rect:?}");
        }
        assert_eq!(label_width_em("", TextRole::Caption), 0.0);
    }

    #[test]
    fn a_part_without_text_gets_no_shift() {
        let line = Part::new(
            Primitive::Line {
                from: Point::new(-50.0, 0.0),
                to: Point::new(500.0, 0.0),
            },
            crate::property_illustration::Style::edge(),
        );
        let bounds = Size::new(100.0, 100.0);
        let fit = Fit::new(bounds, bounds);
        let shifts = label_shifts([&line].into_iter(), &fit, &Metrics::new(CAPTION), bounds);
        assert_eq!(shifts, vec![Vector::new(0.0, 0.0)]);
    }
}
