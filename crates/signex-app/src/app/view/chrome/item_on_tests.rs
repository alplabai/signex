//! #4039: a title bar item its view reports on is drawn in the theme's
//! selected fill, a square item and both parts of a split one; off, the
//! default, it is drawn as before. An item on while its own panel is shown
//! follows the panel open and closed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::ARROW_W;
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::draw_pixels;
use crate::styles::tokens::{composite_over, resolve};

const SQUARE: &str = "ext.lit.square";
const SPLIT: &str = "ext.lit.split";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const WIDTH: f32 = 1280.0;

/// An item drawn on while `on` holds.
struct Lit(Arc<AtomicBool>);

impl TitleBarView for Lit {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn is_on(&self, _cx: ViewContext<'_>) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

struct LitItems(Arc<AtomicBool>);

impl Extension for LitItems {
    fn name(&self) -> &str {
        "lit"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let item = || Lit(Arc::clone(&self.0));
        points
            .title_bar
            .add(SQUARE, TIP, item())
            .expect("the square");
        points
            .title_bar
            .add_next_shaped(SPLIT, TIP, TitleBarItemShape::SQUARE.split(), item())
            .expect("the split");
    }
}

fn app() -> (Signex, Arc<AtomicBool>) {
    let on = Arc::new(AtomicBool::new(false));
    let host = ExtensionHost::install(vec![Box::new(LitItems(Arc::clone(&on)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, on)
}

fn pixels(app: &Signex) -> Vec<u8> {
    let chrome: Element<'_, Message> =
        app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens);
    draw_pixels(chrome, Size::new(WIDTH, 900.0))
}

fn at(pixels: &[u8], x: f32, y: f32) -> [u8; 3] {
    let i = ((y as usize) * WIDTH as usize + x as usize) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn rgb(color: iced::Color) -> [u8; 3] {
    let channel = |c: f32| (c * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 3)
}

#[test]
fn an_item_reported_on_takes_the_selected_fill() {
    let (app, on) = app();
    let sizes = app.title_bar_item_sizes(None);
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    // Just inside the left edge of each part, clear of the control's
    // glyphs and of the rounded corners.
    let spots: Vec<f32> = [0, 1]
        .into_iter()
        .map(|index| WIDTH - sizes.right_inset(index, controls) - sizes.width(index) + 3.0)
        .chain([WIDTH - sizes.right_inset(1, controls) - ARROW_W + 3.0])
        .collect();

    // The strip in the gap before the first item. A split item draws the
    // field fill while off (#4039), so the selected fill is laid over the
    // strip, not over what the item showed off.
    let first_left = WIDTH - sizes.right_inset(0, controls) - sizes.width(0);
    let gap = first_left - super::items::ITEM_GAP / 2.0;

    let off = pixels(&app);
    on.store(true, Ordering::SeqCst);
    let lit = pixels(&app);
    let selected = resolve(&app.document_view.panel_ctx.tokens).selected;
    let bar = at(&off, gap, y);
    let expected = composite_over(selected, iced::Color::from_rgb8(bar[0], bar[1], bar[2]));
    for x in spots {
        let got = at(&lit, x, y);
        assert_ne!(got, at(&off, x, y), "unchanged at {x}");
        assert!(
            near(got, rgb(expected)),
            "at {x}: {got:?}, expected the selected fill {:?}",
            rgb(expected)
        );
    }
}

const MODE_PANEL: &str = "ext.mode.panel";
const MODE_ITEM: &str = "ext.mode.item";

/// An item drawn on while its extension's own panel is shown.
struct PanelLit;

impl TitleBarView for PanelLit {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn is_on(&self, cx: ViewContext<'_>) -> bool {
        cx.panel_shown(MODE_PANEL)
    }
}

struct PanelView;

impl crate::extension::ExtensionView for PanelView {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        iced::widget::Space::new().boxed()
    }
}

struct Mode;

impl Extension for Mode {
    fn name(&self) -> &str {
        "mode"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .panels
            .add(
                MODE_PANEL,
                FACE,
                crate::dock::PanelPosition::Right,
                PanelView,
            )
            .expect("the panel");
        points
            .title_bar
            .add(MODE_ITEM, TIP, PanelLit)
            .expect("the item");
    }
}

/// #4039: `panel_shown` reaches the item's `is_on` through the host. The
/// item is drawn lit once its panel opens and unlit once it closes.
#[test]
fn an_item_lit_by_its_own_panel_follows_the_panel() {
    let host = ExtensionHost::install(vec![Box::new(Mode)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    let kind = app.extensions().panel(MODE_PANEL).expect("registered");

    let sizes = app.title_bar_item_sizes(None);
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let x = WIDTH - sizes.right_inset(0, controls) - sizes.width(0) + 3.0;
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    let selected = resolve(&app.document_view.panel_ctx.tokens).selected;

    let off = at(&pixels(&app), x, y);
    let lit = rgb(composite_over(
        selected,
        iced::Color::from_rgb8(off[0], off[1], off[2]),
    ));
    assert!(
        !near(off, lit),
        "fixture: the selected fill shows on the bar"
    );

    let _ = app.update(kind.open_message());
    assert!(
        app.is_panel_on_screen(crate::panels::PanelKind::Extension(kind)),
        "fixture: the panel is on screen"
    );
    let got = at(&pixels(&app), x, y);
    assert!(
        near(got, lit),
        "open: {got:?}, expected the selected fill {lit:?}"
    );

    let _ = app.update(kind.close_message());
    assert!(
        !app.is_panel_on_screen(crate::panels::PanelKind::Extension(kind)),
        "fixture: the panel is closed"
    );
    let got = at(&pixels(&app), x, y);
    assert!(near(got, off), "closed: {got:?}, expected the bar {off:?}");
}

#[test]
fn an_item_is_off_by_default() {
    struct Plain;
    impl TitleBarView for Plain {
        fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
            text(t!(cx.i18n, FACE)).boxed()
        }

        fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
            text(t!(cx.i18n, FACE)).boxed()
        }
    }
    let i18n = signex_i18n::I18n::en_us();
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let off = crate::extension::AgentConnections::default();
    assert!(!Plain.is_on(ViewContext::new(&tokens, &i18n, off)));
}
