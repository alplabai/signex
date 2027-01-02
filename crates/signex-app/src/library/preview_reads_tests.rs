//! The off-thread reads of the Component Preview editors (#859): nothing is
//! read when planning, and an answer that went stale is dropped.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use signex_library::{
    ComponentRow, LibraryAdapter, LibraryError, Manifest, PrimitiveRef, RowId, Symbol,
};
use uuid::Uuid;

use super::component_preview::test_row;
use super::preview_reads::{EditorReloadPlan, ReloadApplied, TabResolvePlan};
use super::state::{
    ComponentPreviewState, EditorAddress, LibraryDisplaySettings, LibraryState, OpenLibrary,
    PreviewTab, RowDrafts,
};
use super::test_adapters::ScriptedSymbolsAdapter;
use crate::test_adapter::library::as_person;

/// A library that stores one row and one symbol the test can change, and
/// counts every read.
struct Shelf {
    manifest: Manifest,
    row: Arc<Mutex<ComponentRow>>,
    symbol: Arc<Mutex<Symbol>>,
    reads: Arc<AtomicUsize>,
}

impl LibraryAdapter for Shelf {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        Ok(Vec::new())
    }

    fn read_row(&self, _table: &str, _row_id: RowId) -> Result<ComponentRow, LibraryError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.row.lock().expect("row").clone())
    }

    fn get_symbol(&self, _uuid: Uuid) -> Result<Symbol, LibraryError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.symbol.lock().expect("symbol").clone())
    }
}

struct Fixture {
    state: LibraryState,
    /// The core map of open rows (`DocumentState::row_drafts`).
    drafts: RowDrafts,
    root: PathBuf,
    library_id: Uuid,
    address: EditorAddress,
    row: Arc<Mutex<ComponentRow>>,
    symbol: Arc<Mutex<Symbol>>,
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

fn mount_shelf(f: &mut Fixture, library_id: Uuid) {
    let shelf = Shelf {
        manifest: ScriptedSymbolsAdapter::new(library_id).0.manifest().clone(),
        row: f.row.clone(),
        symbol: f.symbol.clone(),
        reads: f.reads.clone(),
    };
    f.state.mount_stub(&f.root, Box::new(shelf)).expect("mount");
}

/// A mounted library storing row "Stored" and symbol "Disk", and an open
/// preview of a copy of that row that has drawn nothing yet.
fn fixture() -> Fixture {
    let library_id = Uuid::now_v7();
    let root = PathBuf::from("/tmp/preview-reads/Lib.snxlib");
    let mut stored = test_row();
    stored.symbol_ref = PrimitiveRef::new(library_id, Uuid::now_v7());
    stored.description = "Stored".into();
    let address = EditorAddress::new(root.clone(), "R".into(), RowId::from_uuid(stored.row_id));
    let mut copy = stored.clone();
    copy.description = "Old".into();
    let mut f = Fixture {
        state: LibraryState::default(),
        drafts: RowDrafts::new(),
        root: root.clone(),
        library_id,
        address: address.clone(),
        row: Arc::new(Mutex::new(stored)),
        symbol: Arc::new(Mutex::new(Symbol::empty("Disk"))),
        reads: Arc::new(AtomicUsize::new(0)),
    };
    mount_shelf(&mut f, library_id);
    open(&mut f.state, &root, library_id);
    crate::library::state::open_row_editor(
        &mut f.drafts,
        &mut f.state.editors,
        address,
        ComponentPreviewState::from_row(copy),
    );
    f
}

impl Fixture {
    fn plan_tab(&mut self, tab: PreviewTab) -> Option<TabResolvePlan> {
        as_person(|person| {
            self.state
                .plan_tab_resolve(&self.drafts, person, &self.address, tab)
        })
    }

    fn plan_reload(&mut self, require_clean: bool, requested: bool) -> Option<EditorReloadPlan> {
        let (drafts, address) = (&self.drafts, &self.address);
        as_person(|person| {
            self.state
                .plan_editor_reload(drafts, person, address, require_clean, requested)
        })
    }

    fn description(&self) -> String {
        self.drafts[&self.address].row.description.clone()
    }

