//! app-handlers-1-11 — the Save As lines for a typed name that had the
//! extension appended are written once, here.

use super::save::{log_appended_extension_refused, log_extension_appended};
use crate::test_scope::OwnLines;
use std::path::Path;

#[test]
fn a_refused_appended_extension_names_the_file_and_the_remedy() {
    let target = Path::new("/w/appended-3734.snxsch");
    let caught = OwnLines::begin();
    log_appended_extension_refused(target);
    assert_eq!(caught.count("appended-3734.snxsch already exists"), 1);
}

#[test]
fn an_appended_extension_is_announced_with_the_saved_name() {
    let target = Path::new("/w/announced-3734.snxsch");
    let caught = OwnLines::begin();
    log_extension_appended(target);
    assert_eq!(caught.count("saving as /w/announced-3734.snxsch"), 1);
}
