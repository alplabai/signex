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
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_in, call_settled, line};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::{activate, add_sheet_with};
use crate::app::project_sheets::lexically_normalize;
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
pub(super) fn library_on_disk(root: &Path) -> Uuid {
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

pub(super) fn args_of(id: &str, operands: &[String]) -> (AppCommandId, CommandArgs) {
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

/// A person's scope did not move with the read of the agent channel into
/// `agent_channel_scope`: off the channel every open library is in scope,
/// whatever the request names and whether or not a project is open.
#[test]
fn a_persons_library_scope_is_every_open_library_with_or_without_a_project() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _, _) = two_projects(a.path(), b.path());
    app.agent.serving = false;
    let (_, with_document) = args_of(
        "query_part_heights",
        &[format!("document={}", doc(a.path()))],
    );
    let without_document = CommandArgs::none();
    let in_scope = |app: &Signex, args: &CommandArgs| -> Vec<bool> {
        let libraries = &app.library.open_libraries;
        libraries
            .iter()
            .map(|library| app.library_in_scope(library, args))
            .collect()
    };
    assert_eq!(in_scope(&app, &with_document), [true, true]);
    assert_eq!(in_scope(&app, &without_document), [true, true]);
    app.document_state.projects.clear();
    assert_eq!(app.library.open_libraries.len(), 2);
    assert_eq!(in_scope(&app, &with_document), [true, true]);
    assert_eq!(in_scope(&app, &without_document), [true, true]);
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
/// `dir/libs/Parts/Parts.snxlib` by its folder's relative path `libs/Parts`,
/// and a second one, `libs/Gone`, that is not open. Returns the app and the
/// library's id.
fn project_with_a_relative_library(dir: &Path) -> (Signex, Uuid) {
    std::fs::create_dir_all(dir.join("libs")).expect("libs folder");
    let id = library_on_disk(&dir.join("libs/Parts/Parts.snxlib"));
    let mut app = app_in(dir);
    app.library.pending_mounts.clear();
    app.library
        .open_library(dir.join("libs/Parts/Parts.snxlib"))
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
    }
    // The runner reads a row write's name as the command does.
    assert_eq!(app.library_path(&by_file), Ok(file));
}

/// #4048: `document` naming a loose sheet (no project) reads a relative path
/// against that sheet's own folder, never against an open project's.
#[test]
fn a_loose_sheet_document_reads_against_its_own_folder() {
    let (a, loose) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _) = project_with_a_relative_library(a.path());
    std::fs::create_dir_all(loose.path().join("libs")).expect("libs folder");
    let id = library_on_disk(&loose.path().join("libs/Mine/Mine.snxlib"));
    app.library
        .open_library(loose.path().join("libs/Mine/Mine.snxlib"))
        .expect("Mine");
    let sheet = loose.path().join("loose.snxsch");
    add_sheet_with(&mut app, &sheet, SchematicSheet::default());
    app.document_state.active_path = None;
    let on_loose = format!("document={}", sheet.display());
    let (_, args) = args_of("query_library", &["library=x".into(), on_loose]);
    assert_eq!(
        app.open_library_named("libs/Mine", &args)
            .map(|l| l.library_id),
        Ok(id)
    );
    // The only open project's library is not reached through it.
    let why = app.open_library_named("libs/Parts", &args).unwrap_err();
    assert!(why.contains("no open library has that path"), "{why}");
}

/// Project Q at `dir` beside the fixture's P: its sheet `q` is open and is
/// the one edited, and it declares the library mounted from
/// `dir/libs/Parts/Parts.snxlib` by its folder's relative path `libs/Parts`.
/// Returns that library's id.
fn add_project_q(app: &mut Signex, dir: &Path) -> Uuid {
    std::fs::create_dir_all(dir.join("libs")).expect("libs folder");
    let id = library_on_disk(&dir.join("libs/Parts/Parts.snxlib"));
    app.library
        .open_library(dir.join("libs/Parts/Parts.snxlib"))
        .expect("Q's Parts");
    let mut q = app.document_state.projects[0].clone();
    q.id = app.document_state.mint_project_id();
    q.data.document_id = Some(signex_types::document_id::DocumentId::new());
    q.path = dir.join("Q.snxprj");
    q.data.name = "Q".into();
    q.data.dir = dir.to_string_lossy().into_owned();
    q.data.sheets = vec![super::sheet_entry("q")];
    q.data.schematic_root = Some("q.snxsch".into());
    q.data.libraries = vec![entry("libs/Parts", id)];
    app.document_state.projects.push(q);
    add_sheet_with(app, &dir.join("q.snxsch"), SchematicSheet::default());
    activate(app, &dir.join("q.snxsch"));
    id
}

