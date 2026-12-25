//! #3829: renaming a project's own library re-points the saved `.snxprj`
//! through its link: the link stays, and the file it points to gets the new
//! name, as a normal save keeps the link. Unix only: making a link on
//! Windows needs a privilege a test run may not have.

use std::path::{Path, PathBuf};

use signex_types::project::parse_project;

use super::project_rename_tests::run_task;
use crate::app::{LoadedProject, Message, RenameDialogState, RenameMsg, Signex};
use crate::library::mount::MountIntent;

/// A project whose `.snxprj` is a link to another file of its folder,
/// listing the project-local library `alpha.snxlib`, open in an app.
struct Linked {
    app: Signex,
    link: PathBuf,
    real: PathBuf,
    library: PathBuf,
    _dir: tempfile::TempDir,
}

impl Linked {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let body = serde_json::json!({
            "name": "proj", "dir": "", "schematic_root": null, "pcb_file": null,
            "libraries": [{"path": "alpha.snxlib", "kind": "project_local", "library_id": null}],
        });
        let real = dir.path().join("shared.snxprj");
        std::fs::write(&real, body.to_string()).unwrap();
        let link = dir.path().join("proj.snxprj");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let library = dir.path().join("alpha.snxlib");
        std::fs::write(&library, b"x").unwrap();
        let (mut app, _task) = Signex::new();
        let id = app.document_state.mint_project_id();
        app.document_state.projects.push(LoadedProject {
            id,
            path: link.clone(),
            data: parse_project(&link).unwrap(),
            pending_libraries: Default::default(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
        crate::test_adapter::saves_to_disk(&mut app);
        Self {
            app,
            link,
            real,
            library,
            _dir: dir,
        }
    }

    fn submit(&mut self) -> iced::Task<Message> {
        self.app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
            project_id: None,
            target_path: self.library.clone(),
            tree_path: vec![0, 0],
            buffer: "beta.snxlib".into(),
            error: None,
            is_project_rename: false,
            placing_symbols: Vec::new(),
            name_clash: None,
            placing_known: true,
        }));
        self.app.update(Message::Rename(RenameMsg::Submit))
    }

    /// The link is one still, and the file behind it lists `library`, the
    /// one library in the folder.
    fn assert_link_lists(&self, library: &str) {
        let link = std::fs::symlink_metadata(&self.link).unwrap();
        assert!(link.file_type().is_symlink(), "the link was replaced");
        let saved = parse_project(&self.real).unwrap();
        assert_eq!(saved.libraries[0].path, Path::new(library));
        for name in ["alpha.snxlib", "beta.snxlib"] {
            let is_there = self.library.with_file_name(name).exists();
            assert_eq!(is_there, name == library, "{name}");
        }
    }
}

#[test]
fn a_library_rename_keeps_a_linked_project_file_a_link() {
    let mut f = Linked::new();

    let task = f.submit();
    run_task(&mut f.app, task);

    f.assert_link_lists("beta.snxlib");
}

/// A mount of the library that started meanwhile cannot follow, so the
/// rename is undone.
#[test]
fn a_rename_rollback_keeps_a_linked_project_file_a_link() {
    let mut f = Linked::new();
    let task = f.submit();
    let mounting = &mut f.app.library.pending_mounts;
    mounting.insert(f.library.clone(), MountIntent::Silent);

    run_task(&mut f.app, task);

    f.assert_link_lists("alpha.snxlib");
    assert!(f.app.document_state.pending_path_ops.is_empty());
}
