//! What importing a pin-assignment file does to one part of a project.
//!
//! [`plan`] finds every placed symbol whose reference is the chosen part, on
//! every sheet and in every unit, takes the pins each unit shows
//! (`pin_tips`, so units and body styles resolve as the canvas does) and
//! matches the file's assignments to them:
//!
//! - [`PinKey::Name`]: the pin's name exactly, or its first `/`-separated
//!   alternate (`PA5/ADC1_IN5` is `PA5`), or that alternate's part before a
//!   `-` (`PC14-OSC32_IN` is `PC14`);
//! - [`PinKey::Number`]: the pin's number, in any case, or one of the pads
//!   a pin like `1,10` lists (`Pin::pads`, #4424), the row naming that pad;
//! - [`PinKey::Either`]: the number; the name only when no pin has that
//!   number.
//!
//! One assignment gives a row to every pin it matches (a repeated sheet, or
//! several ground pins); the pads of one pin share its tip, so it takes one
//! label (`one_label_per_pin`). The row's state compares the net with what
//! the pin's tip already carries: a label sitting exactly on the tip, else
//! the name of the net the tip is on (`signex_net::net_signatures_at`, which
//! also counts
//! wires, junctions and power ports). Nothing here edits a sheet; a differing
//! name is reported as a [`PinRowState::Conflict`], and the labels on the tip
//! that applying it would replace are listed in [`PinPlanRow::replaces`].
//! Assignments no pin takes are listed, with their line; pins of the part no
//! assignment names are not.

use std::collections::HashSet;
use std::path::Path;

use signex_net::{net_signatures_at, pt_key};
use signex_types::schematic::{LibPin, Point, SchematicSheet, Symbol};
use signex_types::schematic::{pin_outward, pin_tips, same_net_name};
use uuid::Uuid;

use super::{PinAssignment, PinFile, PinKey};

/// What a row's pin carries now, against the file's net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinRowState {
    /// No label at the tip and the tip is on no named net: a label can be
    /// added.
    New,
    /// The tip already carries this name: nothing to do.
    Same,
    /// The tip carries a different name.
    Conflict { existing: String },
}

/// One pin of one placed unit that an assignment names.
#[derive(Debug, Clone, PartialEq)]
pub struct PinPlanRow {
    /// The sheet's index in the sheets given to [`plan`].
    pub sheet: usize,
    pub symbol_uuid: Uuid,
    pub unit: u32,
    /// The pad the row names: the one a number matched, or the pin's number
    /// as written when its name matched.
    pub pin_number: String,
    pub pin_name: String,
    /// The pin's connection point, world mm.
    pub tip: Point,
    /// Unit vector from the pin's body end to its tip, sheet space: the way
    /// a label on the tip reads (`signex_types::schematic::pin_outward`).
    pub outward: (f64, f64),
    pub net: String,
    pub state: PinRowState,
    /// For a [`PinRowState::Conflict`] whose name comes from labels exactly
    /// on the tip: those labels, which applying the row replaces. Empty when
    /// the name comes from a net the tip joins further along (a wire label,
    /// a power port): that label is left alone and the new one joins it.
    pub replaces: Vec<Uuid>,
}

/// The rows of an import and the assignments no pin takes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PinPlan {
    /// In file order, then sheet, symbol and pin order.
    pub rows: Vec<PinPlanRow>,
    pub unmatched: Vec<PinAssignment>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PinPlanError {
    #[error("no placed symbol has the reference {part_ref}")]
    PartNotFound { part_ref: String },
}

/// A pin of the part, with where it is.
struct PartPin<'a> {
    sheet: usize,
    symbol: &'a Symbol,
    pin: &'a LibPin,
    tip: Point,
}

/// Every pin of every placed unit referenced `part_ref`; `None` when no
/// symbol has that reference.
fn part_pins<'a>(
    project_sheets: &[(&Path, &'a SchematicSheet)],
    part_ref: &str,
) -> Option<Vec<PartPin<'a>>> {
    let mut found = false;
    let mut pins: Vec<PartPin<'a>> = Vec::new();
    for (sheet, &(_, doc)) in project_sheets.iter().enumerate() {
        for symbol in doc.symbols.iter().filter(|s| s.reference == part_ref) {
            found = true;
            let Some(lib) = doc.body_of(symbol) else {
                continue;
            };
            pins.extend(pin_tips(lib, symbol).map(|(pin, tip)| PartPin {
                sheet,
                symbol,
                pin,
                tip,
            }));
        }
    }
    found.then_some(pins)
}

