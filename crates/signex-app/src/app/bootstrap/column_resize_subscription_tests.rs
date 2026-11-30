//! #3246: the end of a Components panel column resize reaches the table
//! through the listener `Signex::subscription` really returns, so removing
//! it from the batch fails a test, not only the predicate it runs.

use futures::executor::block_on;
use futures::{StreamExt, stream};
use iced::advanced::subscription::{Event as RuntimeEvent, Hasher, Recipe, into_recipes};
use iced::event::Status;
use iced::mouse::{Button, Event as Mouse};
use iced::window::Id;
use iced::{Event, Subscription};
use signex_library::templates::ColumnKey;

use super::window_subscriptions::column_resize_end;
use crate::app::{Message, Signex};
use crate::library::messages::ComponentsTableMsg;

fn identity(recipe: &dyn Recipe<Output = Message>) -> u64 {
    let mut hasher = Hasher::default();
    recipe.hash(&mut hasher);
    std::hash::Hasher::finish(&hasher)
}

fn identities(subscription: Subscription<Message>) -> Vec<u64> {
    into_recipes(subscription)
        .iter()
        .map(|recipe| identity(recipe.as_ref()))
        .collect()
}

fn has_listener(app: &Signex) -> bool {
    let wanted = identities(column_resize_end(true));
    identities(app.subscription())
        .iter()
        .any(|id| wanted.contains(id))
}

fn is_resizing(app: &Signex) -> bool {
    app.library.components_panel.table.resize.is_some()
}

/// Runs `event` through the live listener and applies what it produces.
fn deliver(app: &mut Signex, event: Event) {
    let wanted = identities(column_resize_end(true));
    let input = RuntimeEvent::Interaction {
        window: Id::unique(),
        event,
        status: Status::Captured,
    };
    let mut messages = Vec::new();
    for recipe in into_recipes(app.subscription()) {
        if wanted.contains(&identity(recipe.as_ref())) {
            let output = recipe.stream(stream::iter([input.clone()]).boxed());
            messages.extend(block_on(output.collect::<Vec<_>>()));
        }
    }
    for message in messages {
        let _ = app.update(message);
    }
}

fn app_resizing() -> Signex {
    let (mut app, _task) = Signex::new();
    let _ = app
        .library
        .components_panel
        .table
        .apply(ComponentsTableMsg::ResizeStarted(ColumnKey::Description));
    app
}

#[test]
fn the_resize_end_listener_runs_only_while_a_column_resize_is_in_progress() {
    let (app, _task) = Signex::new();
    assert!(!is_resizing(&app));
    assert!(!has_listener(&app));

    let mut app = app_resizing();
    assert!(is_resizing(&app));
    assert!(has_listener(&app), "the batch carries column_resize_end");

    deliver(&mut app, Event::Mouse(Mouse::ButtonReleased(Button::Left)));
    assert!(!is_resizing(&app), "a captured release ends the resize");
    assert!(!has_listener(&app));
}
