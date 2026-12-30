//! Which documents a confine root names, alone and as a folder.

use super::{documents_below, names_document};
use crate::StoreKey;

fn key(path: &str) -> StoreKey {
    StoreKey::root(path).expect("a key")
}

#[test]
fn a_folder_root_names_what_lies_below_it_and_nothing_else() {
    let folder = documents_below("/w/A").expect("a folder");
    assert_eq!(folder, documents_below("/w/A/").expect("a folder"));
    for inside in ["/w/A/x.snxsch", "/w/A/sub/x.snxsch", "/w/A\\sub\\x.snxsch"] {
        assert!(names_document(&folder, &key(inside)), "{inside}");
    }
    for outside in [
        "/w/A",
        "/w/AB/x.snxsch",
        "/w/a/x.snxsch",
        "/w/A/../B/x.snxsch",
        "/w/A\\..\\B\\x.snxsch",
    ] {
        assert!(!names_document(&folder, &key(outside)), "{outside}");
    }
}

#[test]
fn a_documents_own_key_names_it_alone() {
    let document = key("/w/A");
    assert!(names_document(&document, &document));
    assert!(!names_document(&document, &key("/w/A/x.snxsch")));
}
