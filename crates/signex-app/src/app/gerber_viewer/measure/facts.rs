//! The words of Measure, from the catalog: the names of what was measured,
//! the readout facts of a result, the labels pinned on the board and the
//! live one, the readout corner and the text Copy puts on the clipboard.
//! The view, the board and Copy read the same facts, so they cannot
//! disagree. Every string is plain (no bidi marks): it is drawn on a canvas
//! or pasted elsewhere.

use pcb_geom::PointNm;
use signex_gerber::{ObjectKind, Reading, SnapKind};
use signex_i18n::{Arg, I18n, MessageId, ids};

use super::state::{Anchor, Measurement, Pending};
use crate::app::gerber_viewer::view::{type_name, unit_label};
use crate::app::gerber_viewer::{LengthUnit, ObjectRef, OpenPackage};

/// A fact of the selected result: its name, its value, and a second line
/// under the value (the name of what an end snapped to).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fact {
    pub name: MessageId,
    pub value: String,
    pub note: Option<String>,
}

impl Fact {
    fn new(name: MessageId, value: String) -> Self {
        Self {
            name,
            value,
            note: None,
        }
    }
}

/// What the board prints: a label on each result, and the live readout.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    /// By place in the results: "M1 2.540 mm".
    pub pinned: Vec<String>,
    /// The first point is placed and the pointer is over the board.
    pub live: Option<String>,
}

/// The readout in the board's top-left corner (mockup row 193c): the live
/// result while a point is placed, else the selected one.
#[derive(Debug, Clone, PartialEq)]
pub struct Readout {
    /// The distance, or the gap: in large type.
    pub value: String,
    /// dX, dY and Angle, or the centre-to-centre distance.
    pub facts: Vec<(MessageId, String)>,
    /// "M1", or "Live".
    pub tag: String,
    /// "J1-1 centre → J2-1 centre", or "C1-1 ↔ C2-1".
    pub ends: String,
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
    let pinned = open
        .measure
        .items
        .iter()
        .enumerate()
        .map(|(place, item)| {
            say(
                i18n,
                ids::GERBER_MEASURE_LABEL,
                &[
                    ("name", Arg::from(row_name(i18n, place))),
                    ("value", Arg::from(row_value(i18n, unit, item))),
                ],
            )
        })
        .collect();
    let live = live_result(open).map(|item| live_label(i18n, unit, &item.reading()));
    Notes { pinned, live }
}

/// The result being made: the first point and where the pointer snapped.
fn live_result(open: &OpenPackage) -> Option<Measurement> {
    match (open.measure.pending, open.measure.cursor) {
        (Some(Pending::Point(from)), Some(to)) => Some(Measurement::Points { from, to }),
        _ => None,
    }
}

