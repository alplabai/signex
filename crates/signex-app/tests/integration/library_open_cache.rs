//! Both halves of the #99 part-2a cache contract for
//! `auto_mount_project_libraries`.
//!
//! **Cold path.** `auto_mount` no longer chases each `open_library` with a
//! `refresh_components` that recomputed the identical five fields off the
//! identical adapter calls — that duplicate roughly doubled every project
//! open. `open_library` is now the sole thing standing between a mounted
//! library and a populated panel, so
//! `open_library_primes_every_cache` pins that it fills all five, and
//! `refresh_components_after_open_changes_nothing` pins that the dropped
//! call really was a no-op there.
//!
//! **Warm path.** `open_library` early-returns at
//! `library/state/methods.rs:83-85` when the library is already mounted and
//! never reaches `reload_tables`, so for an already-open library the
//! refresh is the *only* thing that rescans anything.
//! `auto_mount_refreshes_an_already_mounted_library` pins that — it is the
//! case a blanket deletion would have silently broken.
//!
//! That test also pins that the refresh sees rows another process added to
//! the `.snxlib` itself (#531): the mounted `LocalGitAdapter` re-reads the
//! file when its mtime/length changed.
//!
//! Between them: trimming `reload_tables` / `reload_primitives` out of the
//! open path fails here, and so does deleting the warm-path refresh, rather
//! than the UI silently rendering a stale or empty library.

use crate::support;

use std::path::{Path, PathBuf};

use signex_app::library::commands::auto_mount_project_libraries;
use signex_app::library::state::LibraryState;
use signex_types::project::{LibraryEntry, LibraryEntryKind, ProjectData};

use support::{Scale, append_component, generate_library};

/// Deliberately small — this runs in the default `cargo test` (debug)
/// profile, where generation is >10× slower than release. Ten of each is
/// enough to tell "populated" from "empty", which is all the test claims.
const SYMBOLS: usize = 10;
const FOOTPRINTS: usize = 10;

#[test]
fn open_library_primes_every_cache() {
    // Arrange — a real `.snxlib` written by the real Signex writers.
    let scale = Scale::new("cache", SYMBOLS, FOOTPRINTS);
    assert!(
        scale.sims > 0,
        "scale must generate at least one sim, else the cached_sims assertion is vacuous"
    );
    let tmp = tempfile::Builder::new()
        .prefix("signex-open-cache-")
        .tempdir()
        .expect("tempdir");
    // NOTE: `generate_library` returns the `.snxlib` FILE path, and
    // `open_library` wants exactly that — handing it the directory fails at
    // runtime in `validate_file_path`, not at compile time.
    let snxlib = generate_library(tmp.path(), "cache", &scale).expect("generate_library");

    // Act — the open path on its own, with no `refresh_components` chaser.
    let mut state = LibraryState::default();
    state
        .open_library(snxlib.clone())
        .expect("open_library should mount the generated library");

    // Assert — all five caches, by count, not merely non-empty.
    let lib = state
        .library_at(&snxlib)
        .expect("library should be registered in open_libraries");

    assert_eq!(
        lib.tables.keys().collect::<Vec<_>>(),
        vec!["ICs"],
        "open_library must populate `tables` via reload_tables"
    );
    assert_eq!(
        lib.tables.get("ICs").map(Vec::len),
        Some(SYMBOLS),
        "every generated component row must be cached"
    );
    assert_eq!(
        lib.cached_components.len(),
        SYMBOLS,
        "open_library must populate `cached_components` (picker summary tier)"
    );
    assert_eq!(
        lib.cached_symbols.len(),
        scale.symbols,
        "open_library must populate `cached_symbols` via reload_primitives"
    );
    assert_eq!(
        lib.cached_footprints.len(),
        scale.footprints,
        "open_library must populate `cached_footprints` via reload_primitives"
    );
    assert_eq!(
        lib.cached_sims.len(),
        scale.sims,
        "open_library must populate `cached_sims` via reload_primitives"
    );
}

/// The stronger claim behind the deletion: a `refresh_components` run
/// straight after `open_library` is a no-op on the cache contents. If this
/// ever stops holding, the dropped call in `auto_mount_project_libraries`
/// was load-bearing after all.
#[test]
fn refresh_components_after_open_changes_nothing() {
    let scale = Scale::new("noop", SYMBOLS, FOOTPRINTS);
    let tmp = tempfile::Builder::new()
        .prefix("signex-open-noop-")
        .tempdir()
        .expect("tempdir");
    let snxlib = generate_library(tmp.path(), "noop", &scale).expect("generate_library");

    let mut state = LibraryState::default();
    state.open_library(snxlib.clone()).expect("open_library");

    let before = snapshot(&state, &snxlib);
    state
        .refresh_components(&snxlib)
        .expect("refresh_components on a mounted library");
    let after = snapshot(&state, &snxlib);

    assert_eq!(
        before, after,
        "refresh_components recomputed the same five caches open_library had already filled"
    );
}

