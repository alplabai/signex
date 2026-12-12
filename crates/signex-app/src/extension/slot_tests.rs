//! The title bar item, New Project step and Project Options section points
//! (#3072, #3073): what install refuses, the order the surfaces are listed
//! in, and where a popover's own message goes. The surfaces are driven in
//! `app/view/chrome/items_tests.rs`, `app/new_project/steps_tests.rs`,
//! `app/view/dialogs/new_project/steps_tests.rs` and
//! `app/project_tab/extension_sections_tests.rs`.

use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_widgets::text;

use super::points::RegisterError;
use super::test_project_data::{STEP_TITLE, ValueView, planners};
use super::*;
use crate::app::Message;
use crate::dock::PanelPosition;

const ITEM: &str = "ext.probe.item";

/// A title bar item that records the numbers its popover's messages carry.
struct Item {
    seen: Arc<Mutex<Vec<u32>>>,
}

#[derive(Debug)]
struct Picked(u32);

impl TitleBarView for Item {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(signex_i18n::t!(cx.i18n, STEP_TITLE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(signex_i18n::t!(cx.i18n, STEP_TITLE)).boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(Picked(n)) = message.payload::<Picked>() {
            self.seen.lock().expect("seen").push(*n);
        }
        Task::none()
    }
}

/// A view that draws nothing, for a dock panel.
struct Blank;

impl ExtensionView for Blank {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        iced::widget::Space::new().boxed()
    }
}

/// An extension whose `register` is `add`.
struct Probe<F: FnMut(&mut ExtensionPoints) + Send + 'static> {
    add: F,
}

impl<F: FnMut(&mut ExtensionPoints) + Send + 'static> Extension for Probe<F> {
    fn name(&self) -> &str {
        "probe"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        (self.add)(points);
    }
}

fn install(
    add: impl FnMut(&mut ExtensionPoints) + Send + 'static,
) -> Result<ExtensionHost, InstallError> {
    ExtensionHost::install(vec![Box::new(Probe { add })])
}

fn item() -> Item {
    Item {
        seen: Arc::default(),
    }
}

fn refusal(result: Result<ExtensionHost, InstallError>) -> RegisterError {
    match result {
        Err(InstallError::Refused { error, .. }) => error,
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("installed"),
    }
}

#[test]
fn a_second_title_bar_item_is_refused() {
    let error = refusal(install(|points| {
        points
            .title_bar
            .add(ITEM, STEP_TITLE, item())
            .expect("the first");
        let second = points.title_bar.add("ext.probe.other", STEP_TITLE, item());
        assert_eq!(second, Err(RegisterError::SlotTaken(ITEM.to_owned())));
    }));
    assert_eq!(error, RegisterError::SlotTaken(ITEM.to_owned()));
}

#[test]
fn a_title_bar_item_key_a_panel_uses_is_refused() {
    let error = refusal(install(|points| {
        points
            .panels
            .add(ITEM, STEP_TITLE, PanelPosition::Right, Blank)
            .expect("the panel");
        points
            .title_bar
            .add(ITEM, STEP_TITLE, item())
            .expect("its own point takes it");
    }));
    assert_eq!(error, RegisterError::Duplicate(ITEM.to_owned()));
}

/// The top of Home takes one row per extension (#3890): a second is
/// refused, naming the first; an end-of-Home section beside it is not.
#[test]
fn a_second_top_of_home_row_is_refused() {
    use super::points::StartScreenSlot;
    const TOP: &str = "ext.probe.status";
    let error = refusal(install(|points| {
        points
            .start_screen
            .add(TOP, STEP_TITLE, StartScreenSlot::HomeTop, Blank)
            .expect("the first row");
        points
            .start_screen
            .add("ext.probe.end", STEP_TITLE, StartScreenSlot::HomeEnd, Blank)
            .expect("an end-of-Home section");
        let second = points.start_screen.add(
            "ext.probe.other",
            STEP_TITLE,
            StartScreenSlot::HomeTop,
            Blank,
        );
        assert_eq!(second, Err(RegisterError::SlotTaken(TOP.to_owned())));
    }));
    assert_eq!(error, RegisterError::SlotTaken(TOP.to_owned()));
}

#[test]
fn steps_and_sections_outside_the_prefix_or_twice_are_refused() {
    let view = || ValueView {
        next: serde_json::json!(1),
    };
    let error = refusal(install(move |points| {
        let _ = points.new_project.add("ext.other.step", STEP_TITLE, view());
    }));
    assert_eq!(error, RegisterError::NotOwned("ext.other.step".to_owned()));
    let error = refusal(install(move |points| {
        let _ = points
            .project_options
            .add("ext.probe.opts", STEP_TITLE, view());
        let _ = points
            .project_options
            .add("ext.probe.opts", STEP_TITLE, view());
    }));
    assert_eq!(error, RegisterError::Duplicate("ext.probe.opts".to_owned()));
}

#[test]
fn steps_and_sections_are_listed_in_install_order() {
    let host = planners();
    let steps: Vec<_> = host
        .new_project_steps()
        .iter()
        .map(|step| (step.extension, step.key))
        .collect();
    assert_eq!(
        steps,
        [("first", "ext.first.step"), ("second", "ext.second.step")]
    );
    let sections: Vec<_> = host
        .project_options_sections()
        .iter()
        .map(|section| section.key)
        .collect();
    assert_eq!(sections, ["ext.first.options", "ext.second.options"]);
    assert!(ExtensionHost::default().new_project_steps().is_empty());
    assert!(
        ExtensionHost::default()
            .project_options_sections()
            .is_empty()
    );
}

