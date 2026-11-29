//! Keyboard navigation of the table: the highlight over group lines and
//! part rows (mockup row 52, #3199).

use super::nav::{NavKey, NavOutcome, scroll_to_show};
use super::test_fixture::{key_of, parts, show};
use super::{TableLine, body};
use crate::library::messages::ComponentsTableMsg as M;
use crate::library::state::LibraryState;

/// Capacitors grouped by package then value, every group open.
fn open_capacitors() -> LibraryState {
    let mut state = parts();
    show(&mut state, "capacitor");
    let _ = state.components_panel.table.apply(M::ExpandAllPressed);
    state.sync_view_caches();
    state
}

/// Press `key` and carry the outcome out as the dispatcher does, without
/// the details read.
fn press(state: &mut LibraryState, key: NavKey) -> NavOutcome {
    let panel = &state.components_panel;
    let outcome = panel.table.navigate(panel.selected.as_ref(), key);
    let panel = &mut state.components_panel;
    match &outcome {
        NavOutcome::Stay => {}
        NavOutcome::HighlightGroup(path) => panel.table.cursor = Some(path.clone()),
        NavOutcome::SelectPart(key) => {
            panel.table.cursor = None;
            panel.selected = Some(key.clone());
        }
        NavOutcome::ToggleGroup(path) => {
            let _ = panel.table.apply(M::GroupToggled(path.clone()));
            state.sync_view_caches();
        }
    }
    outcome
}

fn at(state: &LibraryState) -> Option<usize> {
    let panel = &state.components_panel;
    panel.table.highlighted_line(panel.selected.as_ref())
}

fn line_count(state: &LibraryState) -> usize {
    state.components_panel.table.cache.lines.len()
}

/// Down starts at the first line, visits every line once and stops at the
/// last.
#[test]
fn down_walks_every_line_in_order_and_stops_at_the_end() {
    let mut state = open_capacitors();
    let total = line_count(&state);
    assert!(total > 4);
    for want in 0..total {
        press(&mut state, NavKey::Down);
        assert_eq!(at(&state), Some(want));
    }
    assert_eq!(press(&mut state, NavKey::Down), NavOutcome::Stay);
    assert_eq!(at(&state), Some(total - 1));
}

/// Up walks back, and stops at the first line.
#[test]
fn up_walks_back_and_stops_at_the_top() {
    let mut state = open_capacitors();
    let total = line_count(&state);
    for _ in 0..total {
        press(&mut state, NavKey::Down);
    }
    press(&mut state, NavKey::Up);
    assert_eq!(at(&state), Some(total - 2));
    for _ in 0..total {
        press(&mut state, NavKey::Up);
    }
    assert_eq!(at(&state), Some(0));
    assert_eq!(press(&mut state, NavKey::Up), NavOutcome::Stay);
}

/// A part row is selected when the highlight reaches it; a group line is
/// not a selection.
#[test]
fn the_highlight_selects_parts_and_only_highlights_groups() {
    let mut state = open_capacitors();
    let lines = state.components_panel.table.cache.lines.clone();
    for (i, line) in lines.iter().enumerate() {
        let outcome = press(&mut state, NavKey::Down);
        match line {
            TableLine::Group { .. } => assert!(matches!(outcome, NavOutcome::HighlightGroup(_))),
            TableLine::Row { .. } => assert!(matches!(outcome, NavOutcome::SelectPart(_))),
        }
        assert_eq!(at(&state), Some(i));
    }
}

