//! Per-item selection flags for one redraw (#3738).
//!
//! The canvas colours every pin and graphic by whether it is selected. A
//! box selection holds its indices in a `Vec`, so asking it once per item
//! scans the selection for every item. The mask answers each item with an
//! index lookup; it is built once per scene snapshot.

use super::SymbolSelection;

/// Which pins and graphics a selection covers, one flag per index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SelectionMask {
    pins: Vec<bool>,
    graphics: Vec<bool>,
}

impl SelectionMask {
    /// Flags for a symbol with `pin_count` pins and `graphic_count`
    /// graphics. An index past the end is ignored; a field selection
    /// selects no pin and no graphic.
    pub fn build(sel: &Option<SymbolSelection>, pin_count: usize, graphic_count: usize) -> Self {
        let none = std::iter::empty;
        match sel {
            Some(SymbolSelection::All) => Self {
                pins: vec![true; pin_count],
                graphics: vec![true; graphic_count],
            },
            Some(SymbolSelection::Pin(i)) => {
                Self::from_indices(pin_count, graphic_count, std::iter::once(*i), none())
            }
            Some(SymbolSelection::Graphic(i)) => {
                Self::from_indices(pin_count, graphic_count, none(), std::iter::once(*i))
            }
            Some(SymbolSelection::Multiple {
                pin_indices,
                graphic_indices,
            }) => Self::from_indices(
                pin_count,
                graphic_count,
                pin_indices.iter().copied(),
                graphic_indices.iter().copied(),
            ),
            Some(SymbolSelection::Field(_)) | None => {
                Self::from_indices(pin_count, graphic_count, none(), none())
            }
        }
    }

    /// Flags with the listed indices set, reading each listed index once.
    fn from_indices(
        pin_count: usize,
        graphic_count: usize,
        pin_indices: impl Iterator<Item = usize>,
        graphic_indices: impl Iterator<Item = usize>,
    ) -> Self {
        let mut pins = vec![false; pin_count];
        let mut graphics = vec![false; graphic_count];
        mark(&mut pins, pin_indices);
        mark(&mut graphics, graphic_indices);
        Self { pins, graphics }
    }

    /// Whether the pin at `idx` is selected.
    pub fn pin(&self, idx: usize) -> bool {
        self.pins.get(idx).copied().unwrap_or(false)
    }

    /// Whether the graphic at `idx` is selected.
    pub fn graphic(&self, idx: usize) -> bool {
        self.graphics.get(idx).copied().unwrap_or(false)
    }
}

fn mark(flags: &mut [bool], indices: impl Iterator<Item = usize>) {
    for idx in indices {
        if let Some(flag) = flags.get_mut(idx) {
            *flag = true;
        }
    }
}

#[cfg(test)]
#[path = "selection_mask_tests.rs"]
mod tests;
