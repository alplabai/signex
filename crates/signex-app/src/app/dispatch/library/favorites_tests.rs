//! #3504: starring through the panel's messages updates the Favorites
//! panel, placing from it places like the Components panel does, the list
//! survives a restart through the app's own prefs store (never the prefs
//! file the test process shares), and a favorite no loaded library has is
//! greyed and can be removed.

use crate::app::{Message, Signex};
use crate::library::messages::{FavoritesMsg, LibraryMessage};
use crate::library::state::ComponentsPanelRowKey;
use crate::panels::favorites::tests::{DOCK, click_with_tip, gone, key_of, library, texts_of};
use crate::task_driver::TaskDriver;

fn send(app: &mut Signex, msg: FavoritesMsg) {
    let task = app.update(Message::Library(LibraryMessage::Favorites(msg)));
    TaskDriver::new()
        .settle(app, task)
        .expect("the message and its save settle");
}

fn texts(app: &Signex) -> Vec<String> {
    texts_of(&app.library, &app.document_view.panel_ctx)
}

fn has(app: &Signex, want: &str) -> bool {
    texts(app).iter().any(|t| t == want)
}

/// An app with Passives (`R1`, `C1`) mounted.
fn app_with_passives() -> (Signex, ComponentsPanelRowKey, ComponentsPanelRowKey) {
    let (mut app, _boot) = Signex::new();
    let lib = library("/libs/passives.snxlib", "Passives", &["R1", "C1"]);
    let (r1, c1) = (key_of(&lib, "R1"), key_of(&lib, "C1"));
    app.library.open_libraries.push(lib);
    (app, r1, c1)
}

/// The prefs file the app saves its favorites to.
fn store_of(app: &Signex) -> std::path::PathBuf {
    let favorites = &app.library.components_panel.favorites;
    favorites.store.path().to_path_buf()
}

fn listed(app: &Signex) -> Vec<ComponentsPanelRowKey> {
    let favorites = &app.library.components_panel.favorites;
    favorites.list.iter().map(|f| f.key.clone()).collect()
}

/// Star and unstar through the row star's message: the panel lists what is
/// starred, in the order it was starred, and empties again.
#[test]
fn starring_and_unstarring_updates_the_panel() {
    let (mut app, r1, c1) = app_with_passives();
    assert!(has(&app, "No favorites yet"));
    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    send(&mut app, FavoritesMsg::StarToggled(c1.clone()));
    assert_eq!(listed(&app), [r1.clone(), c1.clone()]);
    let first = &app.library.components_panel.favorites.list[0];
    assert_eq!(
        (first.part.as_str(), first.library.as_str()),
        ("R1", "Passives")
    );
    assert!(has(&app, "R1") && has(&app, "C1") && has(&app, "2 favorites"));
    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    assert_eq!(listed(&app), std::slice::from_ref(&c1));
    assert!(!has(&app, "R1") && has(&app, "1 favorite"));
    send(&mut app, FavoritesMsg::StarToggled(c1));
    assert!(has(&app, "No favorites yet"));
    // A row no loaded library lists cannot be starred.
    send(&mut app, FavoritesMsg::StarToggled(gone().key));
    assert!(listed(&app).is_empty());
}

/// Place on a hovered favorite runs the Components panel's Place: the part
/// starts placing and is recently placed. A press arms the same drag a
/// Components panel row arms.
#[test]
fn placing_from_the_panel_places_the_component() {
    let (mut app, r1, _) = app_with_passives();
    app.document_state.active_path = Some(std::path::PathBuf::from("sheet.snxsch"));
    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    send(&mut app, FavoritesMsg::RowEntered(r1.clone()));
    assert!(has(&app, "Place"));
    let published = crate::layout_probe::messages_on_click(
        crate::panels::favorites::view(&app.library, &app.document_view.panel_ctx),
        DOCK,
        "Place",
    );
    let place = published
        .into_iter()
        .find(|m| matches!(m, LibraryMessage::ComponentsPanelPlace { .. }))
        .expect("Place publishes the Components panel's Place");
    let _ = app.update(Message::Library(place));
    let recent = app.library.components_panel.recent.parts();
    assert_eq!(recent.first().map(|p| &p.key), Some(&r1));

    let _ = app.update(Message::Library(LibraryMessage::ComponentsPanelRowPressed(
        r1.clone(),
    )));
    let drag = app.library.components_panel.drag.as_ref().expect("armed");
    assert_eq!(drag.key, r1);
}

