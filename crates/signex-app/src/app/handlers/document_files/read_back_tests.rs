//! What a Reload from disk and a History restore make of the same file, for
//! each kind of file both read back: the document, or the words of the
//! refusal. The two word a refusal for themselves.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
use signex_types::block_diagram::parse_block_diagram;
use signex_types::format::{BodyStorage, SnxPcb, SnxSchematic};
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::{LibSymbol, SchematicSheet};

use super::restore_commit_tests::collect_messages;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::restore_job::{
    RestoreFailure, RestoreJobDocument, RestoreKind, Revision, read_back,
};
use crate::app::state::document_kinds::ReadAs;
use crate::app::{FileMsg, Message, Signex};
use crate::persist::ContentHash;

const SHEET: uuid::Uuid = uuid::Uuid::from_u128(0x5EE7);
const BOARD: &str = "format = \"snxpcb/1\"\npcb_id = \"00000000-0000-0000-0000-000000000009\"\n";
const DIAGRAM: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");
const SHA: &str = "abc1234";
const NOT_UTF8: &[u8] = b"format = \"\xff\"\n";

/// One file of a kind.
struct Sample {
    kind: RestoreKind,
    name: &'static str,
    good: String,
    /// A token of the next major version.
    newer: &'static str,
}

fn samples() -> [Sample; 5] {
    let sheet = SchematicSheet {
        uuid: SHEET,
        paper_size: "A4".into(),
        ..Default::default()
    };
    let symbol = SymbolFile::from_symbol(Symbol::empty("OPAMP"));
    let footprint = FootprintFile::from_footprint(Footprint::empty("SOT23"));
    [
        Sample {
            kind: RestoreKind::Schematic,
            name: "main.snxsch",
            good: SnxSchematic::new(sheet).write_string().expect("encodes"),
            newer: "snxsch/99",
        },
        Sample {
            kind: RestoreKind::Pcb,
            name: "main.snxpcb",
            good: BOARD.into(),
            newer: "snxpcb/99",
        },
        Sample {
            kind: RestoreKind::Symbol,
            name: "part.snxsym",
            good: symbol.to_toml_string().expect("encodes"),
            newer: "snxsym/v99",
        },
        Sample {
            kind: RestoreKind::Footprint,
            name: "part.snxfpt",
            good: footprint.to_toml_string().expect("encodes"),
            newer: "snxfpt/99",
        },
        Sample {
            kind: RestoreKind::BlockDiagram,
            name: "dcdc.snxblk",
            good: DIAGRAM.into(),
            newer: "snxblk/99",
        },
    ]
}

/// `text` with its format token replaced by `token`.
fn with_token(text: &str, token: &str) -> String {
    let line = text
        .lines()
        .find(|line| line.starts_with("format = "))
        .expect("the file names its format");
    text.replacen(line, &format!("format = \"{token}\""), 1)
}

/// What a read gave, with the newer minor version it was written by.
fn shown(document: &RestoreJobDocument) -> String {
    match document {
        RestoreJobDocument::Schematic(sheet) => {
            format!("{} {:?}", sheet.uuid, sheet.unknown.newer_minor_source)
        }
        RestoreJobDocument::Pcb(board) => {
            format!("{} {:?}", board.uuid, board.unknown.newer_minor_source)
        }
        RestoreJobDocument::Symbol(file) => file.symbols[0].name.clone(),
        RestoreJobDocument::Footprint(file) => file.footprints[0].name.clone(),
        RestoreJobDocument::BlockDiagram(read) => {
            format!("{} blocks, {}", read.diagram.blocks.len(), read.token)
        }
        RestoreJobDocument::Library => "library".into(),
    }
}

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).expect("the file is written");
    path
}

/// What a Reload of the file at `path` hands back.
fn reload(path: &Path) -> Result<RestoreJobDocument, String> {
    let (mut app, _task) = Signex::new();
    let messages = collect_messages(app.start_disk_reload(path.to_path_buf()));
    let [Message::File(FileMsg::DiskReloadFinished { result, .. })] = messages.as_slice() else {
        panic!("expected one finished reload, got {messages:?}");
    };
    let file = result.clone()?;
    let bytes = std::fs::read(path).expect("the file is there");
    assert_eq!(file.hash, ContentHash::of(&bytes));
    Ok(file.document)
}

/// Whether a restore of `kind` writes the file first and then reads it back;
/// one through the document store parses the version before it writes.
fn is_read_back(kind: RestoreKind) -> bool {
    matches!(kind, RestoreKind::Symbol | RestoreKind::Footprint)
}

