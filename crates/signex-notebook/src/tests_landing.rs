//! Where a block named from the schematic lands (mockup row 197): on its
//! line while it is still there, else found again by its id or its kind
//! and title, else nowhere.

use crate::{AnnotationKind, BlockId, BlockLines, BlockSought, find_block};

const FILE: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
#import \"@signex/notebook:0.1.0\": *\n\
= Power stage\n\
Intro.\n\
#annotation(kind: \"decision\", id: \"DEC-001\", title: \"Pick L1\")[\n\
#component(\"L1\") is the inductor.\n\
]\n\
#annotation(kind: \"note\", title: \"Warm\")[#component(\"L1\") runs warm]\n";

fn decision() -> BlockSought {
    BlockSought {
        kind: AnnotationKind::Decision,
        id: BlockId::parse("DEC-001"),
        title: "Pick L1".into(),
        line: 7,
    }
}

#[test]
fn a_block_still_on_its_line_lands_there_with_every_line_it_spans() {
    assert_eq!(
        find_block(FILE, &decision()),
        Some(BlockLines { first: 7, last: 9 })
    );
}

#[test]
fn a_block_that_moved_is_found_again_by_its_id() {
    let moved = FILE.replace("Intro.\n", "Intro.\nTwo more\nlines.\n");
    assert_eq!(
        find_block(&moved, &decision()),
        Some(BlockLines { first: 9, last: 11 })
    );
}

#[test]
fn a_block_without_an_id_is_found_again_by_its_kind_and_title() {
    let note = BlockSought {
        kind: AnnotationKind::Note,
        id: None,
        title: "Warm".into(),
        line: 3,
    };
    assert_eq!(
        find_block(FILE, &note),
        Some(BlockLines {
            first: 10,
            last: 10
        })
    );
}

#[test]
fn another_block_on_the_line_is_not_taken_for_it() {
    let gone = FILE.replace(
        "id: \"DEC-001\", title: \"Pick L1\"",
        "id: \"DEC-007\", title: \"Other\"",
    );
    assert_eq!(find_block(&gone, &decision()), None);
}
