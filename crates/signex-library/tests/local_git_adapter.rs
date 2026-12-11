// Standalone binary: declared as a `[[test]]` with `required-features` in Cargo.toml.
//! Integration tests for the local + git library adapter.
//!
//! Per `v0.9-refactor-2-plan.md` §7, this exercise covers both flows the
//! adapter ships:
//!
//! * Primitive (`Symbol` / `Footprint` / `SimModel`) round-trip + commit.
//! * Row CRUD over `tables/<category>.tsv` — insert/update/delete by id,
//!   lookup by `internal_pn`, and `iter_rows` across every table.

#![cfg(feature = "local-git")]

use std::path::{Path, PathBuf};

use signex_library::adapter::{LibraryAdapter, LibraryError};
use signex_library::adapters::library_set::LibrarySet;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::component::{ComponentRow, DatasheetDoc, DatasheetRef, PlmReserved};
use signex_library::identity::{ComponentClass, InternalPn, RowId};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::lifecycle::LifecycleState;
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig, WorkflowMode};
use signex_library::manufacturer::ManufacturerPart;
use signex_library::param::ParamMap;
use signex_library::primitive::{
    Body3D, BodyShape, Footprint, FootprintFile, LayerId, Pad, PadKind, PadShape, PinDirection,
    Polygon, PrimitiveKind, PrimitiveRef, SimFile, SimKind, SimModel, Symbol, SymbolPin,
};
use uuid::Uuid;

fn empty_snx_manifest(name: &str, review_required: bool) -> SnxlibManifest {
    signex_library::git_identity::test_identity::install();
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig {
            review_required,
            ..Default::default()
        },
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

/// Per-library .snxlib path inside `dir`. The file lives one level
/// down (`dir/<name>/<name>.snxlib`) so each test gets its own
/// directory for the parent-keyed git repo.
fn snxlib_path(dir: &Path, name: &str) -> PathBuf {
    signex_library::git_identity::test_identity::install();
    dir.join(name).join(format!("{name}.snxlib"))
}

fn init_adapter(
    dir: &tempfile::TempDir,
    name: &str,
    review_required: bool,
) -> (PathBuf, LocalGitAdapter) {
    let file = snxlib_path(dir.path(), name);
    let manifest = empty_snx_manifest(name, review_required);
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .expect("init succeeds");
    (file, adapter)
}

/// Initialising at a non-existent path writes the `.snxlib` file + makes a
/// git commit; reopening picks up the same manifest.
#[test]
fn init_open_round_trip_empty_library() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "Empty");
    let manifest = empty_snx_manifest("Empty", false);
    let library_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();
    assert_eq!(adapter.manifest().library.name, "Empty");
    assert!(file.exists(), "expected .snxlib file at {file:?}");
    assert!(file.parent().unwrap().join(".git").is_dir());

    drop(adapter);
    let reopened = LocalGitAdapter::open(&file).unwrap();
    assert_eq!(reopened.manifest().library.library_id, library_id);
}

/// Re-init over an existing `.snxlib` must not silently nuke history.
#[test]
fn init_refuses_existing_library() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "X");
    LocalGitAdapter::init(
        &file,
        empty_snx_manifest("X", false),
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();
    let err = LocalGitAdapter::init(
        &file,
        empty_snx_manifest("X", false),
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap_err();
    assert!(matches!(err, LibraryError::Conflict(_)));
}

// ── Primitive CRUD ───────────────────────────────────────────────────────

fn fixture_symbol(name: &str) -> Symbol {
    let mut s = Symbol::empty(name);
    s.pins.clear();
    let mut p = SymbolPin::new("1", "OUT");
    p.electrical = PinDirection::Output;
    s.pins.push(p);
    s
}

fn fixture_footprint(name: &str) -> Footprint {
    let now = chrono::Utc::now();
    Footprint {
        uuid: Uuid::now_v7(),
        name: name.into(),
        anchor: [0.0, 0.0],
        pads: vec![Pad {
            number: "1".into(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            size: [1.0, 1.4],
            position: [0.0, 0.0],
            rotation: 0.0,
            layers: vec![LayerId::new("F.Cu"), LayerId::new("F.Mask")],
            drill: None,
            solder_mask_margin: None,
            paste_margin: None,
            ..Pad::default()
        }],
        courtyard: Polygon::default(),
        silk_f: Vec::new(),
        silk_b: Vec::new(),
        fab_f: Vec::new(),
        fab_b: Vec::new(),
        layer_graphics: Vec::new(),
        body_3d: Body3D {
            shape: BodyShape::Extrude,
            height_mm: 1.6,
            offset_z_mm: 0.0,
            top_color: [0.1, 0.1, 0.1, 1.0],
            side_color: [0.2, 0.2, 0.2, 1.0],
            outline: None,
        },
        step_attachment: None,
        pcb_params: ParamMap::new(),
        version: "0.0.1".into(),
        released: false,
        created: now,
        updated: now,
        schema_version: 2,
        sketch: None,
        load_repairs: Vec::new(),
        pours: Vec::new(),
        keepouts: Vec::new(),
        cutouts: Vec::new(),
        v_scores: Vec::new(),
        mask_openings: Vec::new(),
        mask_excludes: Vec::new(),
        paste_apertures: Vec::new(),
        description: String::new(),
        default_designator: String::new(),
        component_type: signex_library::primitive::footprint::ComponentType::Standard,
        height_mm: None,
        generated: Default::default(),
    }
}

fn fixture_sim(name: &str) -> SimModel {
    SimModel {
        uuid: Uuid::now_v7(),
        name: name.into(),
        kind: SimKind::Spice3,
        body: ".SUBCKT TEST IN OUT\n.ENDS".into(),
        default_node_map: Default::default(),
        version: "0.0.1".into(),
        released: false,
        created: chrono::Utc::now(),
        updated: chrono::Utc::now(),
    }
}

/// `library_id()` reflects the manifest's stable UUID so the resolver can key
/// `LibrarySet` mounts off the adapter directly.
#[test]
fn library_id_returns_manifest_id() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "Id");
    let manifest = empty_snx_manifest("Id", false);
    let expected = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();
    assert_eq!(adapter.library_id(), expected);
}

/// Save a Symbol → reopen → get_symbol → bytes are identical.
/// Multi-symbol containers (v0.9 phase 2): the adapter writes the
/// symbol into a `SymbolFile` TOML envelope named after the
/// symbol's slugified name (`opamp-dual-8.snxsym`), not
/// `<uuid>.snxsym`. TOML-only since v0.18.4 (alpha policy, no legacy
/// JSON support).
#[test]
fn save_then_get_symbol_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Sym", false);
    let sym = fixture_symbol("OPAMP-DUAL-8");
    let uuid = sym.uuid;
    adapter
        .save_symbol(sym.clone(), "add OPAMP-DUAL-8")
        .unwrap();

    let on_disk = file
        .parent()
        .unwrap()
        .join("symbols")
        .join("opamp-dual-8.snxsym");
    assert!(on_disk.exists(), "expected {on_disk:?} after save_symbol");

    drop(adapter);
    let reopened = LocalGitAdapter::open(&file).unwrap();
    let got = reopened.get_symbol(uuid).unwrap();
    assert_eq!(got, sym);
}

