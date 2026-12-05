//! #2701: the grid keeps its place as its room changes. The tab is driven
//! frame by frame through one widget tree, as the runtime keeps it, so the
//! grid's scroll offset lives where it does in the app: in the tree.

use iced::advanced::shell::{Bus, Waker};
use iced::{Event, Point, Rectangle, Size, Vector, mouse};
use iced_runtime::UserInterface;
use iced_runtime::user_interface::Cache;
use signex_types::theme::{ThemeId, theme_tokens};

use super::fit;
use super::narrow_tests::{app_with_the_stock_open, stock_file};
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};

/// Short enough that the stock rows do not fit: the grid scrolls.
const HEIGHT: f32 = 420.0;
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// Each of `widths` in both Graphite themes.
fn in_both_themes<const N: usize>(widths: [f32; N]) -> Vec<(f32, ThemeId)> {
    widths
        .iter()
        .flat_map(|&width| THEMES.map(|theme| (width, theme)))
        .collect()
}

/// One scrollable as a frame shows it, in window coordinates.
#[derive(Debug, Clone)]
struct Scrolled {
    id: Option<iced::advanced::widget::Id>,
    bounds: Rectangle,
    content: Size,
    translation: Vector,
}

/// What one frame of the tab shows: every text and every scrollable, in
/// window coordinates (a scrolled text is moved by its scroll offset).
#[derive(Default)]
struct Seen {
    texts: Vec<(String, Rectangle)>,
    scrollables: Vec<Scrolled>,
    /// The grid's header-and-rows block, in window coordinates.
    rows: Option<Rectangle>,
    /// Scroll offset of the scrollables around the widget being visited.
    offset: Vector,
    /// Offset of a scrollable just met, applied to its content.
    pending: Vector,
}

impl iced::advanced::widget::Operation for Seen {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        let saved = self.offset;
        self.offset += std::mem::take(&mut self.pending);
        operate(self);
        self.offset = saved;
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.scrollables.push(Scrolled {
            id: id.cloned(),
            bounds: bounds - self.offset,
            content,
            translation,
        });
        self.pending = translation;
    }

    fn container(
        &mut self,
        id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        _viewport: &Rectangle,
    ) {
        if id == Some(&iced::advanced::widget::Id::new(super::grid::GRID_ROWS_ID)) {
            self.rows = Some(bounds - self.offset);
        }
    }

    fn text(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        text: &mut dyn iced::advanced::widget::operation::Text,
    ) {
        self.texts
            .push((text.text().into_owned(), bounds - self.offset));
    }
}

impl Seen {
    /// The grid's scrollable.
    fn grid(&self) -> &Scrolled {
        let id = super::grid_scroll_id(&stock_file());
        self.scrollables
            .iter()
            .find(|s| s.id.as_ref() == Some(&id))
            .unwrap_or_else(|| panic!("no grid scrollable: {:#?}", self.scrollables))
    }

    /// The part numbers the grid shows whole, top to bottom.
    fn part_numbers_in_view(&self) -> Vec<(String, Rectangle)> {
        let grid = self.grid().bounds;
        let mut shown: Vec<(String, Rectangle)> = self
            .texts
            .iter()
            .filter(|(text, at)| {
                text.starts_with("STOCK-")
                    && at.x >= grid.x
                    && at.x + at.width <= grid.x + grid.width
                    && at.y >= grid.y
                    && at.y + at.height <= grid.y + grid.height
            })
            .cloned()
            .collect();
        shown.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
        shown
    }
}

/// The app and the tab's widget tree, kept across frames.
struct Live {
    app: Signex,
    cache: Cache,
    width: f32,
    theme: ThemeId,
}

impl Live {
    fn new(app: Signex, width: f32) -> Self {
        Self {
            app,
            cache: Cache::default(),
            width,
            theme: ThemeId::GraphiteLight,
        }
    }

