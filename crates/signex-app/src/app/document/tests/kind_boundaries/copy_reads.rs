//! What a recovery copy is read as, for each kind that keeps copies, and what
//! a copy that cannot be read is said to be. The copy itself stays where it
//! is: what happens to it next is decided where the read lands.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, RowId, Symbol, SymbolFile};
use signex_types::format::{SnxPcb, SnxSchematic};

use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::state::document_kinds::{claimed_reader, in_reverse_order};
use crate::autosave::recovery::{LoadError, load_document};
use crate::autosave::{RestoredDocument, sidecar};
use crate::library::state::EditorAddress;

/// One document a copy is kept for.
struct Sample {
    name: &'static str,
    /// What a refusal calls the document.
    word: &'static str,
    copy: Vec<u8>,
    is_read: fn(&RestoredDocument) -> bool,
    /// The words of the format's own parser for bytes it refuses.
    parser_words: fn(&Path, &[u8]) -> String,
}

/// The name of a row's sample, whose path is made up from its library.
const ROW: &str = "a row";

impl Sample {
    fn path(&self, dir: &Path) -> PathBuf {
        if self.name != ROW {
            return dir.join(self.name);
        }
        let row = crate::library::component_preview::test_row();
        let row_id = RowId::from_uuid(row.row_id);
        EditorAddress::new(dir.join("lib.snxlib"), "parts".into(), row_id).synthetic_tab_path()
    }
}

fn sheet(name: &'static str) -> Sample {
    let text = SnxSchematic::new(Default::default()).write_string();
    Sample {
        name,
        word: "schematic",
        copy: text.expect("encodes").into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::Schematic(_)),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => SnxSchematic::parse(text).expect_err("refused").to_string(),
            Err(error) => error.to_string(),
        },
    }
}

fn board(name: &'static str) -> Sample {
    let text = SnxPcb::new(empty_board()).write_string();
    Sample {
        name,
        word: "PCB",
        copy: text.expect("encodes").into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::Pcb(_)),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => SnxPcb::parse(text).expect_err("refused").to_string(),
            Err(error) => error.to_string(),
        },
    }
}

fn symbol() -> Sample {
    let text = SymbolFile::from_symbol(Symbol::empty("s")).to_toml_string();
    Sample {
        name: "s.snxsym",
        word: "symbol",
        copy: text.expect("encodes").into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::Symbol(_)),
        parser_words: |_, bytes| {
            let refused = SymbolFile::from_bytes(bytes).expect_err("refused");
            refused.to_string()
        },
    }
}

fn footprint() -> Sample {
    let text = FootprintFile::from_footprint(Footprint::empty("f")).to_toml_string();
    Sample {
        name: "f.snxfpt",
        word: "footprint",
        copy: text.expect("encodes").into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::Footprint(_)),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => {
                let refused = FootprintFile::from_toml_str(text).expect_err("refused");
                refused.to_string()
            }
            Err(error) => error.to_string(),
        },
    }
}

fn project() -> Sample {
    let data = serde_json::from_value(serde_json::json!({
        "name": "p", "dir": "/elsewhere", "schematic_root": null, "pcb_file": null,
    }))
    .expect("a project");
    Sample {
        name: "p.snxprj",
        word: "project",
        copy: signex_types::project::encode_project(&data).expect("encodes"),
        is_read: |read| matches!(read, RestoredDocument::Project(_)),
        parser_words: |path, bytes| {
            let on_disk = signex_types::project::files_on_disk(path);
            let read = signex_types::project::parse_project_bytes(path, bytes, on_disk);
            read.expect_err("refused").to_string()
        },
    }
}

fn row() -> Sample {
    let row = crate::library::component_preview::test_row();
    Sample {
        name: ROW,
        word: "component row",
        copy: serde_json::to_vec_pretty(&row).expect("encodes"),
        is_read: |read| matches!(read, RestoredDocument::Row(_)),
        parser_words: |_, bytes| {
            let read = serde_json::from_slice::<signex_library::ComponentRow>(bytes);
            read.expect_err("refused").to_string()
        },
    }
}

fn diagram() -> Sample {
    use signex_types::block_diagram::{BlockDiagram, encode_block_diagram, parse_block_diagram};
    Sample {
        name: "d.snxblk",
        word: "block diagram",
        copy: encode_block_diagram(&BlockDiagram::new())
            .expect("encodes")
            .into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::BlockDiagram(_)),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => parse_block_diagram(text).expect_err("refused").to_string(),
            Err(error) => error.to_string(),
        },
    }
}

fn job() -> Sample {
    use signex_types::output_job::{OutputJob, encode_output_job, parse_output_job};
    Sample {
        name: "j.snxout",
        word: "Export Job",
        copy: encode_output_job(&OutputJob::default())
            .expect("encodes")
            .into_bytes(),
        is_read: |read| matches!(read, RestoredDocument::OutputJob(_)),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => parse_output_job(text).expect_err("refused").to_string(),
            Err(error) => error.to_string(),
        },
    }
}