/// The readout corner's words; `None` with nothing live or selected.
pub(in crate::app::gerber_viewer) fn readout(
    i18n: &I18n,
    unit: LengthUnit,
    open: &OpenPackage,
) -> Option<Readout> {
    let measure = &open.measure;
    let (item, tag) = match live_result(open) {
        Some(item) => (item, say(i18n, ids::GERBER_MEASURE_READOUT_LIVE, &[])),
        None => {
            let place = measure.selected?;
            (*measure.items.get(place)?, row_name(i18n, place))
        }
    };
    let len = |nm: i64| length(i18n, unit, nm);
    let facts = match item {
        Measurement::Points { .. } => {
            let reading = item.reading();
            vec![
                (ids::GERBER_MEASURE_FACT_DX, len(reading.dx())),
                (ids::GERBER_MEASURE_FACT_DY, len(reading.dy())),
                (ids::GERBER_MEASURE_FACT_ANGLE, angle(i18n, &reading)),
            ]
        }
        Measurement::Objects { centres, .. } => vec![(
            ids::GERBER_MEASURE_READOUT_CENTRES,
            match centres {
                Some(centres) => len(distance_nm(&centres)),
                None => say(i18n, ids::GERBER_MEASURE_NO_CENTRE, &[]),
            },
        )],
    };
    Some(Readout {
        value: row_value(i18n, unit, &item),
        facts,
        tag,
        ends: row_ends(i18n, open, &item),
    })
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

/// A row's head: "M1 · Point to point".
pub(super) fn row_head(i18n: &I18n, place: usize, item: &Measurement) -> String {
    let mode = match item {
        Measurement::Points { .. } => ids::GERBER_MEASURE_MODE_POINT,
        Measurement::Objects { .. } => ids::GERBER_MEASURE_MODE_OBJECT,
    };
    say(
        i18n,
        ids::GERBER_MEASURE_ROW_HEAD,
        &[
            ("name", Arg::from(row_name(i18n, place))),
            ("mode", Arg::from(say(i18n, mode, &[]))),
        ],
    )
}

/// What a result runs between: "J1-1 centre → J2-1 centre", or the two
/// objects, "C1-1 ↔ C2-1".
pub(super) fn row_ends(i18n: &I18n, open: &OpenPackage, item: &Measurement) -> String {
    match *item {
        Measurement::Points { from, to } => say(
            i18n,
            ids::GERBER_MEASURE_ROW_ENDS,
            &[
                ("from", Arg::from(anchor_name(i18n, open, from))),
                ("to", Arg::from(anchor_name(i18n, open, to))),
            ],
        ),
        Measurement::Objects { first, second, .. } => say(
            i18n,
            ids::GERBER_MEASURE_ROW_OBJECTS,
            &[
                ("first", Arg::from(object_name(i18n, open, first))),
                ("second", Arg::from(object_name(i18n, open, second))),
            ],
        ),
    }
}

/// A result's value: its length, or "gap 0.700 mm" (the centres where no
/// gap could be taken).
pub(super) fn row_value(i18n: &I18n, unit: LengthUnit, item: &Measurement) -> String {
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
                end(i18n, unit, open, ids::GERBER_MEASURE_FACT_FROM, *first),
                end(i18n, unit, open, ids::GERBER_MEASURE_FACT_TO, *second),
                Fact::new(ids::GERBER_MEASURE_FACT_DX, len(reading.dx())),
                Fact::new(ids::GERBER_MEASURE_FACT_DY, len(reading.dy())),
                Fact::new(
                    ids::GERBER_MEASURE_FACT_DISTANCE,
                    len(distance_nm(&reading)),
                ),
                Fact::new(ids::GERBER_MEASURE_FACT_ANGLE, angle(i18n, &reading)),
            ]
        }
        Measurement::Objects {
            first,
            second,
            gap,
            centres,
        } => {
            let mut facts = vec![
                Fact::new(
                    ids::GERBER_MEASURE_FACT_OBJECT_A,
                    object_name(i18n, open, *first),
                ),
                Fact::new(
                    ids::GERBER_MEASURE_FACT_OBJECT_B,
                    object_name(i18n, open, *second),
                ),
            ];
            if let Some(gap) = gap {
                facts.push(Fact::new(ids::GERBER_MEASURE_FACT_GAP, len(gap.nm)));
            }
            let between_centres = match centres {
                Some(centres) => len(distance_nm(centres)),
                None => say(i18n, ids::GERBER_MEASURE_NO_CENTRE, &[]),
            };
            facts.push(Fact::new(ids::GERBER_MEASURE_FACT_CENTRES, between_centres));
            facts.push(Fact::new(
                ids::GERBER_MEASURE_FACT_FROM,
                xy(i18n, unit, from),
            ));
            facts.push(Fact::new(ids::GERBER_MEASURE_FACT_TO, xy(i18n, unit, to)));
            facts
        }
    }
}

/// What Copy puts on the clipboard for the selected result: its name, then
/// one `name: value` line per fact (an end as "J1-1 centre · X … Y …").
/// `None` with nothing selected.
pub(super) fn copy_text(i18n: &I18n, unit: LengthUnit, open: &OpenPackage) -> Option<String> {
    let place = open.measure.selected?;
    let item = open.measure.items.get(place)?;
    let mut lines = vec![row_name(i18n, place)];
    lines.extend(facts(i18n, unit, open, item).into_iter().map(|fact| {
        let value = match fact.note {
            Some(note) => say(
                i18n,
                ids::GERBER_MEASURE_END,
                &[("name", Arg::from(note)), ("xy", Arg::from(fact.value))],
            ),
            None => fact.value,
        };
        format!("{}: {value}", say(i18n, fact.name, &[]))
    }));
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

/// A point's end of a point-to-point result: where it is, with what it
/// snapped to on the line under.
fn end(i18n: &I18n, unit: LengthUnit, open: &OpenPackage, name: MessageId, anchor: Anchor) -> Fact {
    Fact {
        name,
        value: xy(i18n, unit, anchor.at),
        note: Some(anchor_name(i18n, open, anchor)),
    }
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
/// A drill hit carries no pin: a hole takes the pin of the copper pad it is
/// drilled through.
fn object_name(i18n: &I18n, open: &OpenPackage, at: ObjectRef) -> String {
    let Some(object) = open.object(at) else {
        return String::new();
    };
    let pin = object
        .attributes
        .pin
        .as_ref()
        .or_else(|| match object.kind {
            ObjectKind::Hole { at, .. } => open.package.pin_at(at),
            _ => None,
        });
    match pin {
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
