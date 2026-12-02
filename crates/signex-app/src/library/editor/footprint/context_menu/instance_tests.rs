//! Mockup row 221: the menu on a pattern instance. A suppressed slot offers
//! Restore instance, a pad of a pattern gets Suppress instance on top of its
//! own menu, and a plain pad's menu has neither.

use signex_sketch::array::ArrayId;

use super::tests::{editor_with_menu, keymap_with, rows};
use crate::library::editor::footprint::state::{
    FootprintContextAction, FootprintContextTarget, PatternInstance,
};
use crate::library::messages::FootprintEditorMsg;

fn instance(is_suppressed: bool) -> PatternInstance {
    PatternInstance {
        array_id: ArrayId::new(),
        i: 3,
        j: 1,
        is_suppressed,
    }
}

fn toggles(row: &(String, Option<FootprintEditorMsg>), want: PatternInstance) -> bool {
    matches!(
        row.1,
        Some(FootprintEditorMsg::ContextMenuAction(
            FootprintContextAction::ToggleInstance(got)
        )) if got == want
    )
}

#[test]
fn a_suppressed_slot_offers_restore_instance_only() {
    let at = instance(true);
    let editor = editor_with_menu(FootprintContextTarget::PatternSlot(at), None);
    let rows = rows(&editor, &keymap_with(Vec::new()));
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "Restore instance");
    assert!(toggles(&rows[0], at));
}

#[test]
fn a_kept_slot_offers_suppress_instance() {
    let at = instance(false);
    let editor = editor_with_menu(FootprintContextTarget::PatternSlot(at), None);
    let rows = rows(&editor, &keymap_with(Vec::new()));
    assert_eq!(rows[0].0, "Suppress instance");
    assert!(toggles(&rows[0], at));
}

#[test]
fn a_pad_of_a_pattern_keeps_its_menu_and_gains_suppress_instance_on_top() {
    let at = instance(false);
    let keymap = keymap_with(Vec::new());
    let plain = rows(
        &editor_with_menu(FootprintContextTarget::Pad(0), None),
        &keymap,
    );
    let patterned = rows(
        &editor_with_menu(
            FootprintContextTarget::PatternPad {
                pad: 0,
                instance: at,
            },
            None,
        ),
        &keymap,
    );
    assert!(plain.iter().all(|r| r.0 != "Suppress instance"));
    assert_eq!(patterned[0].0, "Suppress instance");
    assert!(toggles(&patterned[0], at));
    let rest: Vec<&String> = patterned[1..].iter().map(|r| &r.0).collect();
    let plain_labels: Vec<&String> = plain.iter().map(|r| &r.0).collect();
    assert_eq!(rest, plain_labels, "the pad menu is otherwise unchanged");
}
