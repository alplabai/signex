//! Open-tree-document + tree-path resolution for the project-navigation dock.

use super::*;
use anyhow::{Context, Result};
use iced::Task;
use signex_commands::admission::Subject;

use crate::app::document_read::ReadJob;
use crate::app::file_extension::has_extension;
use crate::app::state::document_kinds::kinds_claiming;

/// Does `name` name a component library, in any letter case?
fn is_library_name(name: &str) -> bool {
    has_extension(std::path::Path::new(name), "snxlib")
}

/// The registered library whose resolved `.snxlib` path is `key` (a library
/// row's tree key). Never falls back to the file name: two libraries may
/// share one (#742).
fn library_path_for_key(
    data: &signex_types::project::ProjectData,
    key: &str,
) -> Option<std::path::PathBuf> {
    data.libraries
        .iter()
        .map(|entry| data.resolve_library_path(entry))
        .find(|path| path.to_string_lossy() == key)
}

impl Signex {
    /// Tab title for a document: its file stem, so `sub/Power.snxsch` reads
    /// `Power`, the same as `rekey_document` titles it after a rename.
    fn document_title(path: &std::path::Path) -> String {
        document_title(path)
    }

    /// Resolve a project-tree path (indices) to the file path on disk
    /// for the leaf node at that position. Multi-root aware: the first
    /// index picks which project's directory to resolve against, so a
    /// leaf under project B isn't accidentally resolved against project
    /// A's parent directory.
    ///
    /// F22 follow-up: `.snxlib` library leaves can live outside the
    /// project directory (`LibraryEntryKind::Shared`). Resolve those
    /// through `ProjectData::resolve_library_path` instead of joining
    /// the leaf label against the project dir; otherwise the assembled
    /// path doesn't exist and downstream remove / open paths bail
    /// silently.
    pub(crate) fn tree_path_to_file_path(&self, tree_path: &[usize]) -> Option<std::path::PathBuf> {
        tree_path_to_file_path(self, tree_path)
    }

    pub(crate) fn open_project_tree_document(
        &mut self,
        tree_path: &[usize],
        filename: String,
    ) -> Result<Task<Message>> {
        open_project_tree_document(self, tree_path, filename)
    }
}

fn document_title(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn tree_path_to_file_path(app: &Signex, tree_path: &[usize]) -> Option<std::path::PathBuf> {
    let node = signex_widgets::tree_view::get_node(
        app.document_view.panel_ctx.project_tree.as_slice(),
        tree_path,
    )?;
    let project_idx = *tree_path.first()?;
    let project = app.document_state.projects.get(project_idx)?;
    // F24 — `build_project_tree` appends "  (missing)" to leaf
    // labels when the backing file is absent from disk. Strip
    // that suffix here so filename-matching against
    // `entry.path.file_name()` still works on orphan rows.
    let raw_label = canonical_tree_label(&node.label);
    if is_library_name(raw_label) {
        return library_path_for_key(&project.data, &node.key);
    }
    let dir = project.path.parent()?;
    // HI-5: refuse to feed `dir.join(raw_label)` if `raw_label` is
    // a path that escapes the project root. The label is a UI
    // string (canonical_tree_label) but a user could craft an
    // entry via "Add Existing" with `..` or a path separator;
    // this then flows into `reveal_in_file_manager` which dispatches
    // `xdg-open` on Linux (MIME-type-driven) and `explorer /select,`
    // on Windows. Reject anything that isn't a single path
    // component free of `..`.
    let raw_path = std::path::Path::new(raw_label);
    if raw_path.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        return None;
    }
    Some(dir.join(raw_label))
}

