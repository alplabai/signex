//! #1926: a run under a config-root override never reads or writes the real
//! config root.
//!
//! The override is process-wide and set once, so each scenario runs in a
//! child process of this test binary: [`probe`] does the work when
//! `PROBE_ENV` names a scenario and is a no-op otherwise. In a test build the
//! "real" root is the per-process test redirect, the root `config_root()`
//! answers without an override.

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_app::app::{FileMsg, Message, Signex};
use signex_app::autosave::AutosaveMsg;
use signex_app::config_root::{
    ConfigRootOverrideError, config_root, default_config_root, set_config_root_override,
};
use signex_app::configure::native::{
    credential_vault, distributors, headless_ports, native_project_lease, project_key,
};
use signex_app::io_ports::Opener;
use signex_app::menu_bar::MenuMessage;
use signex_app::task_driver::TaskDriver;
use signex_io::{ProjectHolder, StoreKey, answer_inline};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manufacturer::DistributorListing;
use signex_library::ports::conformance::{row, scope_of};
use signex_library::ports::{
    CredentialChange, CredentialName, DistributorAnswer, DistributorOutcome, DistributorRequest,
    RowsToRefresh, Secret,
};
use signex_library::{
    ComponentRow, DistributorSource, LibraryAdapter, LibraryMode, UsersConfig, WorkflowConfig,
};

const PROBE_ENV: &str = "SIGNEX_CONFIG_ROOT_PROBE";
/// Set for every probe, so a DigiKey connect gets as far as the keyring.
const DIGIKEY_CLIENT_ID_ENV: &str = "SIGNEX_DIGIKEY_CLIENT_ID";
/// The old paste default the migration rewrites, and autosave on.
const OLD_PASTE_PREFS: &str = r#"{"paste_designators":"Keep","autosave_enabled":true}"#;

