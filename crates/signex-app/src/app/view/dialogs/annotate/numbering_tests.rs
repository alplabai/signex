//! Mockup row 217 (#3159): the Annotate dialog's Page Numbering choice sets
//! the project's numbering scheme as one General undo step, and each option
//! shows what it gives.

use signex_types::designator::NumberingScheme;

use super::{example_designators, example_page};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{AnnotateMsg, Message, Signex};
use crate::layout_probe::lay_out_texts;

fn pick(app: &mut Signex, scheme: NumberingScheme) {
    let _ = app.update(Message::Annotate(AnnotateMsg::NumberingPicked(scheme)));
}

fn project_app() -> Signex {
    let dir = std::env::temp_dir().join(format!("signex-annot-num-{}", uuid::Uuid::now_v7()));
    app_workspace(&dir.to_string_lossy(), &["top.snxsch", "power.snxsch"])
}

fn scheme_of(app: &Signex) -> NumberingScheme {
    app.document_state.projects[0].data.annotate_numbering()
}

#[test]
fn the_example_page_comes_from_the_active_start_else_the_sample_page() {
    assert_eq!(example_page(NumberingScheme::PageHundreds, Some(201)), 2);
    assert_eq!(example_page(NumberingScheme::PageThousands, Some(3001)), 3);
    assert_eq!(example_page(NumberingScheme::Continuous, Some(1)), 2);
    assert_eq!(example_page(NumberingScheme::PageHundreds, None), 2);
    assert_eq!(example_designators(201), "R201, C201, U201");
}

#[test]
fn a_pick_sets_the_project_scheme_as_one_undo_step_each() {
    let mut app = project_app();
    let id = app.document_state.projects[0].id;
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
    pick(&mut app, NumberingScheme::PageHundreds);
    assert_eq!(scheme_of(&app), NumberingScheme::PageHundreds);
    pick(&mut app, NumberingScheme::PageThousands);
    assert_eq!(scheme_of(&app), NumberingScheme::PageThousands);
    // Picking the scheme already set adds no step.
    pick(&mut app, NumberingScheme::PageThousands);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::PageHundreds);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
    assert!(!app.step_project_tab_history(id, true));
    // Continuous again is stored as no key, as the command stores it.
    pick(&mut app, NumberingScheme::PageHundreds);
    pick(&mut app, NumberingScheme::Continuous);
    assert_eq!(app.document_state.projects[0].data.annotation, None);
}

#[test]
fn a_pick_on_a_sheet_in_no_project_changes_nothing() {
    let (mut app, _boot) = Signex::new();
    assert!(app.document_state.projects.is_empty());
    pick(&mut app, NumberingScheme::PageHundreds);
    assert!(app.document_state.projects.is_empty());
}

#[test]
fn the_dialog_lists_every_scheme_with_its_result() {
    let mut app = project_app();
    app.ui_state.window_size = (1100.0, 760.0);
    let texts: Vec<String> =
        lay_out_texts(app.view_annotate_dialog(), iced::Size::new(1100.0, 760.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    for want in [
        "PAGE NUMBERING",
        "Continuous",
        "R1, R2, R3 …",
        "Per sheet, in 100s",
        "sheet 2 → R201",
        "Per sheet, in 1000s",
        "sheet 2 → R2001",
    ] {
        assert!(
            texts.iter().any(|t| t == want),
            "no {want:?} in the dialog: {texts:#?}"
        );
    }
}

/// #3458 (mockup row 217): the fourth option, Custom prefix per sheet, with
/// its result beside it.
#[test]
fn the_dialog_offers_the_custom_prefix_per_sheet_scheme() {
    let mut app = project_app();
    app.ui_state.window_size = (1100.0, 760.0);
    let texts: Vec<String> =
        lay_out_texts(app.view_annotate_dialog(), iced::Size::new(1100.0, 760.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    for want in ["Custom prefix per sheet", "PWR_R1"] {
        assert!(
            texts.iter().any(|t| t == want),
            "no {want:?} in the dialog: {texts:#?}"
        );
    }
}

/// #3458: picking the fourth scheme stores `sheet_prefix`, one undo step
/// like the others.
#[test]
fn a_pick_of_the_custom_prefix_scheme_is_one_undo_step() {
    let mut app = project_app();
    let id = app.document_state.projects[0].id;
    pick(&mut app, NumberingScheme::SheetPrefix);
    assert_eq!(scheme_of(&app), NumberingScheme::SheetPrefix);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
}
