//! Which kind takes a document read back from disk. What a kind does with it
//! is in `handlers/document_files/reload_install_tests.rs`.

use std::path::Path;

use signex_types::block_diagram::parse_block_diagram;

use crate::app::Signex;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::restore_job::{RestoreJobDocument, RestoreKind};
use crate::app::state::document_kinds::{ReadTarget, document_kinds};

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
