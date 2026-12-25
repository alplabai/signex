//! #3076: a History restore of a document an extension holds is refused with
//! the extension's reason, before anything is armed, written or committed.

use super::restore_commit_tests::{click_restore, footprint_fixture};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};

#[test]
fn restoring_a_held_document_is_refused_and_writes_nothing() {
    let (_dir, path, sha, app) = footprint_fixture();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    let before = std::fs::read_to_string(&path).expect("read");

    let messages = click_restore(&mut app, &sha);

    assert!(messages.is_empty(), "no restore worker started");
    assert!(!app.document_state.pending_restores.contains(&path));
    assert!(app.document_state.version_queue.queued().is_empty());
    assert_eq!(std::fs::read_to_string(&path).expect("read"), before);
    let card = format!(
        "{:?}",
        app.document_view.error_notice.as_ref().expect("card")
    );
    assert!(card.contains(HELD_REASON), "{card}");
}
