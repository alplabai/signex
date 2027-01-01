//! Which kind takes a document read back from disk. What a kind does with it
//! is in `handlers/document_files/reload_install_tests.rs`.

use std::path::Path;

use signex_types::block_diagram::parse_block_diagram;

use crate::app::Signex;
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::restore_job::{RestoreJobDocument, RestoreKind};
use crate::app::state::document_kinds::{ReadTarget, document_kinds};
use crate::persist::DiskRead;

const DCDC: &str =
    include_str!("../../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

fn every_document() -> [(RestoreKind, RestoreJobDocument); 6] {
    use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
    let symbol = SymbolFile::from_symbol(Symbol::empty("s"));
    let footprint = FootprintFile::from_footprint(Footprint::empty("f"));
    let diagram = parse_block_diagram(DCDC).expect("parses");
    [
        (
            RestoreKind::Schematic,
            RestoreJobDocument::Schematic(Box::default()),
        ),
        (
            RestoreKind::Pcb,
            RestoreJobDocument::Pcb(Box::new(empty_board())),
        ),
        (
            RestoreKind::Symbol,
            RestoreJobDocument::Symbol(Box::new(symbol)),
        ),
        (
            RestoreKind::Footprint,
            RestoreJobDocument::Footprint(Box::new(footprint)),
        ),
        (
            RestoreKind::BlockDiagram,
            RestoreJobDocument::BlockDiagram(Box::new(diagram)),
        ),
        (RestoreKind::Library, RestoreJobDocument::Library),
    ]
}

/// The first load of a document is taken by one kind too, which gives it a
/// tab it shows.
#[test]
fn a_document_just_read_opens_in_a_tab_of_one_kind() {
    for loaded in every_loaded_document() {
        let mut takers = 0;
        for kind in document_kinds() {
            let Some(install) = kind.installs_loaded() else {
                continue;
            };
            let (mut app, _task) = Signex::new();
            let path = Path::new("/w/just-read");
            if install(&mut app, path, Box::new(loaded.clone())).is_ok() {
                takers += 1;
                let tabs = &app.document_state.tabs;
                let tab = tabs.iter().find(|tab| tab.path == path);
                assert!(kind.shows(&tab.expect("its tab").kind), "{loaded:?}");
            }
        }
        assert_eq!(takers, 1, "{loaded:?}");
    }
}

pub(super) fn every_loaded_document() -> [LoadedDocument; 4] {
    use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
    let disk = || DiskRead::of_bytes(b"");
    [
        LoadedDocument::Schematic {
            title: "a".into(),
            sheet: Box::default(),
            disk: disk(),
        },
        LoadedDocument::Pcb {
            title: "b".into(),
            board: Box::new(empty_board()),
            disk: disk(),
        },
        LoadedDocument::Symbol {
            file: Box::new(SymbolFile::from_symbol(Symbol::empty("s"))),
            repairs: Vec::new(),
        },
        LoadedDocument::Footprint(Box::new(FootprintFile::from_footprint(Footprint::empty(
            "f",
        )))),
    ]
}

/// Two takers of one document would let the order of the kinds pick; none
/// would lose it. A library is taken by none: its tab reads it again.
#[test]
fn a_document_read_back_is_taken_by_the_kind_that_reads_it_alone() {
    let path = Path::new("/w/read-back");
    let (mut app, _task) = Signex::new();
    for (kind, document) in every_document() {
        for reader in document_kinds()
            .into_iter()
            .filter_map(|document| document.file_reader())
        {
            let at = ReadTarget {
                path,
                // No tab is open, so none is in view.
                tab: usize::MAX,
                read_from: app.document_state.edit_stamp(path),
                disk: None,
            };
            let is_taken = reader.install(&mut app, document.clone(), at).is_ok();
            assert_eq!(is_taken, reader.reads() == kind, "{kind:?}");
        }
    }
}