/// The warm path: a library that is *already* mounted when `auto_mount`
/// reaches it. `open_library` early-returns without reloading anything, so
/// the `already_open` refresh in `auto_mount_project_libraries` is the only
/// thing that can notice an out-of-band edit.
///
/// Deleting that refresh makes this test fail — which is the whole reason
/// it is not deleted. It covers both the primitive directories and the
/// `.snxlib` rows.
#[test]
fn auto_mount_refreshes_an_already_mounted_library() {
    // Arrange — project A mounts the library (the cold path).
    let scale = Scale::new("warm", SYMBOLS, FOOTPRINTS);
    let tmp = tempfile::Builder::new()
        .prefix("signex-warm-mount-")
        .tempdir()
        .expect("tempdir");
    let snxlib = generate_library(tmp.path(), "warm", &scale).expect("generate_library");

    let mut state = LibraryState::default();
    state.open_library(snxlib.clone()).expect("cold mount");
    assert_eq!(
        state
            .library_at(&snxlib)
            .expect("mounted")
            .cached_components
            .len(),
        SYMBOLS,
        "cold mount should have cached exactly what was generated"
    );

    // Act 1 — someone edits the library on disk behind our back.
    let new_pn = append_component(&snxlib, SYMBOLS).expect("append_component");

    // Act 2 — project B references the same `.snxlib`. `self.library` is
    // app-global, so this hits the already-mounted branch.
    let project = project_referencing(tmp.path(), std::slice::from_ref(&snxlib));
    let outcome = auto_mount_project_libraries(&mut state, &project);

    // Assert — the library is still mounted exactly once, and the caches
    // that *can* see the edit have seen it.
    assert_eq!(
        outcome.refreshed, 1,
        "the already-mounted library takes the warm path and is refreshed in place"
    );
    // Since #99 part 2c a cold mount is only *recorded* here and prepared
    // off-thread. An already-mounted library must never land in that
    // queue: doing so would re-open an adapter for a library that is
    // already resolvable, and the refresh above would be dead work.
    assert!(
        outcome.pending.is_empty(),
        "an already-mounted library must not be recorded as a pending cold mount, got {:?}",
        outcome.pending
    );
    assert_eq!(
        state.open_libraries.len(),
        1,
        "re-mounting must not duplicate the entry"
    );

    let lib = state.library_at(&snxlib).expect("still mounted");

    // The primitive caches DO refresh: `list_symbols` / `list_footprints` /
    // `list_sims` walk `symbols/` / `footprints/` / `sims/` on every call
    // (`adapters/local_git/primitives.rs::list_primitive_summaries`), so
    // they see files another process wrote. This is the payload of the
    // warm-path refresh — delete it and these two assertions fail.
    assert_eq!(
        lib.cached_symbols.len(),
        scale.symbols + 1,
        "warm auto-mount must rescan symbols/ and pick up the new .snxsym"
    );
    assert_eq!(
        lib.cached_footprints.len(),
        scale.footprints + 1,
        "warm auto-mount must rescan footprints/ and pick up the new .snxfpt"
    );

    // …and since #531 so do the row caches: the mounted adapter re-reads a
    // `.snxlib` another process changed, so the externally-added row shows
    // up in both the panel grid (`tables`) and the picker
    // (`cached_components`).
    assert_eq!(
        lib.tables.get("ICs").map(Vec::len),
        Some(SYMBOLS + 1),
        "warm auto-mount must pick up the row an external writer added to the .snxlib"
    );
    assert_eq!(
        lib.cached_components.len(),
        SYMBOLS + 1,
        "`cached_components` must include the externally-added row"
    );
    assert!(
        lib.cached_components
            .iter()
            .any(|c| c.internal_pn.to_string() == new_pn),
        "the externally-added row {new_pn} must appear after the warm refresh"
    );
}