    /// One frame: the tab built from the app at the kept tree, `events`
    /// delivered with the cursor at `at`, what the frame shows read back,
    /// then every message it published run through `update`.
    fn frame(&mut self, events: &[Event], at: Point) -> Seen {
        let stock = stock_file();
        let tokens = theme_tokens(self.theme);
        let mut renderer = crate::layout_probe::headless_renderer();
        let mut published = Bus::new();
        let mut seen = Seen::default();
        {
            let view = super::view_at(
                self.width,
                &stock,
                &self.app.library,
                &self.app.library.library_browsers[&stock],
                &tokens,
                &self.app.ui_state.i18n,
                super::PreviewLook::for_tests(),
            );
            let cache = std::mem::take(&mut self.cache);
            let mut ui =
                UserInterface::build(view, Size::new(self.width, HEIGHT), cache, &mut renderer);
            let _ = ui.update(
                &iced::window::Headless,
                &Waker::noop(),
                events,
                mouse::Cursor::Available(at),
                &mut renderer,
                &mut published,
            );
            ui.operate(&renderer, &mut seen);
            self.cache = ui.into_cache();
        }
        for (message, _) in published.drain() {
            settle(&mut self.app, Message::Library(message));
        }
        seen
    }

    /// A frame with nothing but the redraw the runtime sends every frame.
    fn redraw(&mut self) -> Seen {
        self.frame(&[redraw()], Point::ORIGIN)
    }
}

fn redraw() -> Event {
    Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))
}

fn click(at: Point) -> [Event; 3] {
    [
        mouse::Event::CursorMoved { position: at },
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ]
    .map(Event::Mouse)
}

/// Review of #3316: picking a row opens the 300 px preview pane, which takes
/// the grid's room below its columns' width, so the grid starts to scroll
/// sideways. The grid keeps its vertical offset across that, and the picked
/// row stays in view. Two widths: one the review names (1310 to 1373 px),
/// and one just above the sidebar's fold. The preview is held open, so on a
/// folded preview the pick adds the rail and the pane.
#[test]
fn picking_a_row_that_opens_the_preview_keeps_the_grids_place() {
    for (width, theme) in in_both_themes([1340.0, fit::SIDEBAR_FOLD_W + 10.0]) {
        let mut live = Live::new(app_with_the_stock_open(), width);
        live.theme = theme;
        let stock = stock_file();
        live.app
            .library
            .library_browsers
            .get_mut(&stock)
            .expect("browser")
            .preview_open = true;

        // The grid measures its height, then lays out at it.
        live.redraw();
        let start = live.redraw();
        let room_before = start.grid().bounds.width;
        let middle = start.grid().bounds.center();

        let wheel = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -160.0 },
        });
        let moved = Event::Mouse(mouse::Event::CursorMoved { position: middle });
        live.frame(&[moved, wheel, redraw()], middle);
        let scrolled = live.redraw();
        let offset = scrolled.grid().translation.y;
        assert!(offset > 0.0, "at {width}: the wheel scrolled the grid");

        let (pn, at) = scrolled
            .part_numbers_in_view()
            .pop()
            .unwrap_or_else(|| panic!("at {width}: no row in view"));
        live.frame(&click(at.center()), at.center());
        assert!(
            live.app.library.library_browsers[&stock]
                .selected_row
                .is_some(),
            "at {width}: the click picked {pn}"
        );

        let after = live.redraw();
        let grid = after.grid();
        assert!(
            grid.bounds.width < room_before && grid.content.width > grid.bounds.width,
            "at {width}: the preview took the grid's room, and it scrolls sideways: {grid:?}"
        );
        assert!(
            (grid.translation.y - offset).abs() < 0.5,
            "at {width}: the grid jumped from {offset} to {}",
            grid.translation.y
        );
        let window_at = live.app.library.library_browsers[&stock]
            .grid_scroll
            .offset_y;
        assert!(
            (window_at - offset).abs() < 0.5,
            "at {width}: the row window ({window_at}) follows the offset the grid shows"
        );
        let in_view = after.part_numbers_in_view();
        assert!(
            in_view.iter().any(|(text, _)| *text == pn),
            "at {width}: {pn} left the view: {in_view:?}"
        );
    }
}

