//! Pairing the objects of one package layer with the board's, and the
//! differences that are left. Two objects pair when they are the same kind
//! (flash, line, arc, region, hole) at the same place, each placing point
//! and the box of their shapes within the tolerance on each axis. Only
//! dark objects pair: clear ones cut out of a region and are drawn, not
//! compared. See `docs/GERBER_VIEWER.md`, "Compare with board".

use std::collections::BTreeMap;

use pcb_geom::{PointNm, Polygon, RectNm, Shape, shape_meets_area};

use crate::package::Package;
use crate::{FileFunction, Image, Object, ObjectKind, Polarity, SourceLine};

use super::figure::track_ends;
use super::{Difference, DifferenceKind, Figure};

/// One package layer and what it is compared with.
pub(super) struct LayerInput<'a> {
    pub layer: usize,
    pub board: &'a FileFunction,
    pub package: &'a Image,
    /// The board's image of the layer; `None` when the board draws nothing
    /// there.
    pub reference: Option<&'a Image>,
    pub tolerance: i64,
    /// What the board keep-outs of this copper layer keep copper out of, in
    /// the file frame: a keep-out zone's area with its holes open (#4349).
    pub keepouts: &'a [Polygon],
    pub pins: &'a PinIndex,
}

/// A board pad's net and pin at a point. Holes carry no X2 attributes, so
/// a hole row names the pad flashed where it is drilled.
pub(super) struct Pin {
    at: PointNm,
    net: Option<String>,
    pin: Option<(String, String)>,
    /// The pad's copper, so a track end anywhere on it names the pin.
    shapes: Vec<Shape>,
    /// The copper layer number the pad is flashed on: a track names only
    /// a pad on its own layer (#3519).
    copper: u32,
}

/// The side of a cell of the pin grid, nm.
const PIN_CELL_NM: i64 = 200_000;
/// A pad whose copper spans more cells than this is checked for every point.
const MAX_PIN_CELLS: i64 = 4096;

/// The board's pins in a grid: a pad is listed in every cell its copper
/// (grown by the tolerance) reaches, so a point looks only at its own cell.
pub(super) struct PinIndex {
    pins: Vec<Pin>,
    tolerance: i64,
    cells: BTreeMap<(i64, i64), Vec<usize>>,
    /// Pads too wide for the grid.
    wide: Vec<usize>,
}

