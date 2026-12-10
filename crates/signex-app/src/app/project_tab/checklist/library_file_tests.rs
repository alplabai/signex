//! The template library file on disk (#1291): no file reads as an empty
//! library, a save writes it and keeps a newer build's keys, and a file that
//! does not read as a library is refused and left as it is.

use serde_json::json;
use signex_types::project::{
    ChecklistStage, SavedTemplate, SavedTemplateItem, TEMPLATE_LIBRARY_FILE, TemplateLibrary,
};

use super::{read_library_file, save_into_library_file};

fn template(name: &str, title: &str) -> SavedTemplate {
    SavedTemplate {
        name: name.into(),
        saved_from: None,
        items: vec![SavedTemplateItem {
            stage: ChecklistStage::Fabrication,
            title: title.into(),
            link: None,
            unknown: Default::default(),
        }],
        unknown: Default::default(),
    }
}

#[test]
fn the_library_file_is_read_saved_and_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config").join(TEMPLATE_LIBRARY_FILE);
    assert_eq!(read_library_file(&path), Ok(TemplateLibrary::default()));
    save_into_library_file(&path, template("A", "one")).unwrap();
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["synced_at"] = json!("2026-11-01");
    std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let library = save_into_library_file(&path, template("A", "two")).unwrap();
    assert_eq!(library.templates.len(), 1, "same name: replaced");
    assert_eq!(read_library_file(&path).unwrap(), library);
    let written: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["synced_at"], "2026-11-01");

    std::fs::write(&path, b"[not a library").unwrap();
    assert!(save_into_library_file(&path, template("C", "four")).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"[not a library");
}

/// A library file far past any real one is refused unread (it is read on a
/// worker, and a huge or endless file must not fill memory).
#[test]
fn an_oversized_library_file_is_refused_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(TEMPLATE_LIBRARY_FILE);
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(64 * 1024 * 1024).unwrap();

    let refused = read_library_file(&path).unwrap_err();

    assert!(refused.contains("too large"), "{refused}");
}