/// Every file under `dir` with its bytes.
fn folder_bytes(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(folder_bytes(&path));
        } else {
            out.push((path.clone(), std::fs::read(&path).expect("a file")));
        }
    }
    out.sort();
    out
}

/// A row command run as a headless run runs it.
pub(super) fn run_headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

/// The whole refusal of a relative path outside a headless run's scope (the
/// #4048 ruling): not a library of the run's project, never "not open", and
/// no word of another project.
fn not_of_the_run(named: &str) -> String {
    format!(
        "library `{named}` is not a library of the run's project; a relative path names only a \
         library of the project or sheet the run was started on, so name an open library by its \
         id or the absolute path of its .snxlib"
    )
}

/// #4048: a headless run started on P reads relative library paths against
/// P alone, whichever sheet is edited. With Q open and its sheet edited, a
/// row write by the path both projects use lands in P's library and Q's files
/// keep their bytes; a `document` in Q is refused with one text, whether the
/// path is Q's open library or nothing. Inside the scope the reasons are the
/// detailed ones, and a run started on Q reaches Q's library.
#[test]
fn a_headless_run_reads_a_relative_library_path_only_against_its_own_project() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_p) = project_with_a_relative_library(a.path());
    let id_q = add_project_q(&mut app, b.path());
    app.scope_libraries_to_run(a.path().join("P.snxprj"));
    let before = folder_bytes(b.path());
    let root_of = |app: &Signex, id: Uuid| {
        let library = app
            .library
            .open_libraries
            .iter()
            .find(|l| l.library_id == id);
        library.expect("mounted").root.clone()
    };

    // With Q edited, an id or an absolute path still names any open
    // library: they do not depend on what a relative path is read against.
    let p_root = root_of(&app, id_p);
    let p_absolute = p_root.display().to_string();
    for (named, part) in [(id_p.to_string(), "R-10"), (p_absolute.clone(), "R-11")] {
        assert_eq!(app.library_path(&named), Ok(p_root.clone()), "{named}");
        let operand = format!("library={named}");
        let part = format!("part={part}");
        let write = run_headless(&mut app, "library_add_row", &[&operand, "table=R", &part]);
        assert!(
            !matches!(&write, CommandOutcome::Disabled { .. }),
            "{named}: {write:?}"
        );
    }
    assert_eq!(app.library_path(&id_q.to_string()), Ok(root_of(&app, id_q)));

    let before_p = folder_bytes(a.path());
    let write = run_headless(
        &mut app,
        "library_add_row",
        &["library=libs/Parts", "table=R", "part=R-9"],
    );
    assert!(
        !matches!(&write, CommandOutcome::Disabled { .. }),
        "{write:?}"
    );
    assert_ne!(folder_bytes(a.path()), before_p, "P's library is written");
    let (on_p, on_q) = (
        format!("document={}", a.path().join("P.snxprj").display()),
        format!("document={}", b.path().join("Q.snxprj").display()),
    );
    let sheet_q = format!("document={}", b.path().join("q.snxsch").display());
    for document in [on_q, sheet_q] {
        let (_, read) = args_of("query_library", &["library=x".into(), document]);
        for named in ["libs/Parts", "libs/Gone", "libs/Other"] {
            let found = app.open_library_named(named, &read).map(|l| l.library_id);
            assert_eq!(found, Err(not_of_the_run(named)), "{named}");
        }
    }
    let (_, read) = args_of("query_library", &["library=x".into(), on_p]);
    let found = app.open_library_named("libs/Parts", &read);
    assert_eq!(found.map(|l| l.library_id), Ok(id_p));
    assert_eq!(folder_bytes(b.path()), before, "Q's files are untouched");

    // Q's sheet edited, then P's own: the same answers.
    for edited in [b.path().join("q.snxsch"), a.path().join("a.snxsch")] {
        activate(&mut app, &edited);
        assert_eq!(app.library_path("libs/Parts"), Ok(p_root.clone()));
        let unloaded = app.library_path("libs/Gone").unwrap_err();
        assert!(
            unloaded.contains("P.snxprj declares it, but it did not load"),
            "{unloaded}"
        );
        let undeclared = app.library_path("libs/Other").unwrap_err();
        assert!(
            undeclared.contains("is not declared by P.snxprj"),
            "{undeclared}"
        );
    }

    // A run started on Q, P's sheet still edited: Q's library.
    app.scope_libraries_to_run(b.path().join("Q.snxprj"));
    assert_eq!(app.library_path("libs/Parts"), Ok(root_of(&app, id_q)));
}

