//! #4039: the order room runs out in with extension items on the bar, one
//! test per step: the search field leaves the window's centre and moves
//! left, it shrinks to 330 px, the items drop their text, the field shrinks
//! further, and it becomes its button. Nothing runs under the menu row or
//! the window controls. The menu row is measured, not estimated, once per
//! language, font and scale; without items public Signex lays out exactly
//! as before.

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::graphite::{
    RIGHT_CLUSTER_W, SEARCH_MAX_W, SEARCH_TEXT_MIN_W, SearchSlot, search_button_clears_menu,
    search_geometry,
};
use super::item_sizes::{ItemMeasure, ItemSizes};
use super::search_field::SearchButton;
use super::unsaved_pill::PillSize;
use crate::app::view::{CHROME_SEARCH_LEFT_GAP, CHROME_SEARCH_RIGHT_GAP};
use crate::app::{Message, PreferencesMsg, Signex, WindowMsg};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::{find, lay_out_texts};
use crate::menu_bar::MenuContext;
use crate::preferences::PrefMsg;

/// Window controls, items and menu row of the step tests.
const LEADING: f32 = 0.0;
const TRAILING: f32 = 138.0;
const MENU: f32 = 420.0;
/// The search field's minimum in the step tests: the app measures its own
/// (`Signex::search_field_min_w`, #4153).
const FIELD_MIN: f32 = 160.0;

const FACE: MessageId = ids::PANELS_KIND_ERC;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
/// About as long as "Chat" and "Open in Agents".
const SHORT_TEXT: MessageId = ids::PDF_NOTES;
const LONG_TEXT: MessageId = ids::NOTEBOOK_DESIGN_NOTES_OPEN;

/// A split item with a short text, a press-only one with a long text and a
/// square.
fn items() -> [ItemMeasure; 3] {
    [
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE.with_text(SHORT_TEXT).split(),
            text_w: Some(36.0),
        },
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE.with_text(LONG_TEXT).press_only(),
            text_w: Some(96.0),
        },
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE,
            text_w: None,
        },
    ]
}

/// The title bar at one window width.
struct Frame {
    window_w: f32,
    sizes: ItemSizes,
    slot: SearchSlot,
}

impl Frame {
    fn at(window_w: f32) -> Self {
        let sizes = ItemSizes::fit(&items(), window_w, LEADING, TRAILING, MENU);
        let button = SearchButton::at(crate::styles::TextScale::DEFAULT);
        let slot = sizes.search_slot(window_w, LEADING, TRAILING, MENU, FIELD_MIN, button);
        Self {
            window_w,
            sizes,
            slot,
        }
    }

    fn field(&self) -> Option<(f32, f32)> {
        match self.slot {
            SearchSlot::Field { x, w } => Some((x, w)),
            SearchSlot::Button { .. } => None,
        }
    }

    fn field_w(&self) -> f32 {
        self.field().map_or(0.0, |(_, w)| w)
    }

    fn centred(&self) -> bool {
        self.field()
            .is_some_and(|(x, w)| (x + w / 2.0 - self.window_w / 2.0).abs() < 0.01)
    }

    fn text(&self) -> bool {
        self.sizes.with_text()
    }

    /// Where the field must end: left of the items, the toggle and the
    /// window controls.
    fn right_limit(&self) -> f32 {
        self.window_w - (TRAILING + self.sizes.total() + RIGHT_CLUSTER_W + CHROME_SEARCH_RIGHT_GAP)
    }
}

const MENU_END: f32 = LEADING + MENU + CHROME_SEARCH_LEFT_GAP;

/// The title bar from 2400 px down to 500 px, one pixel at a time.
fn sweep() -> Vec<Frame> {
    (500..=2400).rev().map(|w| Frame::at(w as f32)).collect()
}

/// Index of the first frame, widest first, where `pred` holds.
fn first(frames: &[Frame], pred: impl Fn(&Frame) -> bool) -> usize {
    frames
        .iter()
        .position(pred)
        .expect("the sweep reaches the step")
}

#[test]
fn step_1_the_field_leaves_the_centre_before_anything_else_gives() {
    let frames = sweep();
    assert!(
        frames[0].centred() && frames[0].text(),
        "fixture: wide window"
    );
    assert_eq!(frames[0].field_w(), SEARCH_MAX_W);
    let i = first(&frames, |f| !f.centred());
    let f = &frames[i];
    assert_eq!(
        f.field_w(),
        SEARCH_MAX_W,
        "shrank before leaving the centre"
    );
    assert!(f.text(), "the text went before the field left the centre");
    let (x, _) = f.field().expect("the field");
    assert!(
        x < (f.window_w - SEARCH_MAX_W) / 2.0,
        "the field moved right at {}",
        f.window_w
    );
}

