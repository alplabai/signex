//! What a row set to Update schematic stages (#3509, mockup row 228): the
//! change Apply writes into the schematic for it, for the tinted line the
//! dialog draws under the row. A board-only part added under a uuid its
//! footprint's link does not name is linked on the board by the same Apply
//! (`relinks`), after its schematic side, so the next Compare finds the pair.

use signex_types::pcb::SymbolLink;

use super::{CompareObject, CompareReport, CompareRow, Direction};
use crate::pcb::eco::{
    BackChange, BackChangeList, EcoChange, EcoChangeList, EcoGroup, EcoKey, EcoRow, TakeChange,
};

/// The schematic change a row stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StagedChange {
    /// The part takes the board's designator.
    Designator { from: String, to: String },
    /// The part takes the board's value.
    Value {
        designator: String,
        from: String,
        to: String,
    },
    /// A part for the board-only footprint goes on the root sheet by the
    /// page's right edge, bound to the board's footprint, its pins
    /// unconnected.
    AddPart {
        designator: String,
        value: String,
        footprint: String,
    },
    /// The part is deleted from its sheet.
    RemovePart { designator: String },
    /// The pin goes on the board's net; `None`: it is disconnected.
    PinNet {
        part: String,
        pin: String,
        net: Option<String>,
    },
}

impl CompareReport {
    /// What `row` stages, while it is set to Update schematic.
    pub fn staged(&self, row: &CompareRow) -> Option<StagedChange> {
        if row.direction != Direction::UpdateSchematic {
            return None;
        }
        if let Some(key) = &row.back {
            return match &self.back.row(key)?.change {
                BackChange::Designator { from, to, .. } => Some(StagedChange::Designator {
                    from: from.clone(),
                    to: to.clone(),
                }),
                BackChange::Value {
                    reference,
                    from,
                    to,
                    ..
                } => Some(StagedChange::Value {
                    designator: reference.clone(),
                    from: from.clone(),
                    to: to.clone(),
                }),
                BackChange::Footprint { .. } => None,
            };
        }
        let take = self.takes.row(row.take.as_ref()?)?;
        let staged = match &take.change {
            TakeChange::AddPart {
                reference,
                value,
                footprint_id,
                ..
            } => StagedChange::AddPart {
                designator: reference.clone(),
                value: value.clone(),
                footprint: footprint_id.clone(),
            },
            TakeChange::RemovePart { designator, .. } => StagedChange::RemovePart {
                designator: designator.clone(),
            },
            TakeChange::PadNet(pin) => {
                let CompareObject::Pin { reference, pad } = &row.object else {
                    return None;
                };
                StagedChange::PinNet {
                    part: reference.clone(),
                    pin: pad.clone(),
                    net: pin.label.as_ref().map(|(_, text)| text.clone()),
                }
            }
        };
        Some(staged)
    }

    /// A ticked Link row for each chosen take that adds a part under a uuid
    /// its footprint's link does not name, keyed as Update PCB keys a link.
    pub(super) fn relinks(&self) -> Vec<EcoRow> {
        self.chosen_takes()
            .into_iter()
            .filter_map(|take| match take.change {
                TakeChange::AddPart {
                    footprint,
                    sheet,
                    unit,
                    relink: true,
                    reference,
                    ..
                } => {
                    let key = EcoKey::Link(footprint);
                    let link = SymbolLink::new(sheet, [unit]);
                    let change = EcoChange::Link {
                        footprint,
                        reference,
                        link,
                    };
                    self.eco
                        .row(&key)
                        .is_none()
                        .then(|| EcoRow::new(key, EcoGroup::Links, change, true))
                }
                _ => None,
            })
            .collect()
    }

    /// [`Self::ticks`] for Apply: the Update PCB list without the board
    /// links of [`Self::relinks`], those links as a list of their own, and
    /// the Back Annotate list. Apply runs the links only once the schematic
    /// side has landed, so a refused schematic side leaves every
    /// footprint's link as it was.
    pub fn apply_lists(&self) -> (EcoChangeList, EcoChangeList, BackChangeList) {
        let (mut eco, back) = self.ticks();
        let links = self.relinks();
        eco.rows
            .retain(|row| links.iter().all(|link| link.key != row.key));
        let links = EcoChangeList {
            revision: eco.revision,
            rows: links,
            notes: Vec::new(),
            pad_locks: Vec::new(),
        };
        (eco, links, back)
    }
}
