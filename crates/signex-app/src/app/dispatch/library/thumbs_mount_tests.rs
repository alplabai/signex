//! app-panels-2-9: a symbol thumbnail that could not be read is asked for
//! again once the set of mounted libraries changed, also when one library
//! was swapped for another and the count stayed.

use std::path::PathBuf;

use signex_library::primitive::PrimitiveRef;
use uuid::Uuid;

use crate::app::Signex;
use crate::library::state::OpenLibrary;

fn mounted(n: u128) -> OpenLibrary {
    OpenLibrary {
        root: PathBuf::from(format!("/tmp/thumbs-{n}.snxlib")),
        display_name: format!("thumbs {n}"),
        library_id: Uuid::from_u128(n),
        tables: Default::default(),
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
        display: Default::default(),
        provenance: Default::default(),
    }
}

#[test]
fn a_failed_thumbnail_is_read_again_after_a_library_swap() {
    let (mut app, _startup) = Signex::new();
    app.library.open_libraries = vec![mounted(1)];
    let _ = app.request_components_thumbnails();
    let symbol = PrimitiveRef::new(Uuid::from_u128(2), Uuid::from_u128(9));
    let thumbs = &mut app.library.components_panel.thumbs;
    assert_eq!(thumbs.take_missing([symbol]), [symbol]);
    thumbs.finish(vec![(symbol, None)]);
    assert!(thumbs.take_missing([symbol]).is_empty(), "not asked again");

    app.library.open_libraries = vec![mounted(2)];
    let _ = app.request_components_thumbnails();
    assert_eq!(
        app.library.components_panel.thumbs.take_missing([symbol]),
        [symbol],
        "the library it lives in has mounted since"
    );
}