/// Review of #3316: from 1310 to 1373 px with a row picked, the grid scrolls
/// sideways. Its vertical scrollbar, drawn on the right edge of the grid's
/// scrollable, stays inside the room the grid has, left of the preview, not
/// on the right of the columns scrolled out of view.
#[test]
fn the_vertical_scrollbar_stays_in_view_while_the_grid_scrolls_sideways() {
    for (width, theme) in in_both_themes([1310.0, 1340.0, 1373.0]) {
        let mut app = super::narrow_tests::app_with_a_selected_row();
        let stock = stock_file();
        // A folded preview is held open, so the pane shows at every width.
        app.library
            .library_browsers
            .get_mut(&stock)
            .expect("browser")
            .preview_open = true;
        let mut live = Live::new(app, width);
        live.theme = theme;
        live.redraw();
        let seen = live.redraw();
        let grid = seen.grid();

        let fit = fit::Fit::at(width);
        let rail = if fit.preview_folded() {
            fit::RAIL_W
        } else {
            0.0
        };
        let room_right = width - super::preview::PREVIEW_W - rail;
        assert!(
            grid.content.width > grid.bounds.width,
            "at {width}: the grid scrolls sideways: {grid:?}"
        );
        assert!(
            grid.content.height > grid.bounds.height,
            "at {width}: the grid scrolls up and down, so it shows its scrollbar: {grid:?}"
        );
        assert!(
            grid.bounds.x >= fit.sidebar_w() - 0.5,
            "at {width}: {grid:?}"
        );
        assert!(
            grid.bounds.x + grid.bounds.width <= room_right + 0.5,
            "at {width}: the vertical scrollbar is past the grid's room ({room_right}): {grid:?}"
        );
    }
}

/// Caner (2026-11-29, #2701): at the smallest supported width both rails
/// show, the grid gets the room left between them, and its columns keep
/// their widths and scroll sideways.
#[test]
fn at_the_smallest_width_the_grid_sits_between_the_rails_and_scrolls_sideways() {
    for theme in THEMES {
        the_grid_sits_between_the_rails(theme);
    }
}

/// One theme's run of the smallest-width check.
fn the_grid_sits_between_the_rails(theme: ThemeId) {
    let width = super::MIN_BROWSER_W;
    let fit = fit::Fit::at(width);
    assert!(fit.sidebar_folded() && fit.preview_folded());
    let mut live = Live::new(super::narrow_tests::app_with_a_selected_row(), width);
    live.theme = theme;
    live.redraw();
    let seen = live.redraw();
    let grid = seen.grid();
    assert!(
        (grid.bounds.x - fit::RAIL_W).abs() < 0.5,
        "the grid starts after the sidebar's rail: {grid:?}"
    );
    assert!(
        (grid.bounds.x + grid.bounds.width - (width - fit::RAIL_W)).abs() < 0.5,
        "the grid ends at the preview's rail: {grid:?}"
    );
    assert!(
        grid.content.width > grid.bounds.width,
        "the columns keep their widths and scroll sideways: {grid:?}"
    );
}

/// Mockup rows 118 and 127: the grid's bars take their own gutter. In a grid
/// wide enough for its columns, the rows end left of the vertical bar and the
/// laid-out content is the viewport less the bar, in both Graphite themes.
#[test]
fn the_grids_scrollbars_have_their_own_gutter() {
    let bar = crate::styles::ChromeMetrics::DEFAULT.scroller;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut live = Live::new(super::narrow_tests::app_with_a_selected_row(), 1900.0);
        live.theme = theme;
        live.redraw();
        let seen = live.redraw();
        let grid = seen.grid();
        assert!(
            grid.content.height > grid.bounds.height,
            "{theme:?}: the grid shows its vertical bar: {grid:?}"
        );
        // A two-way scroller reserves no gutter, so the rows end in the bar
        // clearance inside the content: their block ends left of the bar.
        let rows = seen.rows.expect("the grid's rows block is laid out");
        assert!(
            rows.x + rows.width <= grid.bounds.x + grid.bounds.width - bar + 0.5,
            "{theme:?}: the columns end left of the bar: {rows:?} in {grid:?}"
        );
    }
}
