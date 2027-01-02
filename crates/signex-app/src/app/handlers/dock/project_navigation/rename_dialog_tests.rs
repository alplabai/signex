//! The Rename dialog (mockup row 23): the sheet symbols it names, the name clash it
//! shows at once and the focused field it opens with.

use signex_widgets::tree_view::TreeKey;

use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::runtime::sheet_tree_tests::{settle, write_sheet};
use crate::app::state::document_kinds::names_of_other_kinds;
use crate::app::{Message, ProjectTreeAction, RenameMsg, Signex};

fn row_key(app: &Signex, path: &[&str]) -> TreeKey {
    let mut key = vec![
        app.document_state.projects[0].id.to_string(),
        "Source Documents".to_string(),
    ];
    key.extend(path.iter().map(|s| s.to_string()));
    key
}

/// A project of `top.snxsch` placing `child.snxsch` twice, as "U_power" and
/// "U_aux", both on disk and walked.
fn hierarchy(dir: &std::path::Path) -> Signex {
    let mut top = sheet_with_net("R_TOP", "N", &["child.snxsch", "child.snxsch"]);
    for (symbol, name) in top.child_sheets.iter_mut().zip(["U_power", "U_aux"]) {
        symbol.name = name.to_string();
        symbol.uuid = uuid::Uuid::now_v7();
    }
    let text = signex_types::format::SnxSchematic::new(top)
        .write_string()
        .expect("encode");
    std::fs::write(dir.join("top.snxsch"), text).expect("write top");
    write_sheet(dir, "child.snxsch", &[]);
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch", "child.snxsch"]);
    settle(&mut app, false);
    app
}

fn open(app: &mut Signex, path: &[&str]) -> iced::Task<Message> {
    let key = row_key(app, path);
    app.handle_project_tree_action(ProjectTreeAction::OpenRenameDialog(key))
}

/// Renaming a placed sheet lists the symbols of its own project that place
/// it (the ones the rename re-points); a sheet nobody places lists none.
#[test]
fn the_dialog_names_the_sheet_symbols_that_place_the_file() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());

    let _ = open(&mut app, &["top.snxsch", "child.snxsch"]);
    let dialog = app.ui_state.rename_dialog.clone().expect("dialog opens");
    let mut names: Vec<&str> = dialog
        .placing_symbols
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["U_aux", "U_power"], "{:?}", dialog.placing_symbols);
    assert!(
        dialog
            .placing_symbols
            .iter()
            .all(|s| s.parent == tmp.path().join("top.snxsch")),
        "{:?}",
        dialog.placing_symbols
    );

    app.ui_state.rename_dialog = None;
    let _ = open(&mut app, &["top.snxsch"]);
    let dialog = app.ui_state.rename_dialog.clone().expect("dialog opens");
    assert!(
        dialog.placing_symbols.is_empty(),
        "nobody places the top sheet"
    );
}

/// The field starts with the whole current name. Opening asks for the field's
/// focus and select-all and nothing else (mockup row 23: the field opens
/// focused, the stem selected, also when the dialog shows in the main
/// window); once the dialog's own window exists it asks again, and no other
/// dialog's window does that.
#[test]
fn the_name_field_is_focused_once_the_window_opens() {
    use crate::app::state::ModalId;
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    assert_eq!(
        app.focus_rename_field_once_open(ModalId::RenameDialog)
            .units(),
        0,
        "no dialog, nothing to focus"
    );
    let opened = open(&mut app, &["top.snxsch"]);
    let dialog = app.ui_state.rename_dialog.as_ref().expect("dialog opens");
    assert_eq!(dialog.buffer, "top.snxsch");
    assert!(dialog.name_clash.is_none());
    let focus = app
        .focus_rename_field_once_open(ModalId::RenameDialog)
        .units();
    assert_ne!(focus, 0, "the focus and select-all task");
    assert_eq!(
        opened.units(),
        focus,
        "opening asks for the focus and select-all, no other work"
    );
    assert_eq!(
        app.focus_rename_field_once_open(ModalId::RemoveDialog)
            .units(),
        0
    );
}

