//! A fixed-height dialog window grows with the text it shows: user data (a
//! library name, a part number, a table, a component label) that wraps must
//! not push the footer out of the window (docs/DETACHED_MODALS.md).

use std::path::PathBuf;

use signex_types::theme::ThemeId;

use crate::app::state::{ModalId, Signex, WindowKind};
use crate::layout_probe::lay_out_texts;

const LONG: &str = "Acme precision passives, connectors and electromechanical parts \
                    production library for the northern region";

fn app_on(theme_id: ThemeId) -> Signex {
    let (mut app, _task) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.main_window_opened = true;
    app.ui_state.first_run_tour_open = false;
    app.ui_state.theme_id = theme_id;
    app.document_view.panel_ctx.tokens = app.tokens_for(theme_id);
    app
}

/// Every text of the dialog's window is inside it, the footer button labels
/// included, and the footer is there at all.
fn assert_footer_inside(app: &Signex, id: iced::window::Id, modal: ModalId, what: &str) {
    assert_footer_with_inside(app, id, modal, what, "Cancel");
}

/// [`assert_footer_inside`] for a footer whose button reads `label`.
fn assert_footer_with_inside(
    app: &Signex,
    id: iced::window::Id,
    modal: ModalId,
    what: &str,
    label: &str,
) {
    let size = app.dialog_window_size_of(
        modal,
        app.ui_state
            .library_modal_owners
            .get(&id)
            .map(|p| p.as_path()),
        app.dialog_window_is_borderless(id),
    );
    let texts = lay_out_texts(app.view(id), size);
    assert!(
        texts.iter().any(|t| t.text == label),
        "{what}: no {label} label"
    );
    let bottom = texts
        .iter()
        .map(|t| t.bounds.y + t.bounds.height)
        .fold(0.0_f32, f32::max);
    assert!(
        bottom + 4.0 <= size.height,
        "{what}: content reaches {bottom}, window is {}",
        size.height
    );
}

fn window_of(app: &Signex, modal: ModalId) -> iced::window::Id {
    app.ui_state
        .windows
        .iter()
        .find_map(|(id, kind)| {
            matches!(kind, WindowKind::DetachedModal(m) if *m == modal).then_some(*id)
        })
        .expect("the dialog's window")
}

#[test]
fn a_long_library_name_keeps_the_close_prompt_footer_in_its_window() {
    for &theme_id in ThemeId::BUILTINS {
        let mut app = app_on(theme_id);
        app.library.close_library_confirm = Some(crate::library::state::CloseLibraryConfirmState {
            library_path: "l.snxlib".into(),
            library_name: LONG.repeat(2),
            dirty_editors: Vec::new(),
            dirty_paths: vec!["l.snxlib".into()],
            shown_work: Default::default(),
        });
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::LibraryCloseConfirm);
        assert_footer_inside(
            &app,
            id,
            ModalId::LibraryCloseConfirm,
            &format!("{theme_id:?}"),
        );
    }
}

#[test]
fn a_long_part_number_and_table_keep_the_delete_confirm_footer_in_its_window() {
    for &theme_id in ThemeId::BUILTINS {
        let mut app = app_on(theme_id);
        let path = PathBuf::from("/libs/a.snxlib");
        let mut browser = crate::library::state::LibraryBrowserState::new(path.clone());
        browser.delete_confirm = Some(crate::library::state::DeleteConfirmState {
            table: LONG.into(),
            row_id: signex_library::RowId::new(),
            internal_pn: LONG.into(),
        });
        app.library.library_browsers.insert(path.clone(), browser);
        let _ = app.sync_detached_modals();
        let id = app
            .browser_modal_window(ModalId::LibraryDeleteConfirm, &path)
            .expect("a window bound to the browser");
        assert_footer_inside(
            &app,
            id,
            ModalId::LibraryDeleteConfirm,
            &format!("{theme_id:?}"),
        );
    }
}

