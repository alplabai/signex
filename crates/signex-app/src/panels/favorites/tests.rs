//! #3504 — the Favorites panel's face in Graphite Light and Dark: the
//! starred rows with their library, the group, the hint and the foot; a
//! favorite no loaded library has, greyed with its reason; the empty card;
//! the search; and the row gestures, which publish the Components panel's
//! own place and drag messages.

use std::path::PathBuf;

use iced::{Point, Size};
use signex_types::theme::{ThemeId, theme_tokens};

use super::view;
use crate::fonts::FavoriteComponent;
use crate::layout_probe::{
    find, lay_out_texts, messages_for_events, messages_on_click, probe_points,
};
use crate::library::messages::{FavoritesMsg, LibraryMessage};
use crate::library::state::{ComponentsPanelRowKey, LibraryState, OpenLibrary};
use crate::panels::PanelContext;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
pub(crate) const DOCK: Size = Size::new(300.0, 560.0);

/// A mounted library at `root` named `name`, one table `parts` with a row
/// per part number.
pub(crate) fn library(root: &str, name: &str, parts: &[&str]) -> OpenLibrary {
    let rows = parts
        .iter()
        .map(|pn| {
            let mut row = crate::library::component_preview::test_row();
            row.internal_pn = signex_library::InternalPn::new(*pn);
            row
        })
        .collect();
    OpenLibrary {
        root: PathBuf::from(root),
        display_name: name.into(),
        library_id: uuid::Uuid::now_v7(),
        tables: std::collections::HashMap::from([("parts".to_owned(), rows)]),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        own_edit_stamp: None,
        display: Default::default(),
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        provenance: Default::default(),
    }
}

/// The key of the part numbered `pn` in `lib`.
pub(crate) fn key_of(lib: &OpenLibrary, pn: &str) -> ComponentsPanelRowKey {
    let row = lib.tables["parts"]
        .iter()
        .find(|r| r.internal_pn.as_str() == pn)
        .expect("the part");
    ComponentsPanelRowKey {
        library_path: lib.root.clone(),
        table: "parts".into(),
        row_id: signex_library::RowId::from_uuid(row.row_id),
    }
}

/// A favorite of a library no test mounts: `BAT54`, starred in `diodes`.
pub(crate) fn gone() -> FavoriteComponent {
    FavoriteComponent {
        key: ComponentsPanelRowKey {
            library_path: PathBuf::from("/libs/diodes.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(54)),
        },
        part: "BAT54".into(),
        library: "diodes".into(),
    }
}

/// `R1` and `C1` of Passives starred, then the favorite no library has.
fn starred() -> (LibraryState, ComponentsPanelRowKey) {
    let lib = library("/libs/passives.snxlib", "Passives", &["R1", "C1", "L1"]);
    let mut state = LibraryState::default();
    let favorites = &mut state.components_panel.favorites;
    for pn in ["R1", "C1"] {
        favorites.list.push(FavoriteComponent {
            key: key_of(&lib, pn),
            part: pn.into(),
            library: "Passives".into(),
        });
    }
    favorites.list.push(gone());
    let r1 = key_of(&lib, "R1");
    state.open_libraries.push(lib);
    (state, r1)
}

fn ctx(theme: ThemeId) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx
}

pub(crate) fn texts_of(state: &LibraryState, ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view(state, ctx), DOCK)
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_rows_group_hint_and_foot_show_in_light_and_dark() {
    let (state, _) = starred();
    for theme in THEMES {
        let texts = texts_of(&state, &ctx(theme));
        for want in [
            "Components",
            "3",
            "R1",
            "C1",
            "Passives",
            "BAT54",
            "Not in a loaded library · was in diodes",
            "Place, or drag a row onto a sheet",
            "3 favorites",
            "yours, on this computer",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|t| t == "L1"), "only starred parts");
        assert!(!texts.iter().any(|t| t == "Place"), "Place shows on hover");
        let r1 = texts.iter().position(|t| t == "R1").expect("R1");
        let c1 = texts.iter().position(|t| t == "C1").expect("C1");
        assert!(r1 < c1, "in the order they were starred");
    }
}

/// The hovered favorite shows Place; one that no library has never does.
#[test]
fn a_hovered_favorite_shows_place() {
    let (mut state, r1) = starred();
    state.components_panel.favorites.hovered = Some(r1);
    for theme in THEMES {
        let texts = texts_of(&state, &ctx(theme));
        assert_eq!(texts.iter().filter(|t| *t == "Place").count(), 1);
    }
}

#[test]
fn nothing_starred_shows_the_empty_card_in_light_and_dark() {
    let state = LibraryState::default();
    for theme in THEMES {
        let texts = texts_of(&state, &ctx(theme));
        for want in [
            "No favorites yet",
            "Star a component in the Components panel to keep it here.",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
        }
        assert!(
            !texts.iter().any(|t| t == "yours, on this computer"),
            "no foot"
        );
    }
}