    fn symbol_name(&self) -> Option<String> {
        self.state.editors[&self.address]
            .symbol
            .as_ref()
            .map(|s| s.name.clone())
    }
}

// ── first visit of a tab ────────────────────────────────────────────────

#[test]
fn planning_a_tab_lookup_reads_nothing_and_the_worker_does() {
    let mut f = fixture();
    let plan = f.plan_tab(PreviewTab::Preview).expect("a plan");
    assert_eq!(f.reads.load(Ordering::SeqCst), 0);
    let _outcome = plan.read();
    assert_eq!(f.reads.load(Ordering::SeqCst), 1);
}

#[test]
fn a_tab_that_shows_no_primitive_needs_no_lookup() {
    let mut f = fixture();
    assert!(f.plan_tab(PreviewTab::Parameters).is_none());
}

#[test]
fn a_tab_lookup_fills_the_symbol_when_it_lands() {
    let mut f = fixture();
    let plan = f.plan_tab(PreviewTab::Preview).expect("a plan");
    f.state.apply_tab_resolve(&mut f.drafts, plan.read());
    assert_eq!(f.symbol_name().as_deref(), Some("Disk"));
}

#[test]
fn a_tab_lookup_for_a_preview_rebound_meanwhile_is_dropped() {
    let mut f = fixture();
    let plan = f.plan_tab(PreviewTab::Preview).expect("a plan");
    let outcome = plan.read();
    crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
        .expect("preview")
        .draft
        .row
        .symbol_ref = PrimitiveRef::new(f.library_id, Uuid::now_v7());
    f.state.apply_tab_resolve(&mut f.drafts, outcome);
    assert_eq!(f.symbol_name(), None);
}

#[test]
fn a_tab_lookup_never_overwrites_a_symbol_already_held() {
    let mut f = fixture();
    let plan = f.plan_tab(PreviewTab::Preview).expect("a plan");
    let outcome = plan.read();
    crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
        .expect("preview")
        .gui
        .symbol = Some(Symbol::empty("Held"));
    f.state.apply_tab_resolve(&mut f.drafts, outcome);
    assert_eq!(f.symbol_name().as_deref(), Some("Held"));
}

// ── reloading a row ─────────────────────────────────────────────────────

#[test]
fn planning_a_reload_reads_nothing_and_the_worker_does() {
    let mut f = fixture();
    let plan = f.plan_reload(false, true).expect("a plan");
    assert_eq!(f.reads.load(Ordering::SeqCst), 0);
    let _outcome = plan.read();
    assert!(f.reads.load(Ordering::SeqCst) >= 1);
}

#[test]
fn a_reload_replaces_the_copy_and_what_its_tab_shows() {
    let mut f = fixture();
    let plan = f.plan_reload(false, true).expect("a plan");
    let applied = f.state.apply_editor_reload(&mut f.drafts, plan.read());
    assert_eq!(applied, ReloadApplied::Replaced { resolve_tab: None });
    assert_eq!(f.description(), "Stored");
    assert_eq!(f.symbol_name().as_deref(), Some("Disk"));
}

#[test]
fn a_reload_superseded_by_a_newer_one_is_dropped() {
    let mut f = fixture();
    let first = f.plan_reload(false, true).expect("first");
    let second = f.plan_reload(false, true).expect("second");
    let early = first.read();
    f.row.lock().expect("row").description = "Newest".into();
    let late = second.read();

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, late),
        ReloadApplied::Replaced { resolve_tab: None }
    );
    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, early),
        ReloadApplied::Dropped
    );
    assert_eq!(f.description(), "Newest");
}

#[test]
fn a_reload_of_a_library_closed_and_opened_again_meanwhile_is_dropped() {
    let mut f = fixture();
    let plan = f.plan_reload(false, true).expect("a plan");
    let outcome = plan.read();
    f.state.close_library(&f.root.clone());
    let library_id = f.library_id;
    mount_shelf(&mut f, library_id);
    open(&mut f.state, &f.root.clone(), library_id);
    let mut copy = f.row.lock().expect("row").clone();
    copy.description = "Reopened".into();
    crate::library::state::open_row_editor(
        &mut f.drafts,
        &mut f.state.editors,
        f.address.clone(),
        ComponentPreviewState::from_row(copy),
    );

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Dropped
    );
    assert_eq!(f.description(), "Reopened");
}

#[test]
fn a_reload_nobody_asked_for_yields_to_edits_typed_since() {
    let mut f = fixture();
    let plan = f.plan_reload(true, false).expect("a plan");
    let outcome = plan.read();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.row.description = "Typed".into();
    preview.draft.dirty = true;

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Dropped
    );
    assert_eq!(f.description(), "Typed");
}

#[test]
fn a_reload_the_user_asked_for_replaces_the_edits_that_existed_when_asked() {
    let mut f = fixture();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.row.description = "Typed".into();
    preview.draft.dirty = true;
    let plan = f.plan_reload(false, true).expect("a plan");
    let outcome = plan.read();

    f.state.apply_editor_reload(&mut f.drafts, outcome);
    assert_eq!(f.description(), "Stored");
}

#[test]
fn a_reload_the_user_asked_for_keeps_edits_typed_after_it_was_asked() {
    let mut f = fixture();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.row.description = "Confirmed over".into();
    preview.draft.dirty = true;
    let plan = f.plan_reload(false, true).expect("a plan");
    let outcome = plan.read();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.row.description = "Typed after".into();
    preview.draft.edit_epoch += 1;

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Refused
    );
    assert_eq!(f.description(), "Typed after");
}