// ── Symbol uuid index (#1362) ────────────────────────────────────────────

fn symbols_dir(file: &Path) -> PathBuf {
    file.parent().unwrap().join("symbols")
}

/// A lookup served from the index reads one container: a broken sibling
/// container is not even opened, so no scan problem is recorded.
#[test]
fn symbol_lookup_uses_index_instead_of_scanning() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "idx", false);
    let sym = fixture_symbol("Alpha");
    adapter.save_symbol(sym.clone(), "add").unwrap();
    std::fs::write(symbols_dir(&file).join("broken.snxsym"), b"not toml {{").unwrap();
    assert_eq!(adapter.get_symbol(sym.uuid).unwrap().uuid, sym.uuid);
    assert!(adapter.symbol_file_problems().is_empty());
}

#[test]
fn symbol_lookup_follows_save_and_resave() {
    let dir = tempfile::tempdir().unwrap();
    let (_file, adapter) = init_adapter(&dir, "idx", false);
    let a = fixture_symbol("Alpha");
    let b = fixture_symbol("Beta");
    adapter.save_symbol(a.clone(), "a").unwrap();
    adapter.save_symbol(b.clone(), "b").unwrap();
    let mut a2 = a.clone();
    a2.description = "changed".into();
    adapter.save_symbol(a2, "a2").unwrap();
    assert_eq!(adapter.get_symbol(a.uuid).unwrap().description, "changed");
    assert_eq!(adapter.get_symbol(b.uuid).unwrap().name, "Beta");
}

/// Container renamed outside the app: the stale index entry must fall back
/// to a rescan and return the symbol from its new file.
#[test]
fn symbol_lookup_survives_external_rename() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "idx", false);
    let sym = fixture_symbol("Alpha");
    adapter.save_symbol(sym.clone(), "add").unwrap();
    let old = symbols_dir(&file).join("alpha.snxsym");
    let new = symbols_dir(&file).join("renamed.snxsym");
    std::fs::rename(&old, &new).unwrap();
    assert_eq!(adapter.get_symbol(sym.uuid).unwrap().uuid, sym.uuid);
    // A re-save must update the renamed file, not recreate the old one.
    adapter.save_symbol(sym.clone(), "again").unwrap();
    assert!(new.exists());
    assert!(!old.exists());
}

#[test]
fn symbol_lookup_after_external_delete_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "idx", false);
    let sym = fixture_symbol("Alpha");
    adapter.save_symbol(sym.clone(), "add").unwrap();
    std::fs::remove_file(symbols_dir(&file).join("alpha.snxsym")).unwrap();
    assert!(matches!(
        adapter.get_symbol(sym.uuid),
        Err(LibraryError::NotFound(_))
    ));
}

/// Another tool rewrites the container with different symbols: the indexed
/// file no longer holds the uuid, so the lookup must not return it.
#[test]
fn symbol_lookup_after_external_edit_moves_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "idx", false);
    let a = fixture_symbol("Alpha");
    let b = fixture_symbol("Beta");
    adapter.save_symbol(a.clone(), "a").unwrap();
    adapter.save_symbol(b.clone(), "b").unwrap();
    let alpha = symbols_dir(&file).join("alpha.snxsym");
    let beta = symbols_dir(&file).join("beta.snxsym");
    // Swap contents: each uuid now lives in the other file.
    let (ta, tb) = (
        std::fs::read(&alpha).unwrap(),
        std::fs::read(&beta).unwrap(),
    );
    std::fs::write(&alpha, tb).unwrap();
    std::fs::write(&beta, ta).unwrap();
    assert_eq!(adapter.get_symbol(a.uuid).unwrap().name, "Alpha");
    assert_eq!(adapter.get_symbol(b.uuid).unwrap().name, "Beta");
    // A new symbol added externally is found after an index miss.
    let c = fixture_symbol("Gamma");
    let other = LocalGitAdapter::open(&file).unwrap();
    other.save_symbol(c.clone(), "c").unwrap();
    assert_eq!(adapter.get_symbol(c.uuid).unwrap().name, "Gamma");
}

#[test]
fn get_symbol_missing_uuid_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let (_file, adapter) = init_adapter(&dir, "Miss", false);
    let err = adapter.get_symbol(Uuid::now_v7()).unwrap_err();
    assert!(matches!(err, LibraryError::NotFound(_)));
}

#[test]
fn save_then_get_footprint_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Fpt", false);
    let fp = fixture_footprint("SOIC-8");
    let uuid = fp.uuid;
    adapter.save_footprint(fp.clone(), "add SOIC-8").unwrap();

    let on_disk = file
        .parent()
        .unwrap()
        .join("footprints")
        .join(format!("{uuid}.snxfpt"));
    assert!(on_disk.exists());

    drop(adapter);
    let reopened = LocalGitAdapter::open(&file).unwrap();
    let got = reopened.get_footprint(uuid).unwrap();
    assert_eq!(got, fp);
}

#[test]
fn save_then_get_sim_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Sim", false);
    let sm = fixture_sim("LM358");
    let uuid = sm.uuid;
    adapter.save_sim(sm.clone(), "add LM358").unwrap();

    let on_disk = file
        .parent()
        .unwrap()
        .join("sims")
        .join(format!("{uuid}.snxsim"));
    assert!(on_disk.exists());

    drop(adapter);
    let reopened = LocalGitAdapter::open(&file).unwrap();
    let got = reopened.get_sim(uuid).unwrap();
    assert_eq!(got, sm);
}

/// Each `save_*` produces its own commit (so history mirrors edits).
#[test]
fn primitive_saves_each_create_a_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Hist", false);
    adapter.save_symbol(fixture_symbol("A"), "add A").unwrap();
    adapter.save_symbol(fixture_symbol("B"), "add B").unwrap();
    adapter
        .save_footprint(fixture_footprint("F1"), "add F1")
        .unwrap();
    adapter.save_sim(fixture_sim("S1"), "add S1").unwrap();

    let repo = git2::Repository::open(file.parent().unwrap()).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    let count = walk.count();
    // 1 (init) + 4 (saves) = 5 commits.
    assert_eq!(count, 5, "expected 5 commits, got {count}");
}