#[test]
fn a_short_name_leaves_the_close_and_delete_windows_at_their_base_height() {
    use crate::library::close_prompt::{LIST_MAX_H, list_height};
    use crate::library::modal_chrome::NOTE_LINE_H;
    let mut app = app_on(ThemeId::GraphiteLight);
    let height = |app: &Signex| {
        app.modal_window_size_of(ModalId::LibraryCloseConfirm, None)
            .height
    };
    let confirm = |name: &str| crate::library::state::CloseLibraryConfirmState {
        library_path: "l.snxlib".into(),
        library_name: name.into(),
        dirty_editors: Vec::new(),
        dirty_paths: vec!["l.snxlib".into()],
        shown_work: Default::default(),
    };
    // Written out on its own, not through the sizing code: the fixed window
    // with its longest list swapped for a one-draft list (mockup row 136), the note
    // line naming the library, and what Graphite adds (the intro title and
    // the dense footer). A short name wraps nothing, so nothing more.
    let fixed = crate::app::handlers::erc::modal_size(ModalId::LibraryCloseConfirm).height;
    let graphite = crate::styles::DIALOG_INTRO_EXTRA + crate::kit::dialog_footer::HEIGHT
        - crate::styles::dialog_footer_height();
    let logical = (fixed - LIST_MAX_H + list_height(1) + NOTE_LINE_H + graphite).ceil();
    let expected = (logical * app.ui_state.ui_scale).ceil();
    app.library.close_library_confirm = Some(confirm("l"));
    assert_eq!(height(&app), expected, "a one-letter name keeps the base");
    app.library.close_library_confirm = Some(confirm("x"));
    assert_eq!(height(&app), expected, "any short name keeps the base");
}

#[test]
fn a_long_component_label_keeps_the_copy_to_library_footer_in_its_window() {
    for &theme_id in ThemeId::BUILTINS {
        let mut app = app_on(theme_id);
        app.library.stock_copy = Some(crate::library::stock_copy::StockCopyState {
            source: "/stock/symbols/R.snxsym".into(),
            kind: crate::library::stock_copy::StockPrimitiveKind::Symbol,
            label: LONG.repeat(2),
            previous_unavailable: None,
            error: None,
            selected: None,
        });
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::LibraryStockCopy);
        assert_footer_inside(
            &app,
            id,
            ModalId::LibraryStockCopy,
            &format!("{theme_id:?}"),
        );
    }
}

/// Mockup row 136: the Close Library list is as tall as its drafts until it scrolls,
/// so the window grows with the draft count up to the cap, and the footer
/// stays in the window.
#[test]
fn the_close_library_window_follows_its_drafts_up_to_the_list_cap() {
    let mut app = app_on(ThemeId::GraphiteLight);
    let mut height_for = |drafts: usize| {
        app.library.close_library_confirm = Some(crate::library::state::CloseLibraryConfirmState {
            library_path: "/libs/l/l.snxlib".into(),
            library_name: "l".into(),
            dirty_editors: Vec::new(),
            dirty_paths: (0..drafts)
                .map(|i| PathBuf::from(format!("/libs/l/symbols/s{i}.snxsym")))
                .collect(),
            shown_work: Default::default(),
        });
        app.modal_window_size_of(ModalId::LibraryCloseConfirm, None)
            .height
    };
    let (one, three, forty, fifty) = (height_for(1), height_for(3), height_for(40), height_for(50));
    assert!(one < three && three < forty, "{one} < {three} < {forty}");
    assert_eq!(forty, fifty, "past the cap the list scrolls");
    for &theme_id in ThemeId::BUILTINS {
        let mut app = app_on(theme_id);
        app.library.close_library_confirm = Some(crate::library::state::CloseLibraryConfirmState {
            library_path: "/libs/l/l.snxlib".into(),
            library_name: "l".into(),
            dirty_editors: Vec::new(),
            dirty_paths: (0..3)
                .map(|i| PathBuf::from(format!("/libs/l/symbols/s{i}.snxsym")))
                .collect(),
            shown_work: Default::default(),
        });
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::LibraryCloseConfirm);
        assert_footer_inside(
            &app,
            id,
            ModalId::LibraryCloseConfirm,
            &format!("{theme_id:?}"),
        );
    }
}