#[test]
fn no_reload_replaces_a_copy_that_is_being_saved() {
    let mut f = fixture();
    let plan = f.plan_reload(false, true).expect("a plan");
    let outcome = plan.read();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.saving_row = Some(preview.draft.row.clone());

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Refused
    );
    assert_eq!(f.description(), "Old");
}

#[test]
fn a_reload_after_a_tab_change_asks_for_the_new_tab_to_be_looked_up() {
    let mut f = fixture();
    let plan = f.plan_reload(false, true).expect("a plan");
    let outcome = plan.read();
    crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
        .expect("preview")
        .gui
        .active_tab = PreviewTab::Simulation;

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Replaced {
            resolve_tab: Some(PreviewTab::Simulation)
        }
    );
}

/// An edit typed since is named before a write that runs.
#[test]
fn a_requested_reload_names_the_newer_edit_before_a_running_write() {
    for (is_edited, said) in [(true, "was edited after"), (false, "is being saved")] {
        let lines = crate::test_scope::OwnLines::begin();
        let mut f = fixture();
        let outcome = f.plan_reload(false, true).expect("a plan").read();
        let draft = f.drafts.get_mut(&f.address).expect("open");
        draft.binding_primitive = true;
        if is_edited {
            draft.note_edit();
        }

        let applied = f.state.apply_editor_reload(&mut f.drafts, outcome);

        assert_eq!(applied, ReloadApplied::Refused);
        assert_eq!(lines.count("Reload was ignored"), 1);
        assert!(lines.said(said), "{:?}", lines.messages());
        assert_eq!(f.description(), "Old");
    }
}

/// A cascade moves the base of an edited row only while no write of the row
/// runs: that write settles the base itself.
#[test]
fn a_cascade_leaves_an_edited_row_alone_while_it_is_being_written() {
    for is_binding in [false, true] {
        let lines = crate::test_scope::OwnLines::begin();
        let mut f = fixture();
        let draft = f.drafts.get_mut(&f.address).expect("open");
        draft.mark_dirty();
        let plan = as_person(|person| (f.state).plan_editor_rebase(&f.drafts, person, &f.address));
        let outcome = plan.expect("a plan").read();
        let draft = f.drafts.get_mut(&f.address).expect("open");
        if is_binding {
            draft.binding_primitive = true;
        } else {
            draft.begin_save();
        }

        let applied = f.state.apply_editor_reload(&mut f.drafts, outcome);

        assert_eq!(applied, ReloadApplied::Dropped);
        assert!(!lines.said("was also changed by something other"));
        assert_eq!(f.description(), "Old");
    }
}

#[test]
fn a_requested_reload_that_meets_a_save_says_so_and_an_unrequested_one_does_not() {
    for (requested, expected) in [
        (true, ReloadApplied::Refused),
        (false, ReloadApplied::Dropped),
    ] {
        let mut f = fixture();
        let plan = f.plan_reload(true, requested).expect("a plan");
        let outcome = plan.read();
        let preview =
            crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
                .expect("preview");
        preview.draft.saving_row = Some(preview.draft.row.clone());

        assert_eq!(
            f.state.apply_editor_reload(&mut f.drafts, outcome),
            expected,
            "{requested}"
        );
        assert_eq!(f.description(), "Old");
    }
}

#[test]
fn a_requested_reload_of_a_clean_copy_edited_meanwhile_says_so() {
    let mut f = fixture();
    let plan = f.plan_reload(true, true).expect("a plan");
    let outcome = plan.read();
    let preview =
        crate::library::state::row_editor_mut(&mut f.drafts, &mut f.state.editors, &f.address)
            .expect("preview");
    preview.draft.row.description = "Typed".into();
    preview.draft.edit_epoch += 1;
    preview.draft.dirty = true;

    assert_eq!(
        f.state.apply_editor_reload(&mut f.drafts, outcome),
        ReloadApplied::Refused
    );
    assert_eq!(f.description(), "Typed");
}

#[test]
fn a_tab_lookup_planned_before_a_newer_one_is_dropped() {
    let mut f = fixture();
    let older = f.plan_tab(PreviewTab::Preview).expect("a plan").read();
    // The preview was closed and reopened, and asked again.
    let newer = f.plan_tab(PreviewTab::Preview).expect("a plan");
    f.state.apply_tab_resolve(&mut f.drafts, older);
    assert_eq!(f.symbol_name(), None);
    f.state.apply_tab_resolve(&mut f.drafts, newer.read());
    assert_eq!(f.symbol_name().as_deref(), Some("Disk"));
}
