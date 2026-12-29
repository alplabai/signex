//! #4150: an installed extension's legend reaches the canvas of the document
//! it names, in the canvas's bottom-left corner, stays view state, follows a
//! rename, and goes when the last tab closes or the extension stops.

use std::sync::{Arc, Mutex};

use signex_i18n_ids::Translatable;

use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::extension::points::{CanvasLegend, CanvasLegendSlot, LegendIcon, MarkTone};
use crate::extension::{Extension, ExtensionHost, ExtensionId, ExtensionPoints};

/// An extension with a legend slot.
struct Legendary {
    slot: Arc<Mutex<Option<CanvasLegendSlot>>>,
}

impl Extension for Legendary {
    fn name(&self) -> &str {
        "legendary"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let slot = points
            .canvas_legend
            .add("ext.legendary.legend")
            .expect("the slot");
        *self.slot.lock().expect("slot") = Some(slot);
    }
}

struct Fixture {
    app: Signex,
    slot: CanvasLegendSlot,
}

fn fixture() -> Fixture {
    fixture_on(app_with(&[("a.snxsch", 100)]))
}

/// `app` with the legend extension installed.
fn fixture_on(app: Signex) -> Fixture {
    let slot = Arc::new(Mutex::new(None));
    let extension = Legendary {
        slot: Arc::clone(&slot),
    };
    let host = ExtensionHost::install(vec![Box::new(extension)]).expect("installs");
    let app = app.with_extensions(host);
    let slot = slot.lock().expect("slot").clone().expect("registered");
    Fixture { app, slot }
}

/// The main window's view draws the legend in its sheet canvas's
/// bottom-left corner: the canvas stack holds the legend layer.
#[test]
fn the_main_windows_sheet_canvas_draws_the_legend() {
    let (app, main) = crate::canvas::overlay_camera_tests::graphite_app_showing(|_| {});
    let mut f = fixture_on(app);
    let window = iced::Size::new(1400.0, 900.0);
    f.app.ui_state.window_size = (window.width, window.height);
    let sheet = f
        .app
        .document_state
        .active_path
        .clone()
        .expect("the sheet in view");
    let shown = text().render(&*f.app.ui_state.i18n);
    let drawn = |app: &Signex| {
        crate::layout_probe::lay_out_texts(app.view(main), window)
            .into_iter()
            .find(|t| t.text == shown)
    };
    assert!(drawn(&f.app).is_none(), "no legend before one is set");

    let _ = f.app.update(f.slot.set(&sheet, legend()));
    let at = drawn(&f.app).expect("the legend is drawn").bounds;
    let canvas = f.app.canvas_bounds();
    assert!(
        at.x >= canvas.x && at.x < canvas.x + canvas.width / 4.0,
        "{at:?} in {canvas:?}"
    );
    assert!(
        at.y > canvas.y + canvas.height / 2.0 && at.y + at.height <= canvas.y + canvas.height,
        "{at:?} in {canvas:?}"
    );
}

/// A text nothing else on screen reads.
fn text() -> Translatable {
    Translatable::verbatim(signex_i18n::UserText::new("Added by legendary, not kept"))
}

fn legend() -> CanvasLegend {
    CanvasLegend::new(LegendIcon::Swatch, text(), MarkTone::Info)
}

#[test]
fn a_legend_reaches_the_sheet_canvas_bottom_left_and_never_the_document() {
    let mut f = fixture();
    let sheet = path("a.snxsch");
    let engine = &f.app.document_state.engines[&sheet];
    let (revision, document) = (engine.revision(), format!("{:?}", engine.document()));

    let _ = f.app.update(f.slot.set(&sheet, legend()));
    let rows = f.app.canvas_legend_rows(Some(&sheet));
    let shown = text().render(&*f.app.ui_state.i18n);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text.as_str(), shown, "in the window's language");

    let size = iced::Size::new(900.0, 600.0);
    let texts = crate::layout_probe::lay_out_texts(f.app.canvas_legend(Some(&sheet)), size);
    let at = crate::layout_probe::find(&texts, &shown).bounds;
    assert!(at.x < size.width / 4.0, "{at:?}");
    assert!(at.y > size.height * 3.0 / 4.0, "{at:?}");

    let engine = &f.app.document_state.engines[&sheet];
    assert_eq!(engine.revision(), revision, "a legend is not an edit");
    assert_eq!(format!("{:?}", engine.document()), document);
    assert!(!engine.can_undo(), "nor an undo step");

    let _ = f.app.update(f.slot.clear(&sheet));
    assert!(f.app.canvas_legend_rows(Some(&sheet)).is_empty(), "cleared");
}

#[test]
fn a_legend_follows_a_rename_and_goes_when_the_last_tab_closes() {
    let mut f = fixture();
    let (sheet, renamed) = (path("a.snxsch"), path("b.snxsch"));
    let _ = f.app.update(f.slot.set(&sheet, legend()));
    f.app.rekey_document(&sheet, &renamed);
    assert!(f.app.canvas_legend_rows(Some(&sheet)).is_empty());
    assert_eq!(f.app.canvas_legend_rows(Some(&renamed)).len(), 1);

    let tab = f
        .app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == renamed)
        .expect("the renamed tab");
    let _ = f.app.close_tab_now(tab);
    assert!(f.app.canvas_legend_rows(Some(&renamed)).is_empty());
}