/// Right opens a closed group; on an open one it steps to the next line.
/// Left closes an open group.
#[test]
fn right_opens_a_closed_group_and_left_closes_an_open_one() {
    let mut state = parts();
    show(&mut state, "capacitor");
    press(&mut state, NavKey::Down);
    let Some(TableLine::Group {
        path, open: false, ..
    }) = state.components_panel.table.cache.lines.first().cloned()
    else {
        panic!("a closed first group");
    };
    assert_eq!(
        press(&mut state, NavKey::Right),
        NavOutcome::ToggleGroup(path.clone())
    );
    assert!(state.components_panel.table.is_open(&path));
    assert_eq!(at(&state), Some(0), "the highlight stays on the group");
    press(&mut state, NavKey::Right);
    assert_eq!(at(&state), Some(1));
    press(&mut state, NavKey::Up);
    assert_eq!(
        press(&mut state, NavKey::Left),
        NavOutcome::ToggleGroup(path.clone())
    );
    assert!(!state.components_panel.table.is_open(&path));
}

/// Left on a part, or on a closed inner group, goes to the group above it.
#[test]
fn left_on_a_part_goes_to_the_group_it_is_in() {
    let mut state = open_capacitors();
    let lines = state.components_panel.table.cache.lines.clone();
    let first_row = lines
        .iter()
        .position(|l| matches!(l, TableLine::Row { .. }))
        .expect("a part row");
    for _ in 0..=first_row {
        press(&mut state, NavKey::Down);
    }
    let Some(TableLine::Group { path, .. }) = lines.get(first_row - 1) else {
        panic!("a group line right above the first part");
    };
    assert_eq!(
        press(&mut state, NavKey::Left),
        NavOutcome::HighlightGroup(path.clone())
    );
    assert_eq!(at(&state), Some(first_row - 1));
}

/// Left and Right do nothing on a part row's level or with no highlight.
#[test]
fn left_and_right_do_nothing_without_a_highlight_and_right_on_a_part() {
    let mut state = open_capacitors();
    assert_eq!(press(&mut state, NavKey::Left), NavOutcome::Stay);
    assert_eq!(press(&mut state, NavKey::Right), NavOutcome::Stay);
    let first_row = state
        .components_panel
        .table
        .cache
        .lines
        .iter()
        .position(|l| matches!(l, TableLine::Row { .. }))
        .expect("a part row");
    for _ in 0..=first_row {
        press(&mut state, NavKey::Down);
    }
    assert_eq!(press(&mut state, NavKey::Right), NavOutcome::Stay);
}

/// A cursor on a group the search then removes is dropped, so the selected
/// part's row is the highlight and takes the selected tint again.
#[test]
fn a_cursor_on_a_vanished_group_gives_the_highlight_back_to_the_selected_part() {
    let mut state = open_capacitors();
    press(&mut state, NavKey::Down);
    assert!(state.components_panel.table.cursor.is_some(), "on a group");
    state.components_panel.selected = Some(key_of(&state, "C3"));
    state.components_panel.filter = "C3".into();
    state.sync_view_caches();
    assert_eq!(state.components_panel.table.cursor, None);
    let row = at(&state).expect("the selected part's row is highlighted");
    assert!(matches!(
        state.components_panel.table.cache.lines[row],
        TableLine::Row { .. }
    ));
}

/// A click on a group line toggles it and leaves the keyboard highlight
/// alone, so a selected part keeps its tint; only the arrows move it.
#[test]
fn clicking_a_group_line_leaves_the_highlight_alone() {
    let mut state = open_capacitors();
    let Some(TableLine::Group { path, .. }) =
        state.components_panel.table.cache.lines.first().cloned()
    else {
        panic!("a group line first");
    };
    let before = state.components_panel.table.open_generation;
    let _ = state.components_panel.table.apply(M::GroupToggled(path));
    assert_eq!(state.components_panel.table.cursor, None);
    assert_ne!(
        state.components_panel.table.open_generation, before,
        "toggled"
    );
}

/// The body scrolls only as far as the highlighted line needs.
#[test]
fn the_body_scrolls_to_keep_the_highlight_in_view() {
    let h = body::line_height(false);
    assert_eq!(scroll_to_show(2, 0.0, 10.0 * h, false), None);
    assert_eq!(scroll_to_show(12, 0.0, 10.0 * h, false), Some(3.0 * h));
    assert_eq!(scroll_to_show(1, 5.0 * h, 10.0 * h, false), Some(h));
}