/// A name another file of the folder has is shown as soon as it is typed and
/// Rename is refused while it stands, Enter included; nothing moves. A new
/// name, or the file's own, clears it.
#[test]
fn a_name_the_folder_already_has_is_shown_and_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    let _ = open(&mut app, &["top.snxsch", "child.snxsch"]);

    let _ = app.update(Message::Rename(RenameMsg::BufferChanged(
        "top.snxsch".to_string(),
    )));
    let dialog = app.ui_state.rename_dialog.as_ref().expect("dialog");
    assert_eq!(dialog.name_clash.as_deref(), Some("top.snxsch"));

    // Submit goes through update; the units are counted on the handler,
    // because update() also carries the batched background tasks.
    let _ = app.update(Message::Rename(RenameMsg::Submit));
    let submitted = app.handle_rename_submit();
    assert_eq!(submitted.units(), 0, "no move starts");
    assert!(
        app.ui_state.rename_dialog.is_some(),
        "the dialog stays open"
    );
    assert!(tmp.path().join("child.snxsch").exists());
    assert!(
        app.document_state
            .pending_path_ops
            .blocking_write(&tmp.path().join("child.snxsch"))
            .is_none(),
        "no rename is registered"
    );

    for free in ["power_stage.snxsch", "child.snxsch"] {
        let _ = app.update(Message::Rename(RenameMsg::BufferChanged(free.to_string())));
        let dialog = app.ui_state.rename_dialog.as_ref().expect("dialog");
        assert!(dialog.name_clash.is_none(), "{free}");
    }
}

/// Another kind's extension is refused with the file and the kind named: no
/// move starts, and the file, a file under that name and the parent's bytes
/// stay. Any other new extension is refused in today's words.
#[test]
fn a_sheet_is_not_renamed_to_another_kinds_name() {
    const THERE: &[u8] = b"already there";
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    let top = tmp.path().join("top.snxsch");
    let child = tmp.path().join("child.snxsch");
    let bytes = |path: &std::path::Path| std::fs::read(path).expect("a file");
    let (parent_before, child_before) = (bytes(&top), bytes(&child));
    let _ = open(&mut app, &["top.snxsch", "child.snxsch"]);
    let submit = |app: &mut Signex, name: &str| {
        let _ = app.update(Message::Rename(RenameMsg::BufferChanged(name.to_owned())));
        let submitted = app.handle_rename_submit();
        assert_eq!(submitted.units(), 0, "{name}: no move starts");
        let dialog = app.ui_state.rename_dialog.as_ref();
        let dialog = dialog.expect("the dialog stays open");
        dialog.error.clone().expect("the dialog says why")
    };

    for (name, noun) in names_of_other_kinds("sub") {
        let target = tmp.path().join(&name);
        for has_file in [false, true] {
            if has_file {
                std::fs::write(&target, THERE).expect("an existing file");
            }
            let why = submit(&mut app, &name);
            assert!(why.contains(&name) && why.contains(noun), "{name}: {why}");
            assert_eq!(target.exists(), has_file, "{name}");
        }
        assert_eq!(bytes(&target), THERE, "{name}");
        std::fs::remove_file(&target).expect("removed");
    }
    let why = submit(&mut app, "sub.txt");
    assert!(why.contains("must stay \".snxsch\""), "{why}");
    assert_eq!(bytes(&top), parent_before, "the links");
    assert_eq!(bytes(&child), child_before);
}

/// An edit clears the last refusal and keeps the whole name the field
/// composed (stem plus the fixed extension).
#[test]
fn an_edit_keeps_the_composed_name_and_clears_the_last_error() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    let _ = open(&mut app, &["top.snxsch", "child.snxsch"]);
    app.set_rename_error("Name cannot be empty.");
    let _ = app.update(Message::Rename(RenameMsg::BufferChanged(
        "power_stage.snxsch".to_string(),
    )));
    let dialog = app.ui_state.rename_dialog.as_ref().expect("dialog");
    assert_eq!(dialog.buffer, "power_stage.snxsch");
    assert!(dialog.error.is_none());
}

