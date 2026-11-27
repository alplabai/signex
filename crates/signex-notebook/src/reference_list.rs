//! The References side panel's list (mockup row 196, question 17): the
//! file's references in groups, Stale, Parts, Pins and Nets, each row with
//! what the panel says beside the name and its use count. Rows keep the
//! report's first-use order; a long group lists its first rows and names
//! the rest on one line ("+ C9, C14, C16, R9"). Stale rows are all listed,
//! since each one waits for a fix.

use crate::design::DesignIndex;
use crate::reference::Reference;
use crate::resolution::{ReferenceReport, ReferenceState, ResolvedReference};

/// How many rows a Parts, Pins or Nets group lists before it names the
/// rest on one line.
pub const GROUP_ROWS: usize = 5;

/// The groups, in the order the panel shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceGroupKind {
    Stale,
    Parts,
    Pins,
    Nets,
}

/// What a row says beside the reference's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowDetail {
    /// Stale: the part is called `now` in the design ("now R17").
    Renamed { now: Reference },
    /// Stale: no part or net of that name ("not in the design").
    Deleted,
    /// Stale: the part has no such pin ("no pin 14 on U3").
    MissingPin { part: String, pin: String },
    /// A part's value, or its description when it has no value.
    Value(String),
    /// A pin's name (`SW`).
    PinName(String),
    /// How many pins a net joins.
    NetPins(usize),
}

/// One row of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceRow {
    pub reference: Reference,
    /// `None` when the design says nothing to show (an unnamed pin, a part
    /// with neither value nor description).
    pub detail: Option<RowDetail>,
    pub uses: usize,
}

/// One group: the rows it lists and the references it names on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceGroup {
    pub kind: ReferenceGroupKind,
    pub rows: Vec<ReferenceRow>,
    pub more: Vec<Reference>,
}

impl ReferenceGroup {
    /// Every reference of the group, listed or not: the "Parts · 9".
    pub fn count(&self) -> usize {
        self.rows.len() + self.more.len()
    }
}

/// The groups of `report` that have a reference, Stale first, with the
/// details `design` gives.
pub fn reference_groups(report: &ReferenceReport, design: &DesignIndex) -> Vec<ReferenceGroup> {
    use ReferenceGroupKind::*;
    [Stale, Parts, Pins, Nets]
        .into_iter()
        .filter_map(|kind| {
            let entries: Vec<&ResolvedReference> = report
                .references
                .iter()
                .filter(|entry| group_of(entry) == kind)
                .collect();
            (!entries.is_empty()).then(|| group(kind, &entries, design))
        })
        .collect()
}

fn group_of(entry: &ResolvedReference) -> ReferenceGroupKind {
    if entry.is_stale() {
        return ReferenceGroupKind::Stale;
    }
    match entry.reference {
        Reference::Component(_) => ReferenceGroupKind::Parts,
        Reference::Pin { .. } => ReferenceGroupKind::Pins,
        Reference::Net(_) => ReferenceGroupKind::Nets,
    }
}

fn group(
    kind: ReferenceGroupKind,
    entries: &[&ResolvedReference],
    design: &DesignIndex,
) -> ReferenceGroup {
    let listed = if kind == ReferenceGroupKind::Stale {
        entries.len()
    } else {
        entries.len().min(GROUP_ROWS)
    };
    let (shown, rest) = entries.split_at(listed);
    ReferenceGroup {
        kind,
        rows: shown
            .iter()
            .map(|entry| ReferenceRow {
                reference: entry.reference.clone(),
                detail: detail_of(entry, design),
                uses: entry.uses(),
            })
            .collect(),
        more: rest.iter().map(|entry| entry.reference.clone()).collect(),
    }
}

fn detail_of(entry: &ResolvedReference, design: &DesignIndex) -> Option<RowDetail> {
    match (&entry.state, &entry.reference) {
        (ReferenceState::Renamed { now }, _) => Some(RowDetail::Renamed { now: now.clone() }),
        (ReferenceState::Deleted, _) => Some(RowDetail::Deleted),
        (ReferenceState::MissingPin { .. }, Reference::Pin { component, pin }) => {
            Some(RowDetail::MissingPin {
                part: component.clone(),
                pin: pin.clone(),
            })
        }
        (ReferenceState::MissingPin { .. }, _) => Some(RowDetail::Deleted),
        (ReferenceState::Resolved, Reference::Component(name)) => {
            let part = design.part(name)?;
            let value = [&part.value, &part.description]
                .into_iter()
                .map(|text| text.trim())
                .find(|text| !text.is_empty())?;
            Some(RowDetail::Value(value.to_string()))
        }
        (ReferenceState::Resolved, Reference::Pin { component, pin }) => {
            let found = design.part(component)?.pin(pin)?;
            let name = found.name.trim();
            (!name.is_empty()).then(|| RowDetail::PinName(name.to_string()))
        }
        (ReferenceState::Resolved, Reference::Net(name)) => design
            .net(name)
            .map(|net| RowDetail::NetPins(net.pins.len())),
    }
}
