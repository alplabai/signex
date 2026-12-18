//! Esc closes an open prefix or unit menu of a range filter or of the
//! component editor's Parameters tab before anything else Esc does there
//! (#2573), as it closes the Edit Component dialog's menu first.

use crate::app::Signex;
use crate::app::dispatch::input::InputTarget;
use crate::app::state::WindowKind;
use crate::library::state::EditorAddress;

impl Signex {
    /// Close the menu open in the window Esc was typed in; `true` if one
    /// was. A component editor window answers for its own editor only; the
    /// main window for the Place Component picker, the Library Browser
    /// tabs and the editors shown inline.
    pub(crate) fn close_measurement_menu_in(&mut self, window: Option<iced::window::Id>) -> bool {
        close_measurement_menu_in(self, window)
    }

    fn close_main_window_menu(&mut self) -> bool {
        close_main_window_menu(self)
    }
}

fn close_measurement_menu_in(app: &mut Signex, window: Option<iced::window::Id>) -> bool {
    match app.input_target(window) {
        InputTarget::ComponentEditor => {
            let address = window.and_then(|id| editor_window_address(app, id));
            address.is_some_and(|address| {
                app.library
                    .editors
                    .get_mut(&address)
                    .is_some_and(|gui| gui.params_unit_menu.take().is_some())
            })
        }
        InputTarget::Main => app.close_main_window_menu(),
        InputTarget::UndockedTab | InputTarget::DetachedModal(_) | InputTarget::DetachedPanel => {
            false
        }
    }
}

fn close_main_window_menu(app: &mut Signex) -> bool {
    let in_windows: Vec<EditorAddress> = app
        .ui_state
        .windows
        .keys()
        .filter_map(|id| editor_window_address(app, *id))
        .collect();
    let library = &mut app.library;
    if let Some(picker) = library.picker.as_mut()
        && picker.range_filters.close_prefix_menu()
    {
        return true;
    }
    if library
        .library_browsers
        .values_mut()
        .any(|b| b.range_filters.close_prefix_menu())
    {
        return true;
    }
    library
        .editors
        .iter_mut()
        .filter(|(address, _)| !in_windows.contains(address))
        .any(|(_, gui)| gui.params_unit_menu.take().is_some())
}

/// The editor a component editor window shows.
fn editor_window_address(app: &Signex, id: iced::window::Id) -> Option<EditorAddress> {
    match app.ui_state.windows.get(&id)? {
        WindowKind::ComponentEditor {
            library_path,
            table,
            row_id,
        } => Some(EditorAddress::new(
            library_path.clone(),
            table.clone(),
            *row_id,
        )),
        _ => None,
    }
}