/// The name of a notebook's sample.
const NOTEBOOK: &str = "n.snxnbk";

fn notebook() -> Sample {
    use signex_notebook::NotebookFile;
    Sample {
        name: NOTEBOOK,
        word: "notebook",
        copy: b"= Ripple\n".to_vec(),
        is_read: |read| matches!(read, RestoredDocument::Notebook(text) if text == "= Ripple\n"),
        parser_words: |_, bytes| match std::str::from_utf8(bytes) {
            Ok(text) => NotebookFile::parse(text).expect_err("refused").to_string(),
            Err(error) => error.to_string(),
        },
    }
}

/// Every document a copy is kept for, by each spelling of its file. No kind
/// claims `.txt`: the copy of a held sheet is a sheet's under any name.
fn samples() -> Vec<Sample> {
    vec![
        sheet("a.snxsch"),
        sheet("A.SNXSCH"),
        sheet("a.txt"),
        board("b.snxpcb"),
        board("B.SnxPcb"),
        symbol(),
        footprint(),
        project(),
        row(),
        diagram(),
        job(),
        notebook(),
    ]
}

#[test]
fn a_recovery_copy_is_read_as_the_kind_of_its_document() {
    for sample in samples() {
        let dir = tempfile::tempdir().expect("tempdir");
        let recovery = dir.path().join("recovery");
        let path = sample.path(dir.path());
        sidecar::write(&recovery, &path, &sample.copy).expect("a copy");
        let read = load_document(&recovery, &path)
            .unwrap_or_else(|error| panic!("{}: {}", sample.name, error.reason()));
        assert!((sample.is_read)(&read), "{}: {read:?}", sample.name);
    }
}

/// The reason is the parser's own, then what the copy is not and where it is.
/// The copy is still there, byte for byte. Any text is a notebook's, but for
/// a header that does not end.
#[test]
fn a_copy_that_cannot_be_read_says_why_and_stays() {
    for sample in samples() {
        let no_document = match sample.name {
            NOTEBOOK => b"+++\nno header end".as_slice(),
            _ => b"not a document".as_slice(),
        };
        for bytes in [no_document, &[0xff, 0xfe, 0x00]] {
            let dir = tempfile::tempdir().expect("tempdir");
            let recovery = dir.path().join("recovery");
            let path = sample.path(dir.path());
            sidecar::write(&recovery, &path, bytes).expect("a copy");

            let refused = load_document(&recovery, &path).err();

            let copy = sidecar::sidecar_path(&recovery, &path);
            let reason = format!(
                "{}: recovery copy is not a readable {}, so autosave resumes: {}",
                (sample.parser_words)(&path, bytes),
                sample.word,
                copy.display()
            );
            assert_eq!(refused, Some(LoadError::Invalid(reason)), "{}", sample.name);
            let kept = std::fs::read(&copy).expect("the copy is there");
            assert_eq!(kept, bytes, "{}", sample.name);
        }
    }
}

/// A copy of a library file that holds no symbol or footprint is read; a
/// Reload refuses such a file.
#[test]
fn a_copy_of_an_emptied_library_file_is_read_though_a_reload_refuses_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let recovery = dir.path().join("recovery");
    for (name, token) in [("s.snxsym", "snxsym/v1"), ("f.snxfpt", "snxfpt/1")] {
        let bytes = format!(
            "format = \"{token}\"\nfile_uuid = \"01931234-5678-7abc-8def-0123456789ab\"\n\
             created = \"2026-01-01T00:00:00Z\"\nupdated = \"2026-01-01T00:00:00Z\"\n"
        )
        .into_bytes();
        let path = dir.path().join(name);
        sidecar::write(&recovery, &path, &bytes).expect("a copy");

        let is_empty = match load_document(&recovery, &path) {
            Ok(RestoredDocument::Symbol(file)) => file.symbols.is_empty(),
            Ok(RestoredDocument::Footprint(file)) => file.footprints.is_empty(),
            other => panic!("{name}: {other:?}"),
        };

        assert!(is_empty, "{name}");
        let reader = claimed_reader(&path).expect("a library file has a reader");
        assert!(reader.read(&bytes).is_err(), "{name}");
    }
}

/// The copy holds the folder the project had; the restored one is where the
/// document is.
#[test]
fn a_copy_of_a_project_takes_its_folder_from_the_project_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let recovery = dir.path().join("recovery");
    let sample = project();
    let path = sample.path(dir.path());
    sidecar::write(&recovery, &path, &sample.copy).expect("a copy");

    let read = load_document(&recovery, &path).expect("reads");

    let RestoredDocument::Project(data) = read else {
        panic!("{read:?}");
    };
    assert_eq!(Path::new(&data.dir), dir.path());
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn every_copy_is_read_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 4] = [
        a_recovery_copy_is_read_as_the_kind_of_its_document,
        a_copy_that_cannot_be_read_says_why_and_stays,
        a_copy_of_an_emptied_library_file_is_read_though_a_reload_refuses_one,
        a_copy_of_a_project_takes_its_folder_from_the_project_file,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