#[test]
fn step_2_the_field_shrinks_to_330_while_the_items_keep_their_text() {
    let frames = sweep();
    let i = first(&frames, |f| f.field_w() < SEARCH_MAX_W);
    assert!(!frames[i].centred());
    assert!(frames[i].text(), "the text went before the field shrank");
    for f in frames.iter().filter(|f| f.text()) {
        assert!(
            f.field_w() >= SEARCH_TEXT_MIN_W,
            "the field went under 330 px with the text on at {}",
            f.window_w
        );
    }
    // Some width shows the text beside a field between 330 and 400 px.
    assert!(
        frames
            .iter()
            .any(|f| f.text() && f.field_w() < SEARCH_MAX_W)
    );
}

#[test]
fn step_3_the_items_drop_their_text_only_once_the_field_is_at_330() {
    let frames = sweep();
    let i = first(&frames, |f| !f.text());
    let before = &frames[i - 1];
    assert!(before.text());
    assert!(
        before.field_w() < SEARCH_TEXT_MIN_W + 1.0,
        "the text went with the field at {} px",
        before.field_w()
    );
    // The room the text gave back does not widen the field.
    assert_eq!(frames[i].field_w(), SEARCH_TEXT_MIN_W);
    assert!(
        frames[i..].iter().all(|f| !f.text()),
        "the text came back on a narrower window"
    );
}

#[test]
fn step_4_the_field_shrinks_below_330_only_without_the_text() {
    let frames = sweep();
    let i = first(&frames, |f| {
        f.field().is_some() && f.field_w() < SEARCH_TEXT_MIN_W
    });
    assert!(!frames[i].text());
    assert!(frames[i..].iter().all(|f| !f.text()));
    // The field never widens as the window narrows.
    for pair in frames.windows(2) {
        assert!(
            pair[1].field_w() <= pair[0].field_w(),
            "the field grew from {} to {} px at {}",
            pair[0].field_w(),
            pair[1].field_w(),
            pair[1].window_w
        );
    }
}

#[test]
fn step_5_the_field_becomes_its_button_last() {
    let frames = sweep();
    let i = first(&frames, |f| f.field().is_none());
    let before = &frames[i - 1];
    assert!(!before.text(), "the button came before the text went");
    assert!(before.field_w() < SEARCH_TEXT_MIN_W);
    assert!(
        frames[i..].iter().all(|f| f.field().is_none()),
        "the field came back on a narrower window"
    );
}

#[test]
fn nothing_runs_under_the_menu_or_the_window_controls_at_any_width() {
    for f in sweep() {
        match f.slot {
            SearchSlot::Field { x, w } => {
                assert!(x >= MENU_END, "under the menu at {}: {x}", f.window_w);
                assert!(
                    x + w <= f.right_limit() + 0.01,
                    "under the items or controls at {}: {:?}",
                    f.window_w,
                    f.slot
                );
            }
            // While the strip has room for it, the button clears the menu
            // row; it sits in the right cluster, left of the toggle.
            SearchSlot::Button { x, .. } => {
                let (_, w) = f.slot.anchor();
                if f.right_limit() - MENU_END >= w {
                    assert!(x >= LEADING + MENU, "under the menu at {}", f.window_w);
                }
                assert!(x + w <= f.right_limit() + CHROME_SEARCH_RIGHT_GAP);
            }
        }
    }
}

// ---- The app: measured menu row, four items and the unsaved pill ----

struct Square;