impl PinIndex {
    fn of(pins: Vec<Pin>, tolerance: i64) -> Self {
        let tolerance = tolerance.max(0);
        // A rotated rectangle grown by the tolerance keeps its square corners,
        // which reach `tolerance * sqrt(2)` past the box: two tolerances cover it.
        let margin = tolerance.saturating_mul(2);
        let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        let mut wide = Vec::new();
        for (i, pin) in pins.iter().enumerate() {
            let corners = std::iter::once(pin.at)
                .chain(pin.shapes.iter().flat_map(|s| {
                    let r = s.aabb();
                    [r.min, r.max]
                }))
                .collect::<Vec<_>>();
            let Some(reach) = RectNm::bounding(corners) else {
                wide.push(i);
                continue;
            };
            let cell = |v: i64| v.div_euclid(PIN_CELL_NM);
            let (x0, x1) = (
                cell(reach.min.x.saturating_sub(margin)),
                cell(reach.max.x.saturating_add(margin)),
            );
            let (y0, y1) = (
                cell(reach.min.y.saturating_sub(margin)),
                cell(reach.max.y.saturating_add(margin)),
            );
            let count = (x1 - x0 + 1).saturating_mul(y1 - y0 + 1);
            if count > MAX_PIN_CELLS {
                wide.push(i);
                continue;
            }
            for x in x0..=x1 {
                for y in y0..=y1 {
                    cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        PinIndex {
            pins,
            tolerance,
            cells,
            wide,
        }
    }

    /// The pins whose copper may touch `at`, in board order.
    fn candidates(&self, at: PointNm) -> impl Iterator<Item = &Pin> {
        let key = (at.x.div_euclid(PIN_CELL_NM), at.y.div_euclid(PIN_CELL_NM));
        let mut found: Vec<usize> = self
            .cells
            .get(&key)
            .into_iter()
            .flatten()
            .chain(&self.wide)
            .copied()
            .collect();
        found.sort_unstable();
        found.into_iter().map(|i| &self.pins[i])
    }

    /// [`pin_among`] over the pins near `at`.
    fn pin_at(&self, board: &FileFunction, at: PointNm) -> Option<(String, String)> {
        pin_among(self.candidates(at), board, at, self.tolerance)
    }

    /// The first pad flashed within the tolerance of `at`, on any layer.
    fn pad_near(&self, at: PointNm) -> Option<&Pin> {
        self.candidates(at)
            .find(|pad| near(pad.at, at, self.tolerance))
    }
}

/// Every flash with a pin on the board's copper, with its layer.
pub(super) fn pins_of(reference: &Package, tolerance: i64) -> PinIndex {
    let pins = reference
        .layers
        .iter()
        .filter_map(|layer| match layer.function {
            Some(FileFunction::Copper { number, .. }) => Some((number, &layer.image)),
            _ => None,
        })
        .flat_map(|(copper, image)| image.objects.iter().map(move |o| (copper, o)))
        .filter_map(|(copper, object)| match object.kind {
            ObjectKind::Flash { at } if object.attributes.pin.is_some() => Some(Pin {
                at,
                net: object.attributes.net.clone(),
                pin: object.attributes.pin.clone(),
                shapes: object.shapes.clone(),
                copper,
            }),
            _ => None,
        })
        .collect();
    PinIndex::of(pins, tolerance)
}

/// The one row of a package layer with no board layer.
pub(super) fn unmatched(layer: usize, image: &Image) -> Difference {
    let extent = image.bounds();
    Difference {
        kind: DifferenceKind::UnmatchedLayer,
        layer,
        board_layer: None,
        at: extent.map_or(PointNm::ORIGIN, |(min, max)| middle(min, max)),
        extent,
        net: None,
        pin: None,
        size_in_file_nm: None,
        size_on_board_nm: None,
        inside_keepout: false,
        source: None,
        shapes: Vec::new(),
        figure: None,
        ends: [None, None],
    }
}

/// The differences of one matched layer, appended to `out`.
pub(super) fn compare_layer(input: &LayerInput<'_>, out: &mut Vec<Difference>) {
    let tolerance = input.tolerance;
    let (unreadable, readable): (Vec<&Object>, Vec<&Object>) = input
        .package
        .objects
        .iter()
        .partition(|object| object.shapes.is_empty());
    let board: Vec<&Object> = input
        .reference
        .map(|image| {
            image
                .objects
                .iter()
                .filter(|object| object.polarity == Polarity::Dark && !object.shapes.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let index = Index::of(&board, tolerance);
    let mut used = vec![false; board.len()];
    for object in readable.iter().filter(|o| o.polarity == Polarity::Dark) {
        let partner = index
            .candidates(object)
            .into_iter()
            .find(|&i| !used[i] && same_object(object, board[i], tolerance));
        match partner {
            Some(i) => {
                used[i] = true;
                out.extend(size_mismatch(input, object, board[i]));
            }
            None => out.push(extra(input, object)),
        }
    }
    // An object the reader could not build stands for the board object at
    // its place: that one is not missing, the row says Not readable.
    for object in &unreadable {
        if object.polarity == Polarity::Dark {
            let partner = index
                .candidates(object)
                .into_iter()
                .find(|&i| !used[i] && same_place(&object.kind, &board[i].kind, tolerance));
            if let Some(i) = partner {
                used[i] = true;
            }
        }
        out.push(row(
            DifferenceKind::NotReadable,
            input,
            object,
            Some(object.at.clone()),
        ));
    }
    for (object, used) in board.iter().zip(used) {
        if !used {
            let mut missing = row(DifferenceKind::MissingCopper, input, object, None);
            missing.size_on_board_nm = hole_size(object);
            out.push(missing);
        }
    }
}

/// An object of the package with no board partner.
fn extra(input: &LayerInput<'_>, object: &Object) -> Difference {
    let mut extra = row(
        DifferenceKind::ExtraCopper,
        input,
        object,
        Some(object.at.clone()),
    );
    extra.size_in_file_nm = hole_size(object);
    extra.inside_keepout = object.shapes.iter().any(|shape| {
        input
            .keepouts
            .iter()
            .any(|area| shape_meets_area(shape, area))
    });
    extra
}

/// A paired hole whose sizes differ by more than the tolerance.
fn size_mismatch(input: &LayerInput<'_>, file: &Object, board: &Object) -> Option<Difference> {
    let (in_file, on_board) = (hole_size(file)?, hole_size(board)?);
    if (in_file - on_board).abs() <= input.tolerance {
        return None;
    }
    let mut mismatch = row(
        DifferenceKind::DrillSizeMismatch,
        input,
        file,
        Some(file.at.clone()),
    );
    mismatch.size_in_file_nm = Some(in_file);
    mismatch.size_on_board_nm = Some(on_board);
    Some(mismatch)
}

fn hole_size(object: &Object) -> Option<i64> {
    match object.kind {
        ObjectKind::Hole { diameter, .. } => diameter,
        _ => None,
    }
}

/// A difference about `object`: at the middle of its shapes (or of its
/// placing points when it has none), with the net and pin it carries, or
/// for a hole the pad's at the same place.
fn row(
    kind: DifferenceKind,
    input: &LayerInput<'_>,
    object: &Object,
    source: Option<SourceLine>,
) -> Difference {
    let extent = extent(object).map(|r| (r.min, r.max));
    let placed = RectNm::bounding(anchors(&object.kind));
    let at = extent
        .or(placed.map(|r| (r.min, r.max)))
        .map_or(PointNm::ORIGIN, |(min, max)| middle(min, max));
    let mut net = object.attributes.net.clone();
    let mut pin = object.attributes.pin.clone();
    if let ObjectKind::Hole { at: hole, .. } = object.kind
        && net.is_none()
        && pin.is_none()
        && let Some(pad) = input.pins.pad_near(hole)
    {
        net = pad.net.clone();
        pin = pad.pin.clone();
    }
    Difference {
        kind,
        layer: input.layer,
        board_layer: Some(input.board.clone()),
        at,
        extent,
        net,
        pin,
        size_in_file_nm: None,
        size_on_board_nm: None,
        inside_keepout: false,
        source,
        shapes: object.shapes.clone(),
        figure: Some(Figure::of(object)),
        ends: track_ends(&object.kind).map_or([None, None], |(from, to)| {
            [pin_on(input, from), pin_on(input, to)]
        }),
    }
}

/// The board pin whose pad holds `at`, or whose pad is flashed within the
/// tolerance of it, on the track's own copper layer.
fn pin_on(input: &LayerInput<'_>, at: PointNm) -> Option<(String, String)> {
    input.pins.pin_at(input.board, at)
}

/// [`pin_on`] over `pins`: only a pad on the copper layer `board` is (a
/// track on any other layer touches none), the one flashed nearest `at`
/// when several hold it (#3519).
fn pin_among<'a>(
    pins: impl Iterator<Item = &'a Pin>,
    board: &FileFunction,
    at: PointNm,
    tolerance: i64,
) -> Option<(String, String)> {
    let FileFunction::Copper { number, .. } = *board else {
        return None;
    };
    pins.filter(|pad| pad.copper == number)
        .filter(|pad| {
            near(pad.at, at, tolerance) || pad.shapes.iter().any(|s| s.contains(at, tolerance))
        })
        .min_by_key(|pad| {
            (pad.at.x - at.x)
                .abs()
                .saturating_add((pad.at.y - at.y).abs())
        })
        .and_then(|pad| pad.pin.clone())
}

fn middle(min: PointNm, max: PointNm) -> PointNm {
    PointNm::new(min.x + (max.x - min.x) / 2, min.y + (max.y - min.y) / 2)
}

/// What an object is, for pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Flash,
    Line,
    Arc,
    Region,
    Hole,
}

fn class(kind: &ObjectKind) -> Class {
    match kind {
        ObjectKind::Flash { .. } => Class::Flash,
        ObjectKind::Line { .. } => Class::Line,
        ObjectKind::Arc { .. } => Class::Arc,
        ObjectKind::Region { .. } => Class::Region,
        ObjectKind::Hole { .. } => Class::Hole,
    }
}

/// The points that place an object.
fn anchors(kind: &ObjectKind) -> Vec<PointNm> {
    match kind {
        ObjectKind::Flash { at } => vec![*at],
        ObjectKind::Line { from, to } => vec![*from, *to],
        ObjectKind::Arc {
            from, to, center, ..
        } => vec![*from, *to, *center],
        ObjectKind::Region { outline } => outline.clone(),
        ObjectKind::Hole { at, slot_to, .. } => std::iter::once(*at).chain(*slot_to).collect(),
    }
}

/// The box of an object's shapes; `None` for none.
fn extent(object: &Object) -> Option<RectNm> {
    object
        .shapes
        .iter()
        .map(Shape::aabb)
        .reduce(|a, b| a.union(&b))
}

/// Within `tolerance` of each other on each axis.
fn near(a: PointNm, b: PointNm, tolerance: i64) -> bool {
    (a.x - b.x).abs() <= tolerance && (a.y - b.y).abs() <= tolerance
}

fn boxes_near(a: Option<RectNm>, b: Option<RectNm>, tolerance: i64) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => near(a.min, b.min, tolerance) && near(a.max, b.max, tolerance),
        (None, None) => true,
        _ => false,
    }
}

/// The two ends of a line or arc, in either order.
fn ends_near(a: (PointNm, PointNm), b: (PointNm, PointNm), tolerance: i64) -> bool {
    (near(a.0, b.0, tolerance) && near(a.1, b.1, tolerance))
        || (near(a.0, b.1, tolerance) && near(a.1, b.0, tolerance))
}

/// The same kind of object at the same place: each placing point within
/// the tolerance (a region by the box of its outline).
fn same_place(a: &ObjectKind, b: &ObjectKind, tolerance: i64) -> bool {
    use ObjectKind as K;
    match (a, b) {
        (K::Flash { at: p }, K::Flash { at: q }) => near(*p, *q, tolerance),
        (K::Line { from: f, to: t }, K::Line { from: g, to: u }) => {
            ends_near((*f, *t), (*g, *u), tolerance)
        }
        (
            K::Arc {
                from: f,
                to: t,
                center: c,
                ..
            },
            K::Arc {
                from: g,
                to: u,
                center: d,
                ..
            },
        ) => near(*c, *d, tolerance) && ends_near((*f, *t), (*g, *u), tolerance),
        (K::Region { outline: p }, K::Region { outline: q }) => boxes_near(
            RectNm::bounding(p.iter().copied()),
            RectNm::bounding(q.iter().copied()),
            tolerance,
        ),
        (
            K::Hole {
                at: p, slot_to: s, ..
            },
            K::Hole {
                at: q, slot_to: r, ..
            },
        ) => {
            near(*p, *q, tolerance)
                && match (s, r) {
                    (None, None) => true,
                    (Some(s), Some(r)) => near(*s, *r, tolerance),
                    _ => false,
                }
        }
        _ => false,
    }
}

/// The same object: the same place and, but for a hole (whose size is
/// its own row), the box of the shapes within the tolerance.
fn same_object(a: &Object, b: &Object, tolerance: i64) -> bool {
    same_place(&a.kind, &b.kind, tolerance)
        && (class(&a.kind) == Class::Hole || boxes_near(extent(a), extent(b), tolerance))
}

/// The board objects by kind and by a grid of cells as wide as the
/// tolerance, so an object looks only at its own and the eight next cells.
struct Index {
    cell: i64,
    buckets: BTreeMap<(Class, i64, i64), Vec<usize>>,
}

impl Index {
    fn of(objects: &[&Object], tolerance: i64) -> Self {
        let cell = tolerance.max(1);
        let mut buckets: BTreeMap<(Class, i64, i64), Vec<usize>> = BTreeMap::new();
        for (i, object) in objects.iter().enumerate() {
            let (x, y) = Self::cell_of(&object.kind, cell);
            buckets
                .entry((class(&object.kind), x, y))
                .or_default()
                .push(i);
        }
        Index { cell, buckets }
    }

    /// The cell of the lower-left corner of an object's placing points.
    fn cell_of(kind: &ObjectKind, cell: i64) -> (i64, i64) {
        let corner = RectNm::bounding(anchors(kind)).map_or(PointNm::ORIGIN, |r| r.min);
        (corner.x.div_euclid(cell), corner.y.div_euclid(cell))
    }

    /// The board objects that may pair with `object`, lowest index first.
    fn candidates(&self, object: &Object) -> Vec<usize> {
        let class = class(&object.kind);
        let (x, y) = Self::cell_of(&object.kind, self.cell);
        let mut found: Vec<usize> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (class, x + dx, y + dy)))
            .filter_map(|key| self.buckets.get(&key))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i64, y: i64) -> PointNm {
        PointNm::new(x, y)
    }