/// What a History restore makes of the version in the file at `path`, by the
/// route its kind takes.
fn restore(kind: RestoreKind, path: &Path) -> Result<RestoreJobDocument, RestoreFailure> {
    if is_read_back(kind) {
        return read_back(read_as(kind), path);
    }
    let bytes = std::fs::read(path).expect("the file is there");
    let restored = revision(kind, path).parsed(bytes.clone())?;
    assert_eq!(*restored.bytes, bytes);
    Ok(restored.document)
}

fn revision(kind: RestoreKind, path: &Path) -> Revision {
    Revision {
        project_root: path.parent().expect("a folder").to_path_buf(),
        rel_path: path.file_name().expect("a name").into(),
        full_path: path.to_path_buf(),
        sha: SHA.into(),
        kind: read_as(kind),
    }
}

fn read_as(kind: RestoreKind) -> ReadAs {
    ReadAs::of(kind).expect("a document kind reads it")
}

/// How a restore of `sample` says `why`.
fn refused_restore(sample: &Sample, why: &str, unreadable: bool) -> RestoreFailure {
    if is_read_back(sample.kind) {
        return RestoreFailure::NotReloaded {
            why: why.into(),
            unreadable,
        };
    }
    RestoreFailure::NotRestored(format!(
        "Could not restore {} to {SHA}: that version {why}; the file was left as it is",
        sample.name
    ))
}

fn assert_both_refuse(sample: &Sample, path: &Path, why: &str) {
    let reloaded = reload(path).map(|read| shown(&read));
    assert_eq!(reloaded, Err(why.to_owned()), "{}", sample.name);
    let restored = restore(sample.kind, path).map(|read| shown(&read));
    let refused = refused_restore(sample, why, false);
    assert_eq!(restored, Err(refused), "{}", sample.name);
}

fn assert_both_read(sample: &Sample, path: &Path, document: &str) {
    let reloaded = reload(path).map(|read| shown(&read));
    assert_eq!(reloaded.as_deref(), Ok(document), "{}", sample.name);
    let restored = restore(sample.kind, path).map(|read| shown(&read));
    assert_eq!(restored.as_deref(), Ok(document), "{}", sample.name);
}

fn words<T, E: std::fmt::Display>(read: Result<T, E>) -> String {
    match read {
        Ok(_) => panic!("the parser refuses it"),
        Err(error) => error.to_string(),
    }
}

/// Why the format's own parser refuses `text`.
fn parser_words(kind: RestoreKind, text: &str) -> String {
    match kind {
        RestoreKind::Schematic => words(SnxSchematic::parse(text)),
        RestoreKind::Pcb => words(SnxPcb::parse(text)),
        RestoreKind::Symbol => words(SymbolFile::from_bytes(text.as_bytes())),
        RestoreKind::Footprint => words(FootprintFile::from_toml_str(text)),
        RestoreKind::BlockDiagram => words(parse_block_diagram(text)),
        RestoreKind::Library => panic!("no sample is a library"),
    }
}

#[test]
fn both_read_a_good_file_as_the_same_document() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        let path = write(&dir, sample.name, sample.good.as_bytes());
        let document = match sample.kind {
            RestoreKind::Schematic => format!("{SHEET} None"),
            RestoreKind::Pcb => "00000000-0000-0000-0000-000000000009 None".into(),
            RestoreKind::Symbol => "OPAMP".into(),
            RestoreKind::Footprint => "SOT23".into(),
            RestoreKind::BlockDiagram | RestoreKind::Library => {
                let blocks = DIAGRAM.matches("[[blocks]]").count();
                format!("{blocks} blocks, snxblk/1")
            }
        };
        assert_both_read(&sample, &path, &document);
    }
}

#[test]
fn both_refuse_a_broken_or_blank_file_in_the_parsers_words() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        for text in ["not a signex file", " \n"] {
            let path = write(&dir, sample.name, text.as_bytes());
            let why = format!("could not be parsed: {}", parser_words(sample.kind, text));
            assert_both_refuse(&sample, &path, &why);
        }
    }
}

#[test]
fn both_refuse_a_newer_major_version() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        let text = with_token(&sample.good, sample.newer);
        let path = write(&dir, sample.name, text.as_bytes());
        let words = parser_words(sample.kind, &text);
        assert!(words.contains("was written by a newer Signex"), "{words}");
        let why = format!("could not be parsed: {words}");
        assert_both_refuse(&sample, &path, &why);
    }
}