/// #4048: a run started on a loose sheet reads a relative path against that
/// sheet's folder, whichever sheet is edited. A `document` in a project it
/// opened, or a loose sheet elsewhere, is refused; an id still names any open
/// library.
#[test]
fn a_loose_sheet_run_reads_relative_paths_only_in_its_own_folder() {
    let (a, home, away) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    let (mut app, id_p) = project_with_a_relative_library(a.path());
    std::fs::create_dir_all(home.path().join("libs")).expect("libs folder");
    let id_mine = library_on_disk(&home.path().join("libs/Mine/Mine.snxlib"));
    app.library
        .open_library(home.path().join("libs/Mine/Mine.snxlib"))
        .expect("Mine");
    let started = home.path().join("loose.snxsch");
    let elsewhere = away.path().join("other.snxsch");
    for sheet in [&started, &elsewhere] {
        add_sheet_with(&mut app, sheet, SchematicSheet::default());
    }
    app.scope_libraries_to_run(started.clone());
    let root_of = |app: &Signex, id: Uuid| {
        let library = app
            .library
            .open_libraries
            .iter()
            .find(|l| l.library_id == id);
        library.expect("mounted").root.clone()
    };

    let in_project = a.path().join("a.snxsch");
    for edited in [&started, &in_project, &elsewhere] {
        activate(&mut app, edited);
        assert_eq!(app.library_path("libs/Mine"), Ok(root_of(&app, id_mine)));
        assert_eq!(app.library_path(&id_p.to_string()), Ok(root_of(&app, id_p)));
        let why = app.library_path("libs/Parts").unwrap_err();
        assert!(why.contains("no open library has that path"), "{why}");
    }

    // A project the run opened and a loose sheet outside the run's folder:
    // out of its scope for a relative path.
    for (document, named) in [(&in_project, "libs/Parts"), (&elsewhere, "libs/Mine")] {
        let document = format!("document={}", document.display());
        let (_, read) = args_of("query_library", &["library=x".into(), document]);
        let found = app.open_library_named(named, &read).map(|l| l.library_id);
        assert_eq!(found, Err(not_of_the_run(named)));
    }
}

