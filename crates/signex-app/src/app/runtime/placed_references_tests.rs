//! Details' Placed (#3283): pressing a placed reference opens its sheet
//! and selects the symbol.

use signex_types::schematic::SelectedKind;

use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
use crate::app::path_ops::settle_task;
use crate::app::*;
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};

#[test]
fn pressing_a_placed_reference_brings_its_sheet_forward_and_selects_the_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    // The child is open in a tab, but the top sheet is the one showing.
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let symbol = app.document_state.engines[&child].document().symbols[0].uuid;
    assert!(app.open_or_focus_sheet_path(top.clone()));
    assert_eq!(app.document_state.active_path, Some(top));

    let task = app.update(Message::Library(LibraryMessage::ComponentsTable(
        ComponentsTableMsg::PlacedPartOpened {
            sheet: child.clone(),
            symbol_id: symbol,
        },
    )));
    settle_task(&mut app, task);

    assert_eq!(app.document_state.active_path, Some(child));
    let selected = &app.interaction_state.canvas.selected;
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].uuid, symbol);
    assert_eq!(selected[0].kind, SelectedKind::Symbol);
}