/// Mockup row 138: every recovery case (a failed re-init and a known remote included)
/// keeps its footer in its window.
#[test]
fn every_recovery_case_keeps_its_footer_in_its_window() {
    use crate::library::recovery::RecoveryDialog;
    let cases = [
        RecoveryDialog::LibraryMissing {
            path: PathBuf::from(format!("/libs/{LONG}/power-ics.snxlib")),
        },
        RecoveryDialog::GitMissing {
            path: "/libs/passives/passives.snxlib".into(),
            remote: Some("git@example.com:hw/passives.git".into()),
            error: Some(LONG.into()),
        },
        RecoveryDialog::BrokenPrimitiveBinding {
            library_path: "/libs/passives/passives.snxlib".into(),
            table: LONG.into(),
            row_id: uuid::Uuid::nil(),
            internal_pn: Some("R-0805-1K-1%".into()),
            kind: signex_library::PrimitiveKind::Footprint,
            missing_uuid: uuid::Uuid::nil(),
        },
    ];
    for &theme_id in ThemeId::BUILTINS {
        for dialog in &cases {
            let mut app = app_on(theme_id);
            app.library.recovery = Some(dialog.clone());
            let _ = app.sync_detached_modals();
            let id = window_of(&app, ModalId::LibraryRecovery);
            assert_footer_with_inside(
                &app,
                id,
                ModalId::LibraryRecovery,
                &format!("{theme_id:?} {dialog:?}"),
                "Skip for now",
            );
        }
    }
}

/// The dialogs drawn with the kit footer keep it, the same height as
/// `kit::dialog_footer::HEIGHT`, inside their window (D5).
#[test]
fn the_kit_footer_dialogs_keep_their_footer_in_their_window() {
    use crate::app::state::ErrorNotice;
    use crate::app::{AppQuitConfirmState, ProjectCloseConfirmState};
    for &theme_id in ThemeId::BUILTINS {
        let what = format!("{theme_id:?}");

        let mut app = app_on(theme_id);
        app.ui_state.app_quit_confirm = Some(AppQuitConfirmState {
            dirty_paths: vec!["/p/a.snxsch".into(), "/p/b.snxpcb".into()],
            dirty_rows: Vec::new(),
            keymap_draft: false,
        });
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::AppQuitConfirm);
        assert_footer_inside(&app, id, ModalId::AppQuitConfirm, &format!("quit {what}"));

        let mut app = app_on(theme_id);
        let project_id = app.document_state.mint_project_id();
        app.ui_state.project_close_confirm = Some(Box::new(ProjectCloseConfirmState {
            project_id,
            project_name: "P".into(),
            dirty_paths: vec!["/p/a.snxsch".into()],
            shown_work: Default::default(),
            dirty_rows: Vec::new(),
            kept_paths: Vec::new(),
            sheet_refs: Default::default(),
        }));
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::ProjectCloseConfirm);
        assert_footer_inside(
            &app,
            id,
            ModalId::ProjectCloseConfirm,
            &format!("close project {what}"),
        );

        let mut app = app_on(theme_id);
        app.document_view.error_notice = Some(ErrorNotice::new(
            signex_i18n::ids::BACK_ANNOTATE_TITLE,
            signex_i18n::ids::BACK_ANNOTATE_TITLE,
        ));
        let _ = app.sync_detached_modals();
        let id = window_of(&app, ModalId::ErrorNotice);
        assert_footer_with_inside(
            &app,
            id,
            ModalId::ErrorNotice,
            &format!("error {what}"),
            "OK",
        );
    }
}
