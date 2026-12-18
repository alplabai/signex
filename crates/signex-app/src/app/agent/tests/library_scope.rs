//! #3571: a request on the agent channel reaches the libraries of the
//! project its `document` is in, never another open project's. Project A
//! (`P`, the fixture's) lists library A; project B is open beside it with
//! library B. The requests go through `AgentMsg::Request`, the path a socket
//! client's line takes, so the CLI's scrub is not involved.

use std::path::Path;

use serde_json::{Value, json};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{InternalPn, LibraryAdapter, PrimitiveRef};
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use uuid::Uuid;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_in, call_settled, line};
use crate::app::command::CommandArgs;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::component_preview::test_row;

/// The words every out-of-scope refusal says.
pub(super) const RULE: &str = "is not a library of the document's project";

/// A request row: the command id and how it builds its request for a
/// library id.
type Row<'a> = (&'a str, Box<dyn Fn(String) -> Value + 'a>);

/// Sheet `a` of project A, whose folder is `dir`.
pub(super) fn doc(dir: &Path) -> String {
    dir.join("a.snxsch").display().to_string()
}

/// A library at `root` with one part `R-1`; its id.
fn library_on_disk(root: &Path) -> Uuid {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(root, manifest, options).expect("init library");
    let mut row = test_row();
    row.row_id = Uuid::now_v7();
    row.internal_pn = InternalPn::new("R-1");
    row.symbol_ref = PrimitiveRef::new(adapter.library_id(), Uuid::now_v7());
    adapter.insert_row("R", row, "seed").expect("insert row");
    adapter.library_id()
}

pub(super) fn entry(file: &str, id: Uuid) -> LibraryEntry {
    LibraryEntry {
        path: file.into(),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: Some(id),
        unknown: Default::default(),
    }
}

/// An app with project A (sheets `a` and `b`, lists library A) and project B
/// (lists library B) open, both libraries mounted, and the app serving an
/// agent. Returns the ids of library A and library B.
pub(super) fn two_projects(dir_a: &Path, dir_b: &Path) -> (Signex, Uuid, Uuid) {
    let id_a = library_on_disk(&dir_a.join("A.snxlib"));
    let id_b = library_on_disk(&dir_b.join("B.snxlib"));
    let mut app = app_in(dir_a);
    app.library.pending_mounts.clear();
    app.library.open_library(dir_a.join("A.snxlib")).expect("A");
    app.library.open_library(dir_b.join("B.snxlib")).expect("B");
    app.document_state.projects[0].data.libraries = vec![entry("A.snxlib", id_a)];
    let mut other = app.document_state.projects[0].clone();
    other.id = app.document_state.mint_project_id();
    // A project of its own, not a copy of A: its own document id.
    other.data.document_id = Some(signex_types::document_id::DocumentId::new());
    other.path = dir_b.join("Q.snxprj");
    other.data.name = "Q".into();
    other.data.dir = dir_b.to_string_lossy().into_owned();
    other.data.sheets.clear();
    other.data.schematic_root = None;
    other.data.libraries = vec![entry("B.snxlib", id_b)];
    app.document_state.projects.push(other);
    app.agent.serving = true;
    (app, id_a, id_b)
}

fn args_of(id: &str, operands: &[String]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    (command, args)
}

/// The reply to `request` when the app answered inside `update`.
fn reply_now(app: &mut Signex, request: String) -> Option<Value> {
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(request),
        reply,
    };
    let _ = app.update(Message::Agent(AgentMsg::Request(call)));
    let text = answer.try_recv().ok()??;
    Some(serde_json::from_str(&text).expect("a reply is JSON"))
}

