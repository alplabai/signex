//! `view` must be a pure read of app state (#531 review).
//!
//! `LocalGitAdapter` reads now `stat` the `.snxlib` and, after an external
//! change, re-parse it under a write lock. Doing that from `view` would put
//! a syscall in every frame and a full parse in the frame that notices an
//! edit, so the library views read only the caches on [`OpenLibrary`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::state::{LibraryBrowserState, LibraryDisplaySettings, LibraryState, OpenLibrary};
use super::test_adapters::CountingAdapter;

#[test]
fn library_views_trigger_no_adapter_call() {
    let library_id = Uuid::now_v7();
    let (adapter, calls) = CountingAdapter::new(library_id);
    let root = PathBuf::from("/tmp/purity/Purity.snxlib");

    let mut state = LibraryState::default();
    state.mount_stub(&root, Box::new(adapter)).expect("mount");
    state.open_libraries.push(OpenLibrary {
        root: root.clone(),
        display_name: "Purity".into(),
        library_id,
        tables: HashMap::from([("Resistors".to_string(), Vec::new())]),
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
    calls.store(0, Ordering::SeqCst);

    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let browser = LibraryBrowserState::new(root.clone());

    // Several frames, as the runtime would draw them.
    for _ in 0..3 {
        drop(super::browser::view(
            &root,
            &state,
            &browser,
            &tokens,
            &signex_i18n::I18n::en_us(),
            super::browser::PreviewLook::for_tests(),
        ));
    }

    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "a library view reached the adapter; it must read OpenLibrary caches only"
    );
}
