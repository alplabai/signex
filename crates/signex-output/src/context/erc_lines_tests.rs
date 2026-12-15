//! #3920: the ERC check's lines both shells' Validate say, in their order.

use std::path::PathBuf;

use signex_net::StitchIssue;

use super::erc_unchecked_lines;

#[test]
fn unread_then_absent_then_stitch_issues_each_make_one_line() {
    let unreadable = [(
        PathBuf::from("/p/bad.snxsch"),
        "is not read: no".to_string(),
    )];
    let absent = [PathBuf::from("/p/gone.snxsch")];
    let stitch = [StitchIssue::SheetKeyCollision {
        key: "a.snxsch".to_string(),
        kept: "/p/A.snxsch".to_string(),
        dropped: "/p/a.snxsch".to_string(),
    }];

    let lines = erc_unchecked_lines(&unreadable, &absent, &stitch);

    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "ERC: sheet /p/bad.snxsch is not read: no");
    assert_eq!(lines[1], "ERC: sheet /p/gone.snxsch was not found");
    assert!(
        lines[2].starts_with("Netlist: '/p/a.snxsch' and '/p/A.snxsch'"),
        "{lines:?}"
    );
}

#[test]
fn a_project_that_stitched_cleanly_has_no_line() {
    assert!(erc_unchecked_lines(&[], &[], &[]).is_empty());
}