/// Stage 17: `history(primitive_path)` returns one [`HistoryEntry`]
/// per commit that touched the file, newest-first, capped at 50.
///
/// Two saves of the same symbol uuid land in the same `.snxsym`
/// container (`save_symbol_in_container` upserts in place), so the
/// per-file history must surface both saves' commit messages and
/// none of the unrelated ones (init commit, footprint commit).
#[test]
fn history_returns_per_primitive_commits() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Hist", false);
    let mut sym = fixture_symbol("OPAMP-DUAL-8");
    adapter
        .save_symbol(sym.clone(), "add OPAMP-DUAL-8")
        .unwrap();
    sym.pins.first_mut().unwrap().name = "VOUT".into();
    adapter
        .save_symbol(sym.clone(), "rename pin 1 → VOUT")
        .unwrap();

    // An unrelated footprint save — proves history filters by path.
    adapter
        .save_footprint(fixture_footprint("SOIC-8"), "add SOIC-8")
        .unwrap();

    let symbol_path = file
        .parent()
        .unwrap()
        .join("symbols")
        .join("opamp-dual-8.snxsym");
    assert!(symbol_path.exists());

    let entries = adapter.history(&symbol_path).unwrap();
    assert!(
        entries.len() >= 2,
        "expected ≥ 2 history entries, got {}: {:?}",
        entries.len(),
        entries.iter().map(|e| &e.subject).collect::<Vec<_>>()
    );
    // Newest-first.
    assert_eq!(entries[0].subject, "rename pin 1 → VOUT");
    assert_eq!(entries[1].subject, "add OPAMP-DUAL-8");
    // Author is filled in.
    assert!(!entries[0].author_name.is_empty());
    // 40-char hex SHA.
    assert_eq!(entries[0].sha.len(), 40);
    // Footprint commit must NOT show up in the symbol's history.
    assert!(
        !entries.iter().any(|e| e.subject == "add SOIC-8"),
        "footprint commit leaked into symbol history"
    );

    // Relative paths (from library root) must produce the same list
    // as absolute ones — the trait surface accepts either form.
    let rel = std::path::PathBuf::from("symbols").join("opamp-dual-8.snxsym");
    let entries_rel = adapter.history(&rel).unwrap();
    assert_eq!(entries_rel.len(), entries.len());
}

/// `list_symbols` / `list_footprints` / `list_sims` walk the per-kind dir,
/// return one summary per file, alphabetically sorted by name.
#[test]
fn list_primitives_returns_alphabetic_summaries() {
    let dir = tempfile::tempdir().unwrap();
    let (_file, adapter) = init_adapter(&dir, "List", false);
    adapter.save_symbol(fixture_symbol("Zeta"), "z").unwrap();
    adapter.save_symbol(fixture_symbol("Alpha"), "a").unwrap();
    adapter.save_symbol(fixture_symbol("Mu"), "m").unwrap();

    let summaries = adapter.list_symbols().unwrap();
    let names: Vec<&str> = summaries.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Alpha", "Mu", "Zeta"]);
    for s in &summaries {
        assert_eq!(s.kind, PrimitiveKind::Symbol);
    }

    // Empty footprint dir → empty list.
    assert!(adapter.list_footprints().unwrap().is_empty());

    adapter
        .save_footprint(fixture_footprint("SOIC-8"), "add")
        .unwrap();
    let fps = adapter.list_footprints().unwrap();
    assert_eq!(fps.len(), 1);
    assert_eq!(fps[0].kind, PrimitiveKind::Footprint);
    assert_eq!(fps[0].name, "SOIC-8");
}

/// `list_footprints` / `list_sims` read the name out of every
/// `<uuid>.<ext>` envelope in the per-kind directory, tag each summary
/// with the right [`PrimitiveKind`], and hand the whole list back
/// sorted by name — not by uuid and not in directory-walk order.
///
/// The save order below is deliberately not alphabetic, and the uuids
/// are `now_v7` so filename order tracks save order: a listing that
/// forgot to sort would come back in save order and fail here.
#[test]
fn list_footprints_and_sims_are_name_sorted() {
    let dir = tempfile::tempdir().unwrap();
    let (_file, adapter) = init_adapter(&dir, "Listing", false);

    for name in ["QFN-32", "SOIC-8", "0402", "TSSOP-20"] {
        adapter
            .save_footprint(fixture_footprint(name), "add")
            .unwrap();
    }
    for name in ["LM358", "2N3904", "TL072"] {
        adapter.save_sim(fixture_sim(name), "add").unwrap();
    }

    let fps = adapter.list_footprints().unwrap();
    let fp_names: Vec<&str> = fps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(fp_names, vec!["0402", "QFN-32", "SOIC-8", "TSSOP-20"]);
    for s in &fps {
        assert_eq!(s.kind, PrimitiveKind::Footprint);
        assert_eq!(s.used_by_count, 0);
    }

    let sims = adapter.list_sims().unwrap();
    let sim_names: Vec<&str> = sims.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(sim_names, vec!["2N3904", "LM358", "TL072"]);
    for s in &sims {
        assert_eq!(s.kind, PrimitiveKind::Sim);
        assert_eq!(s.used_by_count, 0);
    }

    // Every summary's uuid must be the one the primitive was saved
    // under — the listing parses it out of the filename stem, so a
    // uuid/name mismatch here means the two halves drifted apart.
    for summary in fps.iter().chain(sims.iter()) {
        let fetched_name = match summary.kind {
            PrimitiveKind::Footprint => adapter.get_footprint(summary.uuid).unwrap().name,
            PrimitiveKind::Sim => adapter.get_sim(summary.uuid).unwrap().name,
            _ => unreachable!("only footprints and sims in this listing"),
        };
        assert_eq!(fetched_name, summary.name);
    }
}

/// Files whose stem is not a uuid, and files with a foreign extension,
/// are skipped rather than surfaced or errored on. A `README.md` or a
/// stray editor backup dropped into `footprints/` must not break the
/// Library Browser.
#[test]
fn list_primitives_skips_non_uuid_and_foreign_files() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Skip", false);
    adapter
        .save_footprint(fixture_footprint("SOIC-8"), "add")
        .unwrap();

    let fpt_dir = file.parent().unwrap().join("footprints");
    std::fs::write(fpt_dir.join("README.md"), b"not a footprint").unwrap();
    std::fs::write(fpt_dir.join("notauuid.snxfpt"), b"garbage").unwrap();

    let fps = adapter.list_footprints().unwrap();
    assert_eq!(fps.len(), 1);
    assert_eq!(fps[0].name, "SOIC-8");
}

/// A well-formed envelope carrying *zero* primitives is a corrupt
/// library, not an empty one: the listing must fail loudly with the
/// `empty .snxfpt <file>` / `empty .snxsim <file>` diagnostic rather
/// than silently dropping the entry.
#[test]
fn list_primitives_rejects_zero_primitive_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Envelope", false);
    let root = file.parent().unwrap();
    let now = chrono::Utc::now();

    let fpt_uuid = Uuid::now_v7();
    let empty_fpt = FootprintFile {
        format: "snxfpt/1".into(),
        file_uuid: Uuid::now_v7(),
        display_name: "empty".into(),
        copied_from: None,
        footprints: Vec::new(),
        grids: Vec::new(),
        created: now,
        updated: now,
        models: Default::default(),
    };
    let fpt_dir = root.join("footprints");
    std::fs::create_dir_all(&fpt_dir).unwrap();
    std::fs::write(
        fpt_dir.join(format!("{fpt_uuid}.snxfpt")),
        empty_fpt.to_toml_string().unwrap(),
    )
    .unwrap();

    let err = adapter.list_footprints().unwrap_err();
    let LibraryError::Backend(msg) = &err else {
        panic!("expected Backend, got {err:?}");
    };
    assert_eq!(msg, &format!("empty .snxfpt {fpt_uuid}.snxfpt"));

    let sim_uuid = Uuid::now_v7();
    let empty_sim = SimFile {
        format: "snxsim/v1".into(),
        file_uuid: Uuid::now_v7(),
        display_name: "empty".into(),
        models: Vec::new(),
        created: now,
        updated: now,
    };
    let sim_dir = root.join("sims");
    std::fs::create_dir_all(&sim_dir).unwrap();
    std::fs::write(
        sim_dir.join(format!("{sim_uuid}.snxsim")),
        empty_sim.to_toml_string().unwrap(),
    )
    .unwrap();

    let err = adapter.list_sims().unwrap_err();
    let LibraryError::Backend(msg) = &err else {
        panic!("expected Backend, got {err:?}");
    };
    assert_eq!(msg, &format!("empty .snxsim {sim_uuid}.snxsim"));
}

