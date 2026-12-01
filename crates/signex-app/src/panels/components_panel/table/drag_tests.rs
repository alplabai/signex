//! Dragging a header moves its column and dragging a group chip moves its
//! level; both persist through the saved setup (mockup row 52, #3199).

use signex_library::templates::{ColumnKey, SortKey};

use super::state::TableDrag;
use super::test_fixture::{parts, show};
use super::update::TableEffects;
use crate::library::messages::ComponentsTableMsg as M;
use crate::library::state::LibraryState;

fn apply(state: &mut LibraryState, msg: M) -> TableEffects {
    let fx = state.components_panel.table.apply(msg);
    state.sync_view_caches();
    fx
}

fn p(name: &str) -> ColumnKey {
    ColumnKey::param(name)
}

/// A press on `from`, then (with `onto`) the pointer leaving it and entering
/// `onto`, as the mouse areas report a real drag, then the release.
fn drag_header(state: &mut LibraryState, from: ColumnKey, onto: Option<ColumnKey>) -> TableEffects {
    apply(state, M::HeaderDragStarted(from));
    if let Some(onto) = onto {
        apply(state, M::HeaderDragLeft);
        apply(state, M::HeaderDragEntered(onto));
    }
    apply(state, M::DragEnded)
}

fn drag_chip(state: &mut LibraryState, from: usize, onto: Option<usize>) -> TableEffects {
    apply(state, M::GroupDragStarted(from));
    if let Some(onto) = onto {
        apply(state, M::GroupDragEntered(onto));
    }
    apply(state, M::DragEnded)
}

fn columns(state: &LibraryState) -> Vec<ColumnKey> {
    state.components_panel.table.cache.setup.visible_columns()
}

fn groups(state: &LibraryState) -> Vec<ColumnKey> {
    let setup = &state.components_panel.table.cache.setup;
    setup.group.iter().map(|k| k.column.clone()).collect()
}

fn capacitors() -> LibraryState {
    let mut state = parts();
    show(&mut state, "capacitor");
    state
}

/// A header dropped on a later header lands after it.
#[test]
fn a_header_dragged_right_lands_after_the_header_it_is_dropped_on() {
    let mut state = capacitors();
    let fx = drag_header(&mut state, p("voltage_max"), Some(p("package")));
    assert!(fx.save_prefs);
    assert_eq!(
        columns(&state),
        [
            ColumnKey::PartNumber,
            p("value"),
            p("dielectric"),
            p("tolerance"),
            p("package"),
            p("voltage_max"),
            ColumnKey::Stock,
            ColumnKey::Price,
        ]
    );
}

/// A header dropped on an earlier header lands before it.
#[test]
fn a_header_dragged_left_lands_before_the_header_it_is_dropped_on() {
    let mut state = capacitors();
    drag_header(&mut state, p("package"), Some(p("value")));
    assert_eq!(
        columns(&state)[..4],
        [
            ColumnKey::PartNumber,
            p("package"),
            p("value"),
            p("voltage_max")
        ]
    );
}

/// The moved columns are in the saved setup, which is what `prefs.json`
/// keeps: no new stored field.
#[test]
fn a_moved_column_is_saved_with_the_setup() {
    let mut state = capacitors();
    drag_header(&mut state, p("package"), Some(p("value")));
    let table = &state.components_panel.table;
    let saved = table
        .prefs()
        .setups
        .get("capacitor")
        .cloned()
        .expect("saved");
    assert_eq!(saved.visible_columns(), columns(&state));
}

/// A press and release on the same header is a click: it sorts, and moves
/// nothing.
#[test]
fn a_header_released_in_place_sorts_and_moves_nothing() {
    let mut state = capacitors();
    let before = columns(&state);
    drag_header(&mut state, p("value"), None);
    assert_eq!(columns(&state), before);
    let sort = &state.components_panel.table.cache.setup.sort;
    assert_eq!(sort, &[SortKey::ascending(p("value"))]);
}

/// A drag that returns to its own header sorts nothing and moves nothing.
#[test]
fn a_header_dragged_back_onto_itself_does_nothing() {
    let mut state = capacitors();
    let (before, sort) = (
        columns(&state),
        state.components_panel.table.cache.setup.sort.clone(),
    );
    let fx = drag_header(&mut state, p("value"), Some(p("value")));
    assert!(!fx.save_prefs);
    assert_eq!(columns(&state), before);
    assert_eq!(state.components_panel.table.cache.setup.sort, sort);
}