/// #4048: an absolute path that names nothing is refused without the base
/// project's reasons when that project is outside the run's scope: Q declares
/// `libs/Gone`, which did not load, and a run scoped to P is not told so. A
/// run on Q is.
#[test]
fn an_absolute_path_out_of_scope_is_refused_without_the_projects_reasons() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, _) = project_with_a_relative_library(a.path());
    add_project_q(&mut app, b.path());
    let q = app.document_state.projects.len() - 1;
    app.document_state.projects[q]
        .data
        .libraries
        .push(entry("libs/Gone", Uuid::now_v7()));
    let gone = b.path().join("libs/Gone").display().to_string();

    app.scope_libraries_to_run(a.path().join("P.snxprj"));
    let reason = app.library_path(&gone).unwrap_err();
    assert_eq!(
        reason,
        format!(
            "library `{gone}` is not open: no open library has that path; name an open \
             library by its id or the path of its .snxlib"
        )
    );
    for leaked in ["Q.snxprj", "declare"] {
        assert!(!reason.contains(leaked), "{leaked} leaked: {reason}");
    }

    app.scope_libraries_to_run(b.path().join("Q.snxprj"));
    assert_eq!(
        app.library_path(&gone),
        Err(format!(
            "library `{gone}` is not open: Q.snxprj declares it, but it did not load when \
             the project opened"
        ))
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

/// `document_info` on the project at `project`, through the query path.
fn project_info(app: &mut Signex, project: &Path) -> Value {
    let operand = format!("document={}", project.display());
    let (command, args) = args_of("document_info", &[operand]);
    match app.run_query(&command, &args).expect("a query").0 {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// #4054: `document_info` on a project lists the libraries its file
/// declares, in its order, one that did not load with `loaded: false`. A
/// headless run lists them only for the project it was started on, and a
/// command client on the socket is told them only for the request's scoping
/// project.
#[test]
fn document_info_lists_the_libraries_a_project_declares() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_p) = project_with_a_relative_library(a.path());
    let id_q = add_project_q(&mut app, b.path());
    let (p, q) = (a.path().join("P.snxprj"), b.path().join("Q.snxprj"));
    let name_of = |app: &Signex, id: Uuid| {
        let library = app
            .library
            .open_libraries
            .iter()
            .find(|l| l.library_id == id);
        library.expect("mounted").display_name.clone()
    };

    let info = project_info(&mut app, &p);
    assert!(info["sheets"].is_array(), "{info}");
    // A relative declared path is answered read from the project folder, a
    // full path an attached run's scrub can judge, normalised as the answer
    // is (a backslash separator on Windows).
    let full = |declared: &str| {
        let joined = a.path().join(declared);
        lexically_normalize(&joined).display().to_string()
    };
    assert_eq!(
        info["libraries"],
        json!([
            {
                "name": name_of(&app, id_p),
                "id": id_p.to_string(),
                "path": full("libs/Parts"),
                "scope": "project_local",
                "loaded": true,
            },
            {
                "name": "Gone",
                "id": null,
                "path": full("libs/Gone"),
                "scope": "project_local",
                "loaded": false,
            },
        ])
    );
    // The window lists every open project's.
    let info = project_info(&mut app, &q);
    assert_eq!(info["libraries"][0]["id"], id_q.to_string(), "{info}");

    // A headless run started on P: Q's libraries are left out, its sheets
    // are not.
    app.scope_libraries_to_run(p.clone());
    assert_eq!(project_info(&mut app, &p)["libraries"][0]["loaded"], true);
    let info = project_info(&mut app, &q);
    assert!(info.get("libraries").is_none(), "{info}");
    assert!(info["sheets"].is_array(), "{info}");

    // A command client's request on the socket, scoped by P's sheet, may be
    // told P's libraries and not Q's.
    app.agent.run_project = None;
    app.agent.serving = true;
    let scoping = format!("document={}", doc(a.path()));
    let (_, scoped) = args_of("query_library", &["library=x".into(), scoping]);
    let projects = &app.document_state.projects;
    let project_p = projects.iter().find(|x| x.path == p).expect("P");
    let project_q = projects.iter().find(|x| x.path == q).expect("Q");
    assert!(app.project_libraries_in_scope(project_p, &scoped));
    assert!(!app.project_libraries_in_scope(project_q, &scoped));
}

/// A headless run on P (folder `inside`) whose project file also lists the
/// mounted library `Outside` in `outside`, by its absolute path. Returns
/// P's library id and the outside one's, and the outside `.snxlib` path.
pub(super) fn run_with_an_outside_library(
    inside: &Path,
    outside: &Path,
) -> (Signex, Uuid, Uuid, String) {
    let (mut app, id_p) = project_with_a_relative_library(inside);
    let file = outside.join("Outside.snxlib");
    let id_out = library_on_disk(&file);
    app.library.open_library(file.clone()).expect("Outside");
    let libraries = &mut app.library.open_libraries;
    let mounted = libraries.iter_mut().find(|l| l.library_id == id_out);
    let mounted = mounted.expect("mounted");
    mounted.display_name = "Outside".into();
    let file = mounted.root.display().to_string();
    let listed = entry(&file, id_out);
    app.document_state.projects[0].data.libraries.push(listed);
    app.document_state.active_path = None;
    app.scope_libraries_to_run(inside.join("P.snxprj"));
    (app, id_p, id_out, file)
}

/// Run folders judged as the runner does: links followed, so a path is held
/// when it resolves inside one of `folders`.
pub(super) fn hold_only(app: &mut Signex, folders: &[&Path]) {
    let resolved = folders.iter().map(std::fs::canonicalize);
    let folders: Vec<std::path::PathBuf> = resolved.collect::<Result<_, _>>().expect("folders");
    app.limit_reads_to_run_folders(move |path| {
        let held = std::fs::canonicalize(path);
        held.is_ok_and(|path| folders.iter().any(|folder| path.starts_with(folder)))
    });
}

/// A headless run's command client reads no library outside the run's
/// folders: the outside library is refused by id, by absolute path and by
/// its name, with the run's own reason, and is left out of every set of
/// libraries a read or a copy takes. P's own library still reads. The run's
/// project file lists the library's path, so the reason gives its folder.
#[test]
fn a_headless_run_reads_no_library_outside_its_folders() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_p, id_out, file) = run_with_an_outside_library(a.path(), b.path());
    hold_only(&mut app, &[a.path()]);
    let project = format!("document={}", a.path().join("P.snxprj").display());
    let (_, read) = args_of("query_library", &["library=x".into(), project]);
    let folder = Path::new(&file).parent().expect("a folder").display();
    let refused = format!(
        "library `Outside` ({id_out}) is outside the folders this run was given; give its \
         folder with `--allow-path {folder}`"
    );

    for named in [id_out.to_string(), file.clone(), "Outside".to_string()] {
        let found = app.open_library_named(&named, &read).map(|l| l.library_id);
        assert_eq!(found, Err(refused.clone()), "{named}");
    }
    for named in [id_p.to_string(), "libs/Parts".to_string()] {
        let found = app.open_library_named(&named, &read).map(|l| l.library_id);
        assert_eq!(found, Ok(id_p), "{named}");
    }
    let searched = app.library_scope_ids(&read).expect("a narrowed set");
    assert!(searched.contains(&id_p) && !searched.contains(&id_out));
    let copied = app.scoped_open_library_roots(&read);
    assert!(copied.iter().any(|(id, _)| *id == id_p), "{copied:?}");
    assert!(!copied.iter().any(|(id, _)| *id == id_out), "{copied:?}");
    let project = app.document_state.projects.first();
    let placed = app.client_project_library_ids(project).expect("a set");
    assert!(!placed.contains(&id_out), "{placed:?}");
    assert!(app.library_id_outside_run(id_out));
    assert!(!app.library_id_outside_run(id_p));
    // A check of the project still reads every library it lists.
    let checked = app.checked_library_roots(&read);
    assert!(checked.iter().any(|(id, _)| *id == id_out), "{checked:?}");

    // Its folder allowed: read like P's own.
    hold_only(&mut app, &[a.path(), b.path()]);
    let found = app.open_library_named(&id_out.to_string(), &read);
    assert_eq!(found.map(|l| l.library_id), Ok(id_out));
}

/// Without run folders (the window, an attached run, a run before
/// `limit_reads_to_run_folders`) the same outside library is read by id,
/// path and name, and no library set is narrowed.
#[test]
fn without_run_folders_every_open_library_is_read() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (app, _, id_out, file) = run_with_an_outside_library(a.path(), b.path());
    let project = format!("document={}", a.path().join("P.snxprj").display());
    let (_, read) = args_of("query_library", &["library=x".into(), project]);

    for named in [id_out.to_string(), file, "Outside".to_string()] {
        let found = app.open_library_named(&named, &read).map(|l| l.library_id);
        assert_eq!(found, Ok(id_out), "{named}");
    }
    assert_eq!(app.library_scope_ids(&read), None);
    let copied = app.scoped_open_library_roots(&read);
    assert!(copied.iter().any(|(id, _)| *id == id_out), "{copied:?}");
    assert!(!app.library_id_outside_run(id_out));
}
