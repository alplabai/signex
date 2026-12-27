//! The signex-cli API a downstream binary builds on (#2959): the project-folder
//! confinement, the answer scrub and the attached runner with a client name of
//! the caller's choosing. Everything here is reached from outside the crate,
//! through `signex_cli`'s public items only.
#![cfg(unix)]

use crate::support;

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use serde_json::{Value, json};
use signex_app::command::catalog::{PathShape, all_command_ids, metadata_for_str};
use signex_app::configure::native::{native_project_lease_in, project_key};
use signex_app::keymap::capability::Capability;
use signex_app::keymap::permission::AgentPermissionMode;
use signex_cli::confine::confine;
use signex_cli::input::Limits;
use signex_cli::policy::Policy;
use signex_cli::protocol::{Mode, Status, request_from_args};
use signex_cli::{
    Attached, Connection, folder_and_roots, named_document_paths, scrub_changed, scrub_command,
    scrub_data,
};
use signex_io::{ProjectHolder, answer_inline};
use support::{agent_entry_file, fixture, temp_root};

const BOOT: &str = "dddddddddddddddd";
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn policy(mode: AgentPermissionMode, capabilities: BTreeSet<Capability>) -> Policy {
    Policy {
        mode,
        capabilities,
        allow_paths: Vec::new(),
        limits: Limits::default(),
    }
}

#[test]
fn confinement_refuses_a_path_outside_the_project_folder() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let outside = root.join("elsewhere.snxsch");
    std::fs::write(&outside, "x").unwrap();
    let (_, roots) = folder_and_roots(&fx.project).expect("the project's roots");

    assert!(confine(&fx.sheet, &roots).is_ok());
    assert!(confine(&outside, &roots).is_err());

    // The same rule applied to the document a command names, as the app
    // resolves it: one file inside is let through, one outside is refused.
    let policy = policy(
        AgentPermissionMode::FullAuto,
        Capability::ALL.into_iter().collect(),
    );
    let args = [format!("document={}", fx.sheet.display())];
    let request = request_from_args("annotate_schematic_quietly", &args).expect("a request");
    let approved = policy
        .authorize_attached(&request, &fx.dir, &roots)
        .expect("authorized");
    let inside = named_document_paths(&policy, &roots, &approved, true, |_| Ok(fx.sheet.clone()));
    assert_eq!(inside, Ok(vec![fx.sheet.clone()]));
    let refused = named_document_paths(&policy, &roots, &approved, true, |_| Ok(outside.clone()))
        .unwrap_err();
    assert!(refused.contains("not inside the folders"), "{refused}");
}

#[test]
fn scrub_drops_a_path_the_run_may_not_see() {
    let inside = |path: &str| path.starts_with("/proj/");

    // A declared list of files keeps only what is inside.
    let (command, key) = all_command_ids()
        .filter_map(metadata_for_str)
        .find_map(|command| {
            let key = command
                .path_keys
                .iter()
                .find(|path| path.shape == PathShape::Files)?;
            Some((command, key.key))
        })
        .expect("a catalog row declares a list of files");
    let data = json!({ key: ["/proj/a.snxsch", "/elsewhere/b.snxsch"] });
    let kept = scrub_command(command, data, &inside).expect("the answer stays");
    assert_eq!(kept[key], json!(["/proj/a.snxsch"]));

    // An answer that is itself a document outside the folders is dropped,
    // whether the command is known or not. A document sits under a declared
    // key (`document`); a bare top-level `path` is the answer's own data.
    let outside = json!({"found": true, "what": "document",
        "document": {"path": "/elsewhere/c.snxsch"}});
    assert!(scrub_data(outside, &inside).is_none());

    assert_eq!(
        scrub_changed(vec!["/proj/a".into(), "/elsewhere/b".into()], &inside),
        ["/proj/a"]
    );
}

/// A stand-in for a running Signex that has the project open: it answers
/// every command and hands each request it receives to the test.
fn serve_a_window(runtime: &Path, project: &Path) -> (mpsc::Receiver<Value>, std::fs::File) {
    let dir = runtime.join("signex-agent");
    for folder in [&dir, &dir.join("registry")] {
        std::fs::create_dir(folder).unwrap();
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let socket = dir.join(format!("{BOOT}.sock"));
    let listener = UnixListener::bind(&socket).unwrap();
    let token = dir.join(format!("{BOOT}.token"));
    std::fs::write(&token, TOKEN).unwrap();
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    let entry = json!({"format": 3, "kind": "gui", "project": project,
        "pid": std::process::id(), "socket": socket, "boot_id": BOOT});
    let entry_file = agent_entry_file(&dir, project);
    std::fs::write(&entry_file, entry.to_string()).unwrap();
    // The shared lock a window holds on the project while it has it open.
    let window = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(entry_file.with_extension("lock"))
        .unwrap();
    window.try_lock_shared().expect("the window's lock");

    let (sent, received) = mpsc::channel();
    std::thread::spawn(move || {
        // A liveness probe connects and closes without a byte; the run's
        // own connection stays until the run drops it.
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let _ = sent.send(serde_json::from_str(&line).unwrap());
                line.clear();
                let reply = json!({"id": null, "status": "answered", "data": {"documents": 1},
                    "messages": [], "changed": []});
                writeln!(reader.get_mut(), "{reply}").unwrap();
            }
        }
    });
    (received, window)
}

