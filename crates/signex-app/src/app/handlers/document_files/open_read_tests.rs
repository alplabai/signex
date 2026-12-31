//! #859 — opening a schematic, PCB or primitive reads the file on a worker;
//! the tab is installed only by a completion that is still current.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use super::restore_commit_tests::{collect_messages, run_task};
use super::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectTreeAction, Signex, TabKind};

pub(super) fn write_schematic(path: &Path) {
    let text = signex_types::format::SnxSchematic::new(signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        ..Default::default()
    })
    .write_string()
    .expect("encode");
    std::fs::write(path, text).expect("write schematic");
}

fn write_pcb(path: &Path) {
    let text = signex_types::format::SnxPcb::new(empty_board())
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write pcb");
}

fn write_symbol(path: &Path) {
    use signex_library::{Symbol, SymbolFile};
    let text = SymbolFile::from_symbol(Symbol::empty("s"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(path, text).expect("write symbol");
}

fn workspace(dir: &Path) -> Signex {
    let _ = crate::diagnostics::init_logging();
    app_workspace(&dir.to_string_lossy(), &[])
}

/// [`workspace`] with the native ports and the project's folder bound as a
/// store root, as a project open leaves it: a tree symbol open reads
/// through them.
fn bound_workspace(dir: &Path) -> Signex {
    let mut app = workspace(dir);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("the native set has every required port");
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, dir);
    run_task(&mut app, bind);
    app
}

/// Double-click `name` in the project tree: the task it returns, unrun.
pub(super) fn open_from_tree(app: &mut Signex, name: &str) -> iced::Task<Message> {
    app.open_project_tree_document(&[0], name.to_string())
        .expect("accepted")
}

fn apply(app: &mut Signex, messages: Vec<Message>) {
    for message in messages {
        let next = app.update(message);
        run_task(app, next);
    }
}

fn tabs_for(app: &Signex, path: &Path) -> usize {
    app.document_state
        .tabs
        .iter()
        .filter(|t| t.path == path)
        .count()
}

fn logged(app: &Signex, needle: &str) -> bool {
    app.document_view
        .panel_ctx
        .diagnostics
        .iter()
        .any(|entry| entry.message.contains(needle))
}

#[test]
fn a_tree_schematic_opens_only_when_its_read_completes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let task = open_from_tree(&mut app, "a.snxsch");
    assert!(app.document_state.tabs.is_empty(), "update() did not read");
    assert!(app.document_state.pending_opens.contains(&path));
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &path), 1);
    let tab = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(tab.title, "a");
    assert!(matches!(tab.kind, TabKind::Schematic));
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(app.document_state.engines.contains_key(&path));
    assert!(!app.document_state.pending_opens.contains(&path));
    assert!(app.document_view.error_notice.is_none());
}

/// #2326: the tree opens every file the sheet kind claims, in any letter
/// case, as File > Open does.
#[test]
fn a_tree_row_opens_a_sheet_by_each_extension_of_a_sheet() {
    for name in ["child.standard_sch", "CHILD.SNXSCH"] {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(name);
        write_schematic(&path);
        let mut app = workspace(dir.path());

        let task = open_from_tree(&mut app, name);
        run_task(&mut app, task);

        assert_eq!(tabs_for(&app, &path), 1, "{name}");
        let tab = &app.document_state.tabs[app.document_state.active_tab];
        assert!(matches!(tab.kind, TabKind::Schematic), "{name}");
        assert!(app.document_state.engines.contains_key(&path), "{name}");
        assert!(!app.document_state.is_document_dirty(&path), "{name}");
    }
}

#[test]
fn a_tree_pcb_opens_only_when_its_read_completes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("b.snxpcb");
    write_pcb(&path);
    let mut app = workspace(dir.path());
    let task = open_from_tree(&mut app, "b.snxpcb");
    assert!(app.document_state.tabs.is_empty());
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &path), 1);
    assert!(matches!(app.document_state.tabs[0].kind, TabKind::Pcb));
    assert_eq!(app.document_state.tabs[0].title, "b");
}

