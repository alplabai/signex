//! #3482: the Move, Select, Align and Text rows of the symbol editor's
//! Active Bar each run a real command through undo, or show greyed with a
//! reason and no action. Rows are read in Graphite Light and Dark.

use std::path::PathBuf;

use signex_library::{Symbol, SymbolFile};
use signex_types::theme::ThemeId;

use super::*;
use crate::app::SymbolDocument;
use crate::library::editor::move_by::MoveByEvent;
use crate::library::editor::symbol::state::add_pin;
use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;

const TAB: &str = "t.snxsym";
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// Three pins off every axis of alignment and of an even spread.
fn editor(selected: Option<SymbolSelection>) -> SymbolDocument {
    let mut sym = Symbol::empty("T");
    for (x, y) in [(1.0, 0.0), (2.0, 2.0), (7.0, 5.0)] {
        let idx = add_pin(&mut sym, x, y, PartView::normal(1));
        sym.pins[idx].position = [x, y];
    }
    let mut editor = SymbolDocument::new(PathBuf::from(TAB), SymbolFile::from_symbol(sym));
    editor.gui.selected = selected;
    editor
}

fn menu_rows(
    menu: SymActiveBarMenu,
    editor: &SymbolDocument,
    tid: ThemeId,
) -> Vec<DropdownEntry<LibraryMessage>> {
    entries(
        menu,
        MenuState {
            selection_filter: editor.gui.selection_filter,
            snap_targets: editor.gui.snap_targets,
            active_tool: editor.gui.tool,
            pin_type: editor.gui.pin_type,
            facts: SelectionFacts::of(editor.primitive(), &editor.gui.selected, editor.view()),
        },
        PathBuf::from(TAB),
        tid,
        &signex_types::theme::theme_tokens(tid),
        &I18n::en_us(),
    )
}

fn row<'a>(
    entries: &'a [DropdownEntry<LibraryMessage>],
    label: &str,
) -> &'a DropdownItem<LibraryMessage> {
    entries
        .iter()
        .find_map(|e| match e {
            DropdownEntry::Item(item) if item.label == label => Some(item),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {label:?}"))
}

/// The message a live row sends.
fn pressed(item: &DropdownItem<LibraryMessage>) -> SymbolEditorMsg {
    match item.on_press.clone() {
        Some(LibraryMessage::PrimitiveEditorEvent {
            msg: PrimitiveEdit::Symbol(msg),
            ..
        }) => msg,
        other => panic!("{:?} sends {other:?}", item.label),
    }
}

fn reason(id: MessageId) -> String {
    t!(&I18n::en_us(), id).into_string()
}

fn assert_greyed(item: &DropdownItem<LibraryMessage>, why: MessageId) {
    assert!(item.disabled, "{} is greyed", item.label);
    assert!(item.on_press.is_none(), "{} does nothing", item.label);
    assert_eq!(item.tooltip, Some(reason(why)), "{} says why", item.label);
}

fn assert_live(item: &DropdownItem<LibraryMessage>) {
    assert!(!item.disabled, "{} is live", item.label);
    assert!(item.on_press.is_some(), "{} has an action", item.label);
    assert!(item.tooltip.is_none(), "{} needs no reason", item.label);
}

/// Run `label` of `menu` on an editor with `selected` and check that it is
/// one undo step that Undo takes back; returns the document after the row.
fn runs_through_undo(
    menu: SymActiveBarMenu,
    label: &str,
    selected: Option<SymbolSelection>,
    tid: ThemeId,
) -> Symbol {
    let mut editor = editor(selected);
    editor.gui.active_bar_menu = Some(menu);
    let before = editor.primitive().clone();
    let msg = pressed(row(&menu_rows(menu, &editor, tid), label));
    apply_symbol_primitive_edit(&mut editor, msg);

    assert_ne!(*editor.primitive(), before, "{label} changed the symbol");
    assert_eq!(editor.draft.history.undo_len(), 1, "{label}: one undo step");
    assert!(editor.is_dirty(), "{label} dirties the document");
    assert!(
        editor.gui.active_bar_menu.is_none(),
        "{label} closes the menu"
    );
    let after = editor.primitive().clone();

    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::Undo);
    assert_eq!(*editor.primitive(), before, "{label}: Undo restores it");
    after
}

#[test]
fn every_align_and_distribute_row_runs_its_command_through_undo() {
    let all = Some(SymbolSelection::All);
    for tid in THEMES {
        for (label, x_or_y) in [
            ("Align Left", [[1.0, 0.0], [1.0, 2.0], [1.0, 5.0]]),
            ("Align Right", [[7.0, 0.0], [7.0, 2.0], [7.0, 5.0]]),
            (
                "Align Horizontal Centers",
                [[4.0, 0.0], [4.0, 2.0], [4.0, 5.0]],
            ),
            (
                "Distribute Horizontally",
                [[1.0, 0.0], [4.0, 2.0], [7.0, 5.0]],
            ),
            ("Align Top", [[1.0, 5.0], [2.0, 5.0], [7.0, 5.0]]),
            ("Align Bottom", [[1.0, 0.0], [2.0, 0.0], [7.0, 0.0]]),
            (
                "Align Vertical Centers",
                [[1.0, 2.5], [2.0, 2.5], [7.0, 2.5]],
            ),
            (
                "Distribute Vertically",
                [[1.0, 0.0], [2.0, 2.5], [7.0, 5.0]],
            ),
        ] {
            let after = runs_through_undo(SymActiveBarMenu::Align, label, all.clone(), tid);
            let got: Vec<[f64; 2]> = after.pins.iter().map(|p| p.position).collect();
            assert_eq!(got, x_or_y, "{tid:?} {label}");
        }
        runs_through_undo(SymActiveBarMenu::Align, "Align To Grid", all.clone(), tid);
    }
}

