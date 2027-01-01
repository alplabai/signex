//! The re-point of a project's own library in the project's data: pure, so
//! whoever holds the project file writes the result.

use std::path::{Path, PathBuf};

use super::retarget_library_entries;
use super::{LibraryRetarget, ProjectData};

fn project(kind: &str) -> ProjectData {
    serde_json::from_value(serde_json::json!({
        "name": "Proj", "dir": "/p", "schematic_root": null, "pcb_file": null,
        "libraries": [{"path": "L.snxlib", "kind": kind, "library_id": null}],
    }))
    .unwrap()
}

#[test]
fn only_the_projects_own_entry_is_re_pointed() {
    for (kind, library, want, listed) in [
        (
            "project_local",
            "/p/L.snxlib",
            LibraryRetarget::Patched,
            "M.snxlib",
        ),
        (
            "project_local",
            "/p/K.snxlib",
            LibraryRetarget::NotListed,
            "L.snxlib",
        ),
        // #4217: a relative shared entry is read from the project folder, so
        // it names `/p/L.snxlib`, as a shared library: listed as another
        // kind, and not re-pointed.
        (
            "shared",
            "/p/L.snxlib",
            LibraryRetarget::ListedAsDifferentKind,
            "L.snxlib",
        ),
    ] {
        let mut data = project(kind);

        let out = retarget_library_entries(&mut data, Path::new(library), "M.snxlib".as_ref());

        assert_eq!(out, want, "{kind} {library}");
        assert_eq!(data.libraries[0].path, PathBuf::from(listed));
    }
}