impl TitleBarView for Square {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

/// A split item with a short text, a press-only one with a long text, an
/// account square and one more square.
struct Four;

impl Extension for Four {
    fn name(&self) -> &str {
        "four"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let bar = &mut points.title_bar;
        let added = [
            bar.add_shaped(
                "ext.four.chat",
                TIP,
                TitleBarItemShape::SQUARE.with_text(SHORT_TEXT).split(),
                Square,
            ),
            bar.add_next_shaped(
                "ext.four.agents",
                TIP,
                TitleBarItemShape::SQUARE.with_text(LONG_TEXT).press_only(),
                Square,
            ),
            bar.add_next("ext.four.account", TIP, Square),
            bar.add_next("ext.four.more", TIP, Square),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app_with(host: ExtensionHost, width: f32) -> Signex {
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (width, 900.0);
    app
}

pub(super) fn four(width: f32) -> Signex {
    app_with(
        ExtensionHost::install(vec![Box::new(Four)]).expect("installs"),
        width,
    )
}

/// The narrowest window of the sweeps, in px: with the menus in the system
/// menu bar the items still keep their text beside the button at 480 px, so
/// a sweep has to go further down to reach its last stage.
pub(super) const NARROWEST: u32 = 200;

/// What `build` returns, once per menu layout this platform has: with the
/// menu row in the window and, on macOS, also with the menus in the system
/// menu bar. `narrowing_moves_through_the_stages_once_each` covers both
/// layouts on every platform, below the app.
pub(super) fn each_menu_layout(build: impl Fn() -> Signex) -> Vec<Signex> {
    let app = build();
    if !app.native_menu.hides_in_window_menu() {
        return vec![app];
    }
    let mut in_window = build();
    let _ = in_window.update(Message::Window(WindowMsg::NativeMenuFailed(
        "no system menu bar".into(),
    )));
    assert!(
        !in_window.native_menu.hides_in_window_menu(),
        "fixture: the row"
    );
    vec![app, in_window]
}

/// The unsaved pill for one document.
pub(super) fn pill(app: &Signex) -> Option<PillSize> {
    PillSize::of(&app.ui_state.i18n, 1, app.chrome_ui_font())
}

fn extents(app: &Signex) -> (f32, f32) {
    super::buttons::extents_for(&app.window_controls_layout(), false, true)
}

/// The menu row the search clears, as the app counts it.
fn menu_w(app: &Signex) -> f32 {
    if app.native_menu.hides_in_window_menu() {
        0.0
    } else {
        app.ui_state.menu_row_width()
    }
}

#[test]
fn with_the_pill_and_four_items_the_labels_stay_at_1440() {
    for width in [1440.0_f32, 1024.0] {
        let app = four(width);
        let pill = pill(&app);
        assert!(pill.is_some(), "fixture: the pill shows");
        let sizes = app.title_bar_item_sizes(pill);
        let slot = app.search_slot_beside(pill);
        if width == 1440.0 {
            assert!(sizes.with_text(), "the labels dropped at 1440: {slot:?}");
        }
        let (leading, controls) = extents(&app);
        let menu_end = leading + menu_w(&app) + CHROME_SEARCH_LEFT_GAP;
        let right_limit = width
            - (controls
                + PillSize::room(pill)
                + sizes.total()
                + RIGHT_CLUSTER_W
                + CHROME_SEARCH_RIGHT_GAP);
        if let SearchSlot::Field { x, w } = slot {
            assert!(x >= menu_end, "under the menu at {width}: {slot:?}");
            assert!(x + w <= right_limit + 0.01, "under the items at {width}");
            if sizes.with_text() {
                assert!(w >= SEARCH_TEXT_MIN_W, "{slot:?} at {width}");
            } else {
                assert!(w <= SEARCH_TEXT_MIN_W, "{slot:?} at {width}");
            }
        } else if text_fits_beside_the_button(&app, pill) {
            // #4153: the button and the labels together while they fit.
            assert!(
                sizes.with_text(),
                "the labels dropped beside the button at {width}"
            );
        }
    }
    // Below the floor the labels go. The floor is derived from the app's
    // own measures, so no font margin is needed; 24 px under it.
    let wide = four(1440.0);
    let width = text_floor_beside_the_button(&wide, pill(&wide)) - 24.0;
    let app = four(width);
    let pill = pill(&app);
    assert!(!text_fits_beside_the_button(&app, pill), "fixture: {width}");
    assert!(
        !app.title_bar_item_sizes(pill).with_text(),
        "the labels stayed below the floor at {width}"
    );
}

/// The window width from which the search button, its gap and the items
/// with their text clear the menu row (`ItemSizes::lay_out`).
fn text_floor_beside_the_button(app: &Signex, pill: Option<PillSize>) -> f32 {
    let (leading, controls) = extents(app);
    let button = SearchButton::at(app.ui_state.text_scale);
    let items = ItemSizes::of(&super::title_bar_item_measures(app), true).total();
    leading
        + menu_w(app)
        + CHROME_SEARCH_LEFT_GAP
        + controls
        + PillSize::room(pill)
        + items
        + RIGHT_CLUSTER_W
        + button.gap
        + button.w
}

/// Whether the items keep their text beside the search button in `app`'s
/// window, as `ItemSizes::lay_out` decides it.
fn text_fits_beside_the_button(app: &Signex, pill: Option<PillSize>) -> bool {
    let (leading, controls) = extents(app);
    let button = SearchButton::at(app.ui_state.text_scale);
    let items = ItemSizes::of(&super::title_bar_item_measures(app), true).total();
    let beside = controls + PillSize::room(pill) + items;
    search_button_clears_menu(
        app.ui_state.window_size.0,
        leading,
        beside,
        menu_w(app),
        button,
    )
}

/// The old layout: the search slot as public Signex computed it before the
/// menu row was measured, with no items, at the search field's measured
/// minimum (#4153) as the app uses it, so both sides compare the menu row
/// alone.
fn old_slot(app: &Signex, width: f32) -> SearchSlot {
    let (leading, trailing) = extents(app);
    let menu_w = if app.native_menu.hides_in_window_menu() {
        0.0
    } else {
        crate::menu_bar::approx_menu_bar_width_with_edition(
            &app.ui_state.i18n,
            app.ui_state.branding.edition(),
        )
    };
    let button = SearchButton::at(app.ui_state.text_scale);
    search_geometry(
        width,
        leading,
        trailing,
        menu_w,
        app.search_field_min_w(),
        button,
    )
}

#[test]
fn without_items_public_signex_is_laid_out_exactly_as_before() {
    // 480 px: the narrowest window the title bar tests cover; the app sets
    // no minimum size.
    for width in [1440.0_f32, 1024.0, 480.0] {
        let mut app = app_with(ExtensionHost::default(), width);
        assert!(app.extensions.title_bar_items().is_empty());
        assert_eq!(app.chrome_search_slot(), old_slot(&app, width), "{width}");
        assert_eq!(app.title_bar_item_sizes(None).total(), 0.0);
        // A measured menu row in the model changes nothing without items.
        app.ui_state.main_window_opened = true;
        app.ui_state.refresh_menu_row_width();
        assert!(app.ui_state.cached_menu_row_width().is_some());
        assert_eq!(app.chrome_search_slot(), old_slot(&app, width), "{width}");
    }
}

/// The in-window menu row as the main window builds it.
fn menu_row(app: &Signex) -> Element<'static, Message> {
    crate::menu_bar::view_with_edition(
        &app.document_view.panel_ctx.tokens,
        &app.document_view.panel_ctx.ui_font_name,
        MenuContext::default(),
        app.ui_state.branding.edition(),
    )
    .map(Message::Menu)
    .boxed()
}

/// The measured row ends where the drawn one does: after the last root's
/// label, its padding and the bar's padding; each label is rounded up to a
/// pixel, so it is never short and at most a pixel a root long. The
/// estimate it replaces counts the row wider.
/// On macOS the system menu bar failing brings the row back, so this runs
/// on every platform.
#[test]
fn the_measured_menu_row_matches_the_drawn_one() {
    /// A root button's side padding (`menu_bar/graphite.rs`).
    const ROOT_PAD_X: f32 = 8.0;
    let mut app = four(1440.0);
    if app.native_menu.hides_in_window_menu() {
        let _ = app.update(Message::Window(WindowMsg::NativeMenuFailed(
            "no system menu bar".into(),
        )));
    }
    assert!(!app.native_menu.hides_in_window_menu(), "fixture: the row");
    let chrome =
        app.view_graphite_window_chrome(Some(menu_row(&app)), &app.document_view.panel_ctx.tokens);
    let texts = lay_out_texts(chrome, Size::new(1440.0, 900.0));
    let help = find(&texts, &help_title()).bounds;
    let drawn_end = help.x + help.width + ROOT_PAD_X + crate::kit::bar_faces::menu_bar_pad().right;
    let measured_end = extents(&app).0 + app.ui_state.menu_row_width();
    assert!(
        measured_end >= drawn_end - 0.5 && measured_end <= drawn_end + 8.5,
        "measured {measured_end}, drawn {drawn_end}"
    );
    let estimate = crate::menu_bar::approx_graphite_menu_bar_width(&app.ui_state.i18n);
    assert!(app.ui_state.menu_row_width() < estimate);
}

/// The Help root's title as the en-US menu row draws it.
fn help_title() -> String {
    signex_i18n::I18n::en_us()
        .message(signex_i18n::menu_ids::MENU_HELP, &[])
        .into_string()
}

/// The items and the search budget for the menu row only where the main
/// window draws it: its measured width off macOS; nothing on macOS, where
/// the system menu bar carries the menus and the row is left out.
#[test]
fn the_search_budget_counts_the_menu_row_only_where_it_is_drawn() {
    let mut told_apart = false;
    for width in [1440.0_f32, 1024.0, 800.0] {
        let app = four(width);
        let hidden = app.native_menu.hides_in_window_menu();
        assert_eq!(hidden, cfg!(target_os = "macos"), "fixture: the platform");
        let pill = pill(&app);
        let (leading, controls) = extents(&app);
        let trailing = controls + PillSize::room(pill);
        let measures = super::title_bar_item_measures(&app);
        let field_min = app.search_field_min_w();
        let button = SearchButton::at(app.ui_state.text_scale);
        let budget = |menu_w: f32| {
            let (sizes, slot) = ItemSizes::lay_out(
                &measures, width, leading, trailing, menu_w, field_min, button,
            );
            (sizes.total(), slot)
        };
        let row_w = app.ui_state.menu_row_width();
        let (drawn, left_out) = if hidden { (0.0, row_w) } else { (row_w, 0.0) };
        let laid_out = (
            app.title_bar_item_sizes(pill).total(),
            app.search_slot_beside(pill),
        );
        assert_eq!(laid_out, budget(drawn), "at {width}");
        told_apart |= laid_out != budget(left_out);
    }
    assert!(
        told_apart,
        "fixture: no width where the menu row moves anything"
    );

    // The main window draws the row only where the budget counts it.
    let app = four(1440.0);
    let main = app
        .ui_state
        .main_window_id
        .expect("fixture: the main window");
    let texts = lay_out_texts(app.view(main), Size::new(1440.0, 900.0));
    let help = help_title();
    assert_eq!(
        texts.iter().any(|t| t.text == help),
        !app.native_menu.hides_in_window_menu(),
        "the in-window menu row"
    );
}

/// The menu row measured now, for the app's language, edition and font.
fn measured(app: &Signex) -> f32 {
    crate::menu_bar::measured_menu_bar_width(
        &app.ui_state.i18n,
        app.ui_state.branding.edition(),
        signex_widgets::ui_font::regular(),
    )
}

/// [`four`] with its main window opened: the row is measured.
fn opened(width: f32) -> Signex {
    let mut app = four(width);
    let _ = app.update(Message::Window(WindowMsg::MainWindowOpened(
        iced::window::Id::unique(),
    )));
    assert!(
        app.ui_state.cached_menu_row_width().is_some(),
        "fixture: measured when the window opened"
    );
    app
}

/// Preferences Save with a new interface scale measures the row for it.
/// `menu_row_width` measures on the spot when the cache is stale, so only
/// the cache shows a missed refresh.
#[test]
fn preferences_save_measures_the_menu_row_for_the_new_scale() {
    let mut app = opened(1440.0);
    let before = app.ui_state.ui_scale;
    let pref = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::DraftUiScalePercent(150)));
    let _ = app.update(pref(PrefMsg::Save));
    assert_ne!(
        app.ui_state.ui_scale, before,
        "fixture: Save took the scale"
    );
    assert_eq!(
        app.ui_state.cached_menu_row_width(),
        Some(measured(&app)),
        "not measured for the saved scale"
    );
}

/// A new edition label rebuilds the catalog (`set_branding` relocalizes),
/// and the row is measured again with the label.
#[test]
fn a_new_edition_measures_the_menu_row_again() {
    let mut app = opened(1440.0);
    let before = measured(&app);
    app.set_branding(crate::branding::Branding::default().with_edition("Team"));
    let after = app
        .ui_state
        .cached_menu_row_width()
        .expect("not measured for the new edition");
    assert_eq!(after, measured(&app));
    assert!(after > before, "the edition label widens the row");
}

#[test]
fn the_menu_row_is_measured_when_the_window_opens_and_per_language_and_scale() {
    let mut app = four(1440.0);
    assert_eq!(app.ui_state.cached_menu_row_width(), None, "no faces yet");
    let _ = app.update(Message::Window(WindowMsg::MainWindowOpened(
        iced::window::Id::unique(),
    )));
    assert_eq!(app.ui_state.cached_menu_row_width(), Some(measured(&app)));

    let en = measured(&app);
    let _task = app.set_language(signex_i18n::LanguagePref::Locale("en-XA".to_owned()));
    let xa = app
        .ui_state
        .cached_menu_row_width()
        .expect("measured again");
    assert_eq!(xa, measured(&app));
    assert!(xa > en, "the pseudolocale's titles are longer");

    app.ui_state.ui_scale = 1.5;
    assert_eq!(
        app.ui_state.cached_menu_row_width(),
        None,
        "stale per scale"
    );
    app.ui_state.refresh_menu_row_width();
    assert_eq!(app.ui_state.cached_menu_row_width(), Some(measured(&app)));
}