/// A message the popover sends to the item's key reaches the item's
/// `update`; the title bar's own press toggles the popover and reaches no
/// update.
#[test]
fn a_popover_message_reaches_the_item_and_a_press_toggles_it() {
    let seen: Arc<Mutex<Vec<u32>>> = Arc::default();
    let probe = Item {
        seen: Arc::clone(&seen),
    };
    let mut slot = Some(probe);
    let mut host = install(move |points| {
        if let Some(probe) = slot.take() {
            points
                .title_bar
                .add(ITEM, STEP_TITLE, probe)
                .expect("the item");
        }
    })
    .expect("installs");
    let owner = host.ids().next().expect("one").clone();
    let _ = host.route(ExtensionMsg::for_view(owner, ITEM, Picked(7)), &|path| {
        path.display().to_string()
    });
    assert_eq!(*seen.lock().expect("seen"), [7]);

    let pressed = host.title_bar_items()[0].pressed();
    let Message::Extension(pressed) = pressed else {
        panic!("an extension message");
    };
    let _ = host.route(pressed.clone(), &|path| path.display().to_string());
    assert_eq!(host.open_title_bar_item(), Some(ITEM));
    let _ = host.route(pressed, &|path| path.display().to_string());
    assert_eq!(host.open_title_bar_item(), None);
    assert_eq!(
        *seen.lock().expect("seen"),
        [7],
        "the press reached no update"
    );
}

const NEXT: &str = "ext.probe.next";

/// An extension with one item has that item alone, under its key.
#[test]
fn one_title_bar_item_is_listed_alone() {
    let host = install(|points| {
        points
            .title_bar
            .add(ITEM, STEP_TITLE, item())
            .expect("the item");
    })
    .expect("installs");
    let keys: Vec<_> = host.title_bar_items().iter().map(|item| item.key).collect();
    assert_eq!(keys, [ITEM]);
}

/// #3892: a further item goes after the first, in the order the extension
/// added them; each item's messages reach its own `update` and each press
/// opens its own popover.
#[test]
fn further_title_bar_items_follow_in_the_order_added() {
    let first: Arc<Mutex<Vec<u32>>> = Arc::default();
    let next: Arc<Mutex<Vec<u32>>> = Arc::default();
    let mut slot = Some((
        Item {
            seen: Arc::clone(&first),
        },
        Item {
            seen: Arc::clone(&next),
        },
    ));
    let mut host = install(move |points| {
        if let Some((one, two)) = slot.take() {
            points
                .title_bar
                .add(ITEM, STEP_TITLE, one)
                .expect("the first");
            points
                .title_bar
                .add_next(NEXT, STEP_TITLE, two)
                .expect("the next");
        }
    })
    .expect("installs");
    let keys: Vec<_> = host.title_bar_items().iter().map(|item| item.key).collect();
    assert_eq!(keys, [ITEM, NEXT]);

    let owner = host.ids().next().expect("one").clone();
    let document_key = |path: &std::path::Path| path.display().to_string();
    let _ = host.route(
        ExtensionMsg::for_view(owner.clone(), NEXT, Picked(1)),
        &document_key,
    );
    let _ = host.route(
        ExtensionMsg::for_view(owner, ITEM, Picked(2)),
        &document_key,
    );
    assert_eq!(*first.lock().expect("first"), [2]);
    assert_eq!(*next.lock().expect("next"), [1]);

    let Message::Extension(pressed) = host.title_bar_items()[1].pressed() else {
        panic!("an extension message");
    };
    let _ = host.route(pressed, &document_key);
    assert_eq!(host.open_title_bar_item(), Some(NEXT));
}

/// A further item keeps the item rules: its key is under the owner's
/// prefix, used once, and shares the key space of panels and sections;
/// `add` after it is refused as a second first item.
#[test]
fn a_further_title_bar_item_keeps_the_item_rules() {
    let error = refusal(install(|points| {
        points
            .title_bar
            .add(ITEM, STEP_TITLE, item())
            .expect("the first");
        let again = points.title_bar.add_next(ITEM, STEP_TITLE, item());
        assert_eq!(again, Err(RegisterError::Duplicate(ITEM.to_owned())));
    }));
    assert_eq!(error, RegisterError::Duplicate(ITEM.to_owned()));

    let error = refusal(install(|points| {
        let _ = points
            .title_bar
            .add_next("ext.other.item", STEP_TITLE, item());
    }));
    assert_eq!(error, RegisterError::NotOwned("ext.other.item".to_owned()));

    let error = refusal(install(|points| {
        points
            .panels
            .add(NEXT, STEP_TITLE, PanelPosition::Right, Blank)
            .expect("the panel");
        points
            .title_bar
            .add(ITEM, STEP_TITLE, item())
            .expect("the first");
        points
            .title_bar
            .add_next(NEXT, STEP_TITLE, item())
            .expect("its own point takes it");
    }));
    assert_eq!(error, RegisterError::Duplicate(NEXT.to_owned()));

    let error = refusal(install(|points| {
        points
            .title_bar
            .add_next(NEXT, STEP_TITLE, item())
            .expect("a further item alone");
        let first = points.title_bar.add(ITEM, STEP_TITLE, item());
        assert_eq!(first, Err(RegisterError::SlotTaken(NEXT.to_owned())));
    }));
    assert_eq!(error, RegisterError::SlotTaken(NEXT.to_owned()));
}