    #[test]
    fn a_line_pairs_in_either_direction_within_the_tolerance() {
        let a = ObjectKind::Line {
            from: p(0, 0),
            to: p(1_000_000, 0),
        };
        let b = ObjectKind::Line {
            from: p(1_000_000, 5_000),
            to: p(5_000, 0),
        };
        assert!(same_place(&a, &b, 10_000));
        assert!(!same_place(&a, &b, 1_000));
        let flash = ObjectKind::Flash { at: p(0, 0) };
        assert!(!same_place(&a, &flash, 10_000), "kinds never pair across");
    }

    #[test]
    fn a_slot_pairs_only_with_a_slot() {
        let hole = ObjectKind::Hole {
            at: p(0, 0),
            diameter: Some(1_000_000),
            tool: 1,
            slot_to: None,
        };
        let slot = ObjectKind::Hole {
            at: p(0, 0),
            diameter: Some(1_000_000),
            tool: 1,
            slot_to: Some(p(2_000_000, 0)),
        };
        assert!(same_place(&hole, &hole, 0));
        assert!(!same_place(&hole, &slot, 10_000));
    }

    fn pad(designator: &str, copper: u32, at: PointNm) -> Pin {
        Pin {
            at,
            net: None,
            pin: Some((designator.to_string(), "1".to_string())),
            shapes: Vec::new(),
            copper,
        }
    }

