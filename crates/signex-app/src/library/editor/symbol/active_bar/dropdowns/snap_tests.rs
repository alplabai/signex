//! #3506 (Caner 2026-12-07, mockup row #226): the Snap menu's four rows are
//! checked toggles, all on in a new editor, with the session caption under
//! them. A toggle is editor session state: no undo step, no edit, and the
//! menu stays open. Read in Graphite Light and Dark.

use std::path::PathBuf;

use signex_library::{Symbol, SymbolFile};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::app::SymbolDocument;
use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;

const TAB: &str = "t.snxsym";
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: iced::Size = iced::Size::new(1200.0, 800.0);
const LABELS: [&str; 4] = ["Pin Tips", "Line Endpoints", "Arc Centres", "Text Origins"];
const CAPTION: &str = "For this session only; a new session starts with all four on.";

fn new_editor() -> SymbolDocument {
    let mut editor = SymbolDocument::new(
        PathBuf::from(TAB),
        SymbolFile::from_symbol(Symbol::empty("T")),
    );
    editor.gui.active_bar_menu = Some(SymActiveBarMenu::Snap);
    editor
}

/// The Snap menu the editor's dropdown overlay shows.
fn snap_menu(editor: &SymbolDocument, tid: ThemeId) -> Vec<DropdownEntry<LibraryMessage>> {
    entries(
        SymActiveBarMenu::Snap,
        MenuState {
            selection_filter: editor.gui.selection_filter,
            snap_targets: editor.gui.snap_targets,
            active_tool: editor.gui.tool,
            pin_type: editor.gui.pin_type,
            facts: SelectionFacts::of(editor.primitive(), &editor.gui.selected, editor.view()),
        },
        editor.path.clone(),
        tid,
        &theme_tokens(tid),
        &I18n::en_us(),
    )
}

/// The rows of `entries`, in order.
fn rows(entries: &[DropdownEntry<LibraryMessage>]) -> Vec<&DropdownItem<LibraryMessage>> {
    entries
        .iter()
        .filter_map(|e| match e {
            DropdownEntry::Item(item) => Some(item),
            _ => None,
        })
        .collect()
}

/// The labels of the checked rows of `entries`. Mockup row #226 draws the
/// check in a leading column: every row reserves it, none draws the
/// trailing check.
fn checked(entries: &[DropdownEntry<LibraryMessage>]) -> Vec<String> {
    let rows = rows(entries);
    for item in &rows {
        assert!(
            item.lead_check.is_some(),
            "{} has the check column",
            item.label
        );
        assert!(!item.checked, "{} draws no trailing check", item.label);
    }
    rows.into_iter()
        .filter(|item| item.lead_check == Some(true))
        .map(|item| item.label.clone())
        .collect()
}

/// The message the row labelled `label` sends, and the tab it names.
fn row_event(entries: &[DropdownEntry<LibraryMessage>], label: &str) -> (PathBuf, SymbolEditorMsg) {
    let item = rows(entries)
        .into_iter()
        .find(|item| item.label == label)
        .unwrap_or_else(|| panic!("no row {label:?}"));
    match item.on_press.clone() {
        Some(LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: PrimitiveEdit::Symbol(msg),
        }) => (path, msg),
        other => panic!("{label:?} sends {other:?}"),
    }
}

/// Mockup row #226: a "Snap targets" header over the four rows in the
/// drawn order, each a live toggle of its own target routed to this tab
/// (#596: the rows once routed an empty path), then a divider and the
/// session caption. A new editor shows all four checked.
#[test]
fn the_snap_menu_lists_the_four_targets_checked_under_its_header() {
    let editor = new_editor();
    for tid in THEMES {
        let entries = snap_menu(&editor, tid);
        assert!(
            matches!(&entries[0], DropdownEntry::Header(h) if h == "SNAP TARGETS"),
            "{tid:?}: the header comes first"
        );
        let labels: Vec<String> = rows(&entries)
            .into_iter()
            .map(|i| i.label.clone())
            .collect();
        assert_eq!(labels, LABELS, "{tid:?}");
        assert_eq!(checked(&entries), LABELS, "{tid:?}: all four on by default");
        for (label, kind) in LABELS.into_iter().zip(SymbolSnapKind::ALL) {
            let (path, msg) = row_event(&entries, label);
            assert_eq!(path, PathBuf::from(TAB), "{label} routes the tab path");
            assert!(
                matches!(msg, SymbolEditorMsg::SnapTargetToggled(k) if k == kind),
                "{label} toggles {kind:?}, sends {msg:?}"
            );
        }
        let n = entries.len();
        assert!(
            matches!(entries[n - 2], DropdownEntry::Separator),
            "{tid:?}"
        );
        assert!(
            matches!(entries[n - 1], DropdownEntry::Custom(_)),
            "{tid:?}: the caption closes the menu"
        );
    }
}