#[test]
fn an_extension_that_stops_loses_its_legend() {
    let mut f = fixture();
    let board = path("main.snxpcb");
    let _ = f.app.update(f.slot.set(&board, legend()));
    assert_eq!(f.app.canvas_legend_rows(Some(&board)).len(), 1);

    let legendary = ExtensionId::new("legendary").expect("a name");
    assert!(f.app.extension_stopped(&legendary));
    assert!(f.app.canvas_legend_rows(Some(&board)).is_empty());
}

/// #4191 review: the sheet's and board's legend keeps clear of the whole
/// zoom cluster, Home as well as the pill, as `cluster_rects` places them,
/// on narrow and wide canvases; a long legend row, laid out, reaches
/// neither. A corner of the pill alone would leave the room under Home.
#[test]
fn the_legend_keeps_clear_of_home_and_the_zoom_pill() {
    use iced::{Padding, Point, Rectangle, Size};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    use crate::kit::canvas_legend::{
        CornerWidget, LegendCorners, LegendGlyph, LegendRow, canvas_legend_clear_of, legend_padding,
    };

    let scale = crate::styles::TextScale::DEFAULT;
    let corner = super::canvas_legend::zoom_cluster_corner();
    let room = |size: Size, padding: Padding| {
        Rectangle::new(
            Point::new(padding.left, padding.top),
            Size::new(
                size.width - padding.left - padding.right,
                size.height - padding.top - padding.bottom,
            ),
        )
    };
    for size in [
        Size::new(460.0, 300.0),
        Size::new(330.0, 300.0),
        Size::new(260.0, 300.0),
        Size::new(1400.0, 600.0),
    ] {
        let rects = super::overlays::zoom_cluster_rects(Rectangle::with_size(size), None);
        let given = room(size, legend_padding(size, scale, Some(corner)));
        assert!(!given.intersects(&rects.home), "{size:?}: under Home");
        assert!(!given.intersects(&rects.pill), "{size:?}: under the pill");
    }

    let size = Size::new(460.0, 300.0);
    let rects = super::overlays::zoom_cluster_rects(Rectangle::with_size(size), None);
    let pill_only = CornerWidget {
        size: rects.pill.size(),
        edge_gap: corner.edge_gap,
    };
    let narrower = room(size, legend_padding(size, scale, Some(pill_only)));
    assert!(
        narrower.intersects(&rects.home),
        "the case: Home is in the way"
    );

    let long = "Added by the layout planner, not kept yet: review before you save";
    let rows = vec![LegendRow {
        glyph: LegendGlyph::Swatch,
        text: UserText::new(long).into(),
        ink: iced::Color::BLACK,
    }];
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let corners = LegendCorners {
        bottom_right: Some(corner),
        bottom_left: None,
    };
    let legend = canvas_legend_clear_of::<()>(&tokens, scale, rows, corners);
    for text in crate::layout_probe::lay_out_texts(legend, size) {
        assert!(!text.bounds.intersects(&rects.home), "{text:?} under Home");
        assert!(
            !text.bounds.intersects(&rects.pill),
            "{text:?} under the pill"
        );
    }
}

/// #4350: the board's orientation tile, as `cluster_rects` places it for a
/// tile of a board's size, gives the legend a bottom-left corner whose room
/// starts above the tile; the legend's room meets neither the tile nor the
/// bottom-right cluster.
#[test]
fn the_legend_keeps_clear_of_the_boards_orientation_tile() {
    use iced::{Rectangle, Size};

    use crate::kit::canvas_legend::{LegendCorners, legend_padding_in};

    let scale = crate::styles::TextScale::DEFAULT;
    let tile_size = (56.0, 64.0);
    let tile = super::canvas_legend::orientation_tile_corner(tile_size).expect("a tile");
    let corners = LegendCorners {
        bottom_right: Some(super::canvas_legend::zoom_cluster_corner()),
        bottom_left: Some(tile),
    };
    for size in [Size::new(1400.0, 600.0), Size::new(460.0, 300.0)] {
        let canvas = Rectangle::with_size(size);
        let rects = super::overlays::zoom_cluster_rects(canvas, Some(tile_size));
        let placed = rects.tile.expect("the tile");
        let padding = legend_padding_in(size, scale, corners);
        let given = Rectangle::new(
            iced::Point::new(padding.left, padding.top),
            Size::new(
                size.width - padding.left - padding.right,
                size.height - padding.top - padding.bottom,
            ),
        );
        assert!(!given.intersects(&placed), "{size:?}: on the tile");
        assert!(!given.intersects(&rects.home) && !given.intersects(&rects.pill));
        let plain = crate::kit::canvas_legend::legend_padding(size, scale, None);
        let before = Rectangle::new(
            iced::Point::new(plain.left, plain.top),
            Size::new(
                size.width - plain.left - plain.right,
                size.height - plain.top - plain.bottom,
            ),
        );
        assert!(
            before.intersects(&placed),
            "the case: the tile is in the way"
        );
    }
}

#[test]
fn the_community_build_shows_no_legend() {
    let app = app_with(&[("a.snxsch", 100)]);
    assert!(app.canvas_legend_rows(Some(&path("a.snxsch"))).is_empty());
}
