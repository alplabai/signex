//! Drive a message and every task it produces to completion without an iced
//! runtime, for tests whose result lands on a background task.

use iced::Task;
use signex_app::app::{Message, Signex};
use signex_app::task_driver::TaskDriver;

/// Send `message` and run every task it (transitively) produces to
/// completion, the way the iced runtime would - ERC and the Annotate preview
/// finish on background tasks, so a bare `update` leaves them pending. The
/// app gets a disk to save to, unless the test gave it a store of its own.
pub fn settle(app: &mut Signex, message: Message) {
    signex_app::test_adapter::saves_to_disk(app);
    send(app, message);
}

/// As [`settle`] in an app the test set up itself before it opened anything:
/// no bind and no recorded version the app lost is filled in.
pub fn send(app: &mut Signex, message: Message) {
    TaskDriver::new()
        .send(app, message)
        .expect("the task chain settled");
}

/// Run an already-returned `task` (and every task its messages produce) to
/// completion, feeding each message back through `update`.
pub fn settle_task(app: &mut Signex, task: Task<Message>) {
    TaskDriver::new()
        .settle(app, task)
        .expect("the task chain settled");
}

/// Mark the History panel as already showing the active tab, the state a
/// running app is in after its first refresh. The first `finish_update`
/// after a tab appears otherwise starts the panel's off-thread history
/// load (#1107), which a test counting or matching the tasks of one
/// message would see as an extra unit.
pub fn settle_history_panel(app: &mut Signex) {
    let d = &mut app.document_state;
    let document_view = &mut app.document_view;
    let path = d.tabs.get(d.active_tab).map(|t| t.path.clone());
    document_view.history.source_key = path.clone();
    document_view.history.active_path = path;
}

/// Show the active tab's history as a finished load leaves it, so a Restore
/// click is not refused for want of a loaded list.
pub fn list_active_history(app: &mut Signex) {
    let d = &mut app.document_state;
    let document_view = &mut app.document_view;
    document_view.history.active_path = d.tabs.get(d.active_tab).map(|tab| tab.path.clone());
    document_view.history.mode = signex_app::panels::history::HistoryRenderMode::Ready;
}