/// Each row flips only its own target and shows it; the menu stays open,
/// and no click is an undo step or an edit.
#[test]
fn each_snap_row_toggles_its_target_and_shows_its_checked_state() {
    for (i, label) in LABELS.into_iter().enumerate() {
        let mut editor = new_editor();
        for round in 0..2 {
            let (_, msg) = row_event(&snap_menu(&editor, ThemeId::GraphiteLight), label);
            apply_symbol_primitive_edit(&mut editor, msg);

            let now_on = round == 1;
            let expected: Vec<&str> = LABELS
                .into_iter()
                .enumerate()
                .filter(|&(j, _)| j != i || now_on)
                .map(|(_, l)| l)
                .collect();
            for tid in THEMES {
                assert_eq!(
                    checked(&snap_menu(&editor, tid)),
                    expected,
                    "{tid:?}: {label} after {} clicks",
                    round + 1
                );
            }
            assert_eq!(
                editor.draft.history.undo_len(),
                0,
                "{label} is no undo step"
            );
            assert!(!editor.is_dirty(), "{label} is no edit");
            assert_eq!(
                editor.gui.active_bar_menu,
                Some(SymActiveBarMenu::Snap),
                "the menu stays open"
            );
        }
    }
}

/// Session state only: a new editor starts with all four on, whatever
/// another editor turned off.
#[test]
fn a_new_editor_session_starts_with_all_four_targets_on() {
    let mut first = new_editor();
    for kind in SymbolSnapKind::ALL {
        apply_symbol_primitive_edit(&mut first, SymbolEditorMsg::SnapTargetToggled(kind));
    }
    assert!(checked(&snap_menu(&first, ThemeId::GraphiteLight)).is_empty());

    let second = new_editor();
    assert_eq!(second.gui.snap_targets, SymbolSnapTargets::default());
    for kind in SymbolSnapKind::ALL {
        assert!(second.gui.snap_targets.is_on(kind), "{kind:?} on");
    }
    assert_eq!(checked(&snap_menu(&second, ThemeId::GraphiteDark)), LABELS);
}

/// The Snap menu laid out in Light and Dark, at the width the overlay gives
/// it: the header, the four rows each with its check in the leading
/// column, then the caption
/// under the last row; no two texts on one line overlap.
#[test]
fn the_snap_menu_lays_out_its_rows_over_the_caption_in_both_themes() {
    let size = crate::active_bar::ActiveBarSize::default();
    let mut editor = new_editor();
    for tid in THEMES {
        for line_ends_on in [true, false] {
            if editor.gui.snap_targets.is_on(SymbolSnapKind::LineEnd) != line_ends_on {
                editor.gui.snap_targets.toggle(SymbolSnapKind::LineEnd);
            }
            let tokens = theme_tokens(tid);
            let panel = signex_widgets::active_bar_dropdown::view_sized(
                snap_menu(&editor, tid),
                &tokens,
                Some(size.px(240.0)),
                &size.menu_metrics(),
            );
            // Empty cells (an icon or chevron column) hold no words to overlap.
            let texts: Vec<_> = crate::layout_probe::lay_out_texts(panel, WINDOW)
                .into_iter()
                .filter(|t| !t.text.trim().is_empty())
                .collect();
            let marks = texts.iter().filter(|t| t.text == "\u{2713}").count();
            let expected_marks = if line_ends_on { 4 } else { 3 };
            assert_eq!(marks, expected_marks, "{tid:?}: one check per row on");
            // Mockup row #226: the check leads its row, left of the labels.
            let labels_x = LABELS
                .iter()
                .map(|label| crate::layout_probe::find(&texts, label).bounds.x)
                .fold(f32::INFINITY, f32::min);
            for mark in texts.iter().filter(|t| t.text == "\u{2713}") {
                assert!(
                    mark.bounds.x + mark.bounds.width <= labels_x,
                    "{tid:?}: a check sits in the leading column"
                );
            }

            let header = crate::layout_probe::find(&texts, "SNAP TARGETS").bounds;
            let caption = crate::layout_probe::find(&texts, CAPTION).bounds;
            let mut above = header;
            for label in LABELS {
                let row = crate::layout_probe::find(&texts, label).bounds;
                assert!(
                    row.y >= above.y + above.height - 0.5,
                    "{tid:?}: {label} in order"
                );
                above = row;
            }
            assert!(
                caption.y >= above.y + above.height,
                "{tid:?}: the caption is under the rows"
            );
            for (i, a) in texts.iter().enumerate() {
                for b in &texts[i + 1..] {
                    let same_line = (a.bounds.y - b.bounds.y).abs() < 1.0;
                    let apart = a.bounds.x + a.bounds.width <= b.bounds.x
                        || b.bounds.x + b.bounds.width <= a.bounds.x;
                    assert!(
                        !same_line || apart,
                        "{tid:?}: {} and {} overlap",
                        a.text,
                        b.text
                    );
                }
            }
        }
    }
}
