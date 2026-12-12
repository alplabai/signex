//! Mockup row 194: the orientation tile's arrows and caption per view
//! state, the Home button's accent dot, the View Options eye, and the tile,
//! Home and the board's zoom pill inside the canvas with a right dock open.

use std::path::PathBuf;

use iced::{Rectangle, Size};
use signex_gfx::view_rotation::ViewRotation;
use signex_types::schematic::PageOrigin;

use super::axes::{ScreenAxes, board_caption};
use super::{ClusterRects, ViewOrientation, cluster_rects};
use crate::app::{FileMsg, Message, PcbMsg, PcbViewMsg, Signex, ViewRotationMsg};
use crate::canvas::overlay_camera_tests::{graphite_app_showing, graphite_app_with_selected_wire};
use crate::dock::PanelPosition;
use crate::layout_probe::{LaidOutText, lay_out_texts};

/// The size the headless renders lay the window out at.
const LAID_OUT: Size = Size::new(1280.0, 800.0);

/// Clockwise screen degrees of `axis` from screen right, whole, in `[0, 360)`.
fn screen_angle(axis: [f32; 2]) -> f32 {
    let degrees = axis[1].atan2(axis[0]).to_degrees().round();
    (degrees + 360.0) % 360.0
}

fn board_angles(degrees: f32, flipped: bool) -> (f32, f32) {
    let axes = ScreenAxes::of_board(ViewRotation::from_degrees(degrees).with_mirror(flipped));
    (screen_angle(axes.x), screen_angle(axes.y))
}

/// `text` without the Unicode isolation marks a message argument may carry.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
        .collect()
}

fn i18n() -> std::sync::Arc<signex_i18n::I18n> {
    signex_i18n::I18n::en_us()
}

/// Screen angles: 0 is right, 90 down, 180 left, 270 up. At 0° +X points
/// right and +Y up; each quarter turn turns both clockwise; Flip mirrors X
/// only.
#[test]
fn the_arrows_turn_with_the_view_and_flip_mirrors_x() {
    assert_eq!(board_angles(0.0, false), (0.0, 270.0));
    assert_eq!(board_angles(90.0, false), (90.0, 0.0));
    assert_eq!(board_angles(180.0, false), (180.0, 90.0));
    assert_eq!(board_angles(270.0, false), (270.0, 180.0));
    assert_eq!(board_angles(0.0, true), (180.0, 270.0));
    // Flipped, then turned: the board canvas's own transform.
    assert_eq!(board_angles(90.0, true), (270.0, 0.0));
}

/// A sheet never turns; its +Y follows the page origin the sheet counts Y
/// from.
#[test]
fn a_sheet_points_y_by_its_page_origin() {
    let up = ScreenAxes::of_sheet(PageOrigin::LowerLeft);
    assert_eq!((screen_angle(up.x), screen_angle(up.y)), (0.0, 270.0));
    let down = ScreenAxes::of_sheet(PageOrigin::UpperLeft);
    assert_eq!((screen_angle(down.x), screen_angle(down.y)), (0.0, 90.0));
}

#[test]
fn the_caption_names_the_turn_and_the_bottom_view() {
    let i18n = i18n();
    let caption =
        |degrees, flipped| board_caption(&i18n, degrees, flipped).map(|c| plain(&c.into_string()));
    assert_eq!(caption(0.0, false), None, "no caption at home");
    assert_eq!(caption(90.0, false).as_deref(), Some("90°"));
    assert_eq!(caption(0.0, true).as_deref(), Some("Bottom"));
    assert_eq!(caption(90.0, true).as_deref(), Some("Bottom · 90°"));
    assert_eq!(caption(37.25, false).as_deref(), Some("37.3°"));
    // Reads as the status bar's angle does: 359.96° shows as 0°.
    assert_eq!(caption(359.96, false), None);
}

