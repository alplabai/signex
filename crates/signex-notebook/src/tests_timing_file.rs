//! The `snxnbk/1.1` token (#3522): a file that holds a timing block is
//! written as `snxnbk/1.1`, one without stays `snxnbk/1` byte for byte,
//! and a build that reads only `snxnbk/1` opens a 1.1 file read-only.

use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};

use crate::timing::{TIMING_SKELETON, block_text, timing_blocks_in};
use crate::{NOTEBOOK_FORMAT, NotebookFile, Reference};

const V1_HEAD: &str = "+++\nformat = \"snxnbk/1\"\n";
const V1_1_HEAD: &str = "+++\nformat = \"snxnbk/1.1\"\n";

fn timing_block() -> String {
    block_text("bus", TIMING_SKELETON)
}

#[test]
fn a_notebook_with_a_timing_block_writes_snxnbk_1_1() {
    let file = NotebookFile::new(format!("= Bus\n{}", timing_block()));
    assert_eq!(file.written_token(), "snxnbk/1.1");
    let written = file.write().expect("a save");
    assert!(written.starts_with(V1_1_HEAD), "{written}");
    let read = NotebookFile::parse(&written).expect("this build reads 1.1");
    assert_eq!(read.token(), "snxnbk/1.1");
    assert!(!read.is_read_only());
    assert_eq!(read.write().expect("a save"), written, "byte for byte");
}

#[test]
fn a_notebook_without_one_stays_snxnbk_1_byte_for_byte() {
    let text = "+++\n# kept comment\nformat=\"snxnbk/1\"\n+++\n= Bus\nThe wavedrom format.\n";
    let file = NotebookFile::parse(text).expect("a notebook");
    assert_eq!(file.written_token(), "snxnbk/1");
    assert_eq!(file.write().expect("a save"), text);
    let new = NotebookFile::new("= Bus\n");
    assert!(new.write().expect("a save").starts_with(V1_HEAD));
}

#[test]
fn removing_the_last_block_writes_snxnbk_1_again() {
    let text = format!("{V1_1_HEAD}+++\n= Bus\n{}", timing_block());
    let mut file = NotebookFile::parse(&text).expect("a notebook");
    assert_eq!(file.write().expect("a save"), text, "unchanged");
    file.body = "= Bus\n".to_string();
    let written = file.write().expect("a save");
    assert_eq!(written, format!("{V1_HEAD}+++\n= Bus\n"));
}

#[test]
fn an_unchanged_header_still_gets_the_new_token() {
    let text = "+++\n# a comment\nformat=\"snxnbk/1\"\n\n[[references]]\nkind=\"net\"\nnet=\"CLK\"\n+++\n= Bus\n";
    let mut file = NotebookFile::parse(text).expect("a notebook");
    file.body.push_str(&timing_block());
    let written = file.write().expect("a save");
    let head = format!("{V1_1_HEAD}\n[[references]]\nkind = \"net\"\nnet = \"CLK\"\n+++\n");
    assert!(written.starts_with(&head), "{written}");
    let read = NotebookFile::parse(&written).expect("reads back");
    assert_eq!(read.header, file.header);
    assert_eq!(read.body, file.body);
}

#[test]
fn a_file_without_a_header_gets_one_for_a_timing_block() {
    let text = format!("= Bus\n{}", timing_block());
    let file = NotebookFile::parse(&text).expect("a notebook");
    let written = file.write().expect("a save");
    assert_eq!(written, format!("{V1_1_HEAD}+++\n{text}"));
}

#[test]
fn each_file_takes_the_token_its_own_body_needs() {
    let main = NotebookFile::new("#include \"chapters/bus.snxnbk\"\n");
    let chapter = NotebookFile::new(format!("= Bus\n{}", timing_block()));
    assert_eq!(main.written_token(), "snxnbk/1");
    assert_eq!(chapter.written_token(), "snxnbk/1.1");
}

/// The policy of a build that reads only `snxnbk/1`.
const OLDER_BUILD: FormatVersion = FormatVersion {
    current: "snxnbk/1",
    readable: &["snxnbk/1"],
    newer_minor: NewerMinor::ReadOnly,
    missing: MissingToken::ReadAs("snxnbk/1"),
};

#[test]
fn a_1_1_file_is_read_only_for_a_build_that_reads_1() {
    assert_eq!(
        OLDER_BUILD.read(Some("snxnbk/1.1")).as_deref(),
        Ok("snxnbk/1.1")
    );
    assert!(OLDER_BUILD.is_newer_minor("snxnbk/1.1"));
    assert!(OLDER_BUILD.refuse_save("snxnbk/1.1").is_err());
    assert!(!NOTEBOOK_FORMAT.is_newer_minor("snxnbk/1.1"));
    assert!(NOTEBOOK_FORMAT.refuse_save("snxnbk/1.1").is_ok());
    assert!(NOTEBOOK_FORMAT.is_newer_minor("snxnbk/1.2"));
}

#[test]
fn the_source_round_trips_byte_for_byte() {
    let sources = [
        "{ \"signal\": [\r\n\t{ \"name\": \"clk\", \"wave\": \"p..\" }\r\n] }",
        "{ \"signal\": [ { \"name\": \"a\u{2028}b\", \"wave\": \"01\" } ] }",
        "{ \"signal\": [ { \"name\": \"```\", \"wave\": \"01\" } ] }",
        "{ \"signal\": [ { \"name\": \"x\", \"wave\": \"1\" } ] }\n",
        "\t{ \"reg\": [ { \"bits\": 4 } ] }  ",
    ];
    for source in sources {
        let mut file = NotebookFile::new("= Bus\n");
        file.header.set_id(&Reference::Net("CLK".into()), None);
        file.body.push_str(&block_text("t", source));
        let written = file.write().expect("a save");
        let read = NotebookFile::parse(&written).expect("reads back");
        assert_eq!(read.body, file.body);
        assert_eq!(read.write().expect("a save"), written, "{source:?}");
        let (blocks, problems) = timing_blocks_in("design.snxnbk", &written);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(blocks[0].source, source, "{source:?}");
    }
}