/// A `ProjectData` whose `libraries` are absolute `Shared` entries, so
/// `resolve_library_path` hands back exactly the paths given —
/// `open_library` matches its already-open check on `==`, so any rewriting
/// here would silently turn the warm path back into a cold one.
fn project_referencing(dir: &Path, libs: &[PathBuf]) -> ProjectData {
    ProjectData {
        document_id: None,
        description: None,
        name: "warm".to_string(),
        dir: dir.to_string_lossy().to_string(),
        schematic_root: None,
        pcb_file: None,
        sheets: Vec::new(),
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: libs
            .iter()
            .map(|p| LibraryEntry {
                path: p.clone(),
                kind: LibraryEntryKind::Shared,
                library_id: None,
                unknown: Default::default(),
            })
            .collect(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    }
}

/// Order-independent fingerprint of the five cached fields — row ids,
/// #530 — the same warm/cold split, on the *interactive* path.
///
/// `commands::open_library` now refreshes only when the library was
/// already mounted. The cold half is covered by
/// `refresh_components_after_open_changes_nothing` above (the refresh was
/// a no-op there, which is why dropping it is safe); this pins the warm
/// half, which is the part a blanket deletion would break.
///
/// Every caller can reach this branch: `self.library` is app-global, so
/// re-opening an already-mounted library from the Components Panel, the
/// primitive picker, the lifecycle handler or a project save all land
/// here.
#[test]
fn commands_open_library_refreshes_an_already_mounted_library() {
    let scale = Scale::new("warmcmd", SYMBOLS, FOOTPRINTS);
    let tmp = tempfile::Builder::new()
        .prefix("signex-warm-cmd-")
        .tempdir()
        .expect("tempdir");
    let snxlib = generate_library(tmp.path(), "warmcmd", &scale).expect("generate_library");

    let mut state = LibraryState::default();
    signex_app::library::commands::open_library(&mut state, snxlib.clone()).expect("cold open");
    assert_eq!(
        state
            .library_at(&snxlib)
            .expect("mounted")
            .cached_symbols
            .len(),
        scale.symbols,
        "the cold open must have primed cached_symbols on its own, with no refresh chaser"
    );

    // Someone writes a new `.snxsym` behind our back.
    append_component(&snxlib, SYMBOLS).expect("append_component");

    // Re-open the same library — the warm branch.
    signex_app::library::commands::open_library(&mut state, snxlib.clone()).expect("warm open");

    let lib = state.library_at(&snxlib).expect("still mounted");
    assert_eq!(
        lib.cached_symbols.len(),
        scale.symbols + 1,
        "a warm open must rescan symbols/ — it is the only thing that can, since \
         LibraryState::open_library early-returns before reload_tables when already mounted"
    );
    assert_eq!(
        state.open_libraries.len(),
        1,
        "re-opening must not duplicate the entry"
    );
}

/// #530 — the two removals rest on a claim, so the claim gets a test: a
/// freshly created library is mounted with its caches already primed, and
/// they are empty because the library is empty.
///
/// It takes New Library's own path: the library is registered pending,
/// created at the project save by `create_pending_library`, then mounted
/// from a prepared mount the way the save's `MountFinished` does. If that
/// path ever stops priming, or starts creating seeded content, this fails
/// and the dropped `refresh_components` has to come back.
#[test]
fn a_created_pending_library_mounts_with_primed_empty_caches() {
    use signex_app::library::commands::{create_pending_library, register_pending_library};

    let tmp = tempfile::Builder::new()
        .prefix("signex-create-empty-")
        .tempdir()
        .expect("tempdir");
    let lib_path = tmp.path().join("fresh.snxlib");

    let mut state = LibraryState::default();
    let (library_id, spec) =
        register_pending_library(lib_path.clone(), false, false).expect("register");
    create_pending_library(library_id, &spec, &state.new_library_defaults)
        .expect("create_pending_library");
    let prepared = signex_app::library::mount::prepare_mount(&lib_path).expect("prepare_mount");
    signex_app::test_adapter::as_person(|person| {
        state.mount_prepared_among_with_drafts(prepared, &[], &mut Default::default(), person)
    })
    .expect("mount");

    let lib = state
        .library_at(&lib_path)
        .expect("a freshly created library must be mounted, not merely registered on the project");
    assert!(
        lib.cached_components.is_empty()
            && lib.cached_symbols.is_empty()
            && lib.cached_footprints.is_empty()
            && lib.cached_sims.is_empty(),
        "a freshly created library is empty by construction, so a refresh chaser could only \
         recompute empty caches: components={} symbols={} footprints={} sims={}",
        lib.cached_components.len(),
        lib.cached_symbols.len(),
        lib.cached_footprints.len(),
        lib.cached_sims.len()
    );
}

/// summary part numbers and primitive uuids. Enough to catch a field that
/// only one of the two paths populates.
fn snapshot(state: &LibraryState, snxlib: &Path) -> Vec<String> {
    let lib = state.library_at(snxlib).expect("library mounted");
    let mut out = Vec::new();
    for (table, rows) in &lib.tables {
        for row in rows {
            out.push(format!("table:{table}:{}", row.row_id));
        }
    }
    for c in &lib.cached_components {
        out.push(format!("component:{}", c.internal_pn));
    }
    for s in &lib.cached_symbols {
        out.push(format!("symbol:{}", s.uuid));
    }
    for f in &lib.cached_footprints {
        out.push(format!("footprint:{}", f.uuid));
    }
    for s in &lib.cached_sims {
        out.push(format!("sim:{}", s.uuid));
    }
    out.sort();
    out
}
