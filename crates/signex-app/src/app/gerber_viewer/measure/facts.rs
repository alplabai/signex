//! The words of Measure, from the catalog: the names of what was measured,
//! the readout facts of a result, the labels pinned on the board and the
//! live one, and the text Copy puts on the clipboard. The view, the board
//! and Copy read the same facts, so they cannot disagree. Every string is
//! plain (no bidi marks): it is drawn on a canvas or pasted elsewhere.

use pcb_geom::PointNm;
use signex_gerber::{Reading, SnapKind};
use signex_i18n::{Arg, I18n, MessageId, ids};

use super::state::{Anchor, Measurement, Pending};
use crate::app::gerber_viewer::view::{type_name, unit_label};
use crate::app::gerber_viewer::{LengthUnit, ObjectRef, OpenPackage};

/// A fact: its name in the catalog and its value, as text.
pub(super) type Fact = (MessageId, String);

/// What the board prints: a label on each result, and the live readout.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    /// By place in the results.
    pub pinned: Vec<String>,
    /// The first point is placed and the pointer is over the board.
    pub live: Option<String>,
}

/// `id` rendered plain, with its arguments.
fn say(i18n: &I18n, id: MessageId, args: &[(&str, Arg)]) -> String {
    i18n.message_plain(id, args)
}

/// The labels the board pins and the live readout, in `unit`.
pub(in crate::app::gerber_viewer) fn notes(
    i18n: &I18n,
    unit: LengthUnit,
    open: &OpenPackage,
) -> Notes {
    let measure = &open.measure;
    let pinned = measure
        .items
        .iter()
        .map(|item| pinned_label(i18n, unit, item))
        .collect();
    let live = match (measure.pending, measure.cursor) {
        (Some(Pending::Point(from)), Some(to)) => {
            let reading = Reading {
                from: from.at,
                to: to.at,
            };
            Some(live_label(i18n, unit, &reading))
        }
        _ => None,
    };
    Notes { pinned, live }
}

fn pinned_label(i18n: &I18n, unit: LengthUnit, item: &Measurement) -> String {
    match item {
        Measurement::Objects { gap: Some(gap), .. } => say(
            i18n,
            ids::GERBER_MEASURE_LABEL_GAP,
            &[
                ("gap", Arg::from(unit.show(gap.nm))),
                ("unit", Arg::from(unit_text(i18n, unit))),
            ],
        ),
        Measurement::Objects {
            centres: Some(centres),
            ..
        } => length(i18n, unit, distance_nm(centres)),
        _ => length(i18n, unit, distance_nm(&item.reading())),
    }
}

fn live_label(i18n: &I18n, unit: LengthUnit, reading: &Reading) -> String {
    say(
        i18n,
        ids::GERBER_MEASURE_LIVE,
        &[
            ("dx", Arg::from(unit.show(reading.dx()))),
            ("dy", Arg::from(unit.show(reading.dy()))),
            ("distance", Arg::from(unit.show(distance_nm(reading)))),
            ("unit", Arg::from(unit_text(i18n, unit))),
            ("angle", Arg::from(angle(i18n, reading))),
        ],
    )
}

/// The place's name in the list, from 1: "M1".
pub(super) fn row_name(i18n: &I18n, place: usize) -> String {
    say(
        i18n,
        ids::GERBER_MEASURE_NAME,
        &[("number", Arg::from(place + 1))],
    )
}

/// A result in one line: its length, or the two objects and their gap.
pub(super) fn row_summary(
    i18n: &I18n,
    unit: LengthUnit,
    open: &OpenPackage,
    item: &Measurement,
) -> String {
    let Measurement::Objects {
        first,
        second,
        gap,
        ..
    } = item
    else {
        return say(
            i18n,
            ids::GERBER_MEASURE_ROW_POINTS,
            &[
                (
                    "distance",
                    Arg::from(unit.show(distance_nm(&item.reading()))),
                ),
                ("unit", Arg::from(unit_text(i18n, unit))),
            ],
        );
    };
    let first = Arg::from(object_name(i18n, open, *first));
    let second = Arg::from(object_name(i18n, open, *second));
    match gap {
        Some(gap) => say(
            i18n,
            ids::GERBER_MEASURE_ROW_OBJECTS_GAP,
            &[
                ("first", first),
                ("second", second),
                ("gap", Arg::from(unit.show(gap.nm))),
                ("unit", Arg::from(unit_text(i18n, unit))),
            ],
        ),
        None => say(
            i18n,
            ids::GERBER_MEASURE_ROW_OBJECTS,
            &[("first", first), ("second", second)],
        ),
    }
}

