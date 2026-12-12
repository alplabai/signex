//! The shared toast surface (#3350): the shell's stack, its timeouts, and
//! the card every toast draws.

use iced::Size;
use signex_i18n::{I18n, Translatable, ids, t};

use super::{MAX_SHELL_TOASTS, ToastAction, ToastCard, ToastMsg, ToastTone, ToastUndo, Toasts};
use crate::app::{Message, ProjectId, Signex, UiMsg};
use crate::layout_probe::{lay_out_texts, messages_on_click};

const PROJECT: ProjectId = ProjectId::test_id(7);
const OTHER: ProjectId = ProjectId::test_id(8);

fn step(project: ProjectId, position: usize) -> ToastUndo {
    ToastUndo::ProjectGeneral { project, position }
}

fn said() -> Translatable {
    Translatable::new(ids::OVERLAY_TOAST_UNDO)
}

fn ids_of(toasts: &Toasts) -> Vec<u64> {
    toasts.shown().iter().map(|toast| toast.id).collect()
}

/// A newer toast goes below the older ones; past the cap the oldest goes.
#[test]
fn a_newer_toast_stacks_below_and_the_oldest_goes_past_the_cap() {
    let mut toasts = Toasts::default();
    let pushed: Vec<u64> = (0..=MAX_SHELL_TOASTS)
        .map(|at| toasts.push(said(), step(PROJECT, at)))
        .collect();
    assert_eq!(
        ids_of(&toasts),
        pushed[1..].to_vec(),
        "oldest first, capped"
    );
    assert_eq!(
        toasts.take(pushed[2]).map(|toast| toast.id),
        Some(pushed[2])
    );
    assert_eq!(toasts.take(pushed[2]).map(|toast| toast.id), None, "gone");
}

/// A step undone closes its toast; an older step of the project and the
/// other project's toasts stay.
#[test]
fn an_undone_step_closes_only_the_toasts_above_it() {
    let mut toasts = Toasts::default();
    let older = toasts.push(said(), step(PROJECT, 5));
    let _newer = toasts.push(said(), step(PROJECT, 6));
    let other = toasts.push(said(), step(OTHER, 9));
    toasts.drop_undone(PROJECT, 5);
    assert_eq!(ids_of(&toasts), [older, other]);
}

/// Only a toast's own timeout closes it; a newer toast outlives an older
/// timer.
#[test]
fn only_its_own_timeout_closes_a_toast() {
    let (mut app, _boot) = Signex::new();
    let _ = app.show_undo_toast(said(), step(PROJECT, 1));
    let _ = app.show_undo_toast(said(), step(PROJECT, 2));
    let first = app.ui_state.toasts.shown()[0].id;
    let second = app.ui_state.toasts.shown()[1].id;
    let _ = app.update(Message::Ui(UiMsg::Toast(ToastMsg::Expired(first))));
    assert_eq!(ids_of(&app.ui_state.toasts), [second]);
}

/// The Undo of a step whose project is gone takes nothing back and the
/// toast still closes.
#[test]
fn a_dead_undo_closes_the_toast_and_changes_nothing() {
    let (mut app, _boot) = Signex::new();
    let _ = app.show_undo_toast(said(), step(PROJECT, 1));
    let toast = app.ui_state.toasts.shown()[0].clone();
    assert!(!app.toast_undo_is_live(toast.undo.as_ref()));
    let _ = app.update(Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(toast.id))));
    assert!(app.ui_state.toasts.shown().is_empty());
}

/// The card says its text and its action; a live action sends its message
/// and a greyed one sends nothing.
#[test]
fn the_card_reads_its_text_and_a_greyed_action_sends_nothing() {
    let (app, _boot) = Signex::new();
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = I18n::en_us_ref();
    let card = |on_press: Option<Message>| {
        ToastCard::new(
            ToastTone::Done,
            t!(i18n, ids::WORKSPACE_LAYOUTS_DELETED, "name" => "A"),
        )
        .action(ToastAction {
            label: t!(i18n, ids::OVERLAY_TOAST_UNDO),
            on_press,
        })
        .view(tokens)
    };
    let size = Size::new(600.0, 200.0);
    let live = Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(3)));

    let texts: Vec<String> = lay_out_texts(card(Some(live.clone())), size)
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(texts.iter().any(|t| t.contains("A")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Undo"), "{texts:?}");

    let clicked = messages_on_click(card(Some(live)), size, "Undo");
    assert!(
        clicked
            .iter()
            .any(|m| matches!(m, Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(3))))),
        "{clicked:?}"
    );
    assert!(messages_on_click(card(None), size, "Undo").is_empty());
}