/// LibrarySet integration test — mount two LocalGit libraries and resolve a
/// `PrimitiveRef` whose `library_id` points at one specific lib. Verifies the
/// cross-library resolver picks the correct adapter and surfaces unresolved
/// refs cleanly.
#[test]
fn library_set_resolves_across_two_local_libs() {
    let dir = tempfile::tempdir().unwrap();
    let file_a = snxlib_path(dir.path(), "A");
    let file_b = snxlib_path(dir.path(), "B");
    let manifest_a = empty_snx_manifest("A", false);
    let manifest_b = empty_snx_manifest("B", false);
    let lib_a = manifest_a.library_id;
    let lib_b = manifest_b.library_id;
    assert_ne!(lib_a, lib_b);

    let adapter_a = LocalGitAdapter::init(
        &file_a,
        manifest_a,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();
    let adapter_b = LocalGitAdapter::init(
        &file_b,
        manifest_b,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    // Each library gets its own symbol with the SAME local UUID — so a
    // resolver that ignores library_id would pick the wrong one. The test
    // forces `library_id` to be load-bearing.
    let shared_uuid = Uuid::now_v7();
    let mut sym_a = fixture_symbol("OPAMP-IN-A");
    sym_a.uuid = shared_uuid;
    let mut sym_b = fixture_symbol("OPAMP-IN-B");
    sym_b.uuid = shared_uuid;
    adapter_a.save_symbol(sym_a.clone(), "in A").unwrap();
    adapter_b.save_symbol(sym_b.clone(), "in B").unwrap();

    // Footprint only lives in B — a ref into A would be unresolved.
    let fp_b = fixture_footprint("SOIC-8");
    let fp_b_uuid = fp_b.uuid;
    adapter_b
        .save_footprint(fp_b.clone(), "soic-8 in B")
        .unwrap();

    let mut set = LibrarySet::new();
    set.mount(Box::new(adapter_a)).unwrap();
    set.mount(Box::new(adapter_b)).unwrap();
    assert_eq!(set.len(), 2);

    // Cross-library resolution: refs disambiguated by library_id.
    let from_a = set
        .resolve_symbol(&PrimitiveRef::new(lib_a, shared_uuid))
        .expect("lib A lookup succeeds")
        .expect("symbol from lib A resolves");
    assert_eq!(from_a.name, "OPAMP-IN-A");
    let from_b = set
        .resolve_symbol(&PrimitiveRef::new(lib_b, shared_uuid))
        .expect("lib B lookup succeeds")
        .expect("symbol from lib B resolves");
    assert_eq!(from_b.name, "OPAMP-IN-B");

    // Footprint only resolves through lib B's id; lib A returns None.
    assert!(
        set.resolve_footprint(&PrimitiveRef::new(lib_b, fp_b_uuid))
            .expect("lib B lookup succeeds")
            .is_some()
    );
    assert!(
        set.resolve_footprint(&PrimitiveRef::new(lib_a, fp_b_uuid))
            .expect("lib A lookup succeeds")
            .is_none()
    );

    // unresolved_refs filters down to misses across both libs. Nothing
    // is unreadable here, so `undetermined` must stay empty — an entry
    // there would mean a good binding was about to be reported wrong.
    let bogus_lib = PrimitiveRef::new(Uuid::now_v7(), Uuid::now_v7());
    let bogus_uuid = PrimitiveRef::new(lib_a, Uuid::now_v7());
    let resolves = PrimitiveRef::new(lib_a, shared_uuid);
    let unresolved = set.unresolved_refs([&bogus_lib, &bogus_uuid, &resolves]);
    assert_eq!(unresolved.missing.len(), 2);
    assert!(unresolved.missing.contains(&bogus_lib));
    assert!(unresolved.missing.contains(&bogus_uuid));
    assert!(!unresolved.missing.contains(&resolves));
    assert!(
        unresolved.undetermined.is_empty(),
        "unexpected read failures: {:?}",
        unresolved.undetermined
    );
}

/// A corrupt `.snxsym` on disk must not read as "this row's symbol_ref
/// points at a UUID that isn't in the library". The resolver hands the
/// caller the parse error so the UI can say what actually happened.
#[test]
fn corrupt_symbol_file_resolves_to_an_error_not_a_missing_uuid() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "corrupt");
    let manifest = empty_snx_manifest("corrupt", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        },
    )
    .unwrap();

    let sym = fixture_symbol("U1");
    let sym_uuid = sym.uuid;
    adapter.save_symbol(sym, "add U1").unwrap();

    // Truncate the on-disk container mid-record — exactly what a half
    // written file or a bad merge leaves behind.
    let symbols_dir = file.parent().expect("library dir").join("symbols");
    let written = std::fs::read_dir(&symbols_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("snxsym"))
        .expect("symbol file written");
    std::fs::write(&written, b"format = \"snxsym/").unwrap();

    let mut set = LibrarySet::new();
    set.mount(Box::new(adapter)).unwrap();

    let r = PrimitiveRef::new(lib_id, sym_uuid);
    let err = set
        .resolve_symbol(&r)
        .expect_err("a corrupt symbol container must not read as an absent UUID");
    assert!(
        !matches!(err, signex_library::LibraryError::NotFound(_)),
        "corrupt file reported as NotFound: {err}"
    );

    let sweep = set.unresolved_refs([&r]);
    assert!(
        sweep.missing.is_empty(),
        "corrupt file filed as a wrong binding: {:?}",
        sweep.missing
    );
    assert_eq!(sweep.undetermined.len(), 1);
    assert_eq!(sweep.undetermined[0].0, r);
}

/// #690 — one unparseable `.snxsym` must affect only itself. Saving a
/// different symbol succeeds and the bad file is left byte-for-byte alone.
#[test]
fn corrupt_symbol_file_does_not_block_saving_another_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Bad", false);
    let symbols_dir = file.parent().unwrap().join("symbols");
    std::fs::create_dir_all(&symbols_dir).unwrap();
    let bad_path = symbols_dir.join("a-broken.snxsym");
    let bad_bytes = b"format = \"signex.symbol/99\"\nthis is = [not valid toml".to_vec();
    std::fs::write(&bad_path, &bad_bytes).unwrap();

    let good = fixture_symbol("GOOD");
    let uuid = good.uuid;
    adapter.save_symbol(good.clone(), "add GOOD").unwrap();
    assert_eq!(adapter.get_symbol(uuid).unwrap(), good);
    assert_eq!(adapter.list_symbols().unwrap().len(), 1);
    assert_eq!(
        std::fs::read(&bad_path).unwrap(),
        bad_bytes,
        "the unreadable container must never be rewritten"
    );

    // The update path (symbol already in a healthy container) works too.
    adapter.save_symbol(good, "touch GOOD").unwrap();
    assert_eq!(std::fs::read(&bad_path).unwrap(), bad_bytes);
}

