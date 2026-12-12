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