#[test]
fn a_corrupt_tree_schematic_logs_the_reason_before_the_path_and_opens_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("bad.snxsch");
    std::fs::write(&path, "not a schematic").expect("write");
    let mut app = workspace(dir.path());
    let task = open_from_tree(&mut app, "bad.snxsch");
    run_task(&mut app, task);
    assert!(app.document_state.tabs.is_empty(), "no half-opened tab");
    assert!(!app.document_state.pending_opens.contains(&path));
    assert!(
        app.document_view.error_notice.is_none(),
        "log only, as before"
    );
    assert!(logged(&app, &format!("parse schematic {}", path.display())));
    assert!(logged(&app, "Failed to open project tree document"));
}

#[test]
fn a_missing_tree_file_says_so_and_a_retry_is_possible() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("gone.snxpcb");
    let mut app = workspace(dir.path());
    let task = open_from_tree(&mut app, "gone.snxpcb");
    run_task(&mut app, task);
    assert!(app.document_state.tabs.is_empty());
    assert!(logged(
        &app,
        &format!("project tree file does not exist: {}", path.display())
    ));
    write_pcb(&path);
    let task = open_from_tree(&mut app, "gone.snxpcb");
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &path), 1, "not stuck loading");
}

#[test]
fn opening_the_same_tree_file_twice_concurrently_makes_one_tab() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let first = open_from_tree(&mut app, "a.snxsch");
    let second = open_from_tree(&mut app, "a.snxsch");
    assert_eq!(first.units(), 1);
    assert_eq!(second.units(), 0, "the second click spawns no read");
    run_task(&mut app, first);
    run_task(&mut app, second);
    assert_eq!(tabs_for(&app, &path), 1);
}

#[test]
fn closing_all_documents_makes_an_in_flight_open_stale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let messages = collect_messages(open_from_tree(&mut app, "a.snxsch"));
    let close = app.handle_project_tree_action(ProjectTreeAction::CloseAllDocuments);
    run_task(&mut app, close);
    apply(&mut app, messages);
    assert!(
        app.document_state.tabs.is_empty(),
        "the stale read is dropped"
    );
    assert!(!app.document_state.engines.contains_key(&path));
    let task = open_from_tree(&mut app, "a.snxsch");
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &path), 1, "a fresh open still works");
}

#[test]
fn closing_the_project_makes_an_in_flight_open_stale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let messages = collect_messages(open_from_tree(&mut app, "a.snxsch"));
    let close = app.handle_project_tree_action(ProjectTreeAction::CloseProject(vec![
        app.document_state.projects[0].id.to_string(),
    ]));
    run_task(&mut app, close);
    assert!(app.document_state.projects.is_empty(), "project closed");
    apply(&mut app, messages);
    assert!(app.document_state.tabs.is_empty());
}

#[test]
fn a_reopen_after_a_cancel_is_not_overwritten_by_the_old_completion() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let old = collect_messages(open_from_tree(&mut app, "a.snxsch"));
    app.cancel_in_flight_reads();
    let new = open_from_tree(&mut app, "a.snxsch");
    apply(&mut app, old);
    assert!(app.document_state.tabs.is_empty(), "old generation dropped");
    assert!(
        app.document_state.pending_opens.contains(&path),
        "the new claim survives the old completion"
    );
    run_task(&mut app, new);
    assert_eq!(tabs_for(&app, &path), 1);
}

#[test]
fn a_tab_opened_by_another_route_meanwhile_is_not_duplicated() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let messages = collect_messages(open_from_tree(&mut app, "a.snxsch"));
    app.open_schematic_tab(path.clone(), "a".into(), Default::default());
    apply(&mut app, messages);
    assert_eq!(tabs_for(&app, &path), 1);
}