/// The facts of one result: both ends with their X and Y, and the readout.
pub(super) fn facts(
    i18n: &I18n,
    unit: LengthUnit,
    open: &OpenPackage,
    item: &Measurement,
) -> Vec<Fact> {
    let len = |nm: i64| length(i18n, unit, nm);
    let (from, to) = item.ends();
    match item {
        Measurement::Points {
            from: first,
            to: second,
        } => {
            let reading = item.reading();
            vec![
                (
                    ids::GERBER_MEASURE_FACT_FROM,
                    end(i18n, unit, open, *first),
                ),
                (ids::GERBER_MEASURE_FACT_TO, end(i18n, unit, open, *second)),
                (ids::GERBER_MEASURE_FACT_DX, len(reading.dx())),
                (ids::GERBER_MEASURE_FACT_DY, len(reading.dy())),
                (ids::GERBER_MEASURE_FACT_DISTANCE, len(distance_nm(&reading))),
                (ids::GERBER_MEASURE_FACT_ANGLE, angle(i18n, &reading)),
            ]
        }
        Measurement::Objects {
            first,
            second,
            gap,
            centres,
        } => {
            let mut facts = vec![
                (
                    ids::GERBER_MEASURE_FACT_OBJECT_A,
                    object_name(i18n, open, *first),
                ),
                (
                    ids::GERBER_MEASURE_FACT_OBJECT_B,
                    object_name(i18n, open, *second),
                ),
            ];
            if let Some(gap) = gap {
                facts.push((ids::GERBER_MEASURE_FACT_GAP, len(gap.nm)));
            }
            let between_centres = match centres {
                Some(centres) => len(distance_nm(centres)),
                None => say(i18n, ids::GERBER_MEASURE_NO_CENTRE, &[]),
            };
            facts.push((ids::GERBER_MEASURE_FACT_CENTRES, between_centres));
            facts.push((ids::GERBER_MEASURE_FACT_FROM, xy(i18n, unit, from)));
            facts.push((ids::GERBER_MEASURE_FACT_TO, xy(i18n, unit, to)));
            facts
        }
    }
}

/// What Copy puts on the clipboard for the selected result: its name, then
/// one `name: value` line per fact. `None` with nothing selected.
pub(super) fn copy_text(i18n: &I18n, unit: LengthUnit, open: &OpenPackage) -> Option<String> {
    let place = open.measure.selected?;
    let item = open.measure.items.get(place)?;
    let mut lines = vec![row_name(i18n, place)];
    lines.extend(
        facts(i18n, unit, open, item)
            .into_iter()
            .map(|(name, value)| format!("{}: {value}", say(i18n, name, &[]))),
    );
    Some(lines.join("\n"))
}

/// A length of `nm` with its unit: "0.700 mm".
fn length(i18n: &I18n, unit: LengthUnit, nm: i64) -> String {
    say(
        i18n,
        ids::GERBER_VIEWER_PROP_LENGTH,
        &[
            ("value", Arg::from(unit.show(nm))),
            ("unit", Arg::from(unit_text(i18n, unit))),
        ],
    )
}

fn unit_text(i18n: &I18n, unit: LengthUnit) -> String {
    say(i18n, unit_label(unit), &[])
}

fn distance_nm(reading: &Reading) -> i64 {
    reading.distance().round() as i64
}

fn angle(i18n: &I18n, reading: &Reading) -> String {
    say(
        i18n,
        ids::GERBER_MEASURE_ANGLE,
        &[("degrees", Arg::from(format!("{:.1}", reading.angle_deg())))],
    )
}

/// "X 1.000 · Y 2.000 mm".
fn xy(i18n: &I18n, unit: LengthUnit, at: PointNm) -> String {
    say(
        i18n,
        ids::GERBER_VIEWER_PROP_XY,
        &[
            ("x", Arg::from(unit.show(at.x))),
            ("y", Arg::from(unit.show(at.y))),
            ("unit", Arg::from(unit_text(i18n, unit))),
        ],
    )
}

/// A point's end of a point-to-point result: what it snapped to, and where.
fn end(i18n: &I18n, unit: LengthUnit, open: &OpenPackage, anchor: Anchor) -> String {
    say(
        i18n,
        ids::GERBER_MEASURE_END,
        &[
            ("name", Arg::from(anchor_name(i18n, open, anchor))),
            ("xy", Arg::from(xy(i18n, unit, anchor.at))),
        ],
    )
}

/// "J1-1 centre", or "Free point".
fn anchor_name(i18n: &I18n, open: &OpenPackage, anchor: Anchor) -> String {
    let Some(subject) = anchor.subject else {
        return say(i18n, ids::GERBER_MEASURE_SUBJECT_FREE, &[]);
    };
    let id = match subject.kind {
        SnapKind::Centre => ids::GERBER_MEASURE_SUBJECT_CENTRE,
        SnapKind::Corner => ids::GERBER_MEASURE_SUBJECT_CORNER,
        SnapKind::Edge => ids::GERBER_MEASURE_SUBJECT_EDGE,
    };
    let name = object_name(i18n, open, subject.object);
    say(i18n, id, &[("name", Arg::from(name))])
}

/// An object by its X2 pin ("J1-1") where it has one, else by what it is.
fn object_name(i18n: &I18n, open: &OpenPackage, at: ObjectRef) -> String {
    let Some(object) = open.object(at) else {
        return String::new();
    };
    match &object.attributes.pin {
        Some((component, pad)) => say(
            i18n,
            ids::GERBER_MEASURE_PIN,
            &[
                ("component", Arg::from(component.as_str())),
                ("pad", Arg::from(pad.as_str())),
            ],
        ),
        None => say(i18n, type_name(&object.kind), &[]),
    }
}
