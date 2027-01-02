//! What a rewrite of a parent sheet's file leaves its next save to compare
//! with.

use std::path::Path;

use super::ParentRewrite;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::persist::ContentHash;

#[test]
fn a_save_follows_a_rewritten_parent_only_from_the_file_it_knew() {
    let parent = Path::new("/w/foo/a.snxsch");
    let (opened, foreign) = (ContentHash::of(b"opened"), ContentHash::of(b"foreign"));
    let patched = b"patched".as_slice();
    for (baseline, read, expected, after) in [
        (None, opened, ParentRewrite::NotCompared, None),
        (
            Some(opened),
            opened,
            ParentRewrite::Followed,
            Some(ContentHash::of(patched)),
        ),
        (
            Some(opened),
            foreign,
            ParentRewrite::OfAnotherFile,
            Some(opened),
        ),
    ] {
        let mut docs = app_workspace("/w/foo", &["a.snxsch"]).document_state;
        if let Some(baseline) = baseline {
            (docs.document_saves).set_baseline(parent.to_path_buf(), baseline);
        }
        assert_eq!(docs.note_parent_rewritten(parent, read, patched), expected);
        assert_eq!(docs.document_saves.baseline(parent), after);
    }
}