/// The list is written through the app's own store and read back at the
/// next launch; the prefs file every test shares never gets it.
#[test]
fn the_favorites_survive_a_restart() {
    let (mut app, r1, c1) = app_with_passives();
    send(&mut app, FavoritesMsg::StarToggled(c1.clone()));
    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    let store = store_of(&app);
    assert_ne!(store, crate::fonts::prefs_file_path(), "a store of its own");
    let shared = std::fs::read(crate::fonts::prefs_file_path()).ok();
    let shared = shared.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    assert!(
        shared
            .as_ref()
            .and_then(|j| j.get(crate::fonts::FAVORITES_KEY))
            .is_none()
    );

    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&store).expect("saved")).expect("json");
    let (next, _boot) = Signex::new_boxed_from(Some(&json));
    let favorites = &next.library.components_panel.favorites;
    assert_eq!(favorites.list, app.library.components_panel.favorites.list);
    assert_eq!(listed(&next), [c1, r1]);
}

/// A launch with no saved list, or one it cannot read, starts empty and
/// writes nothing.
#[test]
fn a_missing_or_unreadable_list_launches_empty_and_is_left_as_is() {
    for raw in [r#"{}"#, r#"{"favorite_components": "R1"}"#] {
        let json: serde_json::Value = serde_json::from_str(raw).expect("json");
        let (app, _boot) = Signex::new_boxed_from(Some(&json));
        let favorites = &app.library.components_panel.favorites;
        assert!(favorites.list.is_empty(), "{raw}");
        assert!(!favorites.store.path().exists(), "{raw}: nothing written");
    }
}

/// A favorite whose library is not loaded shows greyed with its reason;
/// its bin removes it, and the removal is saved.
#[test]
fn a_missing_component_shows_greyed_and_can_be_removed() {
    let (mut app, r1, _) = app_with_passives();
    send(&mut app, FavoritesMsg::StarToggled(r1));
    app.library.components_panel.favorites.list.push(gone());
    assert!(has(&app, "BAT54"));
    assert!(has(&app, "Not in a loaded library · was in diodes"));

    let laid = crate::layout_probe::lay_out_texts(
        crate::panels::favorites::view(&app.library, &app.document_view.panel_ctx),
        DOCK,
    );
    let at = crate::layout_probe::find(&laid, "BAT54").bounds.center();
    let clicked = click_with_tip(
        crate::panels::favorites::view(&app.library, &app.document_view.panel_ctx),
        at,
        "Remove from Favorites",
    );
    let remove = clicked
        .into_iter()
        .find(|m| matches!(m, LibraryMessage::Favorites(FavoritesMsg::RemoveClicked(_))))
        .expect("the bin publishes Remove");
    let LibraryMessage::Favorites(remove) = remove else {
        unreachable!("matched above");
    };
    send(&mut app, remove);
    assert!(!has(&app, "BAT54"));
    let store = store_of(&app);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&store).expect("saved")).expect("json");
    let saved = crate::fonts::read_favorites_from(Some(&json));
    assert_eq!(saved, app.library.components_panel.favorites.list);
    assert_eq!(saved.len(), 1);
}

/// The favorites the store's file holds, read back.
fn saved_in(store: &std::path::Path) -> Vec<crate::fonts::FavoriteComponent> {
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(store).expect("saved")).expect("json");
    crate::fonts::read_favorites_from(Some(&json))
}