fn open_project_tree_document(
    app: &mut Signex,
    tree_path: &[usize],
    filename: String,
) -> Result<Task<Message>> {
    // F24 — strip the "  (missing)" suffix `build_project_tree`
    // appends to orphan rows so filename-matching downstream
    // still resolves the correct entry.
    let filename = canonical_tree_label(&filename).to_string();
    // Multi-project: walk to the owning project via tree_path[0]
    // instead of the active project, so clicking a leaf inside
    // project B opens B's file even when A is the active project.
    // (#54)
    let project_idx = *tree_path
        .first()
        .with_context(|| format!("project tree path was empty for {}", filename))?;
    let loaded = app
        .document_state
        .projects
        .get(project_idx)
        .with_context(|| format!("resolve project for {}", filename))?;
    let project_dir = loaded
        .path
        .parent()
        .with_context(|| format!("resolve project directory for {}", filename))?
        .to_path_buf();

    // F21 follow-up — `.snxlib` library entries can live outside
    // the project directory (`LibraryEntryKind::Shared` when the
    // user picked a destination outside `project_dir` in the
    // New Library save-as dialog). The legacy `project_dir.join
    // (filename)` reconstruction silently broke for those because
    // the assembled path didn't exist on disk → the bail at the
    // bottom fired and the double-click looked dead.
    //
    // For `.snxlib` we resolve through `project.data.libraries`
    // by matching the entry's filename, then ask
    // `ProjectData::resolve_library_path` which returns the
    // canonical absolute path (a relative entry of any kind is joined
    // against `project.dir`; an absolute one is passed through,
    // #4217). Other extensions still use the filename-relative
    // path because schematics / pcbs / primitives have always
    // lived inside the project directory.
    let file_path: std::path::PathBuf = if is_library_name(&filename) {
        // By the row's key (the library's resolved path), so two
        // libraries sharing a file name stay distinct (#742).
        let key = signex_widgets::tree_view::get_node(
            app.document_view.panel_ctx.project_tree.as_slice(),
            tree_path,
        )
        .map(|node| node.key.as_str());
        key.and_then(|key| library_path_for_key(&loaded.data, key))
            .with_context(|| {
                format!(
                    "library {} not registered on project {}",
                    filename,
                    loaded.path.display()
                )
            })?
    } else {
        project_dir.join(&filename)
    };
    // One document per file: a spelling of the path a tab already holds
    // reuses that tab (#1149).
    let file_path = app.resolve_held_spelling_now(file_path);

    // A rename or delete still moving this file would leave the new tab
    // on a path that is about to vanish (#859).
    app.refuse_start_while_path_op(&file_path, "opened")?;

    // F23 — orphan `.snxlib` entries (registered on the project but
    // missing on disk) still flow through to the Library Browser
    // tab so the user sees a "Library not mounted" message and
    // can pick Remove from Project to clean up. Other extensions
    // are checked for existence by their read job (#859) because
    // they have no recovery surface.
    if filename.ends_with(".snxlib") && !file_path.exists() {
        return Ok(app.handle_open_library_browser(file_path));
    }

    if let Some(index) = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == file_path)
    {
        if index != app.document_state.active_tab {
            app.park_active_schematic_session();
            app.document_state.active_tab = index;
            app.sync_active_tab();
        }
        return Ok(Task::none());
    }

    // By the name's extension in any letter case, as File > Open does. The
    // read says so when the file is not there.
    let claimed = std::path::Path::new(&filename);
    let opens = kinds_claiming(claimed).find_map(|kind| kind.opens_tree_row());
    if let Some(open) = opens {
        let asked_by = app.command_subject();
        return open(app, file_path, &asked_by);
    }

    // `.snxlib/` is a directory package, not a document. Open it
    // as a Library Browser tab in the main canvas area — the
    // browser is the primary surface for working with library rows
    // (table grid + symbol/footprint preview).
    if is_library_name(&filename) {
        return Ok(app.handle_open_library_browser(file_path));
    }

    if let Some(why) = listed_name_refusal(app, tree_path, claimed) {
        anyhow::bail!("{filename} {why}");
    }
    anyhow::bail!("unsupported project tree document: {filename}")
}

/// Why the sheet or board the project lists at this row is not read, in the
/// words every reader of it uses. `None` when the project does not list it.
fn listed_name_refusal(
    app: &Signex,
    tree_path: &[usize],
    name: &std::path::Path,
) -> Option<String> {
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let node = signex_widgets::tree_view::get_node(tree, tree_path)?;
    let may_read = listed_name_rule(app, tree_path, &node.key)?;
    may_read(name).err()
}

