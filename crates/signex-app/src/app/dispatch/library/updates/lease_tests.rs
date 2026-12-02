//! #3076: a library update of an open sheet that is not the active one is
//! refused while an extension holds the sheet, and the sheet is unchanged.

use crate::app::agent::tests::app_at_work;
use crate::app::command::queries::tests::{WIRE_A, path, uid};
use crate::app::document_lease::tests::{hold, holder_host};

#[test]
fn a_library_update_of_a_held_parked_sheet_is_refused() {
    let (host, book) = holder_host();
    let mut app = app_at_work().with_extensions(host);
    let a = path("a.snxsch");
    let before = app.document_state.engines[&a].revision();
    hold(&book, &a);
    let colour = signex_types::theme::Color::new(1, 2, 3, 255);
    let commands = vec![signex_engine::Command::SetNetColors {
        colors: [(uid(WIRE_A), colour)].into_iter().collect(),
    }];
    assert!(app.replace_on_parked_sheet(&a, commands, true), "refused");
    assert_eq!(app.document_state.engines[&a].revision(), before);
    assert!(!app.document_state.is_document_dirty(&a));
}
