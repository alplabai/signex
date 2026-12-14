//! #2728: on a slow frame a right press and its release arrive in one event
//! batch, so the release reaches the canvas before the press's message has
//! set the hold. The release must still leave the canvas alone.

use super::*;

/// `events` delivered to the main window in one batch with the cursor at
/// `at`, then run through `update`.
fn one_batch(
    app: &mut Signex,
    main: iced::window::Id,
    at: Point,
    events: &[iced::Event],
) -> Vec<Message> {
    let messages = messages_for_events(app.view(main), WINDOW, at, events);
    run(app, messages.clone());
    messages
}

#[test]
fn a_one_batch_right_click_on_a_bar_button_leaves_the_wire() {
    let (mut app, main) = app();
    drawing_a_wire(&mut app);
    let trigger = trigger_centre(&app, ActiveBarMenu::TextTools);
    let messages = one_batch(
        &mut app,
        main,
        trigger,
        &[press(Button::Right), release(Button::Right)],
    );
    assert_eq!(
        app.interaction_state.active_bar_menu,
        Some(ActiveBarMenu::TextTools),
        "the flyout did not open: {messages:?}"
    );
    assert_still_drawing_a_wire(&app, &messages);
    assert!(
        !app.interaction_state.swallow_right_release,
        "the hold outlived its release: {messages:?}"
    );
}

#[test]
fn a_one_batch_right_click_on_the_flyout_card_leaves_the_wire() {
    let (mut app, main) = app();
    drawing_a_wire(&mut app);
    let trigger = trigger_centre(&app, ActiveBarMenu::TextTools);
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::ToggleMenu(
        ActiveBarMenu::TextTools,
    )));
    let card = flyout_card_point(&app, trigger.x);
    let messages = one_batch(
        &mut app,
        main,
        card,
        &[press(Button::Right), release(Button::Right)],
    );
    assert_eq!(
        app.interaction_state.active_bar_menu,
        Some(ActiveBarMenu::TextTools),
        "the flyout closed: {messages:?}"
    );
    assert_still_drawing_a_wire(&app, &messages);
}
