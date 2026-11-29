//! The tool's settings and what they would do: the next number of a click
//! run and the preview of a re-enumeration. Pure, so the canvas overlay and
//! Properties read the same answer.

use std::collections::BTreeMap;

use signex_library::PrimitiveRef;

use signex_bake::renumber::{
    BgaRows, EnumerateSettings, StartLabel, duplicate_numbers, enumerate, label_at, parse_start,
    visiting_order,
};

use super::{EnumerateOrder, RenumberMode, StartCorner};
use crate::library::editor::footprint::state::EditorPad;
use crate::library::state::EditorAddress;

/// Pads whose centres are closer than this are the same pad (mm).
const SAME_PAD_MM: f64 = 1e-6;

/// One click of the run: the pad it numbered and the undo step it left.
#[derive(Debug, Clone, PartialEq)]
pub struct DoneClick {
    pub at_mm: (f64, f64),
    /// The undo depth after the click; `None` when it changed nothing.
    pub undo_depth: Option<usize>,
}

/// Why the Mapped pin column is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinsNote {
    /// No library part binds this footprint.
    NoPart,
    /// Several parts bind it and the editor was not opened from one.
    Ambiguous(usize),
    /// The chosen part's symbol could not be read.
    ReadFailed,
}

/// The symbol pin of each pad number, as the host read it when the tool
/// started, and the reason when it could not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinNames {
    pub by_pad: BTreeMap<String, String>,
    pub note: Option<PinsNote>,
}

impl PinNames {
    /// No pins, because the symbol could not be read.
    pub fn failed() -> Self {
        Self {
            by_pad: BTreeMap::new(),
            note: Some(PinsNote::ReadFailed),
        }
    }
}

/// A pad the preview renumbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewRow {
    pub pad: usize,
    pub before: String,
    pub after: String,
    /// The symbol pin mapped to the pad's number, when known.
    pub mapped_pin: Option<String>,
}

/// What Apply would do with the selection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    /// The pads that change number.
    pub rows: Vec<PreviewRow>,
    /// The pads in the order, as the dashed path draws them.
    pub path: Vec<usize>,
    /// Selected pads that keep their number because they are in the order.
    pub kept: usize,
    /// Selected pads outside the order (the exposed pad), which keep theirs.
    pub left_out: Vec<usize>,
    /// Numbers that would be on two pads.
    pub duplicates: Vec<String>,
    /// Whether Apply is on: a readable Start and Step, and pads selected.
    pub is_valid: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenumberSession {
    pub mode: RenumberMode,
    pub start: String,
    pub step: String,
    pub prefix: String,
    pub suffix: String,
    pub order: EnumerateOrder,
    pub corner: StartCorner,
    pub bga_rows: bool,
    pub skip_letters: bool,
    pub done: Vec<DoneClick>,
    /// Symbol pin name by pad number, when the host knows the symbol.
    pub pin_names: BTreeMap<String, String>,
    /// Why `pin_names` is empty, when the host could not say.
    pub pins_note: Option<PinsNote>,
    /// The symbol read in flight for the pins: the row and the symbol it
    /// asked for. The column stays empty until it lands.
    pub pins_reading: Option<(EditorAddress, PrimitiveRef)>,
}

impl Default for RenumberSession {
    fn default() -> Self {
        Self {
            mode: RenumberMode::Click,
            start: "1".into(),
            step: "1".into(),
            prefix: String::new(),
            suffix: String::new(),
            order: EnumerateOrder::RowByRow,
            corner: StartCorner::TopLeft,
            bga_rows: false,
            skip_letters: true,
            done: Vec::new(),
            pin_names: BTreeMap::new(),
            pins_note: None,
            pins_reading: None,
        }
    }
}

impl RenumberSession {
    /// Take what the host read of the symbol.
    pub fn set_pin_names(&mut self, pins: PinNames) {
        self.pin_names = pins.by_pad;
        self.pins_note = pins.note;
        self.pins_reading = None;
    }

    /// Take the pins of a finished read, if it is still the one asked for;
    /// `false` when the answer is stale and was dropped.
    pub fn land_pins(&mut self, asked: &(EditorAddress, PrimitiveRef), pins: PinNames) -> bool {
        if self.pins_reading.as_ref() != Some(asked) {
            return false;
        }
        self.set_pin_names(pins);
        true
    }

    /// The Start as a label; `None` while the text is not a number or a
    /// row letter and number.
    pub fn start_label(&self) -> Option<StartLabel> {
        parse_start(&self.start)
    }

    /// The Step; `None` while it is not a whole number other than 0.
    pub fn step_value(&self) -> Option<i64> {
        self.step.trim().parse().ok().filter(|s| *s != 0)
    }

    /// The number the next click gives.
    pub fn next_label(&self) -> Option<String> {
        Some(label_at(
            &self.start_label()?,
            self.step_value()?,
            self.done.len(),
            &self.prefix,
            &self.suffix,
        ))
    }

    /// Whether a click already numbered the pad at `at_mm`.
    pub fn is_done_at(&self, at_mm: (f64, f64)) -> bool {
        self.done.iter().any(|d| same_pad(d.at_mm, at_mm))
    }

    /// Whether the next number is still on a pad the run has not clicked:
    /// clicking would leave it on two pads.
    pub fn next_is_taken(&self, pads: &[EditorPad]) -> bool {
        let Some(next) = self.next_label() else {
            return false;
        };
        pads.iter()
            .any(|p| p.number == next && !self.is_done_at(p.position_mm))
    }

    /// What Apply would do with `selected` (indices into `pads`).
    pub fn preview(&self, pads: &[EditorPad], selected: &[usize]) -> Preview {
        let (Some(start), Some(step)) = (self.start_label(), self.step_value()) else {
            return Preview::default();
        };
        let selected: Vec<usize> = selected
            .iter()
            .copied()
            .filter(|&i| i < pads.len())
            .collect();
        if selected.is_empty() {
            return Preview::default();
        }
        let settings = EnumerateSettings {
            order: self.order,
            corner: self.corner,
            start,
            step,
            bga: self.bga_rows.then_some(BgaRows {
                skip_letters: self.skip_letters,
            }),
        };
        let points: Vec<(f64, f64)> = selected.iter().map(|&i| pads[i].position_mm).collect();
        let labels = enumerate(&points, &settings);
        let mut preview = Preview {
            is_valid: true,
            ..Preview::default()
        };
        let mut after: Vec<&str> = pads.iter().map(|p| p.number.as_str()).collect();
        for (n, &pad) in selected.iter().enumerate() {
            match &labels[n] {
                None => preview.left_out.push(pad),
                Some(label) if *label == pads[pad].number => preview.kept += 1,
                Some(label) => {
                    after[pad] = label.as_str();
                    preview.rows.push(PreviewRow {
                        pad,
                        before: pads[pad].number.clone(),
                        after: label.clone(),
                        mapped_pin: self.pin_names.get(&pads[pad].number).cloned(),
                    });
                }
            }
        }
        let assigned: Vec<&str> = labels.iter().flatten().map(String::as_str).collect();
        preview.duplicates = duplicate_numbers(after.iter().copied())
            .into_iter()
            .filter(|d| assigned.contains(&d.as_str()))
            .collect();
        preview.path = visiting_order(&points, &settings)
            .into_iter()
            .map(|n| selected[n])
            .collect();
        preview
    }
}

fn same_pad(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < SAME_PAD_MM && (a.1 - b.1).abs() < SAME_PAD_MM
}