/// An Align row with every anchor already in place is no edit: the document
/// stays clean, no undo step is recorded and Redo survives.
#[test]
fn an_align_that_moves_nothing_leaves_no_step_and_keeps_redo() {
    for tid in THEMES {
        let mut sym = Symbol::empty("T");
        for (x, y) in [(1.0, 0.0), (1.0, 3.0)] {
            let idx = add_pin(&mut sym, x, y, PartView::normal(1));
            sym.pins[idx].position = [x, y];
        }
        let mut editor = SymbolDocument::new(PathBuf::from(TAB), SymbolFile::from_symbol(sym));
        editor.gui.selected = Some(SymbolSelection::All);
        editor.gui.active_bar_menu = Some(SymActiveBarMenu::Align);
        let spare = editor.snapshot();
        editor.draft.history.redo_steps_mut().push(spare);
        let before = editor.primitive().clone();
        let rows = menu_rows(SymActiveBarMenu::Align, &editor, tid);
        let left = row(&rows, "Align Left");
        assert_live(left);
        apply_symbol_primitive_edit(&mut editor, pressed(left));

        assert_eq!(*editor.primitive(), before, "{tid:?}: nothing moved");
        assert!(!editor.is_dirty(), "{tid:?}: the document stays clean");
        assert!(!editor.draft.history.can_undo(), "{tid:?}: no undo step");
        assert_eq!(editor.draft.history.redo_len(), 1, "{tid:?}: Redo survives");
        assert!(editor.gui.active_bar_menu.is_none(), "{tid:?}");
    }
}

#[test]
fn the_move_menu_transforms_run_through_undo() {
    for tid in THEMES {
        runs_through_undo(
            SymActiveBarMenu::Place,
            "Rotate Selection",
            Some(SymbolSelection::Pin(0)),
            tid,
        );
        runs_through_undo(
            SymActiveBarMenu::Place,
            "Flip Selection",
            Some(SymbolSelection::All),
            tid,
        );
    }
}

#[test]
fn move_selection_by_xy_opens_the_dialog_and_its_move_is_one_undo_step() {
    let mut editor = editor(Some(SymbolSelection::All));
    editor.gui.active_bar_menu = Some(SymActiveBarMenu::Place);
    let before = editor.primitive().clone();
    let msg = pressed(row(
        &menu_rows(SymActiveBarMenu::Place, &editor, ThemeId::GraphiteDark),
        "Move Selection by X, Y…",
    ));
    apply_symbol_primitive_edit(&mut editor, msg);
    assert!(editor.gui.move_by.is_some(), "the row opens the dialog");
    assert!(editor.gui.active_bar_menu.is_none());
    for event in [
        MoveByEvent::XEdited("1.5".into()),
        MoveByEvent::YEdited("-2".into()),
        MoveByEvent::Confirmed,
    ] {
        apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::MoveBy(event));
    }
    assert_eq!(editor.primitive().pins[0].position, [2.5, -2.0]);
    assert_eq!(editor.draft.history.undo_len(), 1);
    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::Undo);
    assert_eq!(*editor.primitive(), before);
}

#[test]
fn the_tool_and_selection_rows_run_their_commands() {
    for tid in THEMES {
        for (menu, label, armed) in [
            (SymActiveBarMenu::Place, "Move", SymbolTool::Select),
            (
                SymActiveBarMenu::Place,
                "Move Selection",
                SymbolTool::Select,
            ),
            (SymActiveBarMenu::Text, "Text Frame", SymbolTool::PlaceText),
            (SymActiveBarMenu::Select, "Inside Area", SymbolTool::Select),
            (SymActiveBarMenu::Select, "Outside Area", SymbolTool::Select),
            (
                SymActiveBarMenu::Select,
                "Touching Rectangle",
                SymbolTool::Select,
            ),
            (
                SymActiveBarMenu::Select,
                "Touching Line",
                SymbolTool::Select,
            ),
            (
                SymActiveBarMenu::Select,
                "Toggle Selection",
                SymbolTool::Select,
            ),
        ] {
            let mut editor = editor(Some(SymbolSelection::All));
            editor.gui.tool = SymbolTool::AddPin;
            let msg = pressed(row(&menu_rows(menu, &editor, tid), label));
            apply_symbol_primitive_edit(&mut editor, msg);
            assert_eq!(editor.gui.tool, armed, "{tid:?} {label}");
            assert!(!editor.draft.history.can_undo(), "{label} edits nothing");
        }
        let mut editor = editor(None);
        editor.gui.active_bar_menu = Some(SymActiveBarMenu::Select);
        let msg = pressed(row(
            &menu_rows(SymActiveBarMenu::Select, &editor, tid),
            "All",
        ));
        apply_symbol_primitive_edit(&mut editor, msg);
        assert_eq!(editor.gui.selected, Some(SymbolSelection::All), "{tid:?}");
        assert!(editor.gui.active_bar_menu.is_none());
    }
}

