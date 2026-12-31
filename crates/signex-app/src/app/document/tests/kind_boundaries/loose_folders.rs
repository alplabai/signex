//! Which tabs a person opens the folder of a loose document with
//! (`loose_binding.rs`): a sheet and a board, in the tab in view or in a
//! window of their own, and no other tab. Which ones is a maintainer
//! decision (docs/DECISIONS.md, 2026-12-24).

use std::path::Path;

use signex_io::StoreKey;

use super::tab;
use super::tab_files::every_tab;
use crate::app::root_binding::folder_key;
use crate::app::state::WindowKind;
use crate::app::state::document_kinds::in_reverse_order;
use crate::app::{Signex, TabKind};

/// Run `show` for every kind of tab, in an app with ports and no project, and
/// check whose folder is asked for at the end of the update.
fn on_each_loose_tab(show: impl Fn(&mut Signex, &TabKind, &Path)) {
    let (mut app, _task) = Signex::new();
    crate::test_adapter::saves_to_disk(&mut app);
    for (index, kind) in every_tab().into_iter().enumerate() {
        let folder = Path::new("/w").join(format!("loose-{index}"));
        show(&mut app, &kind, &folder.join("shown"));
        let _binds = app.sync_loose_folder_binds();

        let asked: Vec<StoreKey> = (app.document_state.admission.loose_folders())
            .cloned()
            .collect();
        let is_granted = matches!(kind, TabKind::Schematic | TabKind::Pcb);
        let want: Vec<StoreKey> = is_granted
            .then(|| folder_key(&folder).expect("a key"))
            .into_iter()
            .collect();
        assert_eq!(asked, want, "{kind:?}");
    }
}

#[test]
fn a_sheet_or_a_board_in_view_has_its_folder_bound_and_no_other_tab() {
    on_each_loose_tab(|app, kind, path| {
        app.document_state.tabs = vec![tab(path, kind.clone())];
        app.document_state.active_tab = 0;
    });
}

#[test]
fn a_sheet_or_a_board_in_its_own_window_has_its_folder_bound_and_no_other_tab() {
    on_each_loose_tab(|app, kind, path| {
        let front = tab(Path::new("/w/front/shown"), TabKind::GerberViewer);
        app.document_state.tabs = vec![front, tab(path, kind.clone())];
        app.document_state.active_tab = 0;
        let window = WindowKind::UndockedTab {
            path: path.to_path_buf(),
            title: "shown".into(),
        };
        app.ui_state.windows.clear();
        app.ui_state
            .windows
            .insert(iced::window::Id::unique(), window);
    });
}

/// Behind another tab nothing is shown, so nothing is bound.
#[test]
fn a_tab_behind_another_binds_nothing() {
    let (mut app, _task) = Signex::new();
    crate::test_adapter::saves_to_disk(&mut app);
    let front = tab(Path::new("/w/front/shown"), TabKind::GerberViewer);
    let mut tabs = vec![front];
    tabs.extend((every_tab().into_iter()).map(|kind| tab(Path::new("/w/behind/shown"), kind)));
    app.document_state.tabs = tabs;
    app.document_state.active_tab = 0;
    let _binds = app.sync_loose_folder_binds();
    assert_eq!(app.document_state.admission.loose_folders().count(), 0);
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_loose_folder_is_bound_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 3] = [
        a_sheet_or_a_board_in_view_has_its_folder_bound_and_no_other_tab,
        a_sheet_or_a_board_in_its_own_window_has_its_folder_bound_and_no_other_tab,
        a_tab_behind_another_binds_nothing,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
