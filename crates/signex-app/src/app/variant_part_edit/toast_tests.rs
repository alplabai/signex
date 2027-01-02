//! #3051 on the shared toast surface (#3350): an applied alternate or
//! variant value shows a toast with Undo; the Undo takes back that one step
//! of the General history, and only while it is still the newest.

use iced::Size;
use signex_i18n::RenderTranslatable as _;
use signex_types::project::{MPN_PARAMETER, PlacedPart, VALUE_PARAMETER};

use super::VariantPartEditMsg;
use super::candidates::Candidates;
use super::state::VariantEditKind;
use super::update_tests::{alternate, app, land, open, send};
use crate::app::toast::{ShellToast, ToastMsg};
use crate::app::{Message, Signex, UiMsg};
use crate::layout_probe::{lay_out_texts, messages_on_click};

/// What Lite gives R5's `parameter`.
fn lite(app: &Signex, parameter: &str) -> Option<String> {
    app.document_state.projects[0]
        .data
        .variant_settings
        .part(Some("Lite"), PlacedPart::from("R5"))
        .and_then(|own| own.parameters.get(parameter).cloned())
}

fn toasts(app: &Signex) -> Vec<ShellToast> {
    app.ui_state.toasts.shown().to_vec()
}

fn press_undo(app: &mut Signex, toast: &ShellToast) {
    let _ = app.update(Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(toast.id))));
}

/// Give R5 `value` in Lite through the Edit value popover's OK.
fn set_value(app: &mut Signex, value: &str) {
    open(app, VariantEditKind::Value);
    send(app, VariantPartEditMsg::ValueEdited(value.into()));
    send(app, VariantPartEditMsg::ApplyPressed);
}

/// Mockup row 208: Apply in the Alternate part picker raises the toast,
/// whose Undo takes the alternate back.
#[test]
fn an_applied_alternate_shows_a_toast_whose_undo_takes_it_back() {
    let (mut app, _id, _path, _dir) = app();
    open(&mut app, VariantEditKind::Alternate);
    land(
        &mut app,
        Candidates {
            alternates: vec![alternate("ERJ-3EKF3162V")],
            ..Candidates::default()
        },
    );
    send(&mut app, VariantPartEditMsg::CandidatePicked(0));
    send(&mut app, VariantPartEditMsg::ApplyPressed);
    assert_eq!(lite(&app, MPN_PARAMETER).as_deref(), Some("ERJ-3EKF3162V"));

    let shown = toasts(&app);
    assert_eq!(shown.len(), 1, "one toast");
    assert_eq!(
        shown[0].text.render_en_us(),
        "R5 uses ERJ-3EKF3162V in Lite."
    );
    assert!(app.toast_undo_is_live(shown[0].undo.as_ref()));

    press_undo(&mut app, &shown[0]);
    assert!(toasts(&app).is_empty(), "the toast closes with its Undo");
    assert_eq!(
        lite(&app, MPN_PARAMETER),
        None,
        "the alternate is taken back"
    );
}

/// Mockup row 209: OK in the Edit value popover raises the toast; once a
/// newer edit is made its Undo is greyed and takes nothing back, and the
/// newer toast's Undo takes back only its own step.
#[test]
fn a_value_toast_undoes_only_while_its_step_is_the_newest() {
    let (mut app, _id, _path, _dir) = app();
    set_value(&mut app, "47k");
    let first = toasts(&app).remove(0);
    assert_eq!(first.text.render_en_us(), "R5 Value is 47k in Lite.");

    set_value(&mut app, "49.9k");
    let shown = toasts(&app);
    assert_eq!(shown.len(), 2, "the newer toast stacks under the older");
    let second = shown[1].clone();
    assert!(
        !app.toast_undo_is_live(first.undo.as_ref()),
        "no longer the newest"
    );
    assert!(app.toast_undo_is_live(second.undo.as_ref()));

    press_undo(&mut app, &first);
    assert_eq!(lite(&app, VALUE_PARAMETER).as_deref(), Some("49.9k"));
    assert_eq!(toasts(&app).len(), 1, "the pressed toast closes");

    press_undo(&mut app, &second);
    assert_eq!(lite(&app, VALUE_PARAMETER).as_deref(), Some("47k"));
    assert!(toasts(&app).is_empty());
}

/// An undo of the step by other means (Edit ▸ Undo on the project) closes
/// its toast, so a later edit at the same place is never taken back by it.
#[test]
fn undoing_the_step_elsewhere_closes_its_toast() {
    let (mut app, id, _path, _dir) = app();
    set_value(&mut app, "47k");
    assert_eq!(toasts(&app).len(), 1);
    assert!(app.step_project_tab_history(id, true));
    assert!(toasts(&app).is_empty(), "its step was undone");
}

/// An edit that changes nothing records no step, so it raises no toast.
#[test]
fn reset_to_base_with_nothing_to_reset_shows_no_toast() {
    let (mut app, _id, _path, _dir) = app();
    open(&mut app, VariantEditKind::Value);
    send(&mut app, VariantPartEditMsg::ResetPressed);
    assert!(toasts(&app).is_empty());
}

/// Nor does Messages say that it was done: it says that nothing was set.
#[test]
fn an_edit_that_changes_nothing_is_not_said_to_be_done() {
    let (mut app, _id, _path, _dir) = app();
    set_value(&mut app, "47k");
    let caught = crate::test_scope::OwnLines::begin();
    set_value(&mut app, "47k");

    let said = caught
        .messages()
        .concat()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert!(!said.contains("R5 Value is 47k in Lite."), "{said}");
    assert!(said.contains("Nothing was set for R5 in Lite"), "{said}");
}

/// The toast paints in the main window with its Undo, which sends the
/// toast's own Undo event.
#[test]
fn the_toast_paints_in_the_main_window_and_its_undo_is_wired() {
    let (mut app, _id, _path, _dir) = app();
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    set_value(&mut app, "47k");
    let toast = toasts(&app).remove(0);
    let size = Size::new(1400.0, 900.0);

    let texts: Vec<String> = lay_out_texts(app.view(window), size)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(
        texts.iter().any(|t| t == "R5 Value is 47k in Lite."),
        "{texts:#?}"
    );
    let clicked = messages_on_click(app.view(window), size, "Undo");
    assert!(
        clicked.iter().any(|m| matches!(
            m,
            Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(id))) if *id == toast.id
        )),
        "{clicked:?}"
    );
}