/// Open the sheet of a tree row. The file is read on a worker; the tab is
/// installed by `handle_document_read_finished` (#859).
pub(crate) fn open_sheet_row(
    app: &mut Signex,
    path: std::path::PathBuf,
    asked_by: &Subject,
) -> Result<Task<Message>> {
    let title = Signex::document_title(&path);
    // If we parked an engine for this file (closed while dirty),
    // restore it instead of reparsing, so reopening shows the unsaved
    // edits the user closed it with. Re-parsing
    // would silently discard the user's in-memory edits, which is
    // exactly what the dirty mark exists to prevent.
    if app.document_state.engines.contains_key(&path) && app.document_state.is_document_dirty(&path)
    {
        app.attach_parked_schematic_tab(path, title);
        return Ok(Task::none());
    }
    Ok(app.begin_document_read(path, ReadJob::TreeSchematic { title }, asked_by))
}

/// [`open_sheet_row`] for a board.
pub(crate) fn open_board_row(
    app: &mut Signex,
    path: std::path::PathBuf,
    asked_by: &Subject,
) -> Result<Task<Message>> {
    let title = Signex::document_title(&path);
    // A board parked when its dirty tab closed holds the unsaved
    // edits; reading the file would discard them (#2149).
    if app.attach_parked_pcb_tab(path.clone(), title.clone()) {
        return Ok(Task::none());
    }
    Ok(app.begin_document_read(path, ReadJob::TreePcb { title }, asked_by))
}

/// Open the symbol or footprint of a tree row through the library subsystem,
/// the route the Library panel's right-click takes too.
pub(crate) fn open_primitive_row(
    app: &mut Signex,
    path: std::path::PathBuf,
    asked_by: &Subject,
) -> Result<Task<Message>> {
    Ok(app.handle_open_primitive_from(path, true, asked_by))
}