/// A connection to the stand-in window in `dir`, found through the lease.
fn connect(dir: &Path, project: &Path) -> Connection {
    let lease = native_project_lease_in(dir.to_path_buf(), Vec::new());
    let key = project_key(project).expect("a key");
    let found = answer_inline(|reply| lease.look_up(key, reply))
        .expect("the lease answers")
        .expect("the registry reads");
    let ProjectHolder::App(app) = found else {
        panic!("the stand-in window is not found: {found:?}");
    };
    Connection::to(&*lease, &app).expect("connects")
}

#[test]
fn an_attached_runner_reports_the_client_name_it_was_built_with() {
    let (_guard, root) = temp_root();
    // Short: a socket path must fit `SUN_LEN` (104 bytes on macOS).
    let runtime_root = tempfile::Builder::new()
        .prefix("s")
        .tempdir_in("/tmp")
        .unwrap();
    let fx = fixture(&root);
    let project: PathBuf = std::fs::canonicalize(&fx.project).unwrap();
    let (requests, _window) = serve_a_window(runtime_root.path(), &project);

    let dir = runtime_root.path().join("signex-agent");
    let connection = connect(&dir, &project).with_mode(AgentPermissionMode::AutoEdit);
    let mut attached = Attached::new(
        connection,
        "downstream-tool",
        policy(
            AgentPermissionMode::AutoEdit,
            BTreeSet::from([Capability::Read, Capability::Edit]),
        ),
        "run-1".into(),
        &project,
    )
    .expect("an attached runner");

    let request = request_from_args("list_documents", &[]).expect("a request");
    let line = attached.execute(1, &request);
    assert!(matches!(line.status, Status::Answered), "{:?}", line.reason);
    assert!(matches!(line.mode, Mode::Attached));
    assert_eq!(line.run, "run-1");

    // The name and rights the app records in its access journal.
    let sent = requests.recv().expect("the app was sent the command");
    assert_eq!(sent["client"], "downstream-tool");
    assert_eq!(sent["grants"], json!(["read", "edit"]));
    assert_eq!(sent["id"], "list_documents");
}

/// #3513: a Manual policy is given Edit and Save on an attached run only
/// because the app asks its person, so the runner sends `mode: manual` itself.
/// A connection built without a mode, or with a looser one, cannot leave the
/// app to its person's own mode while the run holds those rights.
#[test]
fn an_attached_runner_sends_the_mode_of_its_policy() {
    for set_on_connection in [None, Some(AgentPermissionMode::FullAuto)] {
        let sent = first_request_of_a_manual_run(set_on_connection);
        assert_eq!(sent["mode"], "manual", "{set_on_connection:?}: {sent}");
        assert_eq!(sent["grants"], json!(["read", "edit", "save"]), "{sent}");
    }
}

/// What a stand-in window of its own is sent for one `list_documents` of a
/// Manual run whose connection was given `set_on_connection` beforehand.
fn first_request_of_a_manual_run(set_on_connection: Option<AgentPermissionMode>) -> Value {
    let (_guard, root) = temp_root();
    let runtime_root = tempfile::Builder::new()
        .prefix("s")
        .tempdir_in("/tmp")
        .unwrap();
    let fx = fixture(&root);
    let project: PathBuf = std::fs::canonicalize(&fx.project).unwrap();
    let (requests, _window) = serve_a_window(runtime_root.path(), &project);
    let dir = runtime_root.path().join("signex-agent");
    let connection = connect(&dir, &project);
    let connection = match set_on_connection {
        Some(mode) => connection.with_mode(mode),
        None => connection,
    };
    let manual = policy(
        AgentPermissionMode::Manual,
        BTreeSet::from([Capability::Read]),
    );
    let mut attached = Attached::new(
        connection,
        "downstream-tool",
        manual,
        "run-2".into(),
        &project,
    )
    .expect("an attached runner");
    let request = request_from_args("list_documents", &[]).expect("a request");
    let line = attached.execute(1, &request);
    assert!(matches!(line.status, Status::Answered), "{:?}", line.reason);
    requests.recv().expect("the app was sent the command")
}
