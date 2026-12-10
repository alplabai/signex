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

/// Saves made at once each read the old file; without a turn the last
/// rename wins and the others' templates are lost.
#[test]
fn overlapping_saves_all_land() {
    use std::sync::{Arc, Barrier};

    let dir = tempfile::tempdir().unwrap();
    let path = Arc::new(dir.path().join("config").join(TEMPLATE_LIBRARY_FILE));
    let count = 8;
    let start = Arc::new(Barrier::new(count));
    let saves: Vec<_> = (0..count)
        .map(|i| {
            let (path, start) = (Arc::clone(&path), Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                save_into_library_file(&path, template(&format!("T{i}"), "item")).unwrap();
            })
        })
        .collect();
    for save in saves {
        save.join().unwrap();
    }
    assert_eq!(read_library_file(&path).unwrap().templates.len(), count);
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

/// A save into an oversized library file is refused, leaves the file as it
/// is, and gives up the save turn: the next save, of another library, still
/// lands (#3743 with #3750).
#[test]
fn a_refused_oversized_save_gives_up_the_save_turn() {
    let dir = tempfile::tempdir().unwrap();
    let oversized = dir.path().join(TEMPLATE_LIBRARY_FILE);
    let file = std::fs::File::create(&oversized).unwrap();
    file.set_len(64 * 1024 * 1024).unwrap();

    let refused = save_into_library_file(&oversized, template("A", "one")).unwrap_err();
    assert!(refused.contains("too large"), "{refused}");
    assert_eq!(
        std::fs::metadata(&oversized).unwrap().len(),
        64 * 1024 * 1024
    );

    // A turn still held would block this save for good, so it runs on a
    // thread that must finish in time.
    let other = dir.path().join("other").join(TEMPLATE_LIBRARY_FILE);
    let (done, landed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let saved = save_into_library_file(&other, template("B", "two"));
        done.send(saved.map(|library| library.templates.len()))
            .unwrap();
    });
    let saved = landed
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the save after a refused one finishes");
    assert_eq!(saved, Ok(1));
}
