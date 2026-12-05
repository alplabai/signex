//! #3580: the BOM alternates commands edit only the project's own
//! `bom_alternates`, so on the agent channel a library the project lists but
//! has not mounted still takes an alternate on and off; a library it does not
//! list is refused as before (`library_scope.rs`).

use serde_json::json;
use uuid::Uuid;

use super::library_scope::{doc, entry, two_projects};
use super::{call_settled, library_scope::RULE};

/// The stored form of the line key: an MPN is upper-cased.
const LINE: &str = "mpn:X";

fn key(library: Uuid, part: Uuid) -> String {
    format!("{library}/{part}")
}

/// A listed library whose folder is not mounted: an alternate of it is put on
/// and taken off by an agent, and the answer names the line.
#[test]
fn an_agent_adds_and_removes_an_alternate_of_a_listed_unmounted_library() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, _) = two_projects(a.path(), b.path());
    let (gone, part) = (Uuid::now_v7(), Uuid::now_v7());
    app.document_state.projects[0]
        .data
        .libraries
        .push(entry("Gone.snxlib", gone));
    assert!(
        app.library
            .open_libraries
            .iter()
            .all(|library| library.library_id != gone),
        "the library is not mounted"
    );
    let operands = json!({"document": doc(a.path()), "line": LINE,
        "library": gone.to_string(), "part": part.to_string()});

    let added = call_settled(&mut app, "bom_add_alternate", operands.clone());
    assert_eq!(added["status"], "answered", "{added}");
    assert_eq!(
        app.document_state.projects[0].data.bom_alternates_of(LINE),
        [key(gone, part)]
    );

    let removed = call_settled(&mut app, "bom_remove_alternate", operands);
    assert_eq!(removed["status"], "answered", "{removed}");
    assert!(
        app.document_state.projects[0]
            .data
            .bom_alternates_of(LINE)
            .is_empty(),
        "the alternate came off"
    );
}

/// A key the project already holds comes off though its library is no longer
/// listed or mounted; a key it does not hold, of a library it does not list,
/// is refused, and an add of an unlisted library is refused.
#[test]
fn a_held_key_comes_off_but_an_unlisted_library_is_never_added() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    let (old, part) = (Uuid::now_v7(), Uuid::now_v7());
    app.document_state.projects[0]
        .data
        .add_bom_alternate(LINE, &key(old, part))
        .expect("seed the alternate");
    let held = json!({"document": doc(a.path()), "line": LINE,
        "library": old.to_string(), "part": part.to_string()});

    let added = call_settled(&mut app, "bom_add_alternate", {
        let mut other = held.clone();
        other["part"] = json!(Uuid::now_v7().to_string());
        other
    });
    assert_eq!(added["status"], "refused", "{added}");
    assert!(added.to_string().contains(RULE), "{added}");

    let other_projects = json!({"document": doc(a.path()), "line": LINE,
        "library": id_b.to_string(), "part": Uuid::now_v7().to_string()});
    let refused = call_settled(&mut app, "bom_remove_alternate", other_projects);
    assert_eq!(refused["status"], "refused", "{refused}");
    assert!(refused.to_string().contains(RULE), "{refused}");

    let removed = call_settled(&mut app, "bom_remove_alternate", held);
    assert_eq!(removed["status"], "answered", "{removed}");
    assert!(
        app.document_state.projects[0]
            .data
            .bom_alternates_of(LINE)
            .is_empty()
    );
}