    /// The linear scan the grid replaces, kept to check it against.
    fn pin_at(
        pins: &[Pin],
        board: &FileFunction,
        at: PointNm,
        tolerance: i64,
    ) -> Option<(String, String)> {
        pin_among(pins.iter(), board, at, tolerance)
    }

    fn pads() -> Vec<Pin> {
        let rail = Shape::Rect {
            center: p(0, 0),
            half_w: 5_000_000,
            half_h: 500_000,
            rotation_deg: 0.0,
        };
        let mut j1 = pad("J1", 1, p(0, 0));
        j1.shapes = vec![rail];
        vec![
            j1,
            pad("R1", 1, p(6_000_000, 0)),
            pad("R2", 2, p(100, 0)),
            pad("U1", 1, p(2_000, 0)),
            pad("U2", 1, p(-6_000_000, 500_000)),
        ]
    }

    /// #3769: the grid finds what the linear scan finds, a pad's whole copper
    /// included, and the first of the pads at a hole.
    #[test]
    fn the_pin_index_answers_as_the_linear_scan_does() {
        use crate::CopperSide;
        let tolerance = 10_000;
        let top = FileFunction::Copper {
            number: 1,
            side: CopperSide::Top,
        };
        let bottom = FileFunction::Copper {
            number: 2,
            side: CopperSide::Bottom,
        };
        let index = PinIndex::of(pads(), tolerance);
        let linear = pads();
        for x in (-7_000_000..=7_000_000).step_by(250_000) {
            for y in (-1_000_000..=1_000_000).step_by(250_000) {
                let at = p(x, y);
                for board in [&top, &bottom] {
                    assert_eq!(
                        index.pin_at(board, at),
                        pin_at(&linear, board, at, tolerance),
                        "{at:?}"
                    );
                }
                let first = linear.iter().find(|pad| near(pad.at, at, tolerance));
                assert_eq!(
                    index.pad_near(at).map(|pad| pad.at),
                    first.map(|pad| pad.at),
                    "{at:?}"
                );
            }
        }
        let named = index.pin_at(&top, p(4_900_000, 0)).map(|(d, _)| d);
        assert_eq!(named.as_deref(), Some("J1"), "far from the pad's centre");

        // A rectangle turned 45 degrees: its grown corner reaches past the box
        // by more than the tolerance, across a cell edge.
        let tolerance = 100_000;
        let turned = || {
            let mut d1 = pad("D1", 1, p(0, 0));
            d1.shapes = vec![Shape::Rect {
                center: p(0, 0),
                half_w: 1_053_589,
                half_h: 1_053_589,
                rotation_deg: 45.0,
            }];
            d1
        };
        let linear = vec![turned()];
        let index = PinIndex::of(vec![turned()], tolerance);
        let at = p(0, 1_610_000);
        let expected = pin_at(&linear, &top, at, tolerance);
        assert!(expected.is_some(), "the linear scan names the pad");
        assert_eq!(index.pin_at(&top, at), expected);
    }

