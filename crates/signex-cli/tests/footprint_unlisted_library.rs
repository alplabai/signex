//! #3835 end to end: a headless run is an agent (ADR-0008 D3), so its save
//! of a footprint in a library on disk that the project does not list as
//! project-local is refused. The line does not say `ran`, the run exits
//! non-zero, and the footprint file keeps its bytes.

use crate::support;

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use support::{fixture, jsonl, run_cli, temp_root};

/// The stock SOIC-8 footprint, copied into a project as a file of its own.
fn stock_soic8() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/stock-library/footprints/019df45d-af5f-7bb0-914a-26b538180e51.snxfpt")
}

/// An empty library file at `path`, with no repository.
fn library_at(path: &Path) {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "vendor".into(),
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
    LocalGitAdapter::init(path, manifest, options).expect("init library");
}

#[test]
fn a_headless_save_through_an_unlisted_library_is_refused_and_writes_nothing() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let vendor = fx.dir.join("vendor");
    std::fs::create_dir_all(&vendor).expect("vendor folder");
    library_at(&vendor.join("vendor.snxlib"));
    let footprint = vendor.join("footprints").join("soic.snxfpt");
    std::fs::create_dir_all(footprint.parent().unwrap()).expect("footprints folder");
    std::fs::copy(stock_soic8(), &footprint).expect("copy the footprint");
    let before = std::fs::read(&footprint).expect("footprint");

    let out = run_cli(
        &["run", fx.project.to_str().unwrap(), "--save"],
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "vendor/footprints/soic.snxfpt"}}),
            json!({"id": "footprint_move_pads", "args": {
                "document": "soic.snxfpt", "pad_numbers": "1", "by": "1,0"
            }}),
            json!({"id": "save_document", "args": {"document": "soic.snxfpt"}}),
        ]),
    );

    assert_eq!(out.lines.len(), 3, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.lines[1]["status"], "answered", "{}", out.stdout);
    let save = &out.lines[2];
    assert_ne!(save["status"], "ran", "{}", out.stdout);
    let reason = save["reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("vendor.snxlib") && reason.contains("not listed as project-local"),
        "{}",
        out.stdout
    );
    assert_ne!(out.code, Some(0), "{}\n{}", out.stdout, out.stderr);
    assert_eq!(std::fs::read(&footprint).expect("footprint"), before);
}