#[test]
fn a_tree_symbol_opens_on_completion_and_a_corrupt_one_raises_the_card() {
    let dir = tempfile::tempdir().expect("tempdir");
    let good = dir.path().join("g.snxsym");
    let bad = dir.path().join("b.snxsym");
    write_symbol(&good);
    std::fs::write(&bad, "not a symbol").expect("write");
    let mut app = bound_workspace(dir.path());

    let task = open_from_tree(&mut app, "g.snxsym");
    assert!(app.document_state.tabs.is_empty());
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &good), 1);
    assert!(app.document_state.symbol_editors.contains_key(&good));
    assert_eq!(app.document_state.active_path, None);

    let task = open_from_tree(&mut app, "b.snxsym");
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &bad), 0, "no half-opened tab");
    assert!(!app.document_state.symbol_editors.contains_key(&bad));
    let card = app.document_view.error_notice.as_ref().expect("card");
    let detail = card.detail.render_en_us();
    assert!(
        detail.starts_with(&format!("could not parse {}", bad.display())),
        "{detail}"
    );
    assert!(logged(&app, "Failed to open primitive"));
}

#[test]
fn a_primitive_open_is_deduplicated_and_dropped_when_stale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path: PathBuf = dir.path().join("g.snxsym");
    write_symbol(&path);
    let mut app = workspace(dir.path());
    let first = app.handle_open_primitive(path.clone());
    let second = app.handle_open_primitive(path.clone());
    assert_eq!((first.units(), second.units()), (1, 0));
    let messages = collect_messages(first);
    app.cancel_in_flight_reads();
    apply(&mut app, messages);
    assert!(app.document_state.tabs.is_empty());
    assert!(app.document_state.symbol_editors.is_empty());
}

/// A symbol opened outside the project tree (`handle_open_primitive`, as the
/// library panel, File > Open and an agent's `open_document` do) reads from
/// disk as before, with no ports and no bound root: a valid file opens its
/// tab, and a missing one raises the card with the read error as trunk
/// words it.
#[test]
fn a_symbol_opened_outside_the_tree_reads_from_disk_and_a_missing_one_says_could_not_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let good: PathBuf = dir.path().join("g.snxsym");
    let missing: PathBuf = dir.path().join("m.snxsym");
    write_symbol(&good);
    let mut app = workspace(dir.path());

    let task = app.handle_open_primitive(good.clone());
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &good), 1, "the library open made its tab");
    assert!(app.document_state.symbol_editors.contains_key(&good));

    let task = app.handle_open_primitive(missing.clone());
    run_task(&mut app, task);
    assert_eq!(tabs_for(&app, &missing), 0, "no half-opened tab");
    let why = std::fs::read(&missing).expect_err("the file is missing");
    let card = app.document_view.error_notice.as_ref().expect("card");
    assert_eq!(
        card.detail.render_en_us(),
        format!("could not read {}: {why}", missing.display())
    );
}

