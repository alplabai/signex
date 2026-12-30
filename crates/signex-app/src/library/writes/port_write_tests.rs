//! What a write tells of its library once it is over, and what is sent when a
//! part of it fails, seen by a library that records what it is asked.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_library::{
    HeldBackFile, LibraryAdapter, LibraryError, Manifest, RowId, Symbol, SymbolFile, SymbolGraphic,
    SymbolGraphicKind, UncommittedChanges,
};
use signex_types::image_asset::content_hash;
use signex_types::schematic::{Point, SchImage};
use uuid::Uuid;

use super::{WriteDone, WriteKind, WritePermit, write_task};
use crate::app::Message;
use crate::library::access::CommitState;
use crate::library::loose_symbols::copy_into_library;
use crate::library::messages::LibraryMessage;
use crate::library::state::LibraryState;
use crate::library::test_adapters::ScriptedSymbolsAdapter;
use crate::persist::run_task::outputs;

/// A library that deletes no row and stores no picture, and holds one saved
/// file its last commit could not read.
struct Refusing {
    manifest: Manifest,
    held_back: Mutex<Vec<HeldBackFile>>,
    asked: Arc<Mutex<Vec<&'static str>>>,
}

impl LibraryAdapter for Refusing {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        Ok(Vec::new())
    }

    fn store_pictures(
        &self,
        _pictures: &[signex_library::picture_asset::PictureFile],
        _message: &str,
    ) -> Result<signex_library::CommitOutcome, LibraryError> {
        self.asked.lock().expect("asked").push("pictures");
        Err(LibraryError::Backend("the disk is full".into()))
    }

    fn save_symbol(&self, _symbol: Symbol, _message: &str) -> Result<(), LibraryError> {
        self.asked.lock().expect("asked").push("symbol");
        Ok(())
    }

    fn uncommitted_changes(&self) -> Option<UncommittedChanges> {
        Some(uncommitted())
    }

    fn take_held_back_files(&self) -> Vec<HeldBackFile> {
        std::mem::take(&mut *self.held_back.lock().expect("held back"))
    }
}

fn uncommitted() -> UncommittedChanges {
    UncommittedChanges {
        paths: vec!["tables/R.tsv".into()],
        reason: "git is busy".into(),
    }
}

/// `Refusing`, open at `root` of a library list that holds nothing else.
fn open_refusing(root: &Path) -> (LibraryState, Uuid, Arc<Mutex<Vec<&'static str>>>) {
    let library_id = Uuid::now_v7();
    let asked = Arc::default();
    let library = Refusing {
        manifest: ScriptedSymbolsAdapter::new(library_id).0.manifest().clone(),
        held_back: Mutex::new(vec![HeldBackFile {
            path: "symbols/port-write-held.snxsym".into(),
            reason: "locked".into(),
        }]),
        asked: Arc::clone(&asked),
    };
    let mut state = LibraryState::default();
    state.mount_stub(root, Box::new(library)).expect("mount");
    state
        .open_libraries
        .push(crate::library::state::OpenLibrary {
            root: root.to_path_buf(),
            display_name: "Lib".into(),
            library_id,
            tables: Default::default(),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            pricing: Default::default(),
            alternate_supply: Default::default(),
            own_edit_stamp: None,
            display: Default::default(),
            provenance: Default::default(),
        });
    (state, library_id, asked)
}

#[test]
fn a_write_that_fails_still_tells_what_no_commit_holds() {
    let _ = crate::diagnostics::init_logging();
    let root = std::env::temp_dir().join("port-write.snxlib");
    let (mut state, library_id, _) = open_refusing(&root);
    let row_id = RowId::new();
    let kind = WriteKind::RowDeleted {
        table: "R".into(),
        row_id,
    };
    let permit = WritePermit::for_tests(&state, &root);
    let task = write_task(&mut state, &root, permit, kind, move |library| {
        library.delete_row("R", row_id, None, "delete row")?;
        Ok(None)
    });
    let done: WriteDone = outputs(task)
        .into_iter()
        .find_map(|message| match message {
            Message::Library(LibraryMessage::WriteFinished(done)) => Some(*done),
            _ => None,
        })
        .expect("the write finishes");

    assert!(done.outcome.is_err(), "the library deletes no row");
    assert_eq!(
        done.commits,
        [(library_id, CommitState(Some(uncommitted())))]
    );
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|entry| entry.message.contains("symbols/port-write-held.snxsym")),
        "Messages names the file the commit left out"
    );
}

/// A symbol file outside every library, whose one symbol holds a picture.
fn loose_symbol_with_a_picture(dir: &Path) -> (PathBuf, Uuid) {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"></svg>"#;
    let hash = content_hash(svg.as_bytes());
    let picture = format!("assets/images/{hash}.svg");
    let mut symbol = Symbol::empty("Logo");
    symbol.graphics.push(SymbolGraphic {
        kind: SymbolGraphicKind::Image(SchImage::new(
            Uuid::now_v7(),
            Point::new(0.0, 0.0),
            (4.0, 2.0),
            picture.clone(),
            hash,
        )),
        stroke_width: 0.0,
        fill: None,
        part_number: 0,
        body_style: 1,
        unfilled: false,
    });
    let uuid = symbol.uuid;
    let (file, picture) = (dir.join("symbols/Logo.snxsym"), dir.join(picture));
    for path in [&file, &picture] {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
    }
    std::fs::write(&picture, svg).expect("picture");
    let text = SymbolFile::from_symbol(symbol)
        .to_toml_string()
        .expect("symbol file");
    std::fs::write(&file, text).expect("symbol");
    (file, uuid)
}

#[test]
fn a_symbol_whose_pictures_are_not_stored_is_not_sent() {
    let dir = tempfile::tempdir().unwrap();
    let (file, symbol) = loose_symbol_with_a_picture(dir.path());
    let root = std::env::temp_dir().join("port-write-pictures.snxlib");
    let (state, _, asked) = open_refusing(&root);
    let library = WritePermit::for_tests(&state, &root)
        .library
        .expect("the library is open");

    let copied = copy_into_library(&library, &file, symbol, Uuid::now_v7());

    let why = copied.expect_err("the pictures are refused");
    assert!(
        why.contains("Could not copy the symbol's pictures into the library"),
        "{why}"
    );
    assert_eq!(*asked.lock().unwrap(), ["pictures"], "no symbol is sent");
}