fn run_probe(scenario: &str) {
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "headless_config_root::probe",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(PROBE_ENV, scenario)
        .env(DIGIKEY_CLIENT_ID_ENV, "client-id")
        .output()
        .expect("run the probe");
    // The child ran its probe: one test, not none (#3969).
    let ran = String::from_utf8_lossy(&output.stdout);
    assert!(
        ran.contains("ok. 1 passed;"),
        "the probe ran no test:\n{ran}"
    );
    assert!(
        output.status.success(),
        "scenario {scenario} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_headless_boot_open_and_save_leave_the_real_config_root_byte_for_byte_untouched() {
    run_probe("untouched");
}

#[test]
fn an_override_is_refused_after_the_first_config_read() {
    run_probe("late");
}

#[test]
fn an_override_is_taken_after_a_headless_runs_ports_are_built() {
    run_probe("ports_first");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    match scenario.as_str() {
        "untouched" => untouched(),
        "late" => late(),
        "ports_first" => ports_first(),
        other => panic!("unknown scenario {other}"),
    }
}

fn untouched() {
    let real = default_config_root().expect("the test redirect resolves");
    seed_real_root(&real);
    let before = snapshot(&real);

    let isolated = tempfile::tempdir().expect("override root");
    let relative = PathBuf::from("relative/root");
    assert_eq!(
        set_config_root_override(relative.clone()),
        Err(ConfigRootOverrideError::NotAbsolute(relative))
    );
    set_config_root_override(isolated.path().to_path_buf()).expect("first override");
    assert!(matches!(
        set_config_root_override(isolated.path().to_path_buf()),
        Err(ConfigRootOverrideError::AlreadySet(_))
    ));
    assert_eq!(config_root().as_deref(), Some(isolated.path()));
    assert_every_resolver_under(isolated.path());
    std::fs::write(isolated.path().join("prefs.json"), OLD_PASTE_PREFS).expect("seed prefs");

    let work = tempfile::tempdir().expect("work dir");
    let mut driver = TaskDriver::new();
    let (mut app, boot) = Signex::boot(Vec::new());
    driver.settle(&mut app, boot).expect("boot settled");
    assert!(
        app.library.global_libraries.is_empty(),
        "the real global_libraries.toml must not be read"
    );
    assert!(
        app.library.settings.preferred_order.is_empty(),
        "a missing distributors.toml configures no distributor"
    );
    let project = work.path().join("Demo.snxprj");
    driver
        .send(&mut app, Message::File(FileMsg::NewProject(Some(project))))
        .expect("new project settled");
    drop(app);

    // A second run opens the project, dirties its sheet and saves it.
    let project = work.path().join("Demo").join("Demo.snxprj");
    let sheet = project.with_extension("snxsch");
    let (mut app, boot) = Signex::boot(vec![project.clone()]);
    driver.settle(&mut app, boot).expect("open settled");
    assert_eq!(app.document_state.projects.len(), 1, "the project opened");
    // The window locks and lists what it opens (#1924): not in the user's real
    // runtime folder, which a test run must never touch.
    // The window has the project open now, so a lock or an entry of it there
    // would make it held or stale.
    let users = native_project_lease().expect("a folder");
    let key = project_key(&project).expect("a key");
    assert_eq!(
        answer_inline(|reply| users.look_up(key, reply)).expect("an answer"),
        Ok(ProjectHolder::Free),
        "the test window locked a project in the real runtime folder"
    );
    assert!(
        !app.ui_state
            .recent_projects
            .entries()
            .iter()
            .any(|entry| entry.ends_with("real-root-recent.snxprj")),
        "the real recent-projects list must not be read"
    );
    driver
        .send(
            &mut app,
            Message::File(FileMsg::Opened(Some(sheet.clone()))),
        )
        .expect("sheet open settled");
    assert!(
        app.document_state.tabs.iter().any(|tab| tab.path == sheet),
        "the sheet opened"
    );
    signex_app::test_adapter::saves_to_disk(&mut app);
    app.document_state.mark_document_dirty(&sheet);
    driver
        .send(&mut app, Message::Autosave(AutosaveMsg::Ticked))
        .expect("autosave settled");
    let recovery = isolated.path().join("recovery");
    assert!(
        std::fs::read_dir(&recovery).is_ok_and(|mut entries| entries.next().is_some()),
        "the autosave pass writes a recovery copy under the override"
    );
    driver
        .send(&mut app, Message::Menu(MenuMessage::SaveAll))
        .expect("save settled");
    assert!(!app.document_state.is_document_dirty(&sheet), "saved");

    assert_credentials_unused();
    let isolated_prefs =
        std::fs::read_to_string(isolated.path().join("prefs.json")).expect("isolated prefs");
    assert!(
        isolated_prefs.contains("Demo.snxprj"),
        "writes land under the override: {isolated_prefs}"
    );
    assert!(
        !isolated_prefs.contains("paste_designators_schema"),
        "the paste migration must not run under an override: {isolated_prefs}"
    );
    assert_eq!(snapshot(&real), before, "the real config root changed");
}

/// Every config path resolver answers under the override root, including the
/// ones a short run only reads.
fn assert_every_resolver_under(root: &Path) {
    let resolved = [
        ("prefs.json", Some(signex_app::fonts::prefs_file_path())),
        ("recovery", signex_app::autosave::default_recovery_dir()),
        ("shortcuts", signex_app::keymap::config_path()),
        (
            "window geometry",
            signex_app::app::window_geometry::file_path(),
        ),
        ("rule profiles", signex_app::rule_profiles::profiles_dir()),
        (
            "global libraries",
            signex_app::panels::components_panel::global_prefs::prefs_path(),
        ),
        (
            "distributors",
            signex_app::library::settings::persistence::config_path(),
        ),
        ("sample project", signex_app::sample_project::sample_root()),
    ];
    for (name, path) in resolved {
        let path = path.unwrap_or_else(|| panic!("{name} resolves under an override"));
        assert!(
            path.starts_with(root),
            "{name} resolves to {} outside the override {}",
            path.display(),
            root.display()
        );
    }
}

/// The OS keyring is the user's real credential store: under an override a
/// distributor that keeps its credentials there is not configured.
fn assert_credentials_unused() {
    assert_no_price_is_asked_with_a_stored_key();
    let nowhere = StoreKey::root("/no-library").expect("a key");
    // The browser is refused too: without the keyring's refusal the flow
    // stops at the browser, with another reason.
    let connect = ask_distributors(
        &nowhere,
        DistributorRequest::SignIn {
            source: DistributorSource::DigiKey,
            cancel: Default::default(),
        },
    );
    assert!(
        matches!(&connect, Err(reason) if reason.contains("keyring")),
        "DigiKey connect must not reach the keyring: {connect:?}"
    );
    let vault = credential_vault();
    for change in [
        CredentialChange::Forget(CredentialName::DigiKeySignIn),
        CredentialChange::Keep {
            name: CredentialName::MouserKey,
            secret: Secret::new("key".into()),
        },
    ] {
        let named = format!("{change:?}");
        let changed = answer_inline(|reply| vault.change(&scope_of(&nowhere), change, reply));
        assert!(
            matches!(&changed, Ok(Err(reason)) if reason.contains("keyring")),
            "{named} must not reach the keyring: {changed:?}"
        );
    }
}

fn ask_distributors(library: &StoreKey, request: DistributorRequest) -> DistributorOutcome {
    let service = distributors(Opener::Refuse);
    answer_inline(|reply| service.run(&scope_of(library), request, reply)).expect("an answer")
}

fn assert_no_price_is_asked_with_a_stored_key() {
    let dir = tempfile::tempdir().expect("a folder");
    let library = library_with_a_part_at_mouser_and_digikey(dir.path());
    let refreshed = ask_distributors(
        &library,
        DistributorRequest::Refresh {
            library: library.clone(),
            rows: RowsToRefresh::All,
            enabled: vec![DistributorSource::Mouser, DistributorSource::DigiKey],
            cancel: Default::default(),
        },
    );
    let Ok(DistributorAnswer::Refreshed { report, .. }) = refreshed else {
        panic!("the library opens: {refreshed:?}");
    };
    assert_eq!((report.store.stored, report.failures.len()), (0, 2));
    for failure in &report.failures {
        assert!(failure.detail.contains("keyring"), "{}", failure.message());
    }
}

fn library_with_a_part_at_mouser_and_digikey(dir: &Path) -> StoreKey {
    let file = dir.join("Keys").join("Keys.snxlib");
    let header = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "Keys".into(),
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
    let library = LocalGitAdapter::init(&file, header, options).expect("a library");
    let part = ComponentRow {
        supply: vec![
            DistributorListing::new("Mouser", "M-1"),
            DistributorListing::new("DigiKey", "D-1"),
        ],
        ..row("R-1")
    };
    library.insert_row("R", part, "seed").expect("a part");
    project_key(&file).expect("a key")
}

fn late() {
    assert!(config_root().is_some());
    let root = tempfile::tempdir().expect("override root");
    assert_eq!(
        set_config_root_override(root.path().to_path_buf()),
        Err(ConfigRootOverrideError::AfterFirstRead)
    );
    assert_eq!(config_root(), default_config_root(), "no override took");
}

/// Building the ports reads no config path, so the root may still be named.
fn ports_first() {
    let _ports = headless_ports();
    let root = tempfile::tempdir().expect("override root");
    assert_eq!(set_config_root_override(root.path().to_path_buf()), Ok(()));
    assert_eq!(config_root().as_deref(), Some(root.path()));
}

/// Every config file a run would read or write, so a leak shows as a change.
fn seed_real_root(root: &Path) {
    let files: [(&str, &str); 5] = [
        (
            "prefs.json",
            r#"{"paste_designators":"Keep","recent_projects":["/elsewhere/real-root-recent.snxprj"]}"#,
        ),
        (
            "global_libraries.toml",
            "[[libraries]]\npath = \"/elsewhere/real-root-library\"\n",
        ),
        (
            "distributors.toml",
            "[distributor_apis]\npreferred_order = [\"mouser\"]\n",
        ),
        ("keyboard_shortcuts.toml", "# the user's shortcuts\n"),
        ("recovery/keep.txt", "a recovery copy\n"),
    ];
    for (name, body) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, body).expect("seed");
    }
}

/// Every file and folder under `root` with its bytes (`None` for a folder).
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                out.insert(path.clone(), None);
                stack.push(path);
            } else {
                out.insert(path.clone(), Some(std::fs::read(&path).expect("read")));
            }
        }
    }
    out
}