/// F24 — strip the "  (missing)" suffix `build_project_tree` appends
/// to leaves whose backing file is absent from disk, so downstream
/// filename matching against `entry.path.file_name()` still works.
/// Returns the original `&str` when no suffix is present (zero-copy).
fn canonical_tree_label(label: &str) -> &str {
    label
        .trim_end_matches(crate::panels::MISSING_MARK)
        .trim_end_matches(crate::panels::UNREADABLE_MARK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Signex;

    /// Regression (#99 part 1): `open_project_tree_document` used to
    /// return `Result<()>` and the `.snxsym` / `.snxlib` branches
    /// discarded the `Task` from `handle_open_primitive` /
    /// `handle_open_library_browser` via `let _ = ...`. The signature
    /// now carries the `Task` out — the explicit `Task<Message>`
    /// annotation below is a compile-time tripwire: this test stops
    /// compiling (rather than merely failing) if that return type is
    /// ever swallowed back down to `Result<()>`.
    ///
    /// A Task-*value* assertion isn't meaningful here: every callee on
    /// this path returns `Task::none()` unconditionally today (async
    /// `.snxlib` mounting lands in part 2 of #99), so the propagated
    /// and dropped cases are runtime-indistinguishable until then.
    #[test]
    fn open_project_tree_document_snxsym_carries_the_task_out() {
        let (mut app, _bootstrap_task) = Signex::new();

        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("proj.snxprj");
        std::fs::write(&project_path, b"").unwrap();
        // Content doesn't need to parse — `handle_open_primitive`
        // returns `Task::none()` on a parse failure too, and this test
        // only needs the file to exist so the tree-document lookup
        // doesn't bail with "does not exist".
        std::fs::write(dir.path().join("Comp.snxsym"), b"").unwrap();

        // Named binding, not `drop(..)` (walks past the #577 / #627 gate) and
        // not an assertion: what the project-open Task carries is not what
        // this test is about.
        let _opened_task: iced::Task<Message> = app.handle_document_file_opened(Some(project_path));
        assert_eq!(
            app.document_state.projects.len(),
            1,
            "project must have loaded before resolving a tree document against it"
        );

        let result: anyhow::Result<iced::Task<Message>> =
            app.open_project_tree_document(&[0], "Comp.snxsym".to_string());
        assert!(result.is_ok(), "expected Ok(Task), got {result:?}");
    }

    /// A project that lists a sheet with a development-time file name opens
    /// and is written with the entry; the sheet's row says why it stays shut.
    #[test]
    fn a_listed_sheet_with_a_development_time_name_stays_listed_and_is_refused() {
        use signex_types::project::{ProjectData, parse_project, write_project};
        let (mut app, _bootstrap_task) = Signex::new();
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("proj.snxprj");
        let listed = serde_json::json!({
            "name": "proj", "dir": "", "schematic_root": null, "pcb_file": null,
            "sheets": [{ "name": "Power", "filename": "Power.standard_sch" }],
        });
        let data: ProjectData = serde_json::from_value(listed).unwrap();
        write_project(&project_path, &data).unwrap();
        let sheet = dir.path().join("Power.standard_sch");
        std::fs::write(&sheet, b"kept").unwrap();

        let _opened_task: iced::Task<Message> =
            app.handle_document_file_opened(Some(project_path.clone()));
        let result = app.open_project_tree_document(&[0], "Power.standard_sch".to_string());

        let why = result.expect_err("the row is refused").to_string();
        assert!(why.contains("Power.standard_sch"), "{why}");
        assert!(app.document_state.tabs.is_empty());
        assert_eq!(std::fs::read(&sheet).unwrap(), b"kept");

        write_project(&project_path, &app.document_state.projects[0].data).unwrap();
        let written = parse_project(&project_path).unwrap();
        let names: Vec<_> = written.sheets.iter().map(|s| s.filename.as_str()).collect();
        assert_eq!(names, ["Power.standard_sch"]);
    }

    /// #1149 — the project tree resolves `dir/Top.snxsch`; a tab that holds
    /// the same file as `dir/sub/../Top.snxsch` is activated, not duplicated.
    #[test]
    fn project_tree_open_under_another_spelling_reuses_the_tab() {
        let (mut app, _bootstrap_task) = Signex::new();
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("proj.snxprj");
        std::fs::write(&project_path, b"").unwrap();
        let sheet_file = dir.path().join("Top.snxsch");
        std::fs::write(&sheet_file, b"").unwrap();
        let _opened_task: iced::Task<Message> = app.handle_document_file_opened(Some(project_path));

        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let held = dir.path().join("sub").join("..").join("Top.snxsch");
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "Top".to_string(),
            path: held.clone(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "Other".to_string(),
            path: dir.path().join("Other.snxsch"),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.active_tab = 1;

        let result = app.open_project_tree_document(&[0], "Top.snxsch".to_string());

        assert!(result.is_ok(), "expected Ok(Task), got {result:?}");
        assert_eq!(app.document_state.tabs.len(), 2);
        assert_eq!(app.document_state.active_tab, 0, "the held tab is focused");
        assert_eq!(app.document_state.tabs[0].path, held);
    }

    /// #1208 — a sheet opened from the project tree must be checked for an
    /// earlier run's recovery copy like File > Open: until the check
    /// resolves, autosave may not write over that copy.
    #[test]
    fn a_sheet_opened_from_the_project_tree_holds_autosave_back_until_its_recovery_check() {
        let (mut app, _bootstrap_task) = Signex::new();
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("proj.snxprj");
        std::fs::write(&project_path, b"").unwrap();
        let sheet = signex_types::schematic::SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            ..Default::default()
        };
        let text = signex_engine::Engine::new(sheet)
            .unwrap()
            .serialize()
            .unwrap();
        std::fs::write(dir.path().join("Top.snxsch"), text).unwrap();
        app.document_state
            .autosave
            .set_dir(Some(dir.path().join("recovery")));
        let _opened_task: iced::Task<Message> = app.handle_document_file_opened(Some(project_path));

        // The read runs off the UI thread: the tab appears only when its
        // completion reaches `update`, and that same update hands back the
        // recovery check.
        let task = app
            .open_project_tree_document(&[0], "Top.snxsch".to_string())
            .expect("expected Ok(Task)");
        let mut recovery_checks = Vec::new();
        for message in collect_outputs(task) {
            recovery_checks.push(app.update(message));
        }
        let opened = app
            .document_state
            .tabs
            .last()
            .expect("a tab opened")
            .path
            .clone();
        let stamp = crate::autosave::DocStamp { revision: 1 };
        assert!(
            !app.document_state.autosave.needs_write(&opened, stamp),
            "autosave must wait for the recovery check of a freshly opened sheet"
        );

        // Once the recovery check has resolved (nothing to recover here),
        // autosave may write again.
        for task in recovery_checks {
            settle(&mut app, task);
        }
        assert!(
            app.document_state.autosave.needs_write(&opened, stamp),
            "autosave resumes after the recovery check resolves"
        );
    }

    /// The messages `task` emits, without applying them.
    fn collect_outputs(task: iced::Task<Message>) -> Vec<Message> {
        use futures::StreamExt;
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            return Vec::new();
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let mut out = Vec::new();
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
            out
        })
    }

    /// Run `task` and feed every message it emits back through `update`.
    fn settle(app: &mut Signex, task: iced::Task<Message>) {
        use futures::StreamExt;
        let mut pending = vec![task];
        while let Some(task) = pending.pop() {
            let Some(mut stream) = iced_runtime::task::into_stream(task) else {
                continue;
            };
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let messages = runtime.block_on(async {
                let mut out = Vec::new();
                while let Some(action) = stream.next().await {
                    if let iced_runtime::Action::Output(message) = action {
                        out.push(message);
                    }
                }
                out
            });
            pending.extend(messages.into_iter().map(|message| app.update(message)));
        }
    }

    /// #1208 end to end: double-clicking a sheet in the project tree shows
    /// the recovery prompt for an earlier run's copy, like File > Open.
    #[test]
    fn double_clicking_a_sheet_in_the_project_tree_offers_its_recovery_copy() {
        use signex_widgets::tree_view::{TreeMsg, TreeNode, key_of};

        let (mut app, _bootstrap_task) = Signex::new();
        let dir = tempfile::tempdir().unwrap();
        let project_path = dir.path().join("proj.snxprj");
        std::fs::write(&project_path, b"").unwrap();
        let sheet = signex_types::schematic::SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            ..Default::default()
        };
        let text = signex_engine::Engine::new(sheet)
            .unwrap()
            .serialize()
            .unwrap();
        let file = dir.path().join("Top.snxsch");
        std::fs::write(&file, &text).unwrap();
        let recovery = dir.path().join("recovery");
        crate::autosave::sidecar::write(&recovery, &file, b"edits the file lacks").unwrap();
        app.document_state.autosave.set_dir(Some(recovery));
        let _opened_task: iced::Task<Message> = app.handle_document_file_opened(Some(project_path));
        app.document_state.projects[0]
            .data
            .sheets
            .push(signex_types::project::SheetEntry {
                name: "Top.snxsch".to_string(),
                filename: "Top.snxsch".to_string(),
                symbols_count: 0,
                wires_count: 0,
                labels_count: 0,
                unknown: Default::default(),
            });
        app.refresh_panel_ctx();
        fn find(nodes: &[TreeNode], label: &str, path: &mut Vec<usize>) -> bool {
            for (index, node) in nodes.iter().enumerate() {
                path.push(index);
                if node.label == label || find(&node.children, label, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut row = Vec::new();
        let tree = &app.document_view.panel_ctx.project_tree;
        assert!(find(tree, "Top.snxsch", &mut row), "the sheet has a row");
        let key = key_of(tree, &row).expect("row");

        for click in 0..2 {
            if click == 1 {
                // Settling the first click's tasks takes wall time that
                // grows under load, so pin the memo to a future instant:
                // `duration_since` saturates to zero, keeping the second
                // click inside the double-click window deterministically.
                assert!(
                    app.interaction_state.last_tree_click.key().is_some(),
                    "first click memoed"
                );
                app.interaction_state
                    .last_tree_click
                    .restamp(std::time::Instant::now() + std::time::Duration::from_secs(3600));
            }
            let task = app.update(Message::Dock(crate::dock::DockMessage::Panel(
                crate::panels::PanelMsg::Tree(TreeMsg::Select(key.clone())),
            )));
            settle(&mut app, task);
        }

        assert_eq!(app.document_state.tabs.len(), 1, "the sheet opened");
        let offer = app.document_state.autosave.current_offer();
        assert!(
            offer.is_some_and(|offer| offer.path == app.document_state.tabs[0].path),
            "the earlier copy must be offered: {offer:?}"
        );
    }
}