/// The view is away exactly while it is turned or flipped; a sheet is
/// always home and has no Flip caption. The Home pill itself shows no dot.
#[test]
fn the_view_is_away_while_turned_or_flipped() {
    let i18n = i18n();
    let board = |degrees: f32, flipped: bool| ViewOrientation::Board {
        rotation: ViewRotation::from_degrees(degrees).with_mirror(flipped),
        tile_shown: true,
    };
    assert!(!board(0.0, false).away_from_home(&i18n));
    assert!(board(90.0, false).away_from_home(&i18n));
    assert!(board(0.0, true).away_from_home(&i18n));
    for origin in [PageOrigin::LowerLeft, PageOrigin::UpperLeft] {
        let sheet = ViewOrientation::Sheet { origin };
        assert!(!sheet.away_from_home(&i18n));
        assert!(sheet.caption(&i18n).is_none());
        // #3474: a sheet has a fixed origin and never turns; no tile.
        assert!(!sheet.tile_shown());
    }
}

fn holds(outer: Rectangle, inner: Rectangle) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

/// Home a small gap left of the pill on its line; the tile in the
/// bottom-left corner at the pill's inset, its bottom on the pill's
/// (#3474); all inside `canvas`.
fn assert_cluster_inside(canvas: Rectangle, rects: ClusterRects, case: &str) {
    const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
    for (name, rect) in [
        ("pill", Some(rects.pill)),
        ("home", Some(rects.home)),
        ("tile", rects.tile),
    ] {
        if let Some(rect) = rect {
            assert!(
                holds(canvas, rect),
                "{case}: {name} {rect:?} leaves {canvas:?}"
            );
        }
    }
    let (pill, home) = (rects.pill, rects.home);
    assert_eq!(home.y, pill.y, "{case}: Home is off the pill's line");
    assert!(
        (pill.x - (home.x + home.width) - SP.s).abs() < 1e-3,
        "{case}: Home gap"
    );
    if let Some(tile) = rects.tile {
        let inset = super::super::zoom_pill::EDGE_GAP;
        assert!(
            (tile.x - (canvas.x + inset)).abs() < 1e-3,
            "{case}: tile left inset"
        );
        assert!(
            (canvas.x + canvas.width - (pill.x + pill.width) - inset).abs() < 1e-3,
            "{case}: the pill's right inset is the tile's left one"
        );
        assert!(
            (tile.y + tile.height - (pill.y + pill.height)).abs() < 1e-3,
            "{case}: tile bottom"
        );
        assert!(tile.x + tile.width < home.x, "{case}: tile meets Home");
    }
}

fn assert_right_dock_open(app: &Signex) {
    let dock = &app.document_view.dock;
    assert!(dock.has_panels(PanelPosition::Right), "no right dock");
    assert!(
        !dock.is_collapsed(PanelPosition::Right),
        "right dock collapsed"
    );
}

/// The main window showing an empty board, laid out at [`LAID_OUT`].
fn board_app() -> (Signex, iced::window::Id, PathBuf) {
    let (mut app, main) = graphite_app_with_selected_wire();
    let path = PathBuf::from("/w/orientation.snxpcb");
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: path.clone(),
        title: "orientation".to_string(),
        result: Ok(Box::new(
            crate::app::handlers::document_files::save_async_tests::empty_board(),
        )),
    }));
    assert!(app.has_active_pcb());
    app.sync_pcb_canvas_from_visible_board();
    app.ui_state.window_size = (LAID_OUT.width, LAID_OUT.height);
    (app, main, path)
}

fn canvas_of(app: &Signex) -> Rectangle {
    app.canvas_bounds_sized(None, (LAID_OUT.width, LAID_OUT.height))
}

/// The canvas the cluster sits in: above a board's layer strip (#3474).
fn cluster_canvas_of(app: &Signex, main: iced::window::Id) -> Rectangle {
    let orientation = app.view_orientation(main).expect("a canvas in view");
    app.cluster_canvas(main, orientation, canvas_of(app))
}

fn rects_of(app: &Signex, main: iced::window::Id) -> ClusterRects {
    let orientation = app.view_orientation(main).expect("a canvas in view");
    let size = super::tile_size_of(orientation, &app.ui_state.i18n);
    cluster_rects(
        cluster_canvas_of(app, main),
        orientation.tile_shown().then_some(size),
    )
}

