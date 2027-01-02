//! #3830: an import commit whose `.gitattributes` the setup had to leave as
//! it is (here a read-only file) says so in Messages, naming the library.

use super::snapshot::record_snapshot;
use crate::test_scope::OwnLines;

const IMPORT: &str = "Import Lib\n\nSignex-Import: example-import 1.0\n";

#[test]
fn a_read_only_gitattributes_is_said_in_messages() {
    let _ = crate::diagnostics::init_logging();
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("attributes-skipped-3830");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("Lib.snxlib"), "format = \"snxlib/2\"\n").unwrap();
    git2::Repository::init(&library).unwrap();
    let attributes = library.join(".gitattributes");
    std::fs::write(&attributes, "*.step filter=lfs\n").unwrap();
    let mut permissions = std::fs::metadata(&attributes).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&attributes, permissions).unwrap();
    let caught = OwnLines::begin();

    record_snapshot(&library, IMPORT).expect("committed");

    let said = caught.lines();
    assert!(
        said.iter().any(|entry| {
            entry.message.contains("attributes-skipped-3830")
                && entry.message.contains(".gitattributes")
        }),
        "Messages names the library and its .gitattributes: {said:?}"
    );
}