/// Library B named by a request of project A's document is refused with the
/// rule, whatever the row; the answer is the same for a library that does not
/// exist; nothing of the sheet changes.
#[test]
fn every_row_refuses_the_other_projects_library_the_same_as_a_missing_one() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    let missing = Uuid::now_v7();
    let sheet = a.path().join("a.snxsch");
    let revision = app.document_state.engines[&sheet].revision();
    let dir = a.path();

    let rows: [Row<'_>; 6] = [
        (
            "query_library",
            Box::new(|id| json!({"library": id, "document": doc(dir)})),
        ),
        (
            "apply_edits",
            // At the sheet's current revision, so the library check is what
            // answers, not the missing operand.
            Box::new(|id| {
                json!({"document": doc(dir), "expect_revision": revision,
                    "edits": [{"id": "place_component",
                    "args": {"library": id, "part": "R-1", "at": [10, 10]}}]})
            }),
        ),
        (
            "change_component",
            Box::new(|id| {
                json!({"document": doc(dir), "id": Uuid::now_v7().to_string(),
                    "library": id, "part": "R-1"})
            }),
        ),
        // Each request is otherwise well formed (U3 is the fixture sheet's
        // part, `mpn:x` a BOM line key), so the library check answers.
        (
            "assign_footprint",
            Box::new(|id| {
                json!({"document": doc(dir), "designator": "U3",
                    "footprint": format!("{id}:fp")})
            }),
        ),
        (
            "bom_add_alternate",
            Box::new(
                |id| json!({"document": doc(dir), "line": "mpn:x", "library": id, "part": "R-1"}),
            ),
        ),
        (
            "bom_remove_alternate",
            Box::new(|id| {
                json!({"document": doc(dir), "line": "mpn:x", "library": id,
                    "part": Uuid::now_v7().to_string()})
            }),
        ),
    ];
    for (id, args) in rows {
        let mut said = Vec::new();
        for library in [id_b, missing] {
            // A request that waits for reads is driven to its reply, and a
            // missing reply fails the test: no row is skipped.
            let reply = call_settled(&mut app, id, args(library.to_string()));
            let text = reply.to_string();
            assert!(text.contains(RULE), "{id}: {text}");
            assert!(
                !text.contains(&b.path().display().to_string()),
                "{id}: {text}"
            );
            said.push(text.replace(&library.to_string(), "<library>"));
        }
        assert_eq!(said.len(), 2, "{id}: a reply for B and one for a missing");
        assert_eq!(said[0], said[1], "{id}: B and a missing library differ");
    }
    assert_eq!(
        app.document_state.engines[&sheet].revision(),
        revision,
        "the sheet changed"
    );
}

/// Library A, the project's own, is let through by every row's resolution,
/// and `query_library` answers its rows.
#[test]
fn the_projects_own_library_is_accepted() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let request = line(
        &app,
        "query_library",
        json!({"library": id_a.to_string(), "document": doc(a.path())}),
    );
    let reply = reply_now(&mut app, request).expect("answered");
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["library"]["id"], id_a.to_string());
    assert_eq!(reply["data"]["count"], 1);

    let (_, args) = args_of(
        "place_component",
        &[
            format!("library={id_a}"),
            "part=R-1".into(),
            "at=10,10".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let named = id_a.to_string();
    assert!(app.open_library_scoped(&named, &args).is_ok());
    assert!(app.library_id_in_scope(id_a, &args));
}

/// The sweeps that read every open library (`query_part_heights`,
/// `check_drc`, the DRC fixes, the footprint reads of an assignment) see only
/// project A's libraries; `query_footprint_assignments` resolves nothing in
/// B's.
#[test]
fn a_sweep_of_the_open_libraries_leaves_the_other_project_out() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    let (_, args) = args_of(
        "query_part_heights",
        &[format!("document={}", doc(a.path()))],
    );
    let ids: Vec<Uuid> = app
        .scoped_open_library_roots(&args)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ids, [id_a]);
    assert!(!app.library_id_in_scope(id_b, &args));
    // A person's window and a headless run keep every open library.
    app.agent.serving = false;
    assert_eq!(app.scoped_open_library_roots(&args).len(), 2);
    assert!(app.library_id_in_scope(id_b, &args));
}

/// The window is unchanged: a person's placement or edit may use another open
/// project's library by id or path, and the refusal is the old one for a
/// library that is not open.
#[test]
fn the_window_still_reaches_every_open_library() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, id_b) = two_projects(a.path(), b.path());
    app.agent.serving = false;
    let (_, args) = args_of(
        "place_component",
        &[
            format!("library={id_b}"),
            "part=R-1".into(),
            "at=10,10".into(),
            format!("document={}", doc(a.path())),
        ],
    );
    let named = id_b.to_string();
    assert_eq!(
        app.open_library_scoped(&named, &args).map(|l| l.library_id),
        Ok(id_b)
    );
    let missing = Uuid::now_v7().to_string();
    let why = app.open_library_scoped(&missing, &args).unwrap_err();
    assert!(why.contains("is not open"), "{why}");
}