#[test]
fn a_tree_footprint_opens_on_completion() {
    use signex_library::{Footprint, FootprintFile};
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("f.snxfpt");
    let text = FootprintFile::from_footprint(Footprint::empty("f"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(&path, text).expect("write");
    let mut app = workspace(dir.path());
    let task = open_from_tree(&mut app, "f.snxfpt");
    assert!(app.document_state.tabs.is_empty());
    run_task(&mut app, task);
    assert!(app.document_state.footprint_editors.contains_key(&path));
    assert!(matches!(
        app.document_state.tabs[0].kind,
        TabKind::FootprintEditor(_)
    ));
}

/// #3791: opening a symbol or footprint draft from its file is no change
/// (ADR-0008 D7): neither gets a revision a consent ticket would hash.
#[test]
fn a_tree_draft_open_moves_no_revision() {
    use signex_library::{Footprint, FootprintFile};
    let dir = tempfile::tempdir().expect("tempdir");
    let symbol = dir.path().join("g.snxsym");
    write_symbol(&symbol);
    let footprint = dir.path().join("f.snxfpt");
    let text = FootprintFile::from_footprint(Footprint::empty("f"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(&footprint, text).expect("write");
    let mut app = bound_workspace(dir.path());
    for (name, path) in [("g.snxsym", &symbol), ("f.snxfpt", &footprint)] {
        let task = open_from_tree(&mut app, name);
        run_task(&mut app, task);
        assert!(app.document_state.holds_document(path), "{name} open");
        app.document_state.track_document_revisions();
        let revision = app.document_state.dirty_docs.revisions.get(path);
        assert_eq!(revision, None, "{name}");
    }
}

#[test]
fn file_open_then_close_all_then_file_open_again_makes_one_tab() {
    use crate::app::FileMsg;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let first = app.update(Message::File(FileMsg::Opened(Some(path.clone()))));
    let messages = collect_messages(first);
    let close = app.handle_project_tree_action(ProjectTreeAction::CloseAllDocuments);
    run_task(&mut app, close);
    let second = app.update(Message::File(FileMsg::Opened(Some(path.clone()))));
    assert_eq!(
        second.units(),
        0,
        "the File > Open claim survived Close All"
    );
    apply(&mut app, messages);
    assert_eq!(tabs_for(&app, &path), 1);
}

/// File > Open `path`: the task it returns, unrun.
fn open_from_dialog(app: &mut Signex, path: &Path) -> iced::Task<Message> {
    app.update(Message::File(crate::app::FileMsg::Opened(Some(
        path.to_path_buf(),
    ))))
}

fn tab_index(app: &Signex, path: &Path) -> usize {
    app.document_state
        .tabs
        .iter()
        .position(|tab| tab.path == path)
        .expect("a tab for the file")
}

fn path_in_front(app: &Signex) -> &Path {
    &app.document_state.tabs[app.document_state.active_tab].path
}

/// Click the tab of `path` on the main window's strip.
fn click_tab(app: &mut Signex, path: &Path) {
    let window_id = app.ui_state.main_window_id.expect("the main window");
    let msg = crate::tab_bar::TabMessage::Select(tab_index(app, path));
    let switched = app.update(Message::Tab { window_id, msg });
    run_task(app, switched);
}

/// Draw a wire on the sheet in view and return its id.
fn draw_wire(app: &mut Signex) -> uuid::Uuid {
    use signex_types::schematic::{Point, Wire};
    let wire = Wire {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.16, 10.16),
        end: Point::new(30.48, 10.16),
        ..Default::default()
    };
    let id = wire.uuid;
    let command = signex_engine::Command::PlaceWireSegment { wire };
    assert!(app.apply_engine_command(command, true, true), "the edit");
    id
}

fn wire_ids(app: &Signex, path: &Path) -> Vec<uuid::Uuid> {
    let engine = &app.document_state.engines[path];
    engine.document().wires.iter().map(|w| w.uuid).collect()
}

/// A sheet and a board asked for while the project's folder is still being
/// bound are open once everything has answered, one tab each.
#[test]
fn a_sheet_and_a_board_asked_for_before_the_folder_is_bound_both_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheet = dir.path().join("a.snxsch");
    let board = dir.path().join("b.snxpcb");
    write_schematic(&sheet);
    write_pcb(&board);
    for from_tree in [true, false] {
        let mut app = workspace(dir.path());
        app.configure_ports(crate::configure::native::native_ports())
            .expect("the native set has every required port");
        let project = app.document_state.projects[0].id;
        let bind = app.bind_project_root(project, dir.path());

        let opens = if from_tree {
            [
                open_from_tree(&mut app, "a.snxsch"),
                open_from_tree(&mut app, "b.snxpcb"),
            ]
        } else {
            [
                open_from_dialog(&mut app, &sheet),
                open_from_dialog(&mut app, &board),
            ]
        };
        for open in opens {
            run_task(&mut app, open);
        }
        run_task(&mut app, bind);

        assert_eq!(tabs_for(&app, &sheet), 1, "from the tree: {from_tree}");
        assert_eq!(tabs_for(&app, &board), 1, "from the tree: {from_tree}");
    }
}

/// Ask for `path` from the project tree or by File > Open: the task, unrun.
fn ask_for(app: &mut Signex, path: &Path, from_tree: bool) -> iced::Task<Message> {
    if from_tree {
        let name = path.file_name().expect("a name").to_string_lossy();
        open_from_tree(app, &name)
    } else {
        open_from_dialog(app, path)
    }
}

/// A sheet or a board of a bound project that is a link leading out of its
/// folder is not read, and the open says so; the file itself in its place
/// opens.
#[cfg(unix)]
#[test]
fn a_sheet_or_a_board_that_links_out_of_the_project_is_refused() {
    let away = tempfile::tempdir().expect("tempdir");
    write_schematic(&away.path().join("a.snxsch"));
    write_pcb(&away.path().join("b.snxpcb"));
    for name in ["a.snxsch", "b.snxpcb"] {
        for from_tree in [true, false] {
            let dir = tempfile::tempdir().expect("tempdir");
            let path = dir.path().join(name);
            std::os::unix::fs::symlink(away.path().join(name), &path).expect("a link");
            let mut app = bound_workspace(dir.path());

            let open = ask_for(&mut app, &path, from_tree);
            run_task(&mut app, open);

            let case = format!("{name}, from the tree: {from_tree}");
            assert!(app.document_state.tabs.is_empty(), "{case}");
            // The log line is cut at 160 bytes, a temp folder's path included.
            assert!(logged(&app, "it lies outside"), "{case}");
            assert!(!app.document_state.pending_opens.contains(&path), "{case}");

            std::fs::remove_file(&path).expect("unlink");
            std::fs::copy(away.path().join(name), &path).expect("the file itself");
            let open = ask_for(&mut app, &path, from_tree);
            run_task(&mut app, open);
            assert_eq!(tabs_for(&app, &path), 1, "{case}: a retry opens it");
        }
    }
}

/// A sheet that links to a file elsewhere in its bound project opens: the
/// document store reads it over the whole project folder, where the read of
/// a picked file reaches only the file's own folder.
#[cfg(unix)]
#[test]
fn a_sheet_that_links_within_its_bound_project_opens() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_schematic(&dir.path().join("real.snxsch"));
    std::fs::create_dir(dir.path().join("sub")).expect("a folder");
    let path = dir.path().join("sub/a.snxsch");
    std::os::unix::fs::symlink("../real.snxsch", &path).expect("a link");
    let mut app = bound_workspace(dir.path());
    let open = open_from_dialog(&mut app, &path);
    run_task(&mut app, open);
    assert_eq!(tabs_for(&app, &path), 1);
}

/// While the project's folder is still being bound, that sheet is read as a
/// picked file and refused; once the folder is bound it opens.
#[cfg(unix)]
#[test]
fn a_link_within_the_project_waits_for_the_folder_to_be_bound() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_schematic(&dir.path().join("real.snxsch"));
    std::fs::create_dir(dir.path().join("sub")).expect("a folder");
    let path = dir.path().join("sub/a.snxsch");
    std::os::unix::fs::symlink("../real.snxsch", &path).expect("a link");
    let mut app = workspace(dir.path());
    app.configure_ports(crate::configure::native::native_ports())
        .expect("the native set has every required port");
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, dir.path());

    let early = open_from_dialog(&mut app, &path);
    run_task(&mut app, early);
    assert_eq!(
        tabs_for(&app, &path),
        0,
        "refused while the folder is bound"
    );
    assert!(app.document_view.error_notice.is_some(), "with a card");

    run_task(&mut app, bind);
    let later = open_from_dialog(&mut app, &path);
    run_task(&mut app, later);
    assert_eq!(tabs_for(&app, &path), 1);
}

