//! #4077: a `library` operand names a library by its own name, the name
//! `new_library` and `query_library` report, when exactly one library the
//! request may use has it. The fixture's libraries A and B are both named
//! `parts`; on the channel only the document's project's one is usable.

use serde_json::json;

use super::call_settled;
use super::library_scope::{RULE, doc, two_projects};
use crate::app::command::CommandArgs;
use crate::keymap::AppCommandId;

fn args_of(id: &str, operands: &[String]) -> CommandArgs {
    let command = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    CommandArgs::parse_operands(&command, &refs).expect("operands parse")
}

/// On the channel, `parts` with a document of project A is library A: B has
/// the same name but is not A's. `query_library` answers it by that name.
#[test]
fn a_library_is_named_by_its_own_name_when_one_in_scope_has_it() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let args = args_of(
        "query_library",
        &[
            "library=parts".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    assert_eq!(
        app.open_library_scoped("parts", &args)
            .map(|l| l.library_id),
        Ok(id_a)
    );
    let reply = call_settled(
        &mut app,
        "query_library",
        json!({"library": "parts", "document": doc(a.path())}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["library"]["id"], id_a.to_string(), "{reply}");
}

/// In the window both libraries are usable, so the shared name is refused
/// with each library's id; each id still names its library.
#[test]
fn two_libraries_of_one_name_are_refused_with_their_ids() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    app.agent.serving = false;
    let args = args_of(
        "query_library",
        &[
            "library=parts".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let why = app.open_library_named("parts", &args).unwrap_err();
    assert!(why.contains("several libraries are named `parts`"), "{why}");
    assert!(why.contains(&id_a.to_string()), "{why}");
    assert!(why.contains(&id_b.to_string()), "{why}");
    let by_id = app.open_library_named(&id_b.to_string(), &args);
    assert_eq!(by_id.map(|l| l.library_id), Ok(id_b));
}

/// One library renamed: its name finds it in the window and in a placement
/// through `place_component`'s lookup.
#[test]
fn a_unique_name_finds_its_library_in_the_window() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    app.agent.serving = false;
    rename(&mut app, id_b, "Bravo");
    let args = args_of(
        "place_component",
        &[
            "library=Bravo".into(),
            "part=R-1".into(),
            "at=10,10".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let found = app.open_library_scoped("Bravo", &args);
    assert_eq!(found.map(|l| l.library_id), Ok(id_b));
}

/// A name nothing has is refused with what the operand takes and the
/// libraries the request can use, never "not open" about an open library.
#[test]
fn an_unknown_name_lists_the_libraries_the_request_can_use() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    app.agent.serving = false;
    rename(&mut app, id_b, "Bravo");
    let args = args_of(
        "query_library",
        &[
            "library=MyParts".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let why = app.open_library_named("MyParts", &args).unwrap_err();
    assert!(
        why.contains("no library in scope is named or found at `MyParts`"),
        "{why}"
    );
    assert!(why.contains("its id, its path or its name"), "{why}");
    assert!(why.contains(&format!("parts ({id_a}")), "{why}");
    assert!(why.contains(&format!("Bravo ({id_b}")), "{why}");
    // The open library's own name is found, not refused.
    let open = app.open_library_named("Bravo", &args).map(|l| l.library_id);
    assert_eq!(open, Ok(id_b));
}

/// On the channel a name of another project's library gets the refusal a
/// name that matches nothing gets.
#[test]
fn on_the_channel_another_projects_library_name_is_refused_as_nothing() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    rename(&mut app, id_b, "Bravo");
    let args = args_of(
        "query_library",
        &[
            "library=Bravo".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let other = app
        .open_library_scoped("Bravo", &args)
        .map(|l| l.library_id);
    let nothing = app
        .open_library_scoped("Nothing", &args)
        .map(|l| l.library_id);
    let other = other.unwrap_err();
    let nothing = nothing.unwrap_err();
    assert!(other.contains(RULE), "{other}");
    assert_eq!(
        other.replace("Bravo", "<name>"),
        nothing.replace("Nothing", "<name>")
    );
}

fn rename(app: &mut crate::app::Signex, id: uuid::Uuid, name: &str) {
    let library = (app.library.open_libraries.iter_mut())
        .find(|l| l.library_id == id)
        .expect("mounted");
    library.display_name = name.to_string();
}
