//! The dialogs drawn by `kit::modal` (#3480 kit migration): each has the
//! kit's title bar with its title, a body inset from the card's edge, and a
//! footer inside the card; the title bar drags the card with the app's
//! drag message and offset; and in an OS window of its own there is no
//! title bar. Light and Dark.

use iced::advanced::widget::Id;
use iced::{Element, Point, Rectangle, Size};
use signex_i18n::{I18n, MessageId, ids};
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::state::{ModalId, WindowKind};
use crate::app::{Message, Signex};
use crate::kit::metrics::DIALOG_HEAD_HEIGHT;
use crate::kit::modal::CARD_ID;
use crate::layout_probe::{
    LaidOutText, lay_out_containers, lay_out_inputs, lay_out_texts, messages_on_click_at,
};

/// The texts and the text inputs' values of `view`, isolates stripped: the
/// path of Create Sheet lives in an input.
fn texts_and_inputs(app: &Signex, view: View) -> Vec<LaidOutText> {
    let mut all = lay_out_texts(view(app), WINDOW);
    all.extend(lay_out_inputs(view(app), WINDOW));
    plain(all)
}

const WINDOW: Size = Size::new(1200.0, 800.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

type View = for<'a> fn(&'a Signex) -> Element<'a, Message>;

/// One migrated dialog: how to open it, its two views, its title, a text of
/// its body and the labels of its footer.
struct Dialog {
    modal: ModalId,
    open: fn(&mut Signex),
    window: View,
    body: View,
    title: MessageId,
    inside: &'static str,
    footer: &'static [&'static str],
}

fn plain(texts: Vec<LaidOutText>) -> Vec<LaidOutText> {
    texts
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

fn card_of(element: Element<'_, Message>) -> Rectangle {
    lay_out_containers(element, WINDOW)
        .into_iter()
        .find(|(id, _)| *id == Id::new(CARD_ID))
        .map(|(_, bounds)| bounds)
        .expect("the card")
}

fn opened(dialog: &Dialog, theme: ThemeId) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.theme_id = theme;
    app.document_view.panel_ctx.tokens = theme_tokens(theme);
    (dialog.open)(&mut app);
    app
}

fn open_quit(app: &mut Signex) {
    app.ui_state.app_quit_confirm = Some(crate::app::AppQuitConfirmState {
        dirty_paths: vec![std::path::PathBuf::from("a.snxsch")],
        dirty_rows: Vec::new(),
        keymap_draft: false,
    });
}

fn open_close_project(app: &mut Signex) {
    let project_id = app.document_state.mint_project_id();
    app.ui_state.project_close_confirm = Some(Box::new(crate::app::ProjectCloseConfirmState {
        project_id,
        project_name: "P".into(),
        dirty_paths: vec![std::path::PathBuf::from("a.snxsch")],
        shown_work: Default::default(),
        dirty_rows: Vec::new(),
        kept_paths: Vec::new(),
        sheet_refs: Default::default(),
    }));
}

fn open_create_sheet(app: &mut Signex) {
    app.ui_state.create_child_sheet_confirm =
        Some(crate::app::contracts::CreateChildSheetConfirmState {
            symbol: uuid::Uuid::from_u128(1),
            name: "Power".to_string(),
            parent: "proj/top.snxsch".into(),
            project_dir: "proj".into(),
            path_text: "power.snxsch".to_string(),
            error: None,
            exists: false,
            reuse_warning: None,
        });
}