/// The search finds a part number or a library name, case-insensitively;
/// a search that finds nothing says so. A folded group hides its rows.
#[test]
fn the_search_and_the_fold_narrow_the_list() {
    let (mut state, _) = starred();
    let ctx = ctx(ThemeId::GraphiteDark);
    state.components_panel.favorites.query = "c1".into();
    let texts = texts_of(&state, &ctx);
    assert!(texts.iter().any(|t| t == "C1"));
    assert!(!texts.iter().any(|t| t == "R1" || t == "BAT54"));
    state.components_panel.favorites.query = "DIODES".into();
    let texts = texts_of(&state, &ctx);
    assert!(texts.iter().any(|t| t == "BAT54"));
    state.components_panel.favorites.query = "zzz".into();
    let texts = texts_of(&state, &ctx);
    assert!(
        texts.iter().any(|t| t == "No favorite matches zzz"),
        "{texts:?}"
    );
    state.components_panel.favorites.query.clear();
    state.components_panel.favorites.folded = true;
    let texts = texts_of(&state, &ctx);
    assert!(texts.iter().any(|t| t == "Components"));
    assert!(!texts.iter().any(|t| t == "R1"));
}

/// A press on a favorite arms the Components panel's drag, a double-click
/// and Place put it on the cursor through the Components panel's Place:
/// the same command path.
#[test]
fn a_favorite_publishes_the_components_panels_press_and_place() {
    use iced::mouse::{Button, Event};
    let (mut state, r1) = starred();
    let ctx = ctx(ThemeId::GraphiteLight);
    let at = find(&lay_out_texts(view(&state, &ctx), DOCK), "R1")
        .bounds
        .center();
    let events = |state: &LibraryState, clicks: usize| -> Vec<LibraryMessage> {
        let events: Vec<iced::Event> = (0..clicks)
            .flat_map(|_| {
                [
                    Event::ButtonPressed(Button::Left),
                    Event::ButtonReleased(Button::Left),
                ]
            })
            .map(iced::Event::Mouse)
            .collect();
        without_hover(messages_for_events(view(state, &ctx), DOCK, at, &events))
    };
    let pressed = events(&state, 1);
    assert!(
        matches!(pressed.as_slice(), [LibraryMessage::ComponentsPanelRowPressed(k)] if *k == r1),
        "{pressed:?}"
    );
    let double = events(&state, 2);
    assert!(
        double.iter().any(|m| matches!(
            m,
            LibraryMessage::ComponentsPanelPlace { row_id, .. } if *row_id == r1.row_id
        )),
        "{double:?}"
    );
    state.components_panel.favorites.hovered = Some(r1.clone());
    let placed = without_hover(messages_on_click(view(&state, &ctx), DOCK, "Place"));
    assert!(
        matches!(
            placed.as_slice(),
            [LibraryMessage::ComponentsPanelPlace { library_path, table, row_id }]
                if *library_path == r1.library_path && *table == r1.table && *row_id == r1.row_id
        ),
        "{placed:?}"
    );
}

/// `published` without the pointer's enter and leave of a row.
fn without_hover(mut published: Vec<LibraryMessage>) -> Vec<LibraryMessage> {
    published.retain(|m| {
        !matches!(
            m,
            LibraryMessage::Favorites(FavoritesMsg::RowEntered(_) | FavoritesMsg::RowExited(_))
        )
    });
    published
}

/// The messages a click publishes at the point along the line through
/// `label` whose hover hint is `tip`.
pub(crate) fn click_with_tip(
    element: iced::Element<'_, LibraryMessage>,
    label_at: Point,
    tip: &str,
) -> Vec<LibraryMessage> {
    // A row is two lines (part over library) with its buttons centred on
    // both, so the scan covers the row's height below the label, not only
    // the label's own line.
    let points: Vec<Point> = (0..=8)
        .flat_map(|dy| {
            (0..(DOCK.width as usize / 2))
                .map(move |i| Point::new(i as f32 * 2.0, label_at.y + dy as f32 * 2.0))
        })
        .collect();
    probe_points(element, DOCK, &points)
        .into_iter()
        .find(|probe| probe.tips.iter().any(|t| t == tip))
        .map(|probe| probe.clicked)
        .unwrap_or_default()
}

/// The lit star on a favorite unstars it, and the bin of a favorite no
/// library has removes it; each says so on hover.
#[test]
fn the_star_and_the_bin_publish_unstar_and_remove() {
    let (state, r1) = starred();
    let ctx = ctx(ThemeId::GraphiteDark);
    let texts = lay_out_texts(view(&state, &ctx), DOCK);
    let star = click_with_tip(
        view(&state, &ctx),
        find(&texts, "R1").bounds.center(),
        "Remove from Favorites",
    );
    assert!(
        star.iter().any(|m| matches!(
            m,
            LibraryMessage::Favorites(FavoritesMsg::StarToggled(k)) if *k == r1
        )),
        "{star:?}"
    );
    let bin = click_with_tip(
        view(&state, &ctx),
        find(&texts, "BAT54").bounds.center(),
        "Remove from Favorites",
    );
    assert!(
        bin.iter().any(|m| matches!(
            m,
            LibraryMessage::Favorites(FavoritesMsg::RemoveClicked(k)) if *k == gone().key
        )),
        "{bin:?}"
    );
}