/// At the narrowest a done toast is drawn with its link and its Undo, the
/// text keeps its least width: the Undo and its gap are counted (#3847).
#[test]
fn the_narrowest_done_toast_leaves_its_text_room_beside_the_undo() {
    let (app, _boot) = Signex::new();
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = I18n::en_us_ref();
    let link = t!(i18n, ids::OVERLAY_TOAST_CHANGE).into_string();
    let undo_label = t!(i18n, ids::OVERLAY_TOAST_UNDO).into_string();
    let narrowest = super::narrowest_done_toast(&link, Some(&undo_label));
    let setup = "HDI · 8 layers · 0.075 mm clearance · 0.075 mm tracks ".repeat(3);
    let said = t!(i18n, ids::NEW_PCB_CREATED_FROM_SETUP,
        "board" => "Signex Test.snxpcb", "setup" => setup.as_str());
    let card = ToastCard::new(ToastTone::Done, said)
        .link(super::ToastLink {
            label: t!(i18n, ids::OVERLAY_TOAST_CHANGE),
            tip: t!(i18n, ids::OVERLAY_TOAST_CHANGE_TIP),
            on_press: Message::Ui(UiMsg::Toast(ToastMsg::LinkPressed(1))),
        })
        .action(ToastAction {
            label: t!(i18n, ids::OVERLAY_TOAST_UNDO),
            on_press: None,
        })
        .wrapped_at(narrowest)
        .view(tokens);
    let texts = lay_out_texts(card, Size::new(1200.0, 400.0));
    let said = texts
        .iter()
        .find(|laid| laid.text.contains("Signex Test.snxpcb"))
        .unwrap_or_else(|| panic!("{texts:?}"));
    let least = super::card::NARROWEST_TEXT_EM * crate::styles::TypeScale::DEFAULT.caption;
    assert!(
        said.bounds.width + 1.0 >= least,
        "text {} wide, at least {least}: {texts:?}",
        said.bounds.width
    );
    // And the Undo still ends on the card, not past its narrowest width.
    let undo = texts
        .iter()
        .find(|laid| laid.text == "Undo")
        .unwrap_or_else(|| panic!("{texts:?}"));
    assert!(
        undo.bounds.x + undo.bounds.width <= narrowest + 1.0,
        "Undo ends at {}, past {narrowest}: {texts:?}",
        undo.bounds.x + undo.bounds.width
    );
    // The link and the Undo keep their own width: the text does not take
    // the row and crush them. The Undo's label spans its fixed-width button;
    // the link is drawn at about its measured width (shaping differs a little
    // from the estimate).
    let button = crate::styles::dialog_button_width(&undo_label);
    assert!(
        (undo.bounds.width - button).abs() <= 1.0,
        "Undo {} wide, its button {button}: {texts:?}",
        undo.bounds.width
    );
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let measured =
        crate::dock::measure::text_width_in(&link, crate::styles::TypeScale::DEFAULT.body, mono);
    let drawn = texts
        .iter()
        .find(|laid| laid.text == link)
        .unwrap_or_else(|| panic!("{texts:?}"));
    assert!(
        drawn.bounds.width >= 0.9 * measured,
        "link {} wide, measured {measured}: {texts:?}",
        drawn.bounds.width
    );
}

/// Every tone draws the same parts: its text and its action.
#[test]
fn every_tone_draws_its_text_and_action() {
    let (app, _boot) = Signex::new();
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = I18n::en_us_ref();
    for tone in [ToastTone::Done, ToastTone::Inverse, ToastTone::Error] {
        let card = ToastCard::new(tone, t!(i18n, ids::BLOCK_DIAGRAM_REVIEW_APPLY))
            .action(ToastAction {
                label: t!(i18n, ids::OVERLAY_TOAST_UNDO),
                on_press: None,
            })
            .view(tokens);
        let texts: Vec<String> = lay_out_texts(card, Size::new(600.0, 200.0))
            .into_iter()
            .map(|laid| laid.text)
            .collect();
        assert!(
            texts.iter().any(|t| t == "Apply selected") && texts.iter().any(|t| t == "Undo"),
            "{tone:?}: {texts:?}"
        );
    }
}