/// #3549 nit 9: a star or unstar is merged into the list the file holds, so
/// a star another running Signex saved after this one launched stays.
#[test]
fn a_star_keeps_the_stars_another_signex_saved() {
    let (mut app, r1, _) = app_with_passives();
    let store = store_of(&app);
    let other = gone();
    let favorites_key = crate::fonts::FAVORITES_KEY;
    let seed = serde_json::json!({ favorites_key: [{
        "library": other.key.library_path.display().to_string(),
        "table": other.key.table,
        "row_id": other.key.row_id.as_uuid().to_string(),
        "part": other.part,
        "library_name": other.library,
    }] });
    std::fs::create_dir_all(store.parent().expect("a folder")).expect("folder");
    std::fs::write(&store, seed.to_string()).expect("the other app's save");

    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    let saved: Vec<_> = saved_in(&store).into_iter().map(|f| f.key).collect();
    assert_eq!(saved, [other.key.clone(), r1.clone()]);

    send(&mut app, FavoritesMsg::StarToggled(r1));
    let saved: Vec<_> = saved_in(&store).into_iter().map(|f| f.key).collect();
    assert_eq!(saved, [other.key]);
}

/// Record the identity probe of the libraries' folder `/libs`: whether its
/// volume ignores case. The Favorites views read it from the noted folds.
fn probe_libs_folder(app: &mut Signex, ignores_case: bool) {
    let answer = crate::app::CaseProbeOutcome::Decided(ignores_case);
    (app.document_state.dir_case).record(std::path::Path::new("/libs"), answer);
    app.note_favorite_folds();
}

/// A favorite of `r1`'s row whose library path is spelled `path`, starred
/// when its part number was `OLD-PN`.
fn favorite_spelled(r1: &ComponentsPanelRowKey, path: &str) -> crate::fonts::FavoriteComponent {
    let mut favorite = crate::fonts::FavoriteComponent {
        key: r1.clone(),
        part: "OLD-PN".into(),
        library: "Passives".into(),
    };
    favorite.key.library_path = std::path::PathBuf::from(path);
    favorite
}

/// #3549 nit 10: a favorite saved under another spelling of its library's
/// path (case, a `.` segment) finds the library where the volume's
/// identity rule ignores case (Caner 2026-12-17: the per-volume rule): it
/// shows the row's part number now, not the missing line, its row shows
/// starred, and the row's star unstars it.
#[test]
fn a_favorite_finds_its_library_under_another_spelling() {
    let (mut app, r1, _) = app_with_passives();
    probe_libs_folder(&mut app, true);
    let favorite = favorite_spelled(&r1, "/LIBS/./Passives.snxlib");
    app.library.components_panel.favorites.list.push(favorite);

    assert!(has(&app, "R1"), "the part number the library lists now");
    assert!(!has(&app, "OLD-PN"));
    assert!(
        !texts(&app)
            .iter()
            .any(|t| t.starts_with("Not in a loaded library"))
    );
    assert!(app.library.components_panel.favorites.is_starred(&r1));

    send(&mut app, FavoritesMsg::StarToggled(r1));
    assert!(listed(&app).is_empty(), "the star unstars it");
    assert!(saved_in(&store_of(&app)).is_empty());
}

/// #3549, per volume (Caner 2026-12-17): where the identity rule keeps
/// case, a favorite whose library path differs only in case names another
/// library: it stays the missing line, the row is not starred, and the row's
/// star adds the row beside it. A `.` segment is still the same library.
#[test]
fn a_case_variant_is_another_library_where_the_volume_keeps_case() {
    let (mut app, r1, _) = app_with_passives();
    probe_libs_folder(&mut app, false);
    let variant = favorite_spelled(&r1, "/libs/Passives.snxlib");
    app.library
        .components_panel
        .favorites
        .list
        .push(variant.clone());

    assert!(has(&app, "OLD-PN"), "the names it was starred with");
    assert!(
        texts(&app)
            .iter()
            .any(|t| t.starts_with("Not in a loaded library"))
    );
    assert!(!app.library.components_panel.favorites.is_starred(&r1));

    send(&mut app, FavoritesMsg::StarToggled(r1.clone()));
    assert_eq!(listed(&app), [variant.key.clone(), r1.clone()]);
    let saved: Vec<_> = saved_in(&store_of(&app))
        .into_iter()
        .map(|f| f.key)
        .collect();
    assert_eq!(saved, std::slice::from_ref(&r1));

    let dotted = favorite_spelled(&r1, "/libs/./passives.snxlib");
    let favorites = &mut app.library.components_panel.favorites;
    favorites.list = vec![dotted];
    assert!(
        favorites.is_starred(&r1),
        "a `.` segment is the same library"
    );
}