/// #690 — the skipped file is named with its path and parse error, once.
#[test]
fn corrupt_symbol_file_is_reported_with_path_and_error() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Rep", false);
    let symbols_dir = file.parent().unwrap().join("symbols");
    std::fs::create_dir_all(&symbols_dir).unwrap();
    let bad_path = symbols_dir.join("broken.snxsym");
    std::fs::write(&bad_path, b"not = [valid").unwrap();

    adapter.save_symbol(fixture_symbol("A"), "add A").unwrap();
    adapter.save_symbol(fixture_symbol("B"), "add B").unwrap();

    let problems = adapter.symbol_file_problems();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].path, bad_path);
    assert!(!problems[0].error.is_empty());
    assert!(problems[0].error.chars().count() <= 400, "error is bounded");
}

/// #690 — a skipped file that mentions the uuid being saved may already
/// hold that symbol; the save refuses rather than fork a second copy.
#[test]
fn save_refuses_when_unreadable_file_may_hold_the_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Fork", false);
    let symbols_dir = file.parent().unwrap().join("symbols");
    std::fs::create_dir_all(&symbols_dir).unwrap();
    let sym = fixture_symbol("X");
    let bad_bytes = format!("format = \"newer/9\"\nuuid = \"{}\"\n", sym.uuid).into_bytes();
    let bad_path = symbols_dir.join("x.snxsym");
    std::fs::write(&bad_path, &bad_bytes).unwrap();

    let err = adapter.save_symbol(sym, "add X").unwrap_err();
    assert!(err.to_string().contains("x.snxsym"), "{err}");
    assert_eq!(std::fs::read(&bad_path).unwrap(), bad_bytes);
}

#[test]
fn save_refuses_when_unreadable_file_holds_the_uuid_in_another_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "ForkCase", false);
    let symbols_dir = file.parent().unwrap().join("symbols");
    std::fs::create_dir_all(&symbols_dir).unwrap();
    let sym = fixture_symbol("Y");
    let spellings = [
        sym.uuid.hyphenated().to_string().to_uppercase(),
        sym.uuid.simple().to_string(),
    ];
    for (i, spelled) in spellings.iter().enumerate() {
        let bad_path = symbols_dir.join(format!("y{i}.snxsym"));
        let bad_bytes = format!("format = \"newer/9\"\nuuid = \"{spelled}\"\n").into_bytes();
        std::fs::write(&bad_path, &bad_bytes).unwrap();

        let err = adapter.save_symbol(sym.clone(), "add Y").unwrap_err();
        assert!(err.to_string().contains(&format!("y{i}.snxsym")), "{err}");
        assert_eq!(std::fs::read(&bad_path).unwrap(), bad_bytes);
        std::fs::remove_file(&bad_path).unwrap();
    }
}

// ── Row CRUD ──────────────────────────────────────────────────────────────

/// Build a fixture row with a given internal PN and class. The `lib_id`
/// argument is the library this row's primitives live in — the adapter's
/// own `library_id` for an in-library row, or some other lib for a row
/// pointing at an external primitive.
fn fixture_row(internal_pn: &str, class: &str, lib_id: Uuid) -> ComponentRow {
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(internal_pn),
        class: ComponentClass::new(class),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(lib_id, Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", internal_pn),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

/// `insert_row` → `read_row` round-trip; `update_row` mutates in place;
/// `delete_row` removes the row and `read_row` then returns `NotFound`.
#[test]
fn local_git_round_trip_row() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "RowRT");
    let manifest = empty_snx_manifest("RowRT", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let row = fixture_row("R10K", "resistor", lib_id);
    let row_id = RowId::from_uuid(row.row_id);

    adapter
        .insert_row("resistors", row.clone(), "first")
        .unwrap();
    // Tables now live inside the .snxlib file; the embedded
    // [tables.resistors] block carries the row.
    let snxlib_text = std::fs::read_to_string(&file).unwrap();
    assert!(
        snxlib_text.contains("[tables.resistors]"),
        "expected [tables.resistors] in {file:?}"
    );

    // A read carries the row's base (#1108); everything else round-trips.
    let mut got = adapter.read_row("resistors", row_id).unwrap();
    assert!(got.server_revision.is_some());
    got.server_revision = None;
    assert_eq!(got, row);

    // Mutate a non-key field; update_row must keep the same row_id.
    let mut modified = row.clone();
    modified.internal_pn = InternalPn::new("R10K_RENAMED");
    // The base returned by the write is the base a fresh read carries.
    modified.server_revision = adapter
        .update_row("resistors", modified.clone(), "rename")
        .unwrap();
    let after_update = adapter.read_row("resistors", row_id).unwrap();
    assert_eq!(after_update, modified);
    assert_eq!(after_update.internal_pn.as_str(), "R10K_RENAMED");

    // Delete + read returns NotFound.
    adapter
        .delete_row("resistors", row_id, None, "drop")
        .unwrap();
    let err = adapter.read_row("resistors", row_id).unwrap_err();
    assert!(matches!(err, LibraryError::NotFound(_)));
}

/// Several labelled documents round-trip through the `.snxlib` itself,
/// including labels holding a tab, a newline, a quote and a leading `[`
/// (#1231).
#[test]
fn local_git_round_trip_documents_with_awkward_labels() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "Docs");
    let manifest = empty_snx_manifest("Docs", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let mut row = fixture_row("U1", "opamp", lib_id);
    row.set_documents(vec![
        DatasheetDoc::new(
            "[TI]\tdatasheet",
            DatasheetRef::url("https://ti.example/u1.pdf"),
        ),
        DatasheetDoc::new(
            "Errata \"rev B\"\nsee p. 3",
            DatasheetRef::hash_pinned("ab12", "errata.pdf"),
        ),
    ]);
    let row_id = RowId::from_uuid(row.row_id);
    adapter.insert_row("ics", row.clone(), "docs").unwrap();

    let reopened = LocalGitAdapter::open(&file).unwrap();
    let mut got = reopened.read_row("ics", row_id).unwrap();
    got.server_revision = None;
    assert_eq!(got.documents(), row.documents());
    assert_eq!(got, row);
}

/// `iter_rows` walks every `[tables.<name>]` inside the `.snxlib` and
/// pairs each row with its table name.
#[test]
fn local_git_iter_rows_across_tables() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "IterRows");
    let manifest = empty_snx_manifest("IterRows", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let r1 = fixture_row("R10K", "resistor", lib_id);
    let r2 = fixture_row("R47K", "resistor", lib_id);
    let c1 = fixture_row("C100N", "capacitor", lib_id);

    adapter.insert_row("resistors", r1.clone(), "r1").unwrap();
    adapter.insert_row("resistors", r2.clone(), "r2").unwrap();
    adapter.insert_row("capacitors", c1.clone(), "c1").unwrap();

    let mut got = adapter.iter_rows().unwrap();
    assert_eq!(got.len(), 3);

    // Sort by (table, internal_pn) so the order is stable in the assertion.
    got.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.internal_pn.cmp(&b.1.internal_pn))
    });
    assert_eq!(got[0].0, "capacitors");
    assert_eq!(got[0].1.internal_pn.as_str(), "C100N");
    assert_eq!(got[1].0, "resistors");
    assert_eq!(got[1].1.internal_pn.as_str(), "R10K");
    assert_eq!(got[2].0, "resistors");
    assert_eq!(got[2].1.internal_pn.as_str(), "R47K");

    // `list_tables` returns sorted file stems.
    let tables = adapter.list_tables().unwrap();
    assert_eq!(
        tables,
        vec!["capacitors".to_string(), "resistors".to_string()]
    );
}

