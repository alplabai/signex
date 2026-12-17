//! Re-resolving open Component Previews after a primitive save (#859):
//! the plan reads nothing, the read runs apart from state, and a readout
//! that went stale is dropped.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use signex_library::{LibraryAdapter, LibraryError, PrimitiveRef, RowId, Symbol};
use uuid::Uuid;

use super::component_preview::test_row;
use super::state::{
    ComponentPreviewState, EditorAddress, LibraryDisplaySettings, LibraryState, OpenLibrary,
    RowDrafts,
};
use super::test_adapters::ScriptedSymbolsAdapter;

/// A library whose `get_symbol` answers with whatever the test last stored
/// and counts the calls.
struct SymbolStoreAdapter {
    manifest: signex_library::Manifest,
    symbol: Arc<Mutex<Symbol>>,
    reads: Arc<AtomicUsize>,
}

impl LibraryAdapter for SymbolStoreAdapter {
    fn manifest(&self) -> &signex_library::Manifest {
        &self.manifest
    }

    fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        Ok(Vec::new())
    }

    fn get_symbol(&self, _uuid: Uuid) -> Result<Symbol, LibraryError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.symbol.lock().expect("symbol lock").clone())
    }
}

struct Fixture {
    state: LibraryState,
    /// The core map of open rows (`DocumentState::row_drafts`).
    drafts: RowDrafts,
    root: PathBuf,
    address: EditorAddress,
    stored: Arc<Mutex<Symbol>>,
    reads: Arc<AtomicUsize>,
}

fn open(state: &mut LibraryState, root: &std::path::Path, library_id: Uuid) {
    state.open_libraries.push(OpenLibrary {
        root: root.to_path_buf(),
        display_name: "Lib".into(),
        library_id,
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
}

/// A mounted library holding symbol "Old", and a preview of a row bound to
/// it that already resolved that symbol.
fn fixture() -> Fixture {
    let library_id = Uuid::now_v7();
    let root = PathBuf::from("/tmp/preview-refresh/Lib.snxlib");
    let mut state = LibraryState::default();
    let manifest = ScriptedSymbolsAdapter::new(library_id).0;
    let stored = Arc::new(Mutex::new(Symbol::empty("Old")));
    let reads = Arc::new(AtomicUsize::new(0));
    state
        .set
        .mount(Box::new(SymbolStoreAdapter {
            manifest: manifest_of(manifest),
            symbol: stored.clone(),
            reads: reads.clone(),
        }))
        .expect("mount");
    open(&mut state, &root, library_id);
    let mut row = test_row();
    row.symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());
    let address = EditorAddress::new(root.clone(), "R".into(), RowId::from_uuid(row.row_id));
    let mut preview = ComponentPreviewState::from_row(row);
    preview.gui.symbol = Some(Symbol::empty("Old"));
    let mut drafts = RowDrafts::new();
    crate::library::state::open_row_editor(
        &mut drafts,
        &mut state.editors,
        address.clone(),
        preview,
    );
    Fixture {
        state,
        drafts,
        root,
        address,
        stored,
        reads,
    }
}

fn manifest_of(adapter: ScriptedSymbolsAdapter) -> signex_library::Manifest {
    adapter.manifest().clone()
}

impl Fixture {
    fn store(&self, name: &str) {
        *self.stored.lock().expect("symbol lock") = Symbol::empty(name);
    }

    fn shown(&self) -> String {
        self.state.editors[&self.address]
            .symbol
            .as_ref()
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }
}

#[test]
fn planning_a_preview_refresh_reads_no_primitive() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");

    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");

    assert_eq!(fx.reads.load(Ordering::SeqCst), 0, "update only plans");
    let _readout = plan.read();
    assert_eq!(fx.reads.load(Ordering::SeqCst), 1, "the worker reads");
}

#[test]
fn a_fresh_readout_replaces_the_resolved_symbol() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");
    fx.store("New");

    fx.state.apply_preview_readout(&mut fx.drafts, plan.read());

    assert_eq!(fx.shown(), "New");
}

/// #3550 (#3549 item 2): a re-read symbol drops the last Match by name
/// report, which named the old pins.
#[test]
fn a_fresh_symbol_drops_the_match_by_name_report() {
    let mut fx = fixture();
    let view = fx.state.editors.get_mut(&fx.address).expect("open");
    view.pin_map_state.name_match = Some(signex_library::NameMatch::default());
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");
    fx.store("New");

    fx.state.apply_preview_readout(&mut fx.drafts, plan.read());

    assert_eq!(fx.shown(), "New");
    assert!(
        fx.state.editors[&fx.address]
            .pin_map_state
            .name_match
            .is_none()
    );
}

#[test]
fn a_readout_superseded_by_a_newer_plan_is_dropped() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    fx.store("Middle");
    let first = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("first plan");
    let second = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("second plan");
    let early = first.read();
    fx.store("Newest");
    let late = second.read();

    fx.state.apply_preview_readout(&mut fx.drafts, late);
    fx.state.apply_preview_readout(&mut fx.drafts, early);

    assert_eq!(fx.shown(), "Newest", "the older read must not win");
}