/// The project's folder replaced at its path after it was bound: a sheet of
/// the new folder is not opened as the project's.
#[cfg(unix)]
#[test]
fn a_sheet_of_a_replaced_project_folder_is_not_opened() {
    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = bound_workspace(dir.path());
    std::fs::rename(dir.path(), elsewhere.path().join("away")).expect("moved away");
    std::fs::create_dir(dir.path()).expect("a new folder at the path");
    write_schematic(&path);

    let open = open_from_dialog(&mut app, &path);
    run_task(&mut app, open);

    assert_eq!(tabs_for(&app, &path), 0);
    assert!(app.document_view.error_notice.is_some(), "with a card");
}

/// A symbol or a footprint of a shared library that is linked into a bound
/// project opens, as it can be saved there (DECISIONS 2026-12-25).
#[cfg(unix)]
#[test]
fn a_symbol_or_a_footprint_of_a_library_linked_into_a_bound_project_opens() {
    use signex_library::{Footprint, FootprintFile};
    let team = tempfile::tempdir().expect("tempdir");
    write_symbol(&team.path().join("g.snxsym"));
    let footprint = FootprintFile::from_footprint(Footprint::empty("f"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(team.path().join("f.snxfpt"), footprint).expect("write footprint");
    let dir = tempfile::tempdir().expect("tempdir");
    let library = dir.path().join("shared.snxlib");
    std::os::unix::fs::symlink(team.path(), &library).expect("a link");
    let mut app = bound_workspace(dir.path());
    for name in ["g.snxsym", "f.snxfpt"] {
        let path = library.join(name);
        let open = open_from_dialog(&mut app, &path);
        run_task(&mut app, open);
        assert_eq!(tabs_for(&app, &path), 1, "{name}");
    }
}

/// A file the person picks opens from a folder this user may enter but not
/// list, as macOS may keep Downloads from an app; a file this user may not
/// read is refused. A bound project's own read never goes by path. Skipped
/// as root, which lists any folder.
#[cfg(unix)]
#[test]
fn a_picked_file_opens_from_a_folder_that_cannot_be_listed() {
    use std::os::unix::fs::PermissionsExt;
    // SAFETY: `geteuid` has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let set_mode = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("the mode");
    };
    let project = tempfile::tempdir().expect("tempdir");
    let away = tempfile::tempdir().expect("tempdir");
    let within = project.path().join("sub");
    std::fs::create_dir(&within).expect("a folder");
    write_schematic(&within.join("a.snxsch"));
    for name in ["a.snxsch", "closed.snxsch"] {
        write_schematic(&away.path().join(name));
    }
    write_symbol(&away.path().join("g.snxsym"));
    set_mode(&away.path().join("closed.snxsch"), 0o000);
    let mut app = bound_workspace(project.path());
    for folder in [away.path(), &within] {
        set_mode(folder, 0o300);
    }

    let opened = [
        away.path().join("a.snxsch"),
        away.path().join("g.snxsym"),
        away.path().join("closed.snxsch"),
        within.join("a.snxsch"),
    ]
    .map(|path| {
        let open = open_from_dialog(&mut app, &path);
        run_task(&mut app, open);
        tabs_for(&app, &path)
    });

    for folder in [away.path(), &within] {
        set_mode(folder, 0o700);
    }
    assert_eq!(opened, [1, 1, 0, 0]);
}

/// What File > Open says of a file it cannot read or parse is the same with
/// the project's folder bound and without it, and the open can be repeated.
#[test]
fn a_file_open_that_fails_says_the_same_on_both_routes_and_can_be_repeated() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheet = dir.path().join("a.snxsch");
    let board = dir.path().join("b.snxpcb");
    for bound in [true, false] {
        let mut app = if bound {
            bound_workspace(dir.path())
        } else {
            workspace(dir.path())
        };
        for (path, what) in [(&sheet, "schematic"), (&board, "pcb")] {
            let contents = [None, Some(b"\xff\xfe".to_vec()), Some(b"nothing".to_vec())];
            for content in contents {
                match content {
                    Some(bytes) => std::fs::write(path, bytes).expect("write"),
                    None => drop(std::fs::remove_file(path)),
                }
                let said = match std::fs::read_to_string(path) {
                    Ok(_) => format!("parse {what} {}: ", path.display()),
                    Err(why) => format!("read {what} {}: {why}", path.display()),
                };
                let open = open_from_dialog(&mut app, path);
                run_task(&mut app, open);
                let card = app.document_view.error_notice.take().expect("card");
                let detail = card.detail.render_en_us();
                assert!(detail.starts_with(&said), "bound: {bound}: {detail}");
                assert!(app.document_state.tabs.is_empty(), "{detail}");
            }
        }
        write_schematic(&sheet);
        write_pcb(&board);
        for path in [&sheet, &board] {
            let open = open_from_dialog(&mut app, path);
            run_task(&mut app, open);
            assert_eq!(tabs_for(&app, path), 1, "bound: {bound}");
        }
    }
}