/// `read_row_by_pn` finds the first matching row across every table.
#[test]
fn local_git_read_row_by_pn() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "ByPN");
    let manifest = empty_snx_manifest("ByPN", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let target = fixture_row("R10K", "resistor", lib_id);
    let other = fixture_row("R47K", "resistor", lib_id);
    adapter
        .insert_row("resistors", target.clone(), "target")
        .unwrap();
    adapter.insert_row("resistors", other, "other").unwrap();

    let pn: InternalPn = "R10K".parse().unwrap();
    let (table, mut row) = adapter.read_row_by_pn(&pn).unwrap();
    assert_eq!(table, "resistors");
    row.server_revision = None;
    assert_eq!(row, target);

    // Missing PN returns NotFound, not a panic.
    let missing: InternalPn = "Q_NOT_THERE".parse().unwrap();
    let err = adapter.read_row_by_pn(&missing).unwrap_err();
    assert!(matches!(err, LibraryError::NotFound(_)));
}

/// The `msg` argument on `insert_row` lands on the resulting libgit2 commit,
/// so the user-supplied audit trail is preserved.
#[test]
fn local_git_commits_with_message() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "Commits");
    let manifest = empty_snx_manifest("Commits", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let row = fixture_row("R10K", "resistor", lib_id);
    adapter.insert_row("resistors", row, "msg-XYZ").unwrap();

    let repo = git2::Repository::open(file.parent().unwrap()).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    assert_eq!(head.summary().unwrap(), Some("msg-XYZ"));
}

// ── Cascade engine (Stage 15) ────────────────────────────────────────────

/// Build an `.snxlib` manifest in the given workflow mode. Cascade
/// behaviour gates on this — Personal silently bumps every bound row,
/// Team leaves released rows stale.
fn snx_manifest_with_mode(name: &str, mode: WorkflowMode) -> SnxlibManifest {
    signex_library::git_identity::test_identity::install();
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig {
            mode,
            ..Default::default()
        },
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

/// Personal-mode cascade silently bumps a row binding to the saved
/// symbol — both the row's pinned `symbol_version` and its own
/// `version` patch advance.
#[test]
fn cascade_personal_mode_auto_bumps_bound_row() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "CascadeP");
    let manifest = snx_manifest_with_mode("CascadeP", WorkflowMode::Personal);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    // Save symbol v0.0.1 — no rows yet, cascade is a no-op here.
    let mut sym = fixture_symbol("OPAMP-V1");
    sym.version = "0.0.1".into();
    let sym_uuid = sym.uuid;
    adapter.save_symbol(sym.clone(), "init opamp").unwrap();

    // Insert a row whose symbol_ref points at our saved symbol's uuid;
    // pin its `symbol_version` to the v0.0.1 we just saved.
    let mut row = fixture_row("U-OPAMP-001", "opamp", lib_id);
    row.symbol_ref = PrimitiveRef::new(lib_id, sym_uuid);
    row.symbol_version = "0.0.1".into();
    row.version = "0.0.1".into();
    row.released = false;
    let row_id = RowId::from_uuid(row.row_id);
    adapter
        .insert_row("opamps", row.clone(), "bind row")
        .unwrap();

    // Save symbol v0.0.2 — cascade should silently advance the row.
    let mut sym2 = sym.clone();
    sym2.version = "0.0.2".into();
    adapter.save_symbol(sym2, "edit opamp").unwrap();

    // Row's pinned symbol_version moved to the new symbol version,
    // and the row's own version patch-bumped (0.0.1 → 0.0.2).
    let after = adapter.read_row("opamps", row_id).unwrap();
    assert_eq!(after.symbol_version, "0.0.2");
    assert_eq!(after.version, "0.0.2");
    assert_eq!(after.row_id, row.row_id, "row identity preserved");
}

/// Team-mode + released row — cascade leaves the pinned
/// `symbol_version` alone so the schematic doesn't auto-pull a
/// breaking change. The Library Browser's stale-binding indicator
/// catches the drift visually.
#[test]
fn cascade_team_mode_leaves_released_row_stale() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "CascadeT");
    let manifest = snx_manifest_with_mode("CascadeT", WorkflowMode::Team);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let mut sym = fixture_symbol("OPAMP-V1");
    sym.version = "1.0.0".into();
    let sym_uuid = sym.uuid;
    adapter.save_symbol(sym.clone(), "init opamp").unwrap();

    // Released row binding at v1.0.0.
    let mut row = fixture_row("U-OPAMP-RELEASED", "opamp", lib_id);
    row.symbol_ref = PrimitiveRef::new(lib_id, sym_uuid);
    row.symbol_version = "1.0.0".into();
    row.version = "1.0.0".into();
    row.released = true;
    let row_id = RowId::from_uuid(row.row_id);
    adapter
        .insert_row("opamps", row.clone(), "bind released row")
        .unwrap();

    // Save symbol v1.0.1 — Team mode + released row → stale.
    let mut sym2 = sym.clone();
    sym2.version = "1.0.1".into();
    adapter.save_symbol(sym2, "edit opamp").unwrap();

    let after = adapter.read_row("opamps", row_id).unwrap();
    assert_eq!(
        after.symbol_version, "1.0.0",
        "released row keeps old symbol_version pin"
    );
    assert_eq!(after.version, "1.0.0", "released row's version stays put");
    assert!(after.released, "released flag preserved");

    // Confirm the cascade engine itself bucketed it as stale rather
    // than silently dropping it — call it directly so we can inspect
    // the report shape (the adapter wrapper discards its return).
    let report = signex_library::cascade::cascade_after_symbol_save(
        &adapter,
        sym_uuid,
        "1.0.2",
        WorkflowMode::Team,
    )
    .unwrap();
    assert!(report.auto_bumped.is_empty());
    assert_eq!(report.stale, vec![row_id]);
}

