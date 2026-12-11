//! The Library Browser's sort when a library opens (#2262, mockup row 118:
//! "sorted by Internal PN"), and that a header click still sorts after it.
use std::path::PathBuf;

use super::{BrowserSort, LibraryBrowserState};

fn by(key: &str, descending: bool) -> Option<BrowserSort> {
    Some(BrowserSort {
        key: key.to_owned(),
        descending,
    })
}

#[test]
fn a_new_browser_is_sorted_by_internal_pn_ascending() {
    let browser = LibraryBrowserState::new(PathBuf::from("passives.snxlib"));
    assert_eq!(browser.sort_by, by("internal_pn", false));
}

#[test]
fn a_header_click_after_the_default_sort_still_sorts() {
    let mut browser = LibraryBrowserState::new(PathBuf::from("passives.snxlib"));
    browser.toggle_sort("internal_pn".to_owned());
    assert_eq!(
        browser.sort_by,
        by("internal_pn", true),
        "the same column flips the default to descending"
    );
    browser.toggle_sort("manufacturer".to_owned());
    assert_eq!(
        browser.sort_by,
        by("manufacturer", false),
        "another column sorts ascending"
    );
}
