//! #3992: the dock layout's save debounce runs on a plain `#[test]` thread,
//! with no Tokio runtime, the way plain `cargo test` polls a task by hand.

use std::sync::Arc;

use iced::futures::StreamExt as _;
use iced_runtime::Action;

use crate::app::{Message, Signex};
use crate::dock::{
    DockLayoutMsg, DockLayoutSnapshot, DockLayoutStore, DockLayoutSync, DockMessage, PanelPosition,
};

struct DiscardLayouts;

impl DockLayoutStore for DiscardLayouts {
    fn write(&self, _layout: &DockLayoutSnapshot) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn the_save_debounce_elapses_with_no_runtime_on_the_thread() {
    assert!(
        tokio::runtime::Handle::try_current().is_err(),
        "the test thread has no runtime"
    );
    let (mut app, _boot) = Signex::new();
    let dock = &mut app.document_view.dock;
    app.document_view.dock_layout_sync =
        DockLayoutSync::new(Arc::new(DiscardLayouts), DockLayoutSnapshot::capture(dock));
    dock.update(DockMessage::ToggleCollapse(PanelPosition::Left));

    let task = app.persist_dock_layout_soon();
    let stream = iced_runtime::task::into_stream(task).expect("the change armed the debounce");
    let actions: Vec<_> = futures::executor::block_on(stream.collect());

    assert!(
        matches!(
            actions.as_slice(),
            [Action::Output(Message::DockLayout(
                DockLayoutMsg::SaveDebounceElapsed(_)
            ))]
        ),
        "the debounce ended with its one message"
    );
}