/// Caner, 2026-12-03 (#3474): on a board at rest the tile's arrows sit in
/// the card with the zoom pill's inset on all four sides, and the card is
/// where the cluster places it.
#[test]
fn the_board_tile_wraps_its_arrows_with_one_inset() {
    let (app, main, _) = board_app();
    let containers = crate::layout_probe::lay_out_containers(app.view(main), LAID_OUT);
    let insets = super::tile_glyph_insets(&containers).expect("a tile on the board");
    let inset = crate::canvas::zoom_pill::SHELL_INSET;
    for side in insets {
        assert!((side - inset).abs() <= 1.0, "{insets:?} against {inset}");
    }
    let tile = rects_of(&app, main).tile.expect("tile");
    let card = containers
        .iter()
        .find(|(id, _)| *id == iced::widget::Id::new(super::tile::TILE_ID))
        .map(|(_, b)| *b)
        .expect("the card");
    assert!(
        (card.width - tile.width).abs() < 0.5 && (card.height - tile.height).abs() < 0.5,
        "{card:?} against {tile:?}"
    );
}

/// Texts the main window lays out whose centre is inside `rect`.
fn texts_in(app: &Signex, main: iced::window::Id, rect: Rectangle) -> Vec<LaidOutText> {
    lay_out_texts(app.view(main), LAID_OUT)
        .into_iter()
        .filter(|t| rect.contains(t.bounds.center()))
        .collect()
}

/// On a turned, flipped board with a right dock open, at every dock width,
/// the tile, Home and the board's zoom pill sit inside the canvas, and the
/// layout draws the caption in the tile and Fit in the pill.
#[test]
fn the_board_cluster_stays_inside_the_canvas_with_a_right_dock() {
    let (mut app, main, _) = board_app();
    assert_right_dock_open(&app);
    let _ = app.update(Message::Pcb(PcbMsg::ViewRotation(
        ViewRotationMsg::AngleSet(90.0),
    )));
    let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::BoardFlipToggled)));
    for width in [crate::dock::MIN_SIDE_DOCK_WIDTH, 320.0, 480.0] {
        app.ui_state.right_width = width;
        let rects = rects_of(&app, main);
        let case = format!("right dock {width} px");
        assert!(rects.tile.is_some(), "{case}: no tile");
        assert_cluster_inside(cluster_canvas_of(&app, main), rects, &case);
        let tile = rects.tile.expect("tile");
        assert!(
            texts_in(&app, main, tile)
                .iter()
                .any(|t| plain(&t.text) == "Bottom · 90°"),
            "{case}: no caption in the tile"
        );
        assert!(
            texts_in(&app, main, rects.pill)
                .iter()
                .any(|t| t.text == "Fit"),
            "{case}: no board zoom pill"
        );
    }
}

/// On a sheet Home sits by the sheet's zoom pill and there is no tile: a
/// sheet has a fixed origin, no Flip and does not turn (#3474).
#[test]
fn the_sheet_cluster_has_no_tile_and_stays_inside_the_canvas() {
    let (mut app, main) = graphite_app_showing(|sheet| sheet.page.origin = PageOrigin::UpperLeft);
    app.ui_state.window_size = (LAID_OUT.width, LAID_OUT.height);
    assert_right_dock_open(&app);
    let orientation = app.view_orientation(main).expect("a sheet in view");
    assert_eq!(
        orientation,
        ViewOrientation::Sheet {
            origin: PageOrigin::UpperLeft
        }
    );
    assert!(orientation.caption(&app.ui_state.i18n).is_none());
    assert!(!orientation.tile_shown());
    let rects = rects_of(&app, main);
    assert_eq!(rects.tile, None, "a sheet shows no tile");
    assert_cluster_inside(canvas_of(&app), rects, "sheet");
}

/// A new two-layer board: its layers give the strip tabs.
fn board_with_layers_app() -> (Signex, iced::window::Id) {
    let (mut app, main) = graphite_app_with_selected_wire();
    let board = signex_types::project::SetupProfile::Standard
        .rules_on(2)
        .new_board();
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: PathBuf::from("/w/strip.snxpcb"),
        title: "strip".to_string(),
        result: Ok(Box::new(board)),
    }));
    assert!(app.has_active_pcb());
    app.sync_pcb_canvas_from_visible_board();
    app.ui_state.window_size = (LAID_OUT.width, LAID_OUT.height);
    (app, main)
}

