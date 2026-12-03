//! #2959: what a binary on the headless path needs to classify a command
//! (catalog metadata, query, check) comes from `signex_app::headless` alone.

use signex_app::headless::{CommandMetadata, is_check, is_query, metadata_for_str};
use signex_app::keymap::AppCommandId;

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

#[test]
fn catalog_metadata_is_reachable_from_the_headless_module() {
    let meta: &'static CommandMetadata = metadata_for_str("document_info").expect("a catalog row");
    assert_eq!(meta.id, "document_info");
    assert!(metadata_for_str("no_such_command_anywhere").is_none());
}

#[test]
fn checks_and_queries_are_told_apart_from_the_headless_module() {
    assert!(is_check(&id("check_erc")));
    assert!(is_query(&id("check_erc")));
    assert!(!is_check(&id("document_info")));
    assert!(is_query(&id("document_info")));
}