#[test]
fn a_readout_for_a_library_closed_meanwhile_is_dropped() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");
    fx.store("New");
    let readout = plan.read();
    fx.state.open_libraries.clear();

    fx.state.apply_preview_readout(&mut fx.drafts, readout);

    assert_eq!(fx.shown(), "Old");
}

#[test]
fn a_preview_that_was_rebound_meanwhile_keeps_its_symbol() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");
    fx.store("New");
    let readout = plan.read();
    let library_id = fx.state.open_libraries[0].library_id;
    crate::library::state::row_editor_mut(&mut fx.drafts, &mut fx.state.editors, &fx.address)
        .expect("preview")
        .draft
        .row
        .symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());

    fx.state.apply_preview_readout(&mut fx.drafts, readout);

    assert_eq!(fx.shown(), "Old");
}

#[test]
fn a_failed_lookup_keeps_the_previous_copy() {
    let mut fx = fixture();
    // Swap in an adapter whose `get_symbol` fails.
    let library_id = fx.state.open_libraries[0].library_id;
    let mut state = LibraryState::default();
    let (adapter, _) = ScriptedSymbolsAdapter::new(library_id);
    state.set.mount(Box::new(adapter)).expect("mount");
    state.open_libraries = std::mem::take(&mut fx.state.open_libraries);
    let mut drafts = std::mem::take(&mut fx.drafts);
    state.editors = std::mem::take(&mut fx.state.editors);
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = state
        .plan_preview_refresh(&drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");

    state.apply_preview_readout(&mut drafts, plan.read());

    let kept = state.editors[&fx.address]
        .symbol
        .as_ref()
        .map(|s| s.name.clone());
    assert_eq!(kept.as_deref(), Some("Old"));
}

#[test]
fn a_preview_that_never_resolved_stays_lazy() {
    let mut fx = fixture();
    crate::library::state::row_editor_mut(&mut fx.drafts, &mut fx.state.editors, &fx.address)
        .expect("preview")
        .gui
        .symbol = None;
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");

    assert!(
        fx.state
            .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
            .is_none()
    );
}

#[test]
fn a_readout_planned_under_a_closed_mount_does_not_land_on_the_next_mount() {
    let mut fx = fixture();
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    let plan = fx
        .state
        .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default())
        .expect("a plan");
    fx.store("New");
    let readout = plan.read();
    let library_id = fx.state.open_libraries[0].library_id;
    let row = fx.drafts[&fx.address].row.clone();
    fx.state.close_library(&fx.root.clone());
    // The same library (same id, same path) is opened again, with a
    // preview of its own that resolved "Old".
    let manifest = manifest_of(ScriptedSymbolsAdapter::new(library_id).0);
    fx.state
        .set
        .mount(Box::new(SymbolStoreAdapter {
            manifest,
            symbol: fx.stored.clone(),
            reads: fx.reads.clone(),
        }))
        .expect("remount");
    open(&mut fx.state, &fx.root, library_id);
    let mut preview = ComponentPreviewState::from_row(row);
    preview.gui.symbol = Some(Symbol::empty("Old"));
    crate::library::state::open_row_editor(
        &mut fx.drafts,
        &mut fx.state.editors,
        fx.address.clone(),
        preview,
    );

    fx.state.apply_preview_readout(&mut fx.drafts, readout);

    assert_eq!(fx.shown(), "Old");
}

/// An outer library mounted before the nested one must not take the save:
/// the previews bound to the inner library are the ones re-read (#1916).
#[test]
fn a_save_in_a_nested_library_refreshes_its_own_previews() {
    let mut fx = fixture();
    let outer = PathBuf::from("/tmp/Outer.snxlib");
    open(&mut fx.state, &outer, Uuid::now_v7());
    fx.state.open_libraries.rotate_right(1);
    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");

    let plan =
        fx.state
            .plan_preview_refresh(&fx.drafts, &saved, crate::app::CaseFold::host_default());

    assert!(
        plan.is_some(),
        "the inner library's preview was not planned for re-reading"
    );
}

/// The blocking save path asks for the saved library's row thumbnails
/// again, as the async path does through its snapshot (#2631).
#[test]
fn a_blocking_refresh_asks_for_the_libraries_thumbnails_again() {
    let mut fx = fixture();
    let library_id = fx.state.library_at(&fx.root).expect("open").library_id;
    let symbol = PrimitiveRef::new(library_id, Uuid::from_u128(1));
    let thumbs = &mut fx.state.components_panel.thumbs;
    let asked = thumbs.take_missing([symbol]);
    thumbs.finish(asked.into_iter().map(|r| (r, None)).collect());
    assert!(
        fx.state
            .components_panel
            .thumbs
            .take_missing([symbol])
            .is_empty()
    );

    let saved = fx.root.parent().unwrap().join("symbols/a.snxsym");
    fx.state
        .refresh_loaded_previews(&mut fx.drafts, &saved, crate::app::CaseFold::host_default());

    assert_eq!(
        fx.state.components_panel.thumbs.take_missing([symbol]),
        [symbol]
    );
}