/// Rename Project opens with its field focused too (mockup row 23), from the
/// project tree and from the Project tab's Rename…; a closed project opens
/// nothing and focuses nothing.
#[test]
fn rename_project_opens_with_the_field_focused() {
    use crate::app::state::ModalId;
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    let opened = app.open_project_rename_dialog(vec![0]);
    let focus = app
        .focus_rename_field_once_open(ModalId::RenameDialog)
        .units();
    assert_ne!(focus, 0);
    assert_eq!(opened.units(), focus);

    app.ui_state.rename_dialog = None;
    let project_id = app.document_state.projects[0].id;
    let from_tab =
        app.dispatch_project_tab_message(crate::app::project_tab::ProjectTabMsg::RenameRequested {
            project_id,
        });
    assert!(app.ui_state.rename_dialog.is_some(), "the tab opens it");
    assert_eq!(from_tab.units(), focus);

    app.ui_state.rename_dialog = None;
    assert_eq!(app.open_project_rename_dialog(vec![9]).units(), 0);
    assert!(app.ui_state.rename_dialog.is_none());
}

/// A project rename has no clash check here: its own checks run on submit.
#[test]
fn a_project_rename_is_not_checked_against_the_files() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut app = hierarchy(tmp.path());
    let _ = app.open_project_rename_dialog(vec![0]);
    let _ = app.update(Message::Rename(RenameMsg::BufferChanged("top".to_string())));
    let dialog = app.ui_state.rename_dialog.as_ref().expect("dialog");
    assert!(dialog.is_project_rename);
    assert!(dialog.name_clash.is_none());
    assert!(dialog.placing_symbols.is_empty());
}

/// Mockup row 23: "No sheet symbols place this file." waits for the
/// hierarchy walk. Before it lands no symbol can be ruled out: no line, and
/// the window is as tall as with no line; once it lands the line shows and
/// the window grows to hold it.
#[test]
fn the_no_symbols_line_waits_for_the_hierarchy_walk() {
    use crate::app::state::ModalId;
    const NONE: &str = "No sheet symbols place this file.";
    let tmp = tempfile::tempdir().expect("tempdir");
    write_sheet(tmp.path(), "top.snxsch", &[]);
    let mut app = app_workspace(&tmp.path().to_string_lossy(), &["top.snxsch"]);
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.first_run_tour_open = false;
    // Wanted, not walked yet.
    app.refresh_panel_ctx();
    let shows_none = |app: &Signex| {
        let window = iced::Size::new(1400.0, 900.0);
        crate::layout_probe::lay_out_texts(app.view(main), window)
            .iter()
            .any(|t| t.text == NONE)
    };
    // The height of `dialog` with no project, which never shows the line.
    fn height_without_line(app: &mut Signex, dialog: &crate::app::RenameDialogState) -> f32 {
        let mut bare = dialog.clone();
        bare.project_id = None;
        let shown = app.ui_state.rename_dialog.replace(Box::new(bare));
        let height = app.modal_window_size(ModalId::RenameDialog).height;
        app.ui_state.rename_dialog = shown;
        height
    }

    let _ = open(&mut app, &["top.snxsch"]);
    let dialog = app.ui_state.rename_dialog.clone().expect("dialog opens");
    assert!(dialog.project_id.is_some());
    assert!(!dialog.placing_known, "the walk has not landed");
    assert!(!dialog.says_no_symbols_place_it());
    assert!(!shows_none(&app));
    let base = height_without_line(&mut app, &dialog);
    assert_eq!(app.modal_window_size(ModalId::RenameDialog).height, base);

    // Once the walk lands, a new open knows nobody places the sheet.
    app.ui_state.rename_dialog = None;
    settle(&mut app, false);
    let _ = open(&mut app, &["top.snxsch"]);
    let dialog = app.ui_state.rename_dialog.clone().expect("dialog opens");
    assert!(dialog.placing_known, "the walk has landed");
    assert!(dialog.placing_symbols.is_empty());
    assert!(shows_none(&app));
    let base = height_without_line(&mut app, &dialog);
    assert!(app.modal_window_size(ModalId::RenameDialog).height > base);
}