/// Team-mode + unreleased row — auto-cascade fires (the released
/// flag is the gate, not the workflow mode alone). Mirrors Altium's
/// "edit-in-place is fine while the row is still in draft".
#[test]
fn cascade_team_mode_unreleased_row_auto_bumps() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "CascadeTU");
    let manifest = snx_manifest_with_mode("CascadeTU", WorkflowMode::Team);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let mut sym = fixture_symbol("OPAMP-V1");
    sym.version = "1.0.0".into();
    let sym_uuid = sym.uuid;
    adapter.save_symbol(sym.clone(), "init opamp").unwrap();

    let mut row = fixture_row("U-OPAMP-DRAFT", "opamp", lib_id);
    row.symbol_ref = PrimitiveRef::new(lib_id, sym_uuid);
    row.symbol_version = "1.0.0".into();
    row.version = "0.0.5".into();
    row.released = false;
    let row_id = RowId::from_uuid(row.row_id);
    adapter
        .insert_row("opamps", row.clone(), "bind draft row")
        .unwrap();

    let mut sym2 = sym.clone();
    sym2.version = "1.0.1".into();
    adapter.save_symbol(sym2, "edit opamp").unwrap();

    let after = adapter.read_row("opamps", row_id).unwrap();
    assert_eq!(after.symbol_version, "1.0.1");
    assert_eq!(after.version, "0.0.6", "row.version patch-bumps");
    assert!(!after.released);
}

/// Footprint cascade mirrors symbol cascade — same predicate
/// (Personal mode OR `!row.released`), same auto-bump rules. Test
/// confirms the trait dispatches against `footprint_ref` rather
/// than `symbol_ref`.
#[test]
fn cascade_footprint_personal_mode_auto_bumps_bound_row() {
    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "CascadeF");
    let manifest = snx_manifest_with_mode("CascadeF", WorkflowMode::Personal);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: true,
            use_lfs: false,
        },
    )
    .unwrap();

    let mut fp = fixture_footprint("SOIC-8");
    fp.version = "0.0.1".into();
    let fp_uuid = fp.uuid;
    adapter.save_footprint(fp.clone(), "init fp").unwrap();

    let mut row = fixture_row("U-SOIC-001", "opamp", lib_id);
    row.footprint_ref = Some(PrimitiveRef::new(lib_id, fp_uuid));
    row.footprint_version = "0.0.1".into();
    row.version = "0.0.1".into();
    row.released = false;
    let row_id = RowId::from_uuid(row.row_id);
    adapter
        .insert_row("opamps", row.clone(), "bind row")
        .unwrap();

    let mut fp2 = fp.clone();
    fp2.version = "0.0.2".into();
    adapter.save_footprint(fp2, "edit fp").unwrap();

    let after = adapter.read_row("opamps", row_id).unwrap();
    assert_eq!(after.footprint_version, "0.0.2");
    assert_eq!(after.version, "0.0.2");
    // Symbol pin must NOT have moved — cascade stays scoped to the
    // primitive kind that was saved.
    assert_eq!(after.symbol_version, row.symbol_version);
}

fn commit_count(file: &Path) -> usize {
    let repo = git2::Repository::open(file.parent().unwrap()).unwrap();
    let mut walk = repo.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.count()
}

fn add_class(adapter: &LocalGitAdapter, key: &str, label: &str) {
    use signex_library::library_file::ClassEntry;
    adapter
        .add_library_class(
            ClassEntry {
                key: key.into(),
                label: label.into(),
            },
            &format!("add {key}"),
        )
        .unwrap();
}

/// Removing an absent class is an idempotent no-op: `Ok`, the `.snxlib`
/// stays byte-identical, and no commit lands.
#[test]
fn remove_absent_library_class_adds_no_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Cls", false);
    add_class(&adapter, "res", "Resistors");
    let bytes_before = std::fs::read(&file).unwrap();
    let commits_before = commit_count(&file);

    adapter
        .remove_library_class("missing", "delete class missing")
        .unwrap();

    assert_eq!(std::fs::read(&file).unwrap(), bytes_before);
    assert_eq!(commit_count(&file), commits_before);
}

/// Removing a present class still removes it and still commits; a
/// repeated remove (double-click on `×`) then adds nothing.
#[test]
fn remove_present_library_class_commits_once() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Cls2", false);
    add_class(&adapter, "res", "Resistors");
    let commits_before = commit_count(&file);

    adapter
        .remove_library_class("res", "delete class res")
        .unwrap();
    assert!(adapter.library_classes().iter().all(|c| c.key != "res"));
    assert_eq!(commit_count(&file), commits_before + 1);

    adapter
        .remove_library_class("res", "delete class res")
        .unwrap();
    assert_eq!(commit_count(&file), commits_before + 1);
}

/// #924 — one `.snxfpt` holding `nan` is skipped; the listing survives and
/// the bad file is left untouched.
#[test]
fn non_finite_footprint_file_is_skipped_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "FpNan", false);
    adapter
        .save_footprint(fixture_footprint("GOOD"), "add GOOD")
        .unwrap();
    let fp_dir = file.parent().unwrap().join("footprints");
    let bad_path = fp_dir.join(format!("{}.snxfpt", Uuid::now_v7()));
    let good_path = std::fs::read_dir(&fp_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "snxfpt"))
        .expect("saved footprint file");
    let text = std::fs::read_to_string(&good_path).unwrap();
    let bad_bytes = text.replacen(
        "anchor = [
    0.0,",
        "anchor = [
    nan,",
        1,
    );
    assert_ne!(bad_bytes, text, "fixture must contain the anchor line");
    std::fs::write(&bad_path, &bad_bytes).unwrap();

    let fps = adapter.list_footprints().expect("listing survives");
    assert_eq!(fps.len(), 1);
    assert_eq!(fps[0].name, "GOOD");
    assert_eq!(std::fs::read_to_string(&bad_path).unwrap(), bad_bytes);
}

/// #924 — `.snxsim` listing stays strict: an unparseable sim is an `Err`.
#[test]
fn non_finite_sim_file_still_fails_listing() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "SimNan", false);
    let sim_dir = file.parent().unwrap().join("sims");
    std::fs::create_dir_all(&sim_dir).unwrap();
    std::fs::write(
        sim_dir.join(format!("{}.snxsim", Uuid::now_v7())),
        "format = \"snxsim/v1\"
x = nan
",
    )
    .unwrap();
    assert!(matches!(adapter.list_sims(), Err(LibraryError::Backend(_))));
}

