//! #3401 (mockup row 205): a missing font's notice offers Locate font
//! files..., Replace with another font... and Show texts on its sheet; the
//! texts drawn in a stand-in are marked on the canvas and name the family
//! on hover.

use std::path::{Path, PathBuf};

use signex_engine::font_uses::texts_asking_for;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::*;
use crate::app::command::queries::tests::{SHEET, app_with, path};
use crate::canvas_marks::MarkKind;
use crate::test_scope::OwnLines;

/// A family no machine has.
const GHOST: &str = "Ghost Sans 3401";

/// An app with one sheet open whose default font is [`GHOST`], so every
/// text on it is drawn in the stand-in; the installed-font scan has landed.
fn ghost_app(name: &str) -> (Signex, PathBuf) {
    crate::fonts::catalog::install(crate::fonts::catalog::FontCatalog::from_families([
        "Fira Mono",
    ]));
    let mut app = app_with(&[(name, SHEET)]);
    let set = signex_engine::Command::SetDocumentFontFamily {
        font_family: Some(GHOST.to_string()),
    };
    assert!(app.apply_engine_command(set, true, true));
    (app, path(name))
}

fn ghost_texts(app: &Signex, sheet: &Path) -> Vec<SelectedItem> {
    let engine = &app.document_state.engines[sheet];
    texts_asking_for(engine.document(), GHOST)
        .into_iter()
        .map(|text| text.item)
        .collect()
}

#[test]
fn the_notice_carries_its_sheet_and_family_for_its_actions() {
    let caught = OwnLines::begin();
    let (mut app, sheet) = ghost_app("notice-3401.snxsch");
    app.report_missing_fonts(&sheet);
    // Caner (2026-12-02), #3401 Q6: the text counts sheets and names none,
    // so the notice is found by the sheet its actions act on.
    let entry = caught
        .lines()
        .into_iter()
        .rev()
        .find(|entry| {
            matches!(&entry.link, Some(crate::diagnostics::MessageLink::MissingFont {
                document, ..
            }) if *document == sheet)
        })
        .expect("the notice");
    assert_eq!(
        entry.link,
        Some(crate::diagnostics::MessageLink::MissingFont {
            document: sheet,
            family: GHOST.to_string(),
        })
    );
    let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        text.starts_with(&format!("Font “{GHOST}” is missing")),
        "{text}"
    );
    assert!(
        text.contains("texts on 1 sheet are drawn with Iosevka"),
        "a sheet in no project is its own scope: {text}"
    );
}

#[test]
fn show_texts_selects_every_text_that_asks_for_the_family() {
    let (mut app, sheet) = ghost_app("show-3401.snxsch");
    let expected = ghost_texts(&app, &sheet);
    assert!(expected.len() > 2, "labels, a note, fields: {expected:?}");

    let _ = app.act_on_missing_font(&sheet, &GHOST.to_lowercase(), &MissingFontAction::ShowTexts);

    let selected = &app.interaction_state.active_canvas().selected;
    assert_eq!(selected.len(), expected.len(), "{selected:?}");
    assert!(expected.iter().all(|item| selected.contains(item)));
    assert!(selected.iter().any(|item| item.kind == SelectedKind::Label));
}

#[test]
fn replace_rewrites_the_family_on_the_sheet_as_one_undo_step() {
    let (mut app, sheet) = ghost_app("replace-3401.snxsch");
    // `undo_position` counts the steps; `undo_depth` is the history's cap.
    let steps = app.document_state.engines[&sheet].undo_position();

    let replace = MissingFontAction::Replace {
        with: "Roboto".to_string(),
    };
    let _ = app.act_on_missing_font(&sheet, GHOST, &replace);

    let engine = &app.document_state.engines[&sheet];
    assert_eq!(engine.document().font_family.as_deref(), Some("Roboto"));
    assert!(texts_asking_for(engine.document(), GHOST).is_empty());
    assert_eq!(engine.undo_position(), steps + 1, "one undo step");
}

#[test]
fn an_action_on_a_sheet_that_is_not_open_changes_nothing() {
    let (mut app, sheet) = ghost_app("open-3401.snxsch");
    let gone = path("closed-3401.snxsch");
    let replace = MissingFontAction::Replace {
        with: "Roboto".to_string(),
    };
    let _ = app.act_on_missing_font(&gone, GHOST, &replace);
    let _ = app.act_on_missing_font(&gone, GHOST, &MissingFontAction::ShowTexts);

    let engine = &app.document_state.engines[&sheet];
    assert_eq!(engine.document().font_family.as_deref(), Some(GHOST));
    assert!(app.interaction_state.active_canvas().selected.is_empty());
}

#[test]
fn a_text_in_a_stand_in_names_its_family_and_other_objects_name_none() {
    let (app, sheet) = ghost_app("hover-3401.snxsch");
    let label = app.document_state.engines[&sheet].document().labels[0].uuid;
    let wire = app.document_state.engines[&sheet].document().wires[0].uuid;

    let on_label = app.substituted_family_of(SelectedItem::new(label, SelectedKind::Label));
    assert_eq!(on_label.as_deref(), Some(GHOST));
    let on_wire = app.substituted_family_of(SelectedItem::new(wire, SelectedKind::Wire));
    assert_eq!(on_wire, None);
}

#[test]
fn every_text_in_a_stand_in_is_outlined_and_the_first_names_the_family() {
    let (app, sheet) = ghost_app("marks-3401.snxsch");
    let texts = ghost_texts(&app, &sheet);
    let marks = app.substituted_font_marks(&sheet);

    let outlines = (marks.iter())
        .filter(|mark| mark.kind == MarkKind::DashedOutline)
        .count();
    assert_eq!(outlines, texts.len());
    let badges: Vec<&MarkKind> = (marks.iter())
        .map(|mark| &mark.kind)
        .filter(|kind| matches!(kind, MarkKind::Badge(_)))
        .collect();
    let [MarkKind::Badge(words)] = badges.as_slice() else {
        panic!("one badge per family: {badges:?}");
    };
    assert!(words.contains(GHOST), "{words}");
    assert!(words.contains("Iosevka"), "{words}");
}

/// The marks are read on every view: the sheet's texts are walked in
/// `update` once per change, never per view (#3739).
#[test]
fn the_stand_in_texts_are_walked_once_per_change_not_per_view() {
    let (mut app, sheet) = ghost_app("walks-3739.snxsch");
    let _ = app.update(crate::app::Message::noop());
    let walks = &crate::app::stand_in_texts::STAND_IN_WALKS;
    walks.with(|n| n.set(0));
    let first = app.substituted_font_marks(&sheet);
    let again = app.substituted_font_marks(&sheet);
    assert!(!first.is_empty(), "the ghost texts are marked");
    assert_eq!(first, again);
    assert_eq!(walks.with(std::cell::Cell::get), 0, "no walk per view");

    let other = "Other Ghost 3739";
    let set = signex_engine::Command::SetDocumentFontFamily {
        font_family: Some(other.to_string()),
    };
    assert!(app.apply_engine_command(set, true, true));
    let _ = app.update(crate::app::Message::noop());
    let marks = app.substituted_font_marks(&sheet);
    let _ = app.substituted_font_marks(&sheet);
    assert_eq!(walks.with(std::cell::Cell::get), 1, "one walk for the edit");
    let named = (marks.iter())
        .any(|mark| matches!(&mark.kind, MarkKind::Badge(words) if words.contains(other)));
    assert!(named, "the edit is marked: {marks:?}");
}