/// #3474: on a board that shows its layer strip, the tile, Home and the
/// zoom pill sit above the strip, never over a layer tab; the tile at the
/// bottom left and the pill at the bottom right keep one inset.
#[test]
fn the_board_cluster_sits_above_the_layer_strip() {
    let (app, main) = board_with_layers_app();
    assert!(
        app.shows_pcb_layer_strip(),
        "the Strip switcher is the default"
    );
    let canvas = canvas_of(&app);
    let strip_top = canvas.y + canvas.height - crate::app::view::pcb_strip::STRIP_HEIGHT;
    let above = cluster_canvas_of(&app, main);
    assert!(
        (above.y + above.height - strip_top).abs() < 1e-3,
        "{above:?}"
    );
    let rects = rects_of(&app, main);
    assert!(rects.tile.is_some(), "no tile");
    assert_cluster_inside(above, rects, "above the strip");
    for rect in [Some(rects.pill), Some(rects.home), rects.tile]
        .into_iter()
        .flatten()
    {
        assert!(rect.y + rect.height <= strip_top, "{rect:?} over the strip");
    }
    assert!(
        texts_in(&app, main, rects.pill)
            .iter()
            .any(|t| t.text == "Fit"),
        "no board zoom pill"
    );
}

/// #3519: a toast on a board sits above the layer strip, as the cluster
/// does: the card ends its edge gap above the strip, its link inside it.
#[test]
fn a_toast_on_a_board_sits_above_the_layer_strip() {
    use crate::app::ProjectId;
    use crate::app::toast::ToastOpens;
    use signex_i18n::{Translatable, ids};
    let (mut app, main) = board_with_layers_app();
    app.ui_state.toasts.push_link(
        Translatable::new(ids::OVERLAY_TOAST_CHANGE_TIP),
        ToastOpens::ProjectRules(ProjectId::test_id(7)),
    );
    let canvas = canvas_of(&app);
    let strip_top = canvas.y + canvas.height - crate::app::view::pcb_strip::STRIP_HEIGHT;
    let area = app.toast_canvas(main, LAID_OUT);
    assert!((area.y + area.height - strip_top).abs() < 1e-3, "{area:?}");
    let texts = lay_out_texts(app.view(main), LAID_OUT);
    let link = texts
        .iter()
        .find(|t| plain(&t.text) == "Change…")
        .expect("the toast's link");
    // The toasts' edge gap (`toasts::EDGE_GAP`) above the strip.
    let gap = 14.0;
    assert!(
        link.bounds.y + link.bounds.height <= strip_top - gap,
        "{:?} reaches into the strip's {strip_top}",
        link.bounds
    );
}