/// Passing over another header and releasing in the body moves nothing.
#[test]
fn a_header_released_in_the_body_after_passing_another_header_does_nothing() {
    let mut state = capacitors();
    let (before, sort) = (
        columns(&state),
        state.components_panel.table.cache.setup.sort.clone(),
    );
    apply(&mut state, M::HeaderDragStarted(p("value")));
    apply(&mut state, M::HeaderDragLeft);
    apply(&mut state, M::HeaderDragEntered(p("package")));
    apply(&mut state, M::HeaderDragLeft);
    let fx = apply(&mut state, M::DragEnded);
    assert_eq!(fx, TableEffects::default());
    assert_eq!(columns(&state), before);
    assert_eq!(state.components_panel.table.cache.setup.sort, sort);
}

/// A press dragged off the strip and released elsewhere does not sort.
#[test]
fn a_header_pressed_and_released_outside_the_strip_does_not_sort() {
    let mut state = capacitors();
    let (before, sort) = (
        columns(&state),
        state.components_panel.table.cache.setup.sort.clone(),
    );
    apply(&mut state, M::HeaderDragStarted(p("value")));
    apply(&mut state, M::HeaderDragLeft);
    let fx = apply(&mut state, M::DragEnded);
    assert_eq!(fx, TableEffects::default());
    assert_eq!(columns(&state), before);
    assert_eq!(state.components_panel.table.cache.setup.sort, sort);
}

/// Part number stays first.
#[test]
fn part_number_cannot_be_dragged_away() {
    let mut state = capacitors();
    let fx = drag_header(&mut state, ColumnKey::PartNumber, Some(p("package")));
    assert!(!fx.save_prefs);
    assert_eq!(columns(&state)[0], ColumnKey::PartNumber);
}

/// The drag is over once released, whatever it did.
#[test]
fn a_release_ends_the_drag() {
    let mut state = capacitors();
    apply(&mut state, M::HeaderDragStarted(p("value")));
    assert!(matches!(
        state.components_panel.table.drag,
        Some(TableDrag::Column { over: None, .. })
    ));
    apply(&mut state, M::DragEnded);
    assert_eq!(state.components_panel.table.drag, None);
    let fx = apply(&mut state, M::DragEnded);
    assert_eq!(fx, TableEffects::default());
}

/// The header's own release and the subscription's both send `DragEnded`:
/// a tap sorts once, and the second release changes nothing.
#[test]
fn a_header_tap_sorts_once_when_the_release_arrives_twice() {
    let mut state = capacitors();
    apply(&mut state, M::HeaderDragStarted(p("value")));
    let first = apply(&mut state, M::DragEnded);
    assert!(first.save_prefs);
    let sort = state.components_panel.table.cache.setup.sort.clone();
    assert_eq!(sort, [SortKey::ascending(p("value"))]);
    let second = apply(&mut state, M::DragEnded);
    assert_eq!(second, TableEffects::default());
    assert_eq!(state.components_panel.table.drag, None);
    assert_eq!(state.components_panel.table.cache.setup.sort, sort);
}

/// A chip dropped on a later chip takes its place, the other moving up.
#[test]
fn a_chip_dragged_later_takes_the_place_of_the_chip_it_is_dropped_on() {
    let mut state = capacitors();
    apply(&mut state, M::GroupAdded(p("voltage_max")));
    let start = groups(&state);
    assert_eq!(start.len(), 3);
    let fx = drag_chip(&mut state, 0, Some(2));
    assert!(fx.save_prefs);
    assert_eq!(
        groups(&state),
        [start[1].clone(), start[2].clone(), start[0].clone()]
    );
}

/// A chip dropped on an earlier chip takes its place, the others moving down.
#[test]
fn a_chip_dragged_earlier_takes_the_place_of_the_chip_it_is_dropped_on() {
    let mut state = capacitors();
    apply(&mut state, M::GroupAdded(p("voltage_max")));
    let start = groups(&state);
    drag_chip(&mut state, 2, Some(0));
    assert_eq!(
        groups(&state),
        [start[2].clone(), start[0].clone(), start[1].clone()]
    );
}

/// The reordered levels are saved with the setup, and a chip released in
/// place changes nothing.
#[test]
fn reordered_groups_are_saved_and_a_chip_released_in_place_is_not_a_move() {
    let mut state = capacitors();
    let start = groups(&state);
    let fx = drag_chip(&mut state, 0, None);
    assert!(!fx.save_prefs);
    assert_eq!(groups(&state), start);
    drag_chip(&mut state, 0, Some(1));
    let saved = state
        .components_panel
        .table
        .prefs()
        .setups
        .get("capacitor")
        .cloned()
        .expect("saved");
    let saved: Vec<_> = saved.group.iter().map(|k| k.column.clone()).collect();
    assert_eq!(saved, groups(&state));
    assert_ne!(saved, start);
}
