//! The grid's derived data is recomputed when, and only when, its inputs
//! change.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
    ParamMap, PlmReserved, PrimitiveRef,
};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::counters::BUILDS;
use crate::library::state::{BrowserSort, LibraryBrowserState, LibraryDisplaySettings};
use crate::library::state::{LibraryState, OpenLibrary};

const TABLE: &str = "Resistors";

fn row(pn: &str) -> ComponentRow {
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(pn),
        class: ComponentClass::generic(),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(Uuid::nil(), Uuid::nil()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", "MPN"),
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

fn fixture() -> (LibraryState, PathBuf) {
    let root = PathBuf::from("/tmp/view-cache/Cache.snxlib");
    let mut state = LibraryState::default();
    state.open_libraries.push(OpenLibrary {
        root: root.clone(),
        display_name: "Cache".into(),
        library_id: Uuid::now_v7(),
        tables: HashMap::from([(TABLE.to_string(), vec![row("R3"), row("R1"), row("R2")])]),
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
    state.touch_data();
    let mut browser = LibraryBrowserState::new(root.clone());
    browser.active_table = Some(TABLE.to_string());
    // These tests read the rows in table order; a new browser opens sorted
    // by Internal PN (#2262), so they turn the sort off.
    browser.sort_by = None;
    state.library_browsers.insert(root.clone(), browser);
    (state, root)
}

fn builds() -> usize {
    BUILDS.with(|c| c.get())
}

fn browser<'a>(state: &'a LibraryState, root: &PathBuf) -> &'a LibraryBrowserState {
    &state.library_browsers[root]
}

fn visible(state: &LibraryState, root: &PathBuf) -> Vec<usize> {
    browser(state, root)
        .view_cache
        .as_ref()
        .expect("synced")
        .visible
        .clone()
}

fn browser_mut<'a>(state: &'a mut LibraryState, root: &PathBuf) -> &'a mut LibraryBrowserState {
    state.library_browsers.get_mut(root).expect("browser")
}

#[test]
fn syncing_with_unchanged_inputs_recomputes_nothing() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let after_first = builds();
    assert_eq!(visible(&state, &root), [0, 1, 2]);

    for _ in 0..3 {
        state.sync_view_caches();
    }

    assert_eq!(builds(), after_first);
}

#[test]
fn drawing_frames_with_a_synced_cache_computes_nothing() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let after_sync = builds();
    let tokens = theme_tokens(ThemeId::GraphiteLight);

    for _ in 0..3 {
        drop(crate::library::browser::view(
            &root,
            &state,
            browser(&state, &root),
            &tokens,
            &signex_i18n::I18n::en_us(),
            crate::library::browser::PreviewLook::for_tests(),
        ));
    }

    assert_eq!(builds(), after_sync, "view reused the cache");
}

#[test]
fn a_view_without_a_current_cache_computes_for_that_frame_only() {
    let (state, root) = fixture();
    let before = builds();
    let tokens = theme_tokens(ThemeId::GraphiteLight);

    drop(crate::library::browser::view(
        &root,
        &state,
        browser(&state, &root),
        &tokens,
        &signex_i18n::I18n::en_us(),
        crate::library::browser::PreviewLook::for_tests(),
    ));

    assert_eq!(builds(), before + 1, "a miss recomputes, and never panics");
    assert!(
        browser(&state, &root).view_cache.is_none(),
        "view stores nothing"
    );
}

#[test]
fn a_filter_change_rebuilds_the_visible_rows() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let before = builds();

    browser_mut(&mut state, &root).search = "r1".into();
    state.sync_view_caches();

    assert_eq!(builds(), before + 1);
    assert_eq!(visible(&state, &root), [1]);
}

fn named_rows(state: &mut LibraryState, mpns: &[&str]) {
    let table = state.open_libraries[0]
        .tables
        .get_mut(TABLE)
        .expect("table");
    *table = mpns
        .iter()
        .map(|mpn| {
            let mut r = row("PN");
            r.primary_mpn = ManufacturerPart::draft("Acme", *mpn);
            r
        })
        .collect();
    state.touch_data();
}

