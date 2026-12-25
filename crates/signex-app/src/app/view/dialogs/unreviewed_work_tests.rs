//! The extension stage as drawn (#3897): the Exit and Close Project
//! confirms list each reason beside its extension's name, in place of the
//! unsaved list, with Close anyway at the left and Cancel and Review at the
//! right; each button answers with its own choice.

use std::path::PathBuf;

use crate::app::contracts::{Message, ProjectMsg};
use crate::app::{ProjectCloseChoice, Signex};
use crate::extension::close_check::{CloseTarget, hold_for_unreviewed_work};
use crate::extension::close_check_tests::{Answer, HOLDER, REASON, holder};
use crate::layout_probe::{find, lay_out_texts, messages_on_click};

const WINDOW: iced::Size = iced::Size::new(500.0, 600.0);

/// The Exit confirm with one unsaved file, open on a holder's reason.
fn quitting() -> Signex {
    let (app, _boot) = Signex::new();
    let (host, _log) = holder(Answer::Holds);
    let mut app = app.with_extensions(host);
    app.ui_state.window_size = (1400.0, 900.0);
    app.ui_state.app_quit_confirm = Some(crate::app::AppQuitConfirmState {
        dirty_paths: vec![PathBuf::from("/x/loose.snxsch")],
        dirty_rows: Vec::new(),
        keymap_draft: false,
    });
    assert!(hold_for_unreviewed_work(&mut app, CloseTarget::App));
    app
}

fn plain_texts(app: &Signex) -> Vec<String> {
    lay_out_texts(app.view_app_quit_confirm_body(), WINDOW)
        .iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_exit_confirm_lists_the_reason_beside_the_extension_first() {
    let app = quitting();
    let plain = plain_texts(&app);
    let has = |needle: &str| plain.iter().any(|t| t == needle);
    assert!(has(REASON) && has(HOLDER), "{plain:#?}");
    assert!(
        has("An extension holds work you have not reviewed."),
        "{plain:#?}"
    );
    assert!(
        !has("loose.snxsch"),
        "the unsaved list comes next: {plain:#?}"
    );
    assert!(!has("Save All") && !has("Discard All"), "{plain:#?}");
}

#[test]
fn close_anyway_leads_the_footer_and_review_ends_it() {
    let app = quitting();
    let texts = lay_out_texts(app.view_app_quit_confirm_body(), WINDOW);
    let close_anyway = find(&texts, "Close anyway").bounds;
    let cancel = find(&texts, "Cancel").bounds;
    let review = find(&texts, "Review").bounds;
    assert!(close_anyway.x < cancel.x && cancel.x < review.x);
}

#[test]
fn each_button_of_the_stage_answers_with_its_choice() {
    let choice = |label: &str| {
        let app = quitting();
        let messages = messages_on_click(app.view_app_quit_confirm_body(), WINDOW, label);
        match messages.as_slice() {
            [Message::Project(ProjectMsg::AppQuitConfirm(choice))] => *choice,
            other => panic!("{label}: {other:?}"),
        }
    };
    assert_eq!(choice("Review"), ProjectCloseChoice::Review);
    assert_eq!(choice("Close anyway"), ProjectCloseChoice::CloseAnyway);
    assert_eq!(choice("Cancel"), ProjectCloseChoice::Cancel);
}

/// The Close Project confirm draws the same stage, and Enter saves nothing
/// there.
#[test]
fn the_close_project_confirm_draws_the_stage_and_enter_does_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let (host, _log) = holder(Answer::Holds);
    app.install_extensions(host);
    app.ui_state.window_size = (1400.0, 900.0);
    let id = app.document_state.projects[0].id;
    let refs = app.resolve_sheet_refs_blocking().expect("refs");
    let _ = app.handle_close_refs_resolved(id, Ok(refs));

    let texts = lay_out_texts(app.view_project_close_confirm_body(), WINDOW);
    let plain: Vec<String> = texts
        .iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(plain.iter().any(|t| t == REASON), "{plain:#?}");
    assert!(plain.iter().any(|t| t == "Review"), "{plain:#?}");
    let keys = app
        .project_close_confirm_keys()
        .expect("the confirm's keys");
    assert!(keys.enter.is_none(), "Enter saves nothing in the stage");
}