    /// #3519: a Top track ending over a bottom-side pad names no pin; the
    /// pad on its own layer is named, and of two the nearer one.
    #[test]
    fn a_track_end_names_only_a_pad_on_its_own_layer() {
        use crate::CopperSide;
        let top = FileFunction::Copper {
            number: 1,
            side: CopperSide::Top,
        };
        let bottom = FileFunction::Copper {
            number: 2,
            side: CopperSide::Bottom,
        };
        let end = p(0, 0);
        let pins = vec![pad("C5", 2, p(1_000, 0))];
        assert_eq!(pin_at(&pins, &top, end, 10_000), None, "C5 is on Bottom");
        assert_eq!(
            pin_at(&pins, &bottom, end, 10_000),
            Some(("C5".to_string(), "1".to_string()))
        );
        let pins = vec![
            pad("C5", 2, p(1_000, 0)),
            pad("U1", 1, p(8_000, 0)),
            pad("R3", 1, p(2_000, 0)),
        ];
        let named = pin_at(&pins, &top, end, 10_000).map(|(d, _)| d);
        assert_eq!(named.as_deref(), Some("R3"), "the nearer Top pad");
        let legend = FileFunction::Legend(crate::Side::Top);
        assert_eq!(pin_at(&pins, &legend, end, 10_000), None);
    }
}
