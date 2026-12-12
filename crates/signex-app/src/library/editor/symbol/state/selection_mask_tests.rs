use super::*;
use crate::library::editor::symbol::state::{FieldKey, graphic_is_selected};

fn selections() -> Vec<Option<SymbolSelection>> {
    vec![
        None,
        Some(SymbolSelection::Field(FieldKey::Reference)),
        Some(SymbolSelection::Pin(1)),
        Some(SymbolSelection::Graphic(2)),
        Some(SymbolSelection::All),
        Some(SymbolSelection::Multiple {
            pin_indices: vec![0, 2, 2, 99],
            graphic_indices: vec![3, 1, 99],
        }),
    ]
}

#[test]
fn the_mask_agrees_with_the_graphic_check_for_every_selection() {
    for sel in selections() {
        let mask = SelectionMask::build(&sel, 4, 4);
        for idx in 0..6 {
            let expected = idx < 4 && graphic_is_selected(&sel, idx);
            assert_eq!(mask.graphic(idx), expected, "{sel:?} graphic {idx}");
        }
    }
}

#[test]
fn the_mask_marks_exactly_the_selected_pins() {
    let picked = |sel: &Option<SymbolSelection>| -> Vec<usize> {
        let mask = SelectionMask::build(sel, 4, 4);
        (0..6).filter(|&i| mask.pin(i)).collect()
    };
    let all = selections();
    assert_eq!(picked(&all[0]), Vec::<usize>::new());
    assert_eq!(picked(&all[1]), Vec::<usize>::new());
    assert_eq!(picked(&all[2]), vec![1]);
    assert_eq!(picked(&all[3]), Vec::<usize>::new());
    assert_eq!(picked(&all[4]), vec![0, 1, 2, 3]);
    assert_eq!(picked(&all[5]), vec![0, 2]);
}

#[test]
fn a_large_box_selection_builds_one_flag_per_item() {
    let n = 20_000;
    let sel = Some(SymbolSelection::Multiple {
        pin_indices: (0..n).rev().collect(),
        graphic_indices: (0..n).step_by(2).collect(),
    });
    let mask = SelectionMask::build(&sel, n, n);
    assert_eq!(mask.pins.len(), n);
    assert_eq!(mask.graphics.len(), n);
    assert_eq!(mask.pins.iter().filter(|f| **f).count(), n);
    assert_eq!(mask.graphics.iter().filter(|f| **f).count(), n / 2);
}

/// Counts every selection index read through it.
struct Counted<'a, I> {
    inner: I,
    reads: &'a std::cell::Cell<usize>,
}

impl<I: Iterator<Item = usize>> Iterator for Counted<'_, I> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let next = self.inner.next();
        if next.is_some() {
            self.reads.set(self.reads.get() + 1);
        }
        next
    }
}

/// A box selection's index lists are read once in all, when the mask is
/// built; answering every pin and graphic afterwards reads them no more.
/// A per-item `contains` reads up to the whole list for each item.
#[test]
fn a_box_selection_is_read_once_however_many_items_are_asked() {
    let n = 20_000;
    let pin_indices: Vec<usize> = (0..n).rev().collect();
    let graphic_indices: Vec<usize> = (0..n).step_by(2).collect();
    let reads = std::cell::Cell::new(0);
    let mask = SelectionMask::from_indices(
        n,
        n,
        Counted {
            inner: pin_indices.iter().copied(),
            reads: &reads,
        },
        Counted {
            inner: graphic_indices.iter().copied(),
            reads: &reads,
        },
    );
    assert_eq!(reads.get(), n + n / 2);

    let selected_pins = (0..n).filter(|&i| mask.pin(i)).count();
    let selected_graphics = (0..n).filter(|&i| mask.graphic(i)).count();
    assert_eq!((selected_pins, selected_graphics), (n, n / 2));
    assert_eq!(reads.get(), n + n / 2, "asking items re-read the selection");

    let sel = Some(SymbolSelection::Multiple {
        pin_indices,
        graphic_indices,
    });
    assert_eq!(SelectionMask::build(&sel, n, n), mask);
}
