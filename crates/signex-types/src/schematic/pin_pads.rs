//! A pin that stands for several pads (#4424). The pin's `number` holds the
//! designator as written (`1,10`, `A6, B6`); the drawn number is that text,
//! and every consumer that links a pin to a pad reads [`Pin::pads`]. Rules:
//! `docs/FORMAT_VERSIONS.md`, `snxsch/1.22`, and DECISIONS 2026-12-30.

use super::{LibSymbol, Pin};

/// The pads a designator names when it lists several: split at commas, each
/// part trimmed, empty and repeated parts dropped, first-seen order kept.
/// `None` when fewer than two pads are left: the designator is one pad, read
/// as it always was (untrimmed).
#[must_use]
pub fn pad_list(designator: &str) -> Option<Vec<&str>> {
    if !designator.contains(',') {
        return None;
    }
    let mut pads: Vec<&str> = Vec::new();
    for pad in designator.split(',').map(str::trim) {
        if !pad.is_empty() && !pads.contains(&pad) {
            pads.push(pad);
        }
    }
    (pads.len() > 1).then_some(pads)
}

/// The pads `designator` stands for: each pad of its [`pad_list`], else the
/// designator itself as one pad.
#[must_use]
pub fn designator_pads(designator: &str) -> Vec<&str> {
    pad_list(designator).unwrap_or_else(|| vec![designator])
}

impl Pin {
    /// The pads this pin stands for, in written order: one for a plain
    /// number, each listed pad for a pin like `1,10`. The netlist makes one
    /// terminal per pad.
    #[must_use]
    pub fn pads(&self) -> Vec<&str> {
        designator_pads(&self.number)
    }

    /// Whether the pin lists several pads.
    #[must_use]
    pub fn has_pad_list(&self) -> bool {
        pad_list(&self.number).is_some()
    }

    /// The pin ids of the netlist terminals this pin makes: each of its
    /// [`pads`](Self::pads), or its name when it has no number.
    #[must_use]
    pub fn terminal_ids(&self) -> Vec<&str> {
        if self.number.is_empty() {
            vec![self.name.as_str()]
        } else {
            self.pads()
        }
    }

    /// The one terminal id that finds this pin's net: its first terminal.
    /// Every listed pad is a terminal at the same tip, so all are on the one
    /// net.
    #[must_use]
    pub fn terminal_id(&self) -> &str {
        if self.number.is_empty() {
            &self.name
        } else {
            designator_pads(&self.number)[0]
        }
    }
}

impl LibSymbol {
    /// Whether a pin of the body lists several pads: the content that needs
    /// `snxsch/1.22` embedded and `snxprj/1.11` in a project table.
    #[must_use]
    pub fn has_pin_pad_lists(&self) -> bool {
        self.pins.iter().any(|lp| lp.pin.has_pad_list())
    }
}