/// A second open of a bound project's sheet or board while the first is
/// being read starts no read and makes no second tab.
#[test]
fn a_second_open_of_a_bound_projects_file_starts_no_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_schematic(&dir.path().join("a.snxsch"));
    write_pcb(&dir.path().join("b.snxpcb"));
    for name in ["a.snxsch", "b.snxpcb"] {
        let path = dir.path().join(name);
        for from_tree in [true, false] {
            let mut app = bound_workspace(dir.path());
            let first = ask_for(&mut app, &path, from_tree);
            let read = collect_messages(first);
            let second = ask_for(&mut app, &path, from_tree);
            assert_eq!(second.units(), 0, "{name}, from the tree: {from_tree}");
            apply(&mut app, read);
            assert_eq!(app.document_state.tabs.len(), 1, "{name}");
        }
    }
}

/// A read through the project's store that ends after the sheet was opened
/// and edited another way leaves the unsaved edit alone.
#[test]
fn a_finished_read_keeps_the_unsaved_edits_of_the_open_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    for from_tree in [true, false] {
        let mut app = bound_workspace(dir.path());
        let read = collect_messages(ask_for(&mut app, &path, from_tree));
        app.open_schematic_tab(path.clone(), "a".into(), Default::default());
        let wire = draw_wire(&mut app);

        apply(&mut app, read);

        assert_eq!(tabs_for(&app, &path), 1, "from the tree: {from_tree}");
        assert_eq!(wire_ids(&app, &path), vec![wire], "the edit stays");
        assert!(app.document_state.is_document_dirty(&path));
    }
}