/// #1056: a NaN parameter is refused on both insert and update, the error
/// names the row and the key, and the `.snxlib` bytes are unchanged.
#[test]
fn non_finite_parameter_is_refused_and_snxlib_unchanged() {
    use signex_library::param::ParamValue;

    let dir = tempfile::tempdir().unwrap();
    let file = snxlib_path(dir.path(), "NanRow");
    let manifest = empty_snx_manifest("NanRow", false);
    let lib_id = manifest.library_id;
    let adapter = LocalGitAdapter::init(
        &file,
        manifest,
        LibraryInitOptions {
            enable_git: false,
            use_lfs: false,
        },
    )
    .unwrap();
    let good = fixture_row("R1", "resistor", lib_id);
    adapter
        .insert_row("resistors", good.clone(), "good")
        .unwrap();
    let before = std::fs::read(&file).unwrap();

    let mut bad = fixture_row("R_BAD", "resistor", lib_id);
    bad.parameters
        .insert("tolerance".into(), ParamValue::Number(f64::NAN));
    let err = adapter
        .insert_row("resistors", bad.clone(), "bad")
        .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("R_BAD") && msg.contains("tolerance"), "{msg}");
    assert_eq!(std::fs::read(&file).unwrap(), before);

    let mut updated = good.clone();
    updated.parameters.insert(
        "voltage".into(),
        ParamValue::Measurement {
            value: f64::INFINITY,
            unit: "V".into(),
        },
    );
    let err = adapter.update_row("resistors", updated, "bad").unwrap_err();
    assert!(err.to_string().contains("voltage"), "{err}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// Adding the first alternate symbol to a row of a 21-column table must
/// declare the column: a cell outside the declared columns is dropped on
/// save, which would lose the alternate silently.
#[test]
fn update_row_adding_an_alternate_symbol_to_a_legacy_table_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Alt", false);
    let lib_id = adapter.manifest().library.library_id;
    let row = fixture_row("R-ALT", "resistor", lib_id);
    adapter
        .insert_row("resistors", row.clone(), "seed")
        .unwrap();
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("alternate_symbols"),
        "a table without alternates stays 21 columns"
    );

    let mut edited = adapter
        .read_row("resistors", RowId::from_uuid(row.row_id))
        .unwrap();
    edited
        .alternate_symbols
        .push(signex_library::AlternateSymbol::new(
            PrimitiveRef::new(lib_id, Uuid::now_v7()),
            "0.0.1",
            "IEC",
        ));
    adapter
        .update_row("resistors", edited.clone(), "add alt")
        .unwrap();

    drop(adapter);
    let reopened = LocalGitAdapter::open(&file).unwrap();
    let back = reopened
        .read_row("resistors", RowId::from_uuid(row.row_id))
        .unwrap();
    assert_eq!(back.alternate_symbols, edited.alternate_symbols);
}

/// A row re-bound after the caller's snapshot is not stamped with a
/// version of a primitive it no longer binds.
#[test]
fn bind_row_primitive_version_skips_a_row_that_no_longer_binds_the_primitive() {
    use signex_library::cascade::{CascadeKind, PrimitiveSave};
    let dir = tempfile::tempdir().unwrap();
    let (_file, adapter) = init_adapter(&dir, "Rebind", false);
    let lib_id = adapter.manifest().library.library_id;
    let mut row = fixture_row("R-REBIND", "resistor", lib_id);
    row.footprint_ref = Some(PrimitiveRef::new(lib_id, Uuid::now_v7()));
    row.footprint_version = "0.0.1".into();
    adapter
        .insert_row("resistors", row.clone(), "seed")
        .unwrap();
    let id = RowId::from_uuid(row.row_id);

    let stale_target = PrimitiveSave {
        kind: CascadeKind::Footprint,
        library_id: lib_id,
        uuid: Uuid::now_v7(),
        version: "0.0.9".into(),
    };
    let changed = adapter
        .bind_row_primitive_version("resistors", id, &stale_target, "stamp")
        .unwrap();
    assert!(!changed);
    let after = adapter.read_row("resistors", id).unwrap();
    assert_eq!(after.footprint_version, "0.0.1");
    assert_eq!(after.version, row.version);
}

// ── Unlistable symbols folder (#1903) ────────────────────────────────────

/// A `symbols/` folder that cannot be listed is a backend failure, not an
/// absent symbol: lookups must not read as `NotFound` (the app would then
/// call every placed part "Symbol missing"). An absent folder stays empty.
#[cfg(unix)]
#[test]
fn an_unlistable_symbols_folder_is_not_reported_as_not_found() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Unreadable", false);
    let sym = fixture_symbol("R-0603");
    let uuid = sym.uuid;
    adapter.save_symbol(sym, "add R-0603").unwrap();
    drop(adapter);

    let folder = symbols_dir(&file);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    let restore = || std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755));
    if std::fs::read_dir(&folder).is_ok() {
        restore().unwrap();
        eprintln!("skipped: permissions are not enforced (running as root?)");
        return;
    }

    let reopened = LocalGitAdapter::open(&file).unwrap();
    let got = reopened.get_symbol(uuid);
    let listed = reopened.list_symbols();
    restore().unwrap();

    assert!(
        matches!(got, Err(LibraryError::Backend(_))),
        "unreadable, not NotFound: {got:?}"
    );
    assert!(listed.is_err(), "listing must not claim an empty folder");

    std::fs::remove_dir_all(&folder).unwrap();
    let absent = LocalGitAdapter::open(&file).unwrap();
    assert!(matches!(
        absent.get_symbol(uuid),
        Err(LibraryError::NotFound(_))
    ));
    assert!(absent.list_symbols().unwrap().is_empty());
}

/// #1903 — a `.snxsym` link to a device is never read (a link to a FIFO or
/// `/dev/zero` would hang or exhaust memory); it is not a symbol file.
#[cfg(unix)]
#[test]
fn a_symbol_link_to_a_device_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Dev", false);
    let symbols_dir = file.parent().unwrap().join("symbols");
    std::fs::create_dir_all(&symbols_dir).unwrap();
    std::os::unix::fs::symlink("/dev/null", symbols_dir.join("dev.snxsym")).unwrap();

    adapter.save_symbol(fixture_symbol("A"), "add A").unwrap();

    assert_eq!(adapter.list_symbols().unwrap().len(), 1);
    assert!(
        adapter.symbol_file_problems().is_empty(),
        "the device link was read as a symbol container"
    );
}

/// Takes read access from `path`; `None` when the process can still read it
/// (running as root), where the unreadable cases cannot be built.
#[cfg(unix)]
fn make_unreadable(path: &Path) -> Option<std::fs::Permissions> {
    use std::os::unix::fs::PermissionsExt;
    let before = std::fs::metadata(path).unwrap().permissions();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let still_readable = std::fs::read(path).is_ok() || std::fs::read_dir(path).is_ok();
    if still_readable {
        std::fs::set_permissions(path, before).unwrap();
        return None;
    }
    Some(before)
}

/// One footprint file that cannot be read is left out of the listing and
/// never fails it (#3757).
#[cfg(unix)]
#[test]
fn an_unreadable_footprint_file_does_not_fail_the_listing() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Unreadable", false);
    adapter
        .save_footprint(fixture_footprint("SOIC-8"), "add")
        .unwrap();
    let bad = file
        .parent()
        .unwrap()
        .join("footprints")
        .join(format!("{}.snxfpt", Uuid::now_v7()));
    std::fs::write(&bad, b"x").unwrap();
    let Some(before) = make_unreadable(&bad) else {
        return;
    };

    let listed = adapter.list_footprints();

    std::fs::set_permissions(&bad, before).unwrap();
    let fps = listed.unwrap();
    assert_eq!(fps.len(), 1);
    assert_eq!(fps[0].name, "SOIC-8");
}

/// A folder that cannot be listed is an error, never an empty listing
/// (#3757).
#[cfg(unix)]
#[test]
fn an_unlistable_footprint_folder_fails_the_listing() {
    let dir = tempfile::tempdir().unwrap();
    let (file, adapter) = init_adapter(&dir, "Unlistable", false);
    adapter
        .save_footprint(fixture_footprint("SOIC-8"), "add")
        .unwrap();
    let folder = file.parent().unwrap().join("footprints");
    let Some(before) = make_unreadable(&folder) else {
        return;
    };

    let listed = adapter.list_footprints();

    std::fs::set_permissions(&folder, before).unwrap();
    assert!(listed.is_err(), "{listed:?}");
}
