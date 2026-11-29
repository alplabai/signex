//! #2694 through the app: boot and a change to the recent or pinned list
//! start a prune off the UI thread that removes the unlisted projects' cache
//! files and keeps every listed project's, and Locate… writes the kept
//! preview under the project's new path. The cache folder is the config
//! root, which a test process shares, so each scenario runs in a child
//! process of this test binary under its own config-root override
//! ([`probe`]).

#![allow(
    clippy::disallowed_methods,
    reason = "the test re-runs its own binary as a child process"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{ProjectThumbnailMsg, Thumbnail, ThumbnailKind, cache};
use crate::app::{Message, ProjectMsg, Signex};
use crate::recent_projects::RecentProjects;
use crate::start_screen::{StartScreenMsg, message};
use crate::task_driver::TaskDriver;

const PROBE_ENV: &str = "SIGNEX_THUMBNAIL_PRUNE_PROBE";

fn run_probe(scenario: &str) {
    let test = module_path!()
        .split_once("::")
        .map(|(_, rest)| format!("{rest}::probe"))
        .expect("a module path");
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(PROBE_ENV, scenario)
        .output()
        .expect("run the probe");
    assert!(
        output.status.success(),
        "scenario {scenario} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn removing_a_recent_project_prunes_its_preview_and_keeps_the_listed_ones() {
    run_probe("remove_from_recent");
}

#[test]
fn unpinning_a_project_prunes_its_preview_and_keeps_the_recent_ones() {
    run_probe("unpin");
}

#[test]
fn boot_prunes_the_previews_of_projects_no_longer_listed() {
    run_probe("boot");
}

#[test]
fn a_located_project_keeps_its_preview_on_disk() {
    run_probe("locate");
}

#[test]
fn probe() {
    let Ok(scenario) = std::env::var(PROBE_ENV) else {
        return;
    };
    let root = tempfile::tempdir().expect("override root");
    crate::config_root::set_config_root_override(root.path().to_path_buf()).expect("override");
    match scenario.as_str() {
        "remove_from_recent" => remove_from_recent(root.path()),
        "unpin" => unpin(root.path()),
        "boot" => boot(root.path()),
        "locate" => locate(root.path()),
        other => panic!("unknown scenario {other}"),
    }
}

fn thumbnail() -> Thumbnail {
    Thumbnail {
        kind: ThumbnailKind::Sheet,
        view_box: [1000.0, 700.0],
        primitives: Vec::new(),
    }
}

/// A project path under `root`, not on disk.
fn project(root: &Path, name: &str) -> PathBuf {
    root.join("work").join(name)
}

/// A cache file for `project` under the config `root`.
fn cached(root: &Path, project: &Path) -> PathBuf {
    cache::write(root, project, &thumbnail()).expect("written");
    cache::cache_path(root, project)
}

/// An app listing `recent` and `pinned`, its boot tasks dropped.
fn app_with(recent: &[PathBuf], pinned: &[PathBuf]) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.io = crate::io_ports::IoPorts::headless(Default::default());
    app.ui_state.recent_projects = RecentProjects::from_paths(recent.iter().cloned());
    for path in pinned {
        app.ui_state.pinned_projects.pin(path);
    }
    app
}

fn send(app: &mut Signex, msg: StartScreenMsg) {
    TaskDriver::new().send(app, message(msg)).expect("settles");
}

fn remove_from_recent(root: &Path) {
    let (a, b, pin) = (
        project(root, "a.snxprj"),
        project(root, "b.snxprj"),
        project(root, "pin.snxprj"),
    );
    let mut app = app_with(&[a.clone(), b.clone()], std::slice::from_ref(&pin));
    let (a_file, b_file, pin_file) = (cached(root, &a), cached(root, &b), cached(root, &pin));
    let notes = root.join(cache::CACHE_DIR).join("notes.txt");
    std::fs::write(&notes, b"keep me").expect("other file");

    send(&mut app, StartScreenMsg::RemoveFromRecentClicked(b));

    assert!(!b_file.exists(), "the removed project's preview is pruned");
    assert!(a_file.is_file(), "a recent project keeps its preview");
    assert!(pin_file.is_file(), "a pinned project keeps its preview");
    assert!(notes.is_file(), "only cache files are pruned");
}

fn unpin(root: &Path) {
    let (a, pin) = (project(root, "a.snxprj"), project(root, "pin.snxprj"));
    let mut app = app_with(std::slice::from_ref(&a), std::slice::from_ref(&pin));
    let (a_file, pin_file) = (cached(root, &a), cached(root, &pin));

    send(&mut app, StartScreenMsg::ProjectUnpinned(pin));

    assert!(
        !pin_file.exists(),
        "the unpinned project's preview is pruned"
    );
    assert!(a_file.is_file(), "a recent project keeps its preview");
}

fn boot(root: &Path) {
    let (kept, gone) = (project(root, "kept.snxprj"), project(root, "gone.snxprj"));
    crate::fonts::write_recent_projects_and_times(
        std::slice::from_ref(&kept),
        &std::collections::BTreeMap::new(),
    );
    let (kept_file, gone_file) = (cached(root, &kept), cached(root, &gone));

    let (_app, boot) = Signex::new();
    let outputs = TaskDriver::new().outputs(boot).expect("boot runs");

    assert!(
        outputs.iter().any(|m| matches!(
            m,
            Message::Project(ProjectMsg::Thumbnail(ProjectThumbnailMsg::Pruned(Ok(_))))
        )),
        "boot starts a prune"
    );
    assert!(
        !gone_file.exists(),
        "an unlisted project's preview is pruned"
    );
    assert!(kept_file.is_file(), "a recent project keeps its preview");
}

fn locate(root: &Path) {
    let gone = project(root, "gone.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    let gone_file = cached(root, &gone);
    let render = Arc::new(thumbnail());
    app.ui_state
        .project_thumbnails
        .insert(gone.clone(), Arc::clone(&render));
    let folder = root.join("moved");
    std::fs::create_dir_all(&folder).expect("folder");
    let moved = folder.join("moved.snxprj");
    std::fs::write(&moved, b"{}").expect("project file");
    let moved = RecentProjects::spelling_of(&moved);

    send(
        &mut app,
        StartScreenMsg::ProjectLocated {
            old: gone.clone(),
            located: Some(Ok(moved.clone())),
        },
    );

    assert_eq!(
        app.ui_state.pinned_projects.entries(),
        std::slice::from_ref(&moved)
    );
    assert!(!gone_file.exists(), "the old path's preview is pruned");
    let loaded = cache::read_all(root, std::slice::from_ref(&moved));
    assert_eq!(
        loaded.found.len(),
        1,
        "the preview is written under the new path"
    );
    assert_eq!(*loaded.found[0].1, *render);
}