/// A sheet, a board or a symbol asked for from the project tree is dropped
/// when its project closes while the file is read.
#[test]
fn closing_the_project_drops_a_board_and_a_symbol_being_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_schematic(&dir.path().join("a.snxsch"));
    write_pcb(&dir.path().join("b.snxpcb"));
    write_symbol(&dir.path().join("g.snxsym"));
    for name in ["a.snxsch", "b.snxpcb", "g.snxsym"] {
        let mut app = bound_workspace(dir.path());
        let messages = collect_messages(open_from_tree(&mut app, name));
        assert!(!messages.is_empty(), "{name}: a read ran");
        let id = app.document_state.projects[0].id.to_string();
        let close = app.handle_project_tree_action(ProjectTreeAction::CloseProject(vec![id]));
        run_task(&mut app, close);
        apply(&mut app, messages);
        assert!(app.document_state.projects.is_empty(), "project closed");
        assert!(app.document_state.tabs.is_empty(), "{name} stayed closed");
    }
}

/// File > Open names a file, not a project's document: closing the project
/// while that file is read does not take the open back.
#[test]
fn a_file_open_being_read_still_lands_after_its_project_closed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let messages = collect_messages(open_from_dialog(&mut app, &path));
    let id = app.document_state.projects[0].id.to_string();
    let close = app.handle_project_tree_action(ProjectTreeAction::CloseProject(vec![id]));
    run_task(&mut app, close);
    apply(&mut app, messages);
    assert!(app.document_state.projects.is_empty(), "project closed");
    assert_eq!(tabs_for(&app, &path), 1);
}