/// A sheet, board or block diagram of a newer minor version is read, and
/// keeps its token; a symbol or footprint is refused.
#[test]
fn both_take_a_newer_minor_version_as_its_format_says() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        let token = match sample.kind {
            RestoreKind::Schematic => "snxsch/1.99",
            RestoreKind::Pcb => "snxpcb/1.99",
            RestoreKind::Symbol => "snxsym/v6.1",
            RestoreKind::Footprint => "snxfpt/1.99",
            RestoreKind::BlockDiagram | RestoreKind::Library => "snxblk/1.99",
        };
        let text = with_token(&sample.good, token);
        let path = write(&dir, sample.name, text.as_bytes());
        if is_read_back(sample.kind) {
            let words = parser_words(sample.kind, &text);
            let why = format!("could not be parsed: {words}");
            assert_both_refuse(&sample, &path, &why);
            continue;
        }
        let reloaded = shown(&reload(&path).expect("a newer minor is read"));
        assert!(reloaded.contains(token), "{reloaded}");
        assert_both_read(&sample, &path, &reloaded);
    }
}

#[test]
fn both_refuse_a_library_file_that_holds_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        let (token, what) = match sample.kind {
            RestoreKind::Symbol => ("snxsym/v1", "symbols"),
            RestoreKind::Footprint => ("snxfpt/1", "footprints"),
            _ => continue,
        };
        let text = format!(
            "format = \"{token}\"\nfile_uuid = \"{SHEET}\"\n\
             created = \"2026-01-01T00:00:00Z\"\nupdated = \"2026-01-01T00:00:00Z\"\n"
        );
        let path = write(&dir, sample.name, text.as_bytes());
        assert_both_refuse(&sample, &path, &format!("contains zero {what}"));
    }
}

/// Where the two differ: a file that is not text is refused by whoever turns
/// its bytes into text first, in that reader's words.
#[test]
fn a_file_that_is_not_text_is_refused_in_each_paths_own_words() {
    let dir = tempfile::tempdir().expect("tempdir");
    for sample in samples() {
        let path = write(&dir, sample.name, NOT_UTF8);
        let whole = words(std::fs::read_to_string(&path));
        let bytes = std::fs::read(&path).expect("the file is there");
        let utf8 = words(std::str::from_utf8(&bytes));

        let reloaded = match sample.kind {
            RestoreKind::Symbol => {
                format!("could not be parsed: invalid UTF-8 in TOML payload: {utf8}")
            }
            RestoreKind::Footprint => format!("could not be read: {utf8}"),
            _ => format!("could not be read: {whole}"),
        };
        let got = reload(&path).map(|read| shown(&read));
        assert_eq!(got, Err(reloaded), "{}", sample.name);

        let restored = if is_read_back(sample.kind) {
            whole
        } else {
            utf8
        };
        let why = format!("could not be read: {restored}");
        let got = restore(sample.kind, &path).map(|read| shown(&read));
        let refused = refused_restore(&sample, &why, true);
        assert_eq!(got, Err(refused), "{}", sample.name);
    }
}

/// A `snxsch/1.6` sheet names bodies its project file holds.
#[test]
fn both_give_a_sheet_its_bodies_from_its_project_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut sheet = SchematicSheet {
        uuid: SHEET,
        paper_size: "A4".into(),
        ..Default::default()
    };
    let body: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "L:A", "pin_name_offset": 0.5 }))
            .expect("a library symbol");
    let body_ref = sheet.embed_body(body).expect("the first body");
    sheet.symbols.push(signex_types::schematic::Symbol {
        uuid: uuid::Uuid::from_u128(0xA1),
        lib_id: "L:A".into(),
        body_ref,
        reference: "U1".into(),
        ..Default::default()
    });
    let mut table = ProjectLibSymbols::default();
    table
        .hoist_sheets([("main.snxsch", &sheet)])
        .expect("one body");
    let text = SnxSchematic::new(sheet)
        .write_string_as(BodyStorage::Project {
            table: &table,
            project_file: "ProjectA.snxprj",
        })
        .expect("encodes");
    let alone = SnxSchematic::parse(&text).expect("parses");
    assert!(alone.sheet.unknown.bodies_pending, "the file names it only");

    let mut app = app_workspace(&dir.path().to_string_lossy(), &["main.snxsch"]);
    let project = &mut app.document_state.projects[0];
    project.data.lib_symbols = table;
    signex_types::project::write_project(&project.path, &project.data).expect("the project file");
    let path = write(&dir, "main.snxsch", text.as_bytes());

    let reloaded = reload(&path).expect("reloads");
    let restored = restore(RestoreKind::Schematic, &path).expect("restores");
    for document in [reloaded, restored] {
        let RestoreJobDocument::Schematic(sheet) = document else {
            panic!("expected a sheet, got {document:?}");
        };
        assert!(!sheet.unknown.bodies_pending, "the project gave it");
        assert_eq!(sheet.lib_symbols.len(), 1);
    }
}