/// `query_library` on the channel needs its `document`, as `search_parts`
/// does; it is not answered "not a library of the document's project".
#[test]
fn query_library_on_the_channel_needs_its_document() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let bare = line(&app, "query_library", json!({"library": id_a.to_string()}));
    let reply = reply_now(&mut app, bare).expect("answered");
    assert_ne!(reply["status"], "answered", "{reply}");
    let text = reply.to_string();
    assert!(text.contains("needs the operand `document`"), "{text}");
    assert!(!text.contains(RULE), "{text}");
}

/// `search_parts` on the channel needs a `document` and then lists only that
/// project's libraries' parts; the window searches every open library.
#[test]
fn search_parts_reads_only_the_documents_projects_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());

    let bare = line(&app, "search_parts", json!({}));
    let reply = reply_now(&mut app, bare).expect("answered");
    assert!(reply.to_string().contains("needs `document`"), "{reply}");

    let scoped = line(&app, "search_parts", json!({"document": doc(a.path())}));
    let reply = reply_now(&mut app, scoped).expect("answered");
    assert_eq!(reply["status"], "answered", "{reply}");
    let found = reply["data"]["matches"].as_array().expect("matches");
    assert_eq!(found.len(), 1, "{reply}");
    assert_eq!(found[0]["library"], id_a.to_string());

    app.agent.serving = false;
    let (command, args) = args_of("search_parts", &[]);
    let window = app.run_query(&command, &args).expect("a query").0;
    let crate::app::command::CommandOutcome::Answered(all) = window else {
        panic!("not answered");
    };
    assert_eq!(all["matches"].as_array().expect("matches").len(), 2);
}

/// The reads behind `query_bom`, `check_requirements`, Update PCB, Back
/// Annotate and the requirement DRC take the project's library ids: A's for A,
/// B's for B, none for no project, and everything off the channel.
#[test]
fn the_project_reads_see_only_their_own_libraries() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, id_b) = two_projects(a.path(), b.path());
    let ids_of = |app: &Signex, at: usize| {
        let project = &app.document_state.projects[at];
        app.project_library_ids(Some(project))
            .expect("on the channel")
    };
    assert_eq!(ids_of(&app, 0), [id_a].into_iter().collect());
    assert_eq!(ids_of(&app, 1), [id_b].into_iter().collect());
    assert!(
        app.project_library_ids(None)
            .expect("on the channel")
            .is_empty()
    );

    let project = app.document_state.projects[0].clone();
    let rows = app.library_rows(&project);
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [id_a]);
    let book = |app: &Signex| {
        crate::library::bom_prices::price_book_in(
            &app.library,
            app.project_library_ids(Some(&project)).as_ref(),
        )
    };
    assert!(book(&app).is_empty());

    app.agent.serving = false;
    assert!(app.project_library_ids(Some(&project)).is_none());
    assert_eq!(app.library_rows(&project).len(), 2);
}

/// Project P (the fixture's, at `dir`) declares the library mounted from
/// `dir/libs/Parts` by that relative path, and a second one, `libs/Gone`,
/// that is not open. Returns the app and the library's id.
fn project_with_a_relative_library(dir: &Path) -> (Signex, Uuid) {
    std::fs::create_dir_all(dir.join("libs")).expect("libs folder");
    let id = library_on_disk(&dir.join("libs/Parts"));
    let mut app = app_in(dir);
    app.library.pending_mounts.clear();
    app.library
        .open_library(dir.join("libs/Parts"))
        .expect("Parts");
    app.document_state.projects[0].data.libraries =
        vec![entry("libs/Parts", id), entry("libs/Gone", Uuid::now_v7())];
    (app, id)
}

/// #4048: a relative library path is read against the project the command's
/// `document` names, a project or a sheet of it, and with no sheet edited
/// against the only open project; the runner's library write resolves it the
/// same way.
#[test]
fn a_declared_relative_library_path_names_the_open_library() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = project_with_a_relative_library(dir.path());
    // As a headless run before any sheet is opened: nothing is edited.
    app.document_state.active_path = None;
    let project = dir.path().join("P.snxprj").display().to_string();
    let file = app
        .library
        .open_libraries
        .iter()
        .find(|l| l.library_id == id)
        .expect("mounted")
        .root
        .clone();
    let by_file = file
        .strip_prefix(dir.path())
        .expect("inside the project")
        .display()
        .to_string();
    for document in [None, Some(project.clone()), Some(doc(dir.path()))] {
        let mut operands = vec!["library=libs/Parts".to_string(), "part=R-1".to_string()];
        operands.extend(document.iter().map(|d| format!("document={d}")));
        let (_, args) = args_of("query_library", &operands);
        for named in ["libs/Parts", by_file.as_str()] {
            let found = app.open_library_named(named, &args).map(|l| l.library_id);
            assert_eq!(found, Ok(id), "{named} with {document:?}");
        }
        assert_eq!(
            app.library_path(&by_file, document.as_deref(), &|_: &Path| true),
            Ok(file.clone()),
            "{document:?}"
        );
    }
}