/// The project tree and File > Open asked for one file while it was read:
/// whichever came first, the file lands once.
#[test]
fn a_file_asked_for_by_the_tree_and_by_file_open_lands_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_schematic(&dir.path().join("a.snxsch"));
    write_pcb(&dir.path().join("b.snxpcb"));
    for name in ["a.snxsch", "b.snxpcb"] {
        let path = dir.path().join(name);
        for tree_first in [true, false] {
            let mut app = workspace(dir.path());
            let (first, second) = if tree_first {
                let tree = open_from_tree(&mut app, name);
                (tree, open_from_dialog(&mut app, &path))
            } else {
                let dialog = open_from_dialog(&mut app, &path);
                (dialog, open_from_tree(&mut app, name))
            };
            run_task(&mut app, first);
            run_task(&mut app, second);
            assert_eq!(
                app.document_state.tabs.len(),
                1,
                "{name}, tree first: {tree_first}"
            );
            assert_eq!(path_in_front(&app), path);
        }
    }
}

/// A tab switch while a sheet is read does not take the open back: the sheet
/// lands in front, and the edits of the sheet left behind stay.
#[test]
fn a_sheet_being_read_lands_after_a_tab_switch_and_keeps_the_other_edits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let [a, b, c] = ["a.snxsch", "b.snxsch", "c.snxsch"].map(|name| dir.path().join(name));
    for path in [&a, &b, &c] {
        write_schematic(path);
    }
    let mut app = workspace(dir.path());
    for name in ["a.snxsch", "b.snxsch"] {
        let open = open_from_tree(&mut app, name);
        run_task(&mut app, open);
    }
    let wire = draw_wire(&mut app);
    let read = collect_messages(open_from_tree(&mut app, "c.snxsch"));

    click_tab(&mut app, &a);
    assert_eq!(path_in_front(&app), a, "the switch itself");
    apply(&mut app, read);

    assert_eq!(app.document_state.tabs.len(), 3);
    assert_eq!(path_in_front(&app), c);
    assert_eq!(app.document_state.active_path.as_deref(), Some(c.as_path()));
    assert_eq!(wire_ids(&app, &b), vec![wire], "the edit stays");
    assert!(app.document_state.is_document_dirty(&b));
    assert!(wire_ids(&app, &a).is_empty() && wire_ids(&app, &c).is_empty());
}

/// Leaving an edited sheet for another tab and then closing the edited
/// sheet's tab parks its edits; opening it again brings them back.
#[test]
fn an_edited_sheet_left_for_another_tab_keeps_its_edits_when_its_tab_closes() {
    use crate::app::{ContextMenuMsg, TabContextAction};
    let dir = tempfile::tempdir().expect("tempdir");
    let edited = dir.path().join("a.snxsch");
    let other = dir.path().join("b.snxsch");
    write_schematic(&edited);
    write_schematic(&other);
    let mut app = workspace(dir.path());
    for name in ["b.snxsch", "a.snxsch"] {
        let open = open_from_tree(&mut app, name);
        run_task(&mut app, open);
    }
    let wire = draw_wire(&mut app);

    click_tab(&mut app, &other);
    let close = TabContextAction::Close(tab_index(&app, &edited));
    let closed = app.update(Message::ContextMenu(ContextMenuMsg::TabAction(close)));
    run_task(&mut app, closed);
    assert_eq!(tabs_for(&app, &edited), 0, "its tab is closed");
    assert_eq!(path_in_front(&app), other);
    assert!(app.document_state.is_document_dirty(&edited), "parked");
    assert!(wire_ids(&app, &other).is_empty());

    let reopen = open_from_tree(&mut app, "a.snxsch");
    run_task(&mut app, reopen);
    assert_eq!(tabs_for(&app, &edited), 1);
    assert_eq!(wire_ids(&app, &edited), vec![wire], "the edit is back");
    assert!(app.document_state.is_document_dirty(&edited), "unsaved");
}

#[test]
fn a_duplicate_file_open_completion_never_makes_a_second_tab() {
    use crate::app::FileMsg;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.snxsch");
    write_schematic(&path);
    let mut app = workspace(dir.path());
    let messages = collect_messages(app.update(Message::File(FileMsg::Opened(Some(path.clone())))));
    app.open_schematic_tab(path.clone(), "a".into(), Default::default());
    apply(&mut app, messages);
    assert_eq!(tabs_for(&app, &path), 1);
}