fn open_remove(app: &mut Signex) {
    app.ui_state.remove_dialog = Some(crate::app::RemoveDialogState {
        target_path: "p.snxsch".into(),
        tree_path: vec![0],
        project_id: None,
        display_name: "p".into(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
}

fn dialogs() -> Vec<Dialog> {
    let exit = if cfg!(target_os = "macos") {
        ids::DIALOG_QUIT_UNSAVED_TITLE
    } else {
        ids::DIALOG_EXIT_UNSAVED_TITLE
    };
    vec![
        Dialog {
            modal: ModalId::AppQuitConfirm,
            open: open_quit,
            window: |app| app.view_app_quit_confirm(),
            body: |app| app.view_app_quit_confirm_body(),
            title: exit,
            inside: "a.snxsch",
            footer: &["Cancel", "Save All"],
        },
        Dialog {
            modal: ModalId::ProjectCloseConfirm,
            open: open_close_project,
            window: |app| app.view_project_close_confirm(),
            body: |app| app.view_project_close_confirm_body(),
            title: ids::DIALOG_CLOSE_PROJECT_UNSAVED_TITLE,
            inside: "a.snxsch",
            footer: &["Cancel", "Save All"],
        },
        Dialog {
            modal: ModalId::CreateChildSheet,
            open: open_create_sheet,
            window: |app| app.view_create_child_sheet_confirm(),
            body: |app| app.view_create_child_sheet_body(),
            title: ids::DIALOG_CREATE_CHILD_SHEET_TITLE,
            inside: "power.snxsch",
            footer: &["Later", "Create"],
        },
        Dialog {
            modal: ModalId::RemoveDialog,
            open: open_remove,
            window: |app| app.view_remove_dialog(),
            body: |app| app.view_remove_dialog_body(),
            title: ids::DIALOG_REMOVE_TITLE,
            inside: "Cancel",
            footer: &["Cancel"],
        },
    ]
}

/// The title is in the 44 px title bar at the card's top, the body starts
/// under it and inside the card's side padding, the footer buttons are
/// inside the card under the body, and the card is centred.
#[test]
fn each_card_has_a_title_bar_a_body_inset_and_a_footer_inside() {
    let i18n = I18n::en_us_ref();
    for dialog in dialogs() {
        for id in THEMES {
            let app = opened(&dialog, id);
            let card = card_of((dialog.window)(&app));
            let what = format!("{:?} {id:?}", dialog.modal);
            assert!((card.center_x() - WINDOW.width / 2.0).abs() < 0.5, "{what}");
            let texts = texts_and_inputs(&app, dialog.window);
            let title = texts
                .iter()
                .find(|t| t.text == i18n.message_plain(dialog.title, &[]))
                .unwrap_or_else(|| panic!("{what}: no title in {texts:#?}"))
                .bounds;
            assert!(
                title.y >= card.y && title.y + title.height <= card.y + DIALOG_HEAD_HEIGHT,
                "{what}: the title is in the title bar {title:?} {card:?}"
            );
            let body = texts
                .iter()
                .find(|t| t.text == dialog.inside)
                .unwrap_or_else(|| panic!("{what}: no {:?}", dialog.inside))
                .bounds;
            assert!(
                body.y >= card.y + DIALOG_HEAD_HEIGHT,
                "{what}: under the bar"
            );
            assert!(body.x > card.x, "{what}: inside the card's edge");
            for label in dialog.footer {
                let b = texts
                    .iter()
                    .find(|t| t.text == *label)
                    .unwrap_or_else(|| panic!("{what}: no {label}"))
                    .bounds;
                assert!(
                    b.y + b.height <= card.y + card.height
                        && b.x >= card.x
                        && b.x + b.width <= card.x + card.width,
                    "{what}: {label} outside the card {b:?} {card:?}"
                );
                assert!(
                    b.y > title.y + title.height,
                    "{what}: {label} under the title"
                );
            }
        }
    }
}

/// A press on the title bar sends the app's drag start for the dialog, and
/// the card sits at the app's offset from the centre.
#[test]
fn the_title_bar_drags_the_card_by_the_apps_offset() {
    for dialog in dialogs() {
        for id in THEMES {
            let mut app = opened(&dialog, id);
            let what = format!("{:?} {id:?}", dialog.modal);
            let home = card_of((dialog.window)(&app));
            let at = Point::new(home.x + 24.0, home.y + DIALOG_HEAD_HEIGHT / 2.0);
            let sent = messages_on_click_at((dialog.window)(&app), WINDOW, None, at);
            assert!(
                sent.iter()
                    .any(|m| format!("{m:?}").contains("ModalDragStart")),
                "{what}: {sent:?}"
            );
            app.ui_state
                .modal_offsets
                .insert(dialog.modal, (30.0, 20.0));
            let moved = card_of((dialog.window)(&app));
            assert!(
                (moved.x - home.x - 30.0).abs() < 0.5 && (moved.y - home.y - 20.0).abs() < 0.5,
                "{what}: {home:?} -> {moved:?}"
            );
        }
    }
}

/// Esc is the dialog's cancel and Enter its default from the dialog's own
/// spec: nothing for the unsaved prompts (never Save All or Discard by
/// accident), Create while the Create Sheet name is new. Detached, the
/// main window claims nothing.
#[test]
fn the_keys_come_from_the_dialogs_own_spec() {
    let by_modal = |modal: ModalId| dialogs().into_iter().find(|d| d.modal == modal).unwrap();
    for (modal, enter) in [
        (ModalId::AppQuitConfirm, false),
        // Enter is Save All, as shipped (remove_choice_tests).
        (ModalId::ProjectCloseConfirm, true),
        (ModalId::CreateChildSheet, true),
    ] {
        let dialog = by_modal(modal);
        let mut app = opened(&dialog, ThemeId::GraphiteLight);
        let keys = app.kit_modal_keys().pop().expect("claims keys");
        assert!(
            format!("{:?}", keys.escape)
                .to_lowercase()
                .contains("cancel")
                || format!("{:?}", keys.escape).contains("CreateChildSheetAnswered"),
            "{modal:?}"
        );
        assert_eq!(keys.enter.is_some(), enter, "{modal:?}");
        app.ui_state
            .windows
            .insert(iced::window::Id::unique(), WindowKind::DetachedModal(modal));
        assert!(app.kit_modal_keys().is_empty(), "{modal:?}: detached");
    }
}

/// In an OS window of its own the card has no title bar and no drag.
#[test]
fn a_detached_card_has_no_title_bar() {
    let i18n = I18n::en_us_ref();
    for dialog in dialogs() {
        let mut app = opened(&dialog, ThemeId::GraphiteLight);
        app.ui_state.windows.insert(
            iced::window::Id::unique(),
            WindowKind::DetachedModal(dialog.modal),
        );
        let texts = texts_and_inputs(&app, dialog.body);
        let title = i18n.message_plain(dialog.title, &[]);
        assert!(
            texts.iter().all(|t| t.text != title),
            "{:?}: the OS window carries the title",
            dialog.modal
        );
        assert!(
            texts.iter().any(|t| t.text == dialog.inside),
            "{:?}",
            dialog.modal
        );
    }
}
