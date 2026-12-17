//! #3470, mockup row 197: a sheet's status bar says how many notebook
//! blocks name the one selected part, and while the badges show, how many
//! parts and nets of the sheet carry one.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::schematic::{
    HAlign, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, VAlign,
};

use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::schematic_runtime::notebook_badges::NotebookBadges;

const DIR: &str = "/w/notebook-status";
const R7: u128 = 0x0347_0007;
const C9: u128 = 0x0347_0009;

/// Three blocks name R7, one names the net +3V3; C9 has none.
const NOTEBOOK: &str = "#annotation(kind: \"calculation\", title: \"Output voltage\")[#component(\"R7\")]\n\
#annotation(kind: \"issue\", status: \"open\", title: \"Worst case\")[#pin(\"R7\", \"1\")]\n\
#annotation(kind: \"note\", title: \"Rail\")[#component(\"R7\") on #net(\"+3V3\")]\n";

fn symbol(id: u128, reference: &str, x: f64) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::from_u128(id),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(x, 40.0),
        ..Default::default()
    }
}

fn label(text: &str, x: f64) -> Label {
    Label {
        uuid: uuid::Uuid::now_v7(),
        text: text.into(),
        position: Point::new(x, 60.0),
        rotation: 0.0,
        label_type: LabelType::Net,
        shape: String::new(),
        font_size: 1.27,
        font_family: None,
        justify: HAlign::Left,
        justify_v: VAlign::Bottom,
        unknown_columns: Default::default(),
        locked: false,
    }
}

/// The sheet with R7, C9 and two +3V3 labels open in the main window, the
/// project's notebook read with its badges on.
fn app() -> (Signex, iced::window::Id) {
    let mut app = app_workspace(DIR, &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = PathBuf::from(DIR).join("a.snxsch");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![symbol(R7, "R7", 50.0), symbol(C9, "C9", 80.0)],
        labels: vec![label("+3V3", 50.0), label("+3V3", 90.0)],
        ..Default::default()
    };
    add_sheet_with(&mut app, &path, sheet);
    let (blocks, problems) = signex_notebook::scan(NOTEBOOK);
    assert!(problems.is_empty(), "{problems:?}");
    let badges = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
    let state = &mut app.ui_state.annotations;
    state.target = Some((id, PathBuf::from(DIR)));
    state.badge_marks = Arc::new(NotebookBadges::from_badges(&badges));
    state.badges = Arc::new(badges);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    (app, window)
}

fn select(app: &mut Signex, id: u128) {
    app.interaction_state.canvas.selected = vec![SelectedItem::new(
        uuid::Uuid::from_u128(id),
        SelectedKind::Symbol,
    )];
}

/// The bar's texts, without Fluent's isolation marks.
fn bar_texts(app: &Signex, window: iced::window::Id) -> Vec<String> {
    crate::layout_probe::lay_out_texts(app.view_status_bar(window), iced::Size::new(1800.0, 40.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

const SUMMARY: &str = "Notebook badges on · 1 part and 1 net carry notes on this sheet";
const SELECTED_R7: &str = "Selected R7 · 3 notebook blocks";

#[test]
fn the_bar_counts_the_selected_parts_blocks_and_the_sheets_badges() {
    let (mut app, window) = app();
    select(&mut app, R7);
    let texts = bar_texts(&app, window);
    for expected in [SELECTED_R7, SUMMARY] {
        assert!(
            texts.iter().any(|t| t == expected),
            "no {expected:?}: {texts:?}"
        );
    }
}

#[test]
fn a_part_the_notebook_does_not_name_leaves_only_the_summary() {
    let (mut app, window) = app();
    select(&mut app, C9);
    let texts = bar_texts(&app, window);
    assert!(texts.iter().any(|t| t == SUMMARY), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.contains("notebook block")),
        "{texts:?}"
    );
}

#[test]
fn hidden_badges_leave_the_summary_out() {
    let (mut app, window) = app();
    app.ui_state.annotations.badges_hidden = true;
    select(&mut app, R7);
    let texts = bar_texts(&app, window);
    assert!(texts.iter().any(|t| t == SELECTED_R7), "{texts:?}");
    assert!(!texts.iter().any(|t| t == SUMMARY), "{texts:?}");

    app.interaction_state.canvas.selected.clear();
    assert!(app.status_notebook(window).is_none(), "nothing to say");
}

/// A read project with no notebook has no badges: its sheets' bars carry
/// no "0 parts and 0 nets" summary.
#[test]
fn a_project_with_no_notebook_has_no_summary() {
    let (mut app, window) = app();
    let state = &mut app.ui_state.annotations;
    state.badges = Arc::default();
    state.badge_marks = Arc::default();
    assert!(app.status_notebook(window).is_none());
    let texts = bar_texts(&app, window);
    assert!(
        !texts.iter().any(|t| t.contains("Notebook badges on")),
        "{texts:?}"
    );
}

/// A sheet none of whose parts or nets carry a badge has no summary.
#[test]
fn a_sheet_with_no_badged_part_or_net_has_no_summary() {
    let (mut app, window) = app();
    let (blocks, _) = signex_notebook::scan(
        "#annotation(kind: \"note\", title: \"Elsewhere\")[#component(\"U1\")]\n",
    );
    let badges = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
    let state = &mut app.ui_state.annotations;
    state.badge_marks = Arc::new(NotebookBadges::from_badges(&badges));
    state.badges = Arc::new(badges);
    assert!(app.status_notebook(window).is_none());
}

/// The badges are of the project the notebook read was for: a sheet of
/// another project says nothing, even with a part of the same designator
/// selected.
#[test]
fn a_sheet_of_another_project_says_nothing() {
    let (mut app, window) = app();
    let other = crate::app::ProjectId::test_id(9_999);
    app.ui_state.annotations.target = Some((other, PathBuf::from("/w/other")));
    select(&mut app, R7);
    assert!(app.status_notebook(window).is_none());
}
