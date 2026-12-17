//! #3829: the re-point of a saved project's library entry reads and writes
//! only through the port it is given, so the caller decides how the file is
//! written (the app's port keeps a linked project file a link).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use super::{LibraryRetarget, ProjectData, ProjectError};
use super::{SavedProjectFile, retarget_library_entry_with};

/// A saved project held in memory; every write is recorded.
struct InMemory {
    saved: Option<ProjectData>,
    written: RefCell<Vec<(PathBuf, ProjectData)>>,
}

impl SavedProjectFile for InMemory {
    fn read(&self, _path: &Path) -> Result<Option<ProjectData>, ProjectError> {
        Ok(self.saved.clone())
    }

    fn write(&self, path: &Path, data: &ProjectData) -> Result<(), ProjectError> {
        let written = (path.to_path_buf(), data.clone());
        self.written.borrow_mut().push(written);
        Ok(())
    }

    fn write_bytes(&self, _path: &Path, _bytes: &[u8]) -> std::io::Result<()> {
        unreachable!("a library re-point writes project data, never raw bytes")
    }
}

fn project(kind: &str) -> ProjectData {
    serde_json::from_value(serde_json::json!({
        "name": "Proj", "dir": "/p", "schematic_root": null, "pcb_file": null,
        "libraries": [{"path": "L.snxlib", "kind": kind, "library_id": null}],
    }))
    .unwrap()
}

fn disk(saved: Option<ProjectData>) -> InMemory {
    InMemory {
        saved,
        written: RefCell::new(Vec::new()),
    }
}

#[test]
fn a_patched_project_is_written_through_the_port() {
    let files = disk(Some(project("project_local")));
    let file = Path::new("/p/Proj.snxprj");
    let old = Path::new("/p/L.snxlib");

    let out = retarget_library_entry_with(&files, file, old, "M.snxlib".as_ref()).unwrap();

    assert_eq!(out, LibraryRetarget::Patched);
    let written = files.written.borrow();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].0, file);
    assert_eq!(written[0].1.libraries[0].path, PathBuf::from("M.snxlib"));
}

#[test]
fn nothing_is_written_when_no_entry_moves() {
    let old = Path::new("/p/L.snxlib");
    let file = Path::new("/p/Proj.snxprj");
    for (saved, want) in [
        (None, LibraryRetarget::NoProjectFile),
        (Some(project("shared")), LibraryRetarget::NotListed),
    ] {
        let files = disk(saved);

        let out = retarget_library_entry_with(&files, file, old, "M.snxlib".as_ref()).unwrap();

        assert_eq!(out, want);
        assert!(files.written.borrow().is_empty());
    }
}