#[test]
fn rows_that_need_a_selection_are_greyed_with_the_reason_until_there_is_one() {
    for tid in THEMES {
        let none = editor(None);
        let place = menu_rows(SymActiveBarMenu::Place, &none, tid);
        for label in [
            "Move Selection",
            "Move Selection by X, Y…",
            "Flip Selection",
        ] {
            assert_greyed(row(&place, label), ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION);
        }
        assert_greyed(
            row(&place, "Rotate Selection"),
            ids::EDITORS_SYMBOL_BAR_ROTATE_ONE,
        );
        assert_live(row(&place, "Move"));

        let align = menu_rows(SymActiveBarMenu::Align, &none, tid);
        assert_greyed(
            row(&align, "Align To Grid"),
            ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION,
        );
        assert_greyed(row(&align, "Align Left"), ids::EDITORS_SYMBOL_BAR_NEEDS_TWO);
        assert_greyed(
            row(&align, "Distribute Vertically"),
            ids::EDITORS_SYMBOL_BAR_NEEDS_THREE,
        );
    }
}

#[test]
fn a_selection_that_is_too_small_or_too_many_greys_the_rows_it_does_not_fit() {
    let one = editor(Some(SymbolSelection::Pin(0)));
    let place = menu_rows(SymActiveBarMenu::Place, &one, ThemeId::GraphiteLight);
    assert_live(row(&place, "Rotate Selection"));
    assert_live(row(&place, "Flip Selection"));
    let align = menu_rows(SymActiveBarMenu::Align, &one, ThemeId::GraphiteLight);
    assert_live(row(&align, "Align To Grid"));
    assert_greyed(row(&align, "Align Left"), ids::EDITORS_SYMBOL_BAR_NEEDS_TWO);

    let two = editor(Some(SymbolSelection::Multiple {
        pin_indices: vec![0, 1],
        graphic_indices: Vec::new(),
    }));
    let place = menu_rows(SymActiveBarMenu::Place, &two, ThemeId::GraphiteDark);
    assert_greyed(
        row(&place, "Rotate Selection"),
        ids::EDITORS_SYMBOL_BAR_ROTATE_ONE,
    );
    let align = menu_rows(SymActiveBarMenu::Align, &two, ThemeId::GraphiteDark);
    assert_live(row(&align, "Align Left"));
    assert_greyed(
        row(&align, "Distribute Horizontally"),
        ids::EDITORS_SYMBOL_BAR_NEEDS_THREE,
    );

    let all = editor(Some(SymbolSelection::All));
    let align = menu_rows(SymActiveBarMenu::Align, &all, ThemeId::GraphiteDark);
    assert_live(row(&align, "Distribute Horizontally"));
}

#[test]
fn the_rows_with_no_symbol_equivalent_are_greyed_with_a_reason_whatever_is_selected() {
    for tid in THEMES {
        for selected in [None, Some(SymbolSelection::All)] {
            let editor = editor(selected);
            let place = menu_rows(SymActiveBarMenu::Place, &editor, tid);
            assert_greyed(row(&place, "Drag"), ids::EDITORS_SYMBOL_BAR_DRAG_IS_MOVE);
            let select = menu_rows(SymActiveBarMenu::Select, &editor, tid);
            for (label, why) in [
                ("Select overlapped", ids::EDITORS_SYMBOL_BAR_UNAVAILABLE),
                ("Select next", ids::EDITORS_SYMBOL_BAR_UNAVAILABLE),
                ("Lasso Select", ids::EDITORS_SYMBOL_BAR_UNAVAILABLE),
            ] {
                assert_greyed(row(&select, label), why);
            }
            for label in [
                "Inside Area",
                "Outside Area",
                "Touching Rectangle",
                "Touching Line",
                "Toggle Selection",
                "All",
            ] {
                assert_live(row(&select, label));
            }
            let align = menu_rows(SymActiveBarMenu::Align, &editor, tid);
            assert_greyed(row(&align, "Align…"), ids::EDITORS_SYMBOL_BAR_UNAVAILABLE);
        }
    }
}

#[test]
fn a_greyed_row_keeps_its_glyph_where_it_had_one() {
    for tid in THEMES {
        let editor = editor(None);
        let place = menu_rows(SymActiveBarMenu::Place, &editor, tid);
        assert_eq!(row(&place, "Drag").icon, Some(ic::icon_dd_drag(tid)));
        assert_eq!(
            row(&place, "Flip Selection").icon,
            Some(ic::icon_dd_flip_x(tid))
        );
    }
}