#[test]
fn a_language_change_rebuilds_with_the_new_fold_and_alphabet() {
    let (mut state, root) = fixture();
    named_rows(&mut state, &["İSTANBUL", "ISPARTA", "ÇAY", "CAM", "DAL"]);
    let tr = signex_i18n::I18n::with_message_locale_for_test("tr");
    browser_mut(&mut state, &root).search = "ıspa".into();
    state.sync_view_caches_in(&tr);
    assert_eq!(visible(&state, &root), [1], "tr: `ı` finds `I`");

    let before = builds();
    state.sync_view_caches_in(&tr);
    assert_eq!(builds(), before, "same language reuses the cache");
    state.sync_view_caches();
    assert_eq!(builds(), before + 1, "a language change rebuilds");
    assert!(visible(&state, &root).is_empty(), "en-US: `ı` is no `I`");

    browser_mut(&mut state, &root).search = "istanbul".into();
    state.sync_view_caches_in(&tr);
    assert_eq!(visible(&state, &root), [0], "tr: `i` finds `İ`");
}

#[test]
fn the_text_sort_follows_the_format_alphabet() {
    let (mut state, root) = fixture();
    named_rows(&mut state, &["ÇAY", "CAM", "DAL"]);
    browser_mut(&mut state, &root).sort_by = Some(BrowserSort {
        key: "mpn".into(),
        descending: false,
    });
    let tr = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("tr-TR".into()));
    state.sync_view_caches_in(&tr);
    assert_eq!(visible(&state, &root), [1, 0, 2], "CAM, ÇAY, DAL");
    // `ı` sorts before `i` under tr-TR and after it under en-US.
    named_rows(&mut state, &["ix", "ıx"]);
    state.sync_view_caches_in(&tr);
    assert_eq!(visible(&state, &root), [1, 0], "tr-TR");
    state.sync_view_caches();
    assert_eq!(visible(&state, &root), [0, 1], "en-US");
    // Case folds by the format language too: `IŞIK` is in the `ı` group,
    // although the en-US catalog is the message language.
    named_rows(&mut state, &["IŞIK", "ılık", "inci"]);
    state.sync_view_caches_in(&tr);
    assert_eq!(visible(&state, &root), [1, 0, 2], "ılık, IŞIK, inci");
}

#[test]
fn a_sort_change_rebuilds_and_orders_the_rows() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let before = builds();

    browser_mut(&mut state, &root).sort_by = Some(BrowserSort {
        key: "internal_pn".into(),
        descending: false,
    });
    state.sync_view_caches();

    assert_eq!(builds(), before + 1);
    assert_eq!(visible(&state, &root), [1, 2, 0], "R1, R2, R3");

    browser_mut(&mut state, &root).toggle_sort("internal_pn".into());
    state.sync_view_caches();
    assert_eq!(builds(), before + 2);
    assert_eq!(visible(&state, &root), [0, 2, 1], "R3, R2, R1");
}

#[test]
fn a_change_of_the_cached_rows_rebuilds() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let before = builds();

    state.open_libraries[0]
        .tables
        .get_mut(TABLE)
        .expect("table")
        .push(row("R4"));
    state.touch_data();
    state.sync_view_caches();

    assert_eq!(builds(), before + 1);
    assert_eq!(visible(&state, &root), [0, 1, 2, 3]);
}

/// The cache holds nothing a clock tick changes: the price column's age
/// label is drawn from the clock at render (`PriceView`), so a tick does
/// not rebuild every browser tab.
#[test]
fn a_clock_tick_does_not_rebuild_because_price_ages_are_drawn_at_render() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let before = builds();

    state.clock += chrono::Duration::seconds(2);
    state.sync_view_caches();
    state.clock += chrono::Duration::days(3);
    state.sync_view_caches();

    assert_eq!(builds(), before);
    assert_eq!(visible(&state, &root), [0, 1, 2]);
}

#[test]
fn selecting_a_row_or_editing_a_cell_does_not_rebuild() {
    let (mut state, root) = fixture();
    state.sync_view_caches();
    let before = builds();

    let browser = browser_mut(&mut state, &root);
    browser.selected_row = Some(signex_library::RowId::from_uuid(Uuid::now_v7()));
    browser.cell_edit.insert(
        (
            signex_library::RowId::from_uuid(Uuid::now_v7()),
            "mpn".into(),
        ),
        "x".into(),
    );
    state.sync_view_caches();

    assert_eq!(builds(), before);
}
