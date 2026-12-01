//! Rename Sheet opens with the name stem selected, so typing replaces it
//! (mockup row 23). Drives the real open flow and applies the widget
//! operations it asks for to laid-out windows, the way the runtime does:
//! the open-time ones to the main window, and, for a dialog in its own
//! window, the ones its window-opened message asks for to both windows.

use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Operation;
use iced::advanced::widget::operation::Outcome;
use iced::keyboard::{self, Key};
use iced_runtime::UserInterface;
use iced_runtime::user_interface::Cache;
use signex_widgets::tree_view::TreeKey;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::runtime::sheet_tree_tests::{settle, write_sheet};
use crate::app::state::ModalId;
use crate::app::{ContextMenuMsg, Message, ProjectTreeAction, RenameMsg, Signex, WindowMsg};

const MAIN_SIZE: iced::Size = iced::Size::new(1400.0, 900.0);
const DIALOG_SIZE: iced::Size = iced::Size::new(800.0, 700.0);

type Ui<'a> = UserInterface<'a, Message, iced::Theme, iced::Renderer>;

/// A project of one sheet, `top.snxsch`, with a main window. `detaches`
/// says whether the main window has opened, so dialogs get their own.
fn project(dir: &std::path::Path, detaches: bool) -> (Signex, iced::window::Id) {
    write_sheet(dir, "top.snxsch", &[]);
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    settle(&mut app, false);
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.main_window_opened = detaches;
    app.ui_state.first_run_tour_open = false;
    (app, main)
}

fn open_rename_on_top(app: &mut Signex) -> iced::Task<Message> {
    let key: TreeKey = vec![
        app.document_state.projects[0].id.to_string(),
        "Source Documents".to_string(),
        "top.snxsch".to_string(),
    ];
    app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::OpenRenameDialog(key),
    )))
}

/// The widget operations `task` hands the runtime, in order, until nothing
/// more arrives (work that never finishes is left).
fn ready_operations(task: iced::Task<Message>) -> Vec<Box<dyn Operation>> {
    use futures::StreamExt as _;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let _entered = runtime.enter();
    // Poll as the runtime does: an item still pending (other work the open
    // started) does not stop the operations queued behind it; give up only
    // when nothing arrives for a while.
    runtime.block_on(async {
        let mut operations = Vec::new();
        let wait = std::time::Duration::from_millis(500);
        while let Ok(Some(action)) = tokio::time::timeout(wait, stream.next()).await {
            if let iced_runtime::Action::Widget(operation) = action {
                operations.push(operation);
            }
        }
        operations
    })
}

/// The interface of `window` laid out at `size`, reusing `cache`.
fn build(app: &Signex, window: iced::window::Id, size: iced::Size, cache: Cache) -> Ui<'_> {
    let mut renderer = crate::layout_probe::headless_renderer();
    Ui::build(app.view(window), size, cache, &mut renderer)
}

/// Run each operation over every window, chained ones included, as the
/// runtime's widget action does.
fn apply(operations: Vec<Box<dyn Operation>>, uis: &mut [&mut Ui<'_>]) {
    let renderer = crate::layout_probe::headless_renderer();
    for operation in operations {
        let mut current = Some(operation);
        while let Some(mut operation) = current.take() {
            for ui in uis.iter_mut() {
                ui.operate(&renderer, operation.as_mut());
            }
            if let Outcome::Chain(next) = operation.finish() {
                current = Some(next);
            }
        }
    }
}

/// The name the Rename field sends when "x" is typed into `ui`, if any.
fn typed_x(ui: &mut Ui<'_>) -> Option<String> {
    let mut renderer = crate::layout_probe::headless_renderer();
    let key = Key::Character("x".into());
    let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyX),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: Some("x".into()),
        repeat: false,
    });
    let mut published = Bus::new();
    let _ = ui.update(
        &iced::window::Headless,
        &Waker::noop(),
        std::slice::from_ref(&event),
        iced::mouse::Cursor::Unavailable,
        &mut renderer,
        &mut published,
    );
    published.into_iter().find_map(|m| match m {
        Message::Rename(RenameMsg::BufferChanged(name)) => Some(name),
        _ => None,
    })
}

/// In the main window: the open asks for the focus and the selection, so
/// the first key typed replaces the whole stem and the extension stays.
#[test]
fn rename_in_the_main_window_opens_with_the_stem_selected() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, main) = project(tmp.path(), false);
    let opened = open_rename_on_top(&mut app);
    assert!(app.detached_window_of(ModalId::RenameDialog).is_none());
    let operations = ready_operations(opened);
    let mut ui = build(&app, main, MAIN_SIZE, Cache::default());
    apply(operations, &mut [&mut ui]);
    assert_eq!(typed_x(&mut ui).as_deref(), Some("x.snxsch"));
}

/// In its own window: the open-time focus finds no window yet, so the field
/// is not focused until the window-opened message asks again; then the
/// first key typed replaces the whole stem and the extension stays.
#[test]
fn rename_in_its_own_window_selects_the_stem_once_the_window_opens() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, main) = project(tmp.path(), true);
    let opened = open_rename_on_top(&mut app);
    let window = app
        .detached_window_of(ModalId::RenameDialog)
        .expect("Rename has its own window");

    // The open: the main window (no field there now) takes the operations.
    let main_cache = {
        let mut ui = build(&app, main, MAIN_SIZE, Cache::default());
        apply(ready_operations(opened), &mut [&mut ui]);
        ui.into_cache()
    };
    // The window is created with its interface built from the Model.
    let window_cache = {
        let mut ui = build(&app, window, DIALOG_SIZE, Cache::default());
        // Control: nothing has focused the field in the new window yet.
        assert_eq!(typed_x(&mut ui), None, "the field is not focused yet");
        ui.into_cache()
    };

    let settled = app.update(Message::Window(WindowMsg::DetachedModalOpened {
        modal: ModalId::RenameDialog,
        id: window,
    }));
    let operations = ready_operations(settled);
    let mut main_ui = build(&app, main, MAIN_SIZE, main_cache);
    let mut window_ui = build(&app, window, DIALOG_SIZE, window_cache);
    apply(operations, &mut [&mut main_ui, &mut window_ui]);
    assert_eq!(typed_x(&mut window_ui).as_deref(), Some("x.snxsch"));
    assert_eq!(typed_x(&mut main_ui), None, "the main window has no field");
}