/// The reference whose pins the most assignments of `file` name, the first
/// such one in sheet order on a tie; `None` when no part takes any. Power
/// symbols are not parts. It plans nothing: the preview's default part.
pub fn suggest_part(project_sheets: &[(&Path, &SchematicSheet)], file: &PinFile) -> Option<String> {
    let mut best: Option<(usize, &str)> = None;
    let mut seen: HashSet<&str> = HashSet::new();
    for &(_, doc) in project_sheets {
        for symbol in doc.symbols.iter().filter(|s| !s.is_power) {
            let reference = symbol.reference.as_str();
            if reference.is_empty() || !seen.insert(reference) {
                continue;
            }
            let Some(pins) = part_pins(project_sheets, reference) else {
                continue;
            };
            let named = (file.assignments.iter())
                .filter(|a| !matching_pins(&pins, &a.key).is_empty())
                .count();
            if named > best.map_or(0, |(count, _)| count) {
                best = Some((named, reference));
            }
        }
    }
    best.map(|(_, reference)| reference.to_string())
}

/// The plan for `file` on the part `part_ref` of `project_sheets`.
pub fn plan(
    project_sheets: &[(&Path, &SchematicSheet)],
    part_ref: &str,
    file: &PinFile,
) -> Result<PinPlan, PinPlanError> {
    let Some(pins) = part_pins(project_sheets, part_ref) else {
        return Err(PinPlanError::PartNotFound {
            part_ref: part_ref.to_string(),
        });
    };
    let mut plan = PinPlan::default();
    // The row's pin, and the net it is planned for, in row order.
    let mut matched: Vec<(&PartPin<'_>, &PinAssignment)> = Vec::new();
    let mut row_pads: Vec<&str> = Vec::new();
    for assignment in &file.assignments {
        let hits = matching_pins(&pins, &assignment.key);
        if hits.is_empty() {
            plan.unmatched.push(assignment.clone());
        }
        for (pin, pad) in hits {
            matched.push((pin, assignment));
            row_pads.push(pad);
        }
    }
    let mut states = states(project_sheets, &matched);
    one_label_per_pin(&matched, &row_pads, &mut states);
    plan.rows = matched
        .into_iter()
        .zip(row_pads)
        .zip(states)
        .map(|(((pin, assignment), pad), (state, replaces))| PinPlanRow {
            sheet: pin.sheet,
            symbol_uuid: pin.symbol.uuid,
            unit: pin.symbol.unit,
            pin_number: pad.to_string(),
            pin_name: pin.pin.pin.name.clone(),
            tip: pin.tip,
            outward: pin_outward(pin.pin, pin.symbol),
            net: assignment.net.clone(),
            state,
            replaces,
        })
        .collect();
    Ok(plan)
}

/// The pads of one pin share its tip (#4424), so the pin takes one label:
/// of the rows naming different pads of one placed pin, the first keeps its
/// state; a later one is [`PinRowState::Same`] when it names the same net
/// (the first row labels it), else a [`PinRowState::Conflict`] with the
/// first row's net, which replaces nothing. Rows naming the same pad, and
/// stacked pins of their own, keep their states, as before.
fn one_label_per_pin(
    matched: &[(&PartPin<'_>, &PinAssignment)],
    row_pads: &[&str],
    states: &mut [(PinRowState, Vec<Uuid>)],
) {
    for later in 1..matched.len() {
        let (pin, assignment) = matched[later];
        let first = (0..later).find(|&at| {
            let earlier = matched[at].0;
            earlier.sheet == pin.sheet
                && earlier.symbol.uuid == pin.symbol.uuid
                && std::ptr::eq(earlier.pin, pin.pin)
                && row_pads[at] != row_pads[later]
        });
        let Some(first) = first else {
            continue;
        };
        let first_net = &matched[first].1.net;
        states[later] = if same_net_name(first_net, &assignment.net) {
            (PinRowState::Same, Vec::new())
        } else {
            let existing = first_net.clone();
            (PinRowState::Conflict { existing }, Vec::new())
        };
    }
}

/// The pins `key` names, each with the pad its row names: the listed pad a
/// number matches (#4424), or the pin's number as written for a name.
fn matching_pins<'p, 'a>(pins: &'p [PartPin<'a>], key: &PinKey) -> Vec<(&'p PartPin<'a>, &'a str)> {
    let by_number = |text: &str| -> Vec<(&'p PartPin<'a>, &'a str)> {
        (pins.iter())
            .filter_map(|p| {
                let pad = p
                    .pin
                    .pin
                    .pads()
                    .into_iter()
                    .find(|pad| pad.eq_ignore_ascii_case(text));
                pad.map(|pad| (p, pad))
            })
            .collect()
    };
    let by_name = |text: &str| -> Vec<(&'p PartPin<'a>, &'a str)> {
        (pins.iter())
            .filter(|p| name_matches(text, &p.pin.pin.name))
            .map(|p| (p, p.pin.pin.number.as_str()))
            .collect()
    };
    match key {
        PinKey::Name(name) => by_name(name),
        PinKey::Number(number) => by_number(number),
        PinKey::Either(text) => {
            let hits = by_number(text);
            if hits.is_empty() { by_name(text) } else { hits }
        }
    }
}

/// Whether the file's `key` names a pin called `pin_name`.
fn name_matches(key: &str, pin_name: &str) -> bool {
    let alternate = pin_name.split('/').next().unwrap_or(pin_name);
    let port = alternate.split('-').next().unwrap_or(alternate);
    key == pin_name || key == alternate || key == port
}

/// The state of each of `matched`, in order. Each sheet's nets are derived
/// once, for all of its tips.
fn states(
    project_sheets: &[(&Path, &SchematicSheet)],
    matched: &[(&PartPin<'_>, &PinAssignment)],
) -> Vec<(PinRowState, Vec<Uuid>)> {
    let mut out: Vec<Option<(PinRowState, Vec<Uuid>)>> = vec![None; matched.len()];
    for (sheet, (_, doc)) in project_sheets.iter().enumerate() {
        let rows: Vec<usize> = (0..matched.len())
            .filter(|&i| matched[i].0.sheet == sheet)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let at: Vec<_> = rows
            .iter()
            .map(|&i| (pt_key(&matched[i].0.tip), false))
            .collect();
        let (nets, found) = net_signatures_at(doc, &at);
        for (&i, (_, net_at)) in rows.iter().zip(found) {
            let (pin, assignment) = matched[i];
            let net_name = net_at.map(|n| nets[n].name.as_str()).unwrap_or("");
            out[i] = Some(state_of(doc, pin.tip, net_name, &assignment.net));
        }
    }
    out.into_iter()
        .map(|s| s.unwrap_or((PinRowState::New, Vec::new())))
        .collect()
}

/// A label exactly on the tip decides first, and a conflict with it lists
/// the labels to replace; else the name of the tip's net decides, and
/// nothing is replaced.
fn state_of(
    doc: &SchematicSheet,
    tip: Point,
    net_name: &str,
    net: &str,
) -> (PinRowState, Vec<Uuid>) {
    let key = pt_key(&tip);
    let at_tip: Vec<(Uuid, &str)> = (doc.labels.iter())
        .filter(|l| pt_key(&l.position) == key)
        .map(|l| (l.uuid, l.text.trim()))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    if at_tip.iter().any(|(_, text)| *text == net) {
        return (PinRowState::Same, Vec::new());
    }
    if let Some((_, existing)) = at_tip.first() {
        let state = PinRowState::Conflict {
            existing: (*existing).to_string(),
        };
        return (state, at_tip.iter().map(|(id, _)| *id).collect());
    }
    let state = match net_name {
        "" => PinRowState::New,
        // A net shown as " LED " is LED by join key (#3682).
        name if same_net_name(name, net) => PinRowState::Same,
        name => PinRowState::Conflict {
            existing: name.to_string(),
        },
    };
    (state, Vec::new())
}
