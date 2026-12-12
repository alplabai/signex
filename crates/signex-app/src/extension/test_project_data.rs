//! Sample extensions for the New Project step and Project Options section
//! points (#3073): each adds steps and a section that show the value they
//! are given and send a fixed new one when their button is pressed. One
//! more adds a step shown only for one draft name, which reads the draft
//! and records how the flow ended (#3889).

use std::sync::{Arc, Mutex};

use iced::widget::column;
use iced::{Element, Task, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::{button, text};

use super::points::NewProjectClosed;
use super::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, Message, ProjectDataView, ViewContext,
};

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

/// What the gated extension's `update` was told of the New Project flow's
/// end, in order.
pub(crate) type Closings = Arc<Mutex<Vec<NewProjectClosed>>>;

/// The draft name that shows the gated step (#3889).
pub(crate) const SHOWN_NAME: &str = "Shown";

/// The line the draft view shows for `name`.
pub(crate) fn draft_name_line(name: &str) -> String {
    format!("draft: {name}")
}

/// The line the draft view shows for `folder`.
pub(crate) fn draft_folder_line(folder: Option<&std::path::Path>) -> String {
    let shown = folder.map_or_else(String::new, |f| f.display().to_string());
    format!("folder: {shown}")
}

/// A step view that shows the draft's name and folder from its view
/// context.
struct DraftView;

impl ProjectDataView for DraftView {
    fn view<'a>(
        &'a self,
        cx: ViewContext<'a>,
        _value: Option<&serde_json::Value>,
    ) -> Element<'a, serde_json::Value> {
        let Some(draft) = cx.new_project else {
            return column![text(signex_i18n::UserText::new("no draft".to_owned()))].boxed();
        };
        column![
            text(signex_i18n::UserText::new(draft_name_line(&draft.name))),
            text(signex_i18n::UserText::new(draft_folder_line(
                draft.folder.as_deref()
            ))),
        ]
        .boxed()
    }
}

/// An extension whose one step is shown only while the draft is named
/// [`SHOWN_NAME`], and which records how the New Project flow ended.
struct Gated {
    closings: Closings,
}

impl Extension for Gated {
    fn name(&self) -> &str {
        "gated"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .new_project
            .add_shown_when("ext.gated.step", STEP_TITLE, DraftView, |draft| {
                draft.name == SHOWN_NAME
            })
            .expect("the gated step");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(closed) = message.payload::<NewProjectClosed>() {
            self.closings.lock().expect("closings").push(closed.clone());
        }
        Task::none()
    }
}

/// `first`, then `gated` (shown only for [`SHOWN_NAME`]), then `second`,
/// installed in that order, and what `gated` is told of the flow's end.
pub(crate) fn gated_planners() -> (ExtensionHost, Closings) {
    let closings = Closings::default();
    let host = ExtensionHost::install(vec![
        Box::new(Planner { name: "first" }),
        Box::new(Gated {
            closings: Arc::clone(&closings),
        }),
        Box::new(Planner { name: "second" }),
    ])
    .expect("the gated planners install");
    (host, closings)
}
