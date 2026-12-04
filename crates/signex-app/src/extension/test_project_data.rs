//! Sample extensions for the New Project step and Project Options section
//! points (#3073): each adds steps and a section that show the value they
//! are given and send a fixed new one when their button is pressed.

use iced::widget::column;
use iced::{Element, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::{button, text};

use super::{Extension, ExtensionHost, ExtensionPoints, ProjectDataView, ViewContext};

/// The heading of every sample step and section.
pub(crate) const STEP_TITLE: MessageId = ids::PANELS_KIND_TODO;
/// The text of the button that sends the new value.
pub(crate) const SET: MessageId = ids::PANELS_TODO_EMPTY_TITLE;
/// The line a view shows while no value is stored.
pub(crate) const UNSET: MessageId = ids::DIALOG_NEW_PROJECT_BROWSE;

/// A view that shows the stored value as JSON text and sends `next` when
/// its button is pressed.
pub(crate) struct ValueView {
    pub next: serde_json::Value,
}

impl ProjectDataView for ValueView {
    fn view<'a>(
        &'a self,
        cx: ViewContext<'a>,
        value: Option<&serde_json::Value>,
    ) -> Element<'a, serde_json::Value> {
        let shown = match value {
            Some(value) => text(signex_i18n::UserText::new(value.to_string())),
            None => text(t!(cx.i18n, UNSET)),
        };
        let set = button(text(t!(cx.i18n, SET))).on_press(self.next.clone());
        column![shown, set].boxed()
    }
}

/// An extension named `name` with one New Project step and one Project
/// Options section, each sending `{"from": "<name>"}`.
struct Planner {
    name: &'static str,
}

impl Extension for Planner {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let next = serde_json::json!({ "from": self.name });
        let step_key = if self.name == "first" {
            "ext.first.step"
        } else {
            "ext.second.step"
        };
        let section_key = if self.name == "first" {
            "ext.first.options"
        } else {
            "ext.second.options"
        };
        points
            .new_project
            .add(step_key, STEP_TITLE, ValueView { next: next.clone() })
            .expect("the step");
        points
            .project_options
            .add(section_key, STEP_TITLE, ValueView { next })
            .expect("the section");
    }
}

/// `first` then `second`, installed in that order.
pub(crate) fn planners() -> ExtensionHost {
    ExtensionHost::install(vec![
        Box::new(Planner { name: "first" }),
        Box::new(Planner { name: "second" }),
    ])
    .expect("the planners install")
}
