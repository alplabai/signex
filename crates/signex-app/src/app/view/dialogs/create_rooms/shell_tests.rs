//! Create Rooms from Sheets on the kit modal: its shell, the margin field's
//! invalid state and what Create does with it (#3482, #3480 kit migration).

use std::path::Path;

use iced::Size;
use iced::advanced::widget::Id;
use signex_i18n::{Arg, I18n, ids};
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::Signex;
use crate::app::rooms::tests::{app_with, sheets};
use crate::app::rooms::{CreateRoomsDialog, CreateRoomsMsg, MarginProblem};
use crate::kit::metrics::{DIALOG_HEAD_HEIGHT, FIELD_HEIGHT, FIELD_PAD_X};
use crate::kit::modal::CARD_ID;
use crate::layout_probe::{
    draw_pixels, find, lay_out_containers, lay_out_inputs, lay_out_texts, messages_on_click,
};

const WINDOW: Size = Size::new(1200.0, 800.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const CREATE: &str = "Create 2 Rooms";
const NOT_A_NUMBER: &str = "Enter a length in mm, such as 1.5.";
const NEGATIVE: &str = "The margin cannot be below zero.";
const BLOCKED: &str = "Create is off until the margin is a length of 0 mm or more.";

/// The Create button's label as the catalog renders it, with the isolates
/// around the count that the click probe matches on.
fn create_label() -> String {
    I18n::en_us_ref()
        .message(ids::ROOMS_CREATE, &[("count", Arg::from(2_usize))])
        .into_string()
}

/// An app with the board open and Create Rooms open on it, the margin
/// typed as `margin`, in the theme `id`.
fn open(id: ThemeId, margin: &str, dir: &Path) -> Signex {
    let (mut app, path) = app_with(dir);
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.document_view.panel_ctx.tokens = theme_tokens(id);
    let mut dialog = CreateRoomsDialog::new(path, "project.snxprj".into(), sheets());
    dialog.margin_text = margin.to_owned();
    app.ui_state.rooms.create = Some(Box::new(dialog));
    app
}

/// The laid-out texts, without the bidi isolates the catalog puts around
/// arguments.
fn texts(app: &Signex) -> Vec<crate::layout_probe::LaidOutText> {
    lay_out_texts(app.view_create_rooms_dialog(), WINDOW)
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

fn has(texts: &[crate::layout_probe::LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

/// What is wrong with a typed margin: nothing for a length of 0 mm or more,
/// "not a number" for text that is not one (and for an empty field), and
/// "negative" below zero.
#[test]
fn the_margin_problem_names_what_is_wrong() {
    let problem = |text: &str| {
        let mut dialog = CreateRoomsDialog::new("b.snxpcb".into(), "p.snxprj".into(), Vec::new());
        dialog.margin_text = text.to_owned();
        dialog.margin_problem()
    };
    assert_eq!(problem("1.5"), None);
    assert_eq!(problem(" 0 "), None);
    assert_eq!(problem("abc"), Some(MarginProblem::NotANumber));
    assert_eq!(problem(""), Some(MarginProblem::NotANumber));
    assert_eq!(problem("NaN"), Some(MarginProblem::NotANumber));
    assert_eq!(problem("-0.5"), Some(MarginProblem::Negative));
}

/// A margin that reads leaves Create on and shows the counts; a non-number
/// or a negative one shows its message under the field, turns Create off
/// and says why in the footer. Light and Dark.
#[test]
fn an_invalid_margin_shows_its_message_and_turns_create_off() {
    for id in THEMES {
        let dir = tempfile::tempdir().expect("tempdir");
        let valid = open(id, "1.5", dir.path());
        let shown = texts(&valid);
        assert!(has(&shown, CREATE), "{id:?}");
        assert!(
            !has(&shown, NOT_A_NUMBER) && !has(&shown, NEGATIVE),
            "{id:?}"
        );
        assert!(!has(&shown, BLOCKED), "{id:?}");
        let sent = messages_on_click(valid.view_create_rooms_dialog(), WINDOW, &create_label());
        assert_eq!(sent.len(), 1, "{id:?}: Create sends Confirmed");

        for (typed, message) in [("abc", NOT_A_NUMBER), ("-2", NEGATIVE)] {
            let app = open(id, typed, dir.path());
            let shown = texts(&app);
            assert!(has(&shown, message), "{id:?} {typed:?}");
            assert!(has(&shown, BLOCKED), "{id:?} {typed:?}: the reason");
            let inputs = lay_out_inputs(app.view_create_rooms_dialog(), WINDOW);
            let field = find(&inputs, typed);
            assert!(
                find(&shown, message).bounds.y > field.bounds.y,
                "{id:?} {typed:?}: the message is under the field"
            );
            let sent = messages_on_click(app.view_create_rooms_dialog(), WINDOW, &create_label());
            assert!(sent.is_empty(), "{id:?} {typed:?}: Create is off");
        }
    }
}

/// The field itself changes look: its frame, drawn within the field's rows,
/// differs between a margin that reads and one that does not.
#[test]
fn an_invalid_margin_draws_the_field_in_the_error_look() {
    for id in THEMES {
        let dir = tempfile::tempdir().expect("tempdir");
        // The frame's top edge and the rows around it: no glyph reaches them,
        // so only the frame colour can differ.
        let crop = |typed: &str| {
            let app = open(id, typed, dir.path());
            let field = find(
                &lay_out_inputs(app.view_create_rooms_dialog(), WINDOW),
                typed,
            )
            .bounds;
            let pixels = draw_pixels(app.view_create_rooms_dialog(), WINDOW);
            let top = (field.center_y() - FIELD_HEIGHT / 2.0).floor() as usize - 1;
            let left = (field.x - FIELD_PAD_X).floor() as usize - 1;
            let width = WINDOW.width as usize;
            let rows = 3;
            let across = super::MARGIN_W as usize - 4;
            let mut out = Vec::new();
            for y in top..top + rows {
                let from = (y * width + left) * 4;
                out.extend_from_slice(&pixels[from..from + across * 4]);
            }
            out
        };
        assert_ne!(crop("1.500"), crop("1,500"), "{id:?}");
    }
}

/// Typing a bad margin keeps the last good one for the plan, and Create is
/// refused even if a Confirmed arrives: the dialog stays open.
#[test]
fn create_waits_for_a_margin_that_reads() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = open(ThemeId::GraphiteLight, "0.000", dir.path());
    let _ = app.update(CreateRoomsMsg::MarginEdited("2".into()).into());
    let _ = app.update(CreateRoomsMsg::MarginEdited("-2".into()).into());
    let dialog = app.ui_state.rooms.create.as_ref().expect("still open");
    assert_eq!(dialog.options.margin_mm, 2.0, "the last good margin");
    assert_eq!(dialog.margin_problem(), Some(MarginProblem::Negative));
    let _ = app.update(CreateRoomsMsg::Confirmed.into());
    assert!(
        app.ui_state.rooms.create.is_some(),
        "Create does not run on a margin that does not read"
    );
}

/// The shell: the card is the dialog's 920 x 560, centred; the title and
/// the project line sit in the 44 px title bar; the body starts under it
/// and the footer, with Cancel and Create, ends inside the card.
#[test]
fn the_shell_has_a_title_bar_a_body_and_a_footer_inside_the_card() {
    for id in THEMES {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = open(id, "1.5", dir.path());
        let card = lay_out_containers(app.view_create_rooms_dialog(), WINDOW)
            .into_iter()
            .find(|(found, _)| *found == Id::new(CARD_ID))
            .map(|(_, bounds)| bounds)
            .expect("the card");
        assert!((card.width - super::SIZE.0).abs() < 0.5, "{id:?} {card:?}");
        assert!((card.height - super::SIZE.1).abs() < 0.5, "{id:?} {card:?}");
        assert!((card.center_x() - WINDOW.width / 2.0).abs() < 0.5, "{id:?}");
        assert!(
            (card.center_y() - WINDOW.height / 2.0).abs() < 0.5,
            "{id:?}"
        );
        let shown = texts(&app);
        let title = find(&shown, "Create Rooms from Sheets").bounds;
        assert!(
            title.y >= card.y && title.y + title.height <= card.y + DIALOG_HEAD_HEIGHT,
            "{id:?}: the title is in the title bar {title:?}"
        );
        let project = shown
            .iter()
            .find(|t| t.text.starts_with("project.snxprj"))
            .expect("the project line");
        assert!(project.bounds.x > title.x + title.width, "{id:?}");
        let body = find(&shown, "ROOMS TO CREATE").bounds;
        assert!(
            body.y >= card.y + DIALOG_HEAD_HEIGHT,
            "{id:?}: under the bar"
        );
        for button in ["Cancel", CREATE] {
            let b = find(&shown, button).bounds;
            assert!(b.y > body.y, "{id:?} {button}: under the body");
            assert!(
                b.y + b.height <= card.y + card.height && b.x + b.width <= card.x + card.width,
                "{id:?} {button}: inside the card"
            );
        }
        assert!(
            find(&shown, "Cancel").bounds.x < find(&shown, CREATE).bounds.x,
            "{id:?}: Cancel before the primary"
        );
    }
}

/// Esc cancels and Enter is swallowed while the dialog is open; both come
/// from the dialog's own spec, and nothing is claimed once it is closed.
#[test]
fn esc_cancels_and_enter_is_swallowed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = open(ThemeId::GraphiteLight, "1.5", dir.path());
    let keys = app.kit_modal_keys().pop().expect("the dialog claims keys");
    assert_eq!(
        format!("{:?}", keys.escape),
        format!("{:?}", crate::app::Message::from(CreateRoomsMsg::Cancelled))
    );
    assert!(keys.enter.is_none());
    app.ui_state.rooms.create = None;
    assert!(app.kit_modal_keys().is_empty());
}
