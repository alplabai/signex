//! The selection each symbol editor undo / redo step brings back (#3207).
//!
//! Selection is GUI state (ADR-0006), so it is kept here, beside the
//! draft's history and never inside it: one record per draft step, in two
//! stacks that mirror the draft's undo and redo stacks.
//!
//! Pins and graphics carry no id in the file, so a record names an item by
//! the symbol's uuid and the item's content as it stood in the step's own
//! snapshot, with its index as the first place to look. Restoring that
//! step brings the same content back, so the item is found again even when
//! an add or a delete shifted the slots; an item that is gone is dropped.

use signex_library::{Symbol, SymbolGraphic, SymbolPin};

use super::{FieldKey, SymbolSelection};

/// One item as it stood when the step was recorded.
#[derive(Debug, Clone, PartialEq)]
struct RecordedItem<T> {
    idx: usize,
    item: T,
}

#[derive(Debug, Clone, PartialEq)]
enum RecordedSelection {
    Pin(RecordedItem<SymbolPin>),
    Graphic(RecordedItem<SymbolGraphic>),
    Field(FieldKey),
    All,
    Multiple {
        pins: Vec<RecordedItem<SymbolPin>>,
        graphics: Vec<RecordedItem<SymbolGraphic>>,
    },
}

/// The selection current when one history step was recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolSelectionRecord {
    symbol: uuid::Uuid,
    selection: RecordedSelection,
}

fn record_items<T: Clone>(indices: &[usize], items: &[T]) -> Vec<RecordedItem<T>> {
    indices
        .iter()
        .filter_map(|&idx| {
            let item = items.get(idx)?.clone();
            Some(RecordedItem { idx, item })
        })
        .collect()
}

/// Where `recorded` sits in `items`: its own slot when that still holds
/// it, else the first equal item not already `taken`. `None` when gone.
fn find_item<T: PartialEq>(
    recorded: &RecordedItem<T>,
    items: &[T],
    taken: &mut Vec<usize>,
) -> Option<usize> {
    let free = |idx: &usize| !taken.contains(idx);
    let at_slot = (items.get(recorded.idx) == Some(&recorded.item)).then_some(recorded.idx);
    let found = at_slot.filter(free).or_else(|| {
        (items.iter().enumerate())
            .find(|(idx, item)| **item == recorded.item && free(idx))
            .map(|(idx, _)| idx)
    })?;
    taken.push(found);
    Some(found)
}

fn find_items<T: PartialEq>(recorded: &[RecordedItem<T>], items: &[T]) -> Vec<usize> {
    let mut taken = Vec::new();
    recorded
        .iter()
        .filter_map(|r| find_item(r, items, &mut taken))
        .collect()
}

impl SymbolSelectionRecord {
    /// Record `selection` against `symbol`, the content it indexes. An
    /// index past the symbol's items records nothing for that item.
    pub fn capture(selection: Option<&SymbolSelection>, symbol: Option<&Symbol>) -> Option<Self> {
        let symbol = symbol?;
        let selection = match selection? {
            SymbolSelection::Pin(idx) => {
                RecordedSelection::Pin(record_items(&[*idx], &symbol.pins).pop()?)
            }
            SymbolSelection::Graphic(idx) => {
                RecordedSelection::Graphic(record_items(&[*idx], &symbol.graphics).pop()?)
            }
            SymbolSelection::Field(key) => RecordedSelection::Field(*key),
            SymbolSelection::All => RecordedSelection::All,
            SymbolSelection::Multiple {
                pin_indices,
                graphic_indices,
            } => RecordedSelection::Multiple {
                pins: record_items(pin_indices, &symbol.pins),
                graphics: record_items(graphic_indices, &symbol.graphics),
            },
        };
        Some(Self {
            symbol: symbol.uuid,
            selection,
        })
    }

    /// The selection this record names in `symbol`, without the items that
    /// no longer exist there. `None` when nothing is left or `symbol` is
    /// another symbol than the one recorded.
    pub fn resolve(&self, symbol: &Symbol) -> Option<SymbolSelection> {
        if symbol.uuid != self.symbol {
            return None;
        }
        let one = |found: Vec<usize>| found.first().copied();
        match &self.selection {
            RecordedSelection::Pin(pin) => {
                one(find_items(std::slice::from_ref(pin), &symbol.pins)).map(SymbolSelection::Pin)
            }
            RecordedSelection::Graphic(graphic) => {
                one(find_items(std::slice::from_ref(graphic), &symbol.graphics))
                    .map(SymbolSelection::Graphic)
            }
            RecordedSelection::Field(key) => Some(SymbolSelection::Field(*key)),
            RecordedSelection::All => Some(SymbolSelection::All),
            RecordedSelection::Multiple { pins, graphics } => {
                let pin_indices = find_items(pins, &symbol.pins);
                let graphic_indices = find_items(graphics, &symbol.graphics);
                (!pin_indices.is_empty() || !graphic_indices.is_empty()).then_some(
                    SymbolSelection::Multiple {
                        pin_indices,
                        graphic_indices,
                    },
                )
            }
        }
    }
}

type Slot = Option<SymbolSelectionRecord>;

/// One selection record per draft undo / redo step, newest last on both
/// stacks, as in `signex_history::History`.
#[derive(Debug, Default)]
pub struct SymbolSelectionHistory {
    undo: Vec<Slot>,
    redo: Vec<Slot>,
}

/// Bring `stack` to the draft's `len`: steps the draft evicted go from the
/// far end, and a step recorded without a record gets an empty one on top,
/// so the newest records stay paired with the newest steps.
fn fit(stack: &mut Vec<Slot>, len: usize) {
    if stack.len() > len {
        stack.drain(..stack.len() - len);
    }
    stack.resize(len, None);
}

impl SymbolSelectionHistory {
    /// The draft recorded a step: `undo_before` and `undo_after` are its
    /// undo depth around the record (the cap may have evicted one).
    pub fn recorded(&mut self, record: Slot, undo_before: usize, undo_after: usize) {
        fit(&mut self.undo, undo_before);
        self.redo.clear();
        self.undo.push(record);
        fit(&mut self.undo, undo_after);
    }

    /// The draft took an Undo (`back`) or Redo step. `before` and `after`
    /// are its `(undo, redo)` depths around the step; `current` is the
    /// selection the step leaves, kept for the opposite step. Returns the
    /// record of the step now shown.
    pub fn stepped(
        &mut self,
        back: bool,
        current: Slot,
        before: (usize, usize),
        after: (usize, usize),
    ) -> Slot {
        fit(&mut self.undo, before.0);
        fit(&mut self.redo, before.1);
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let shown = from.pop().flatten();
        to.push(current);
        fit(&mut self.undo, after.0);
        fit(&mut self.redo, after.1);
        shown
    }
}