/// #3847: the New PCB message, which wraps, keeps its Change… link inside
/// its card, and the card keeps clear of Home, the zoom pill and a board's
/// tile, on a sheet and on a board, down to a narrow window.
#[test]
fn a_long_toast_keeps_its_link_inside_and_clear_of_the_corner_cluster() {
    use crate::app::ProjectId;
    use crate::app::toast::ToastOpens;
    use signex_i18n::{Translatable, ids};
    let sheet = graphite_app_with_selected_wire();
    let board = board_with_layers_app();
    for (name, (mut app, main)) in [("sheet", sheet), ("board", board)] {
        app.ui_state.toasts.push_link(
            Translatable::new(ids::NEW_PCB_CREATED_FROM_SETUP)
                .arg("board", "Signex Test.snxpcb")
                .arg(
                    "setup",
                    "HDI · 8 layers · 0.075 mm clearance · 0.075 mm tracks",
                ),
            ToastOpens::ProjectRules(ProjectId::test_id(7)),
        );
        for width in [1280.0, 1000.0, 820.0] {
            let window = Size::new(width, LAID_OUT.height);
            app.ui_state.window_size = (window.width, window.height);
            let at = format!("{name} at {width}");
            // The rule that placed it: beside the cluster on a wide canvas,
            // lifted above it on a narrow one.
            let canvas = app.toast_canvas(main, window);
            let (_, lift) = app.toast_place(main, canvas);
            if width > 1200.0 {
                assert!(lift.abs() < f32::EPSILON, "{at}: beside the cluster");
            } else if width < 900.0 {
                assert!(lift > 0.0, "{at}: lifted above the cluster");
            }
            let containers = crate::layout_probe::lay_out_containers(app.view(main), window);
            let toast = app.ui_state.toasts.shown().first().map(|t| t.id);
            let card_id = super::super::toasts::toast_card_id(toast.expect("a toast"));
            let card = containers
                .iter()
                .find(|(id, _)| *id == card_id)
                .map(|(_, b)| *b)
                .unwrap_or_else(|| panic!("{at}: no toast card"));
            let texts = lay_out_texts(app.view(main), window);
            let link = texts
                .iter()
                .find(|t| plain(&t.text) == "Change…")
                .unwrap_or_else(|| panic!("{at}: no link"))
                .bounds;
            let inside = link.x >= card.x
                && link.y >= card.y
                && link.x + link.width <= card.x + card.width
                && link.y + link.height <= card.y + card.height;
            assert!(inside, "{at}: link {link:?} outside the card {card:?}");

            let orientation = app.view_orientation(main).expect("a canvas in view");
            let canvas = app.canvas_bounds_sized(None, (window.width, window.height));
            let canvas = app.cluster_canvas(main, orientation, canvas);
            let tile = orientation
                .tile_shown()
                .then(|| super::tile_size_of(orientation, &app.ui_state.i18n));
            let rects = cluster_rects(canvas, tile);
            for (part, rect) in [
                ("pill", Some(rects.pill)),
                ("home", Some(rects.home)),
                ("tile", rects.tile),
            ] {
                if let Some(rect) = rect {
                    assert!(
                        card.intersection(&rect).is_none(),
                        "{at}: the card {card:?} covers the {part} {rect:?}"
                    );
                }
            }
        }
    }
}

/// The layer strip is cut off the canvas only where it shows.
#[test]
fn a_canvas_without_the_strip_keeps_its_height() {
    let canvas = Rectangle::new(iced::Point::new(10.0, 20.0), Size::new(400.0, 300.0));
    let above = super::above_layer_strip(canvas);
    assert_eq!(
        above.height,
        300.0 - crate::app::view::pcb_strip::STRIP_HEIGHT
    );
    assert_eq!((above.x, above.y, above.width), (10.0, 20.0, 400.0));
    let (app, main, _) = board_app();
    // An empty board declares no layers: no strip, the whole canvas.
    assert_eq!(cluster_canvas_of(&app, main), canvas_of(&app));
}

/// The View Options eye hides the tile and keeps Home and the pill; the
/// choice is kept in the board's view (`PcbLayerView`) and in the panel.
#[test]
fn the_view_options_eye_hides_the_tile_and_is_kept_with_the_board_view() {
    let (mut app, main, path) = board_app();
    assert!(rects_of(&app, main).tile.is_some());
    let _ = app.update(Message::Pcb(PcbMsg::View(
        PcbViewMsg::OrientationTileVisibilityToggled,
    )));
    assert!(!app.pcb_layer_view(&path).orientation_tile_visible());
    assert!(
        !app.document_view
            .panel_ctx
            .pcb_layers
            .orientation_tile_visible
    );
    let rects = rects_of(&app, main);
    assert_eq!(rects.tile, None, "the eye did not hide the tile");
    assert_cluster_inside(canvas_of(&app), rects, "tile hidden");
    let _ = app.update(Message::Pcb(PcbMsg::View(
        PcbViewMsg::OrientationTileVisibilityToggled,
    )));
    assert!(
        rects_of(&app, main).tile.is_some(),
        "the eye did not show it again"
    );
}

/// No tile in another window: the cluster is the main window's.
#[test]
fn only_the_main_window_shows_the_tile() {
    let (app, _, _) = board_app();
    assert!(app.view_orientation(iced::window::Id::unique()).is_none());
}