/// #4048: a runner's scope decides what a relative path is read against.
/// Outside it the refusal is exactly the plain one, whether the library is
/// open, declared and not loaded, or not declared; inside it the reason is
/// the detailed one.
#[test]
fn a_project_outside_the_runners_scope_is_never_read_against_or_told_of() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project_with_a_relative_library(dir.path());
    app.document_state.active_path = None;
    let sheet = doc(dir.path());
    let sheet = Some(sheet.as_str());
    let outside = |_: &Path| false;
    for named in ["libs/Parts", "libs/Gone", "libs/Other"] {
        assert_eq!(
            app.library_path(named, sheet, &outside),
            Err(format!("library `{named}` is not open")),
            "{named}"
        );
    }
    let own = dir.path().join("P.snxprj");
    let inside = |project: &Path| project == own.as_path();
    let unloaded = app.library_path("libs/Gone", sheet, &inside).unwrap_err();
    assert!(
        unloaded.contains("P.snxprj declares it, but it did not load"),
        "{unloaded}"
    );
    let undeclared = app.library_path("libs/Other", sheet, &inside).unwrap_err();
    assert!(
        undeclared.contains("is not declared by P.snxprj"),
        "{undeclared}"
    );
}

/// #4048 on the agent channel: the request's scoping project (#3571) is the
/// only base. With no `document` and no edit list running nothing is in
/// scope, so even a declared path is refused with the plain text; named by
/// the project's sheet it resolves, and the detailed reason is the project's.
#[test]
fn on_the_channel_a_relative_path_is_read_only_against_the_scoping_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = project_with_a_relative_library(dir.path());
    app.agent.serving = true;
    let library = "library=libs/Parts".to_string();
    let in_p = format!("document={}", doc(dir.path()));
    let (_, scoped) = args_of("query_library", &[library.clone(), in_p]);
    let (_, bare) = args_of("query_library", &[library]);

    for named in ["libs/Parts", "libs/Gone"] {
        assert_eq!(
            app.open_library_named(named, &bare).map(|l| l.library_id),
            Err(format!("library `{named}` is not open")),
            "{named}"
        );
    }
    assert_eq!(
        app.open_library_named("libs/Parts", &scoped)
            .map(|l| l.library_id),
        Ok(id)
    );
    let unloaded = app.open_library_named("libs/Gone", &scoped).unwrap_err();
    assert!(
        unloaded.contains("P.snxprj declares it, but it did not load"),
        "{unloaded}"
    );
}

/// #4048: with two projects open and no sheet edited, a relative path is read
/// only against the `document`'s project; a path the project does not declare,
/// or declares and did not open, is refused with that reason.
#[test]
fn a_relative_library_path_is_refused_with_the_true_reason() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id) = project_with_a_relative_library(a.path());
    let mut other = app.document_state.projects[0].clone();
    other.id = app.document_state.mint_project_id();
    other.data.document_id = Some(signex_types::document_id::DocumentId::new());
    other.path = b.path().join("Q.snxprj");
    other.data.sheets.clear();
    other.data.schematic_root = None;
    other.data.libraries.clear();
    app.document_state.projects.push(other);
    app.document_state.active_path = None;
    let in_a = format!("document={}", doc(a.path()));
    let library = "library=libs/Parts".to_string();
    let (_, scoped) = args_of("query_library", &[library.clone(), "part=R-1".into(), in_a]);
    let (_, bare) = args_of("query_library", &[library, "part=R-1".into()]);

    assert_eq!(
        app.open_library_named("libs/Parts", &scoped)
            .map(|l| l.library_id),
        Ok(id)
    );
    let unread = app.open_library_named("libs/Parts", &bare).unwrap_err();
    assert!(unread.contains("no open library has that path"), "{unread}");

    let undeclared = app.open_library_named("libs/Other", &scoped).unwrap_err();
    assert!(
        undeclared.contains("is not declared by P.snxprj"),
        "{undeclared}"
    );
    let unloaded = app.open_library_named("libs/Gone", &scoped).unwrap_err();
    assert!(
        unloaded.contains("P.snxprj declares it, but it did not load"),
        "{unloaded}"
    );
}
