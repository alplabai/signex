//! Measure on the laid-out tab and the board view (#3310, mockup row
//! 193c): the measure bar, the Measurements list, units following the
//! toolbar, and the mouse on the board (click, live move, right-click).

use std::path::PathBuf;

use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size, mouse};
use signex_i18n::I18n;

use super::tests::{TOLERANCE, measuring, mm, package};
use super::{MeasureMode, MeasureMsg, Notes, notes};
use crate::app::Signex;
use crate::app::gerber_viewer::canvas::{BoardFit, BoardView, Gesture};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit, OpenPackage};

/// The size the mockup shows the tab at.
const TAB: Size = Size::new(1200.0, 760.0);
/// The board view's size.
const BOARD: Size = Size::new(800.0, 600.0);

fn app_measuring() -> Signex {
    let (mut app, _task) = Signex::new();
    app.open_gerber_viewer_tab();
    let mut open = OpenPackage::new(package(), vec![PathBuf::from("/fab/m")]);
    open.measure.active = true;
    for (x, y) in [(0.0, 0.0), (10.0, 0.0)] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, y),
            tolerance: TOLERANCE,
        });
    }
    app.document_view.gerber_viewer.open = Some(open);
    app
}

fn shown(app: &Signex) -> Vec<String> {
    crate::layout_probe::lay_out_texts(app.view_gerber_viewer_tab(), TAB)
        .into_iter()
        .map(|laid| laid.text)
        .collect()
}

fn shows(app: &Signex, text: &str) -> bool {
    shown(app).iter().any(|laid| laid.contains(text))
}

fn open_mut(app: &mut Signex) -> &mut OpenPackage {
    app.document_view
        .gerber_viewer
        .open
        .as_mut()
        .expect("a package")
}

#[test]
fn the_measure_bar_and_the_measurements_list_show_while_measuring() {
    let mut app = app_measuring();
    for text in [
        "Point to point",
        "Object to object",
        "Snap",
        "Clear all",
        "Done",
        "Measurements",
        "M1",
        "10.000 mm",
        "Copy",
        "Delete",
    ] {
        assert!(shows(&app, text), "{text}: {:?}", shown(&app));
    }
    // Both ends with their X and Y, for the selected result.
    assert!(shows(&app, "X 0.000"), "{:?}", shown(&app));
    assert!(shows(&app, "X 10.000"));
    // Done takes the bar and the list away; Properties comes back.
    open_mut(&mut app).measure_update(MeasureMsg::DonePressed);
    assert!(!shows(&app, "Measurements"));
    assert!(!shows(&app, "Clear all"));
}

#[test]
fn the_hint_follows_the_mode_and_the_first_click() {
    let mut app = app_measuring();
    assert!(shows(&app, "Click the first point."));
    open_mut(&mut app).measure_update(MeasureMsg::Clicked {
        at: mm(0.0, 5.0),
        tolerance: TOLERANCE,
    });
    assert!(shows(&app, "Click the second point"));
    open_mut(&mut app).measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    assert!(shows(&app, "Planes cannot be picked"), "{:?}", shown(&app));
}

#[test]
fn the_toolbar_has_a_measure_button_with_or_without_files() {
    let app = app_measuring();
    assert!(shows(&app, "Measure"));
    let (mut empty, _task) = Signex::new();
    empty.open_gerber_viewer_tab();
    // Greyed with nothing open: the button is there, and Measure is not on.
    assert!(shows(&empty, "Measure"));
    assert!(!shows(&empty, "Measurements"));
}

#[test]
fn lengths_follow_the_toolbar_unit() {
    let mut app = app_measuring();
    assert!(shows(&app, "10.000 mm"));
    app.document_view.gerber_viewer.unit = LengthUnit::Mil;
    // 10 mm is 393.7 mil, printed with one decimal.
    assert!(shows(&app, "393.7 mil"), "{:?}", shown(&app));
    assert!(!shows(&app, "10.000 mm"));
    let viewer = &app.document_view.gerber_viewer;
    let open = viewer.open.as_ref().expect("a package");
    let i18n = I18n::en_us_ref();
    assert_eq!(
        notes(i18n, viewer.unit, open).pinned,
        vec!["393.7 mil".to_string()]
    );
    assert_eq!(
        notes(i18n, LengthUnit::Mm, open).pinned,
        vec!["10.000 mm".to_string()]
    );
}

#[test]
fn an_object_pair_is_labelled_with_its_gap_and_listed_by_pin() {
    let mut open = measuring();
    open.measure_update(MeasureMsg::ModePicked(MeasureMode::ObjectToObject));
    for x in [0.1, 1.7] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, 0.1),
            tolerance: TOLERANCE,
        });
    }
    let i18n = I18n::en_us_ref();
    let pinned = notes(i18n, LengthUnit::Mm, &open).pinned;
    assert_eq!(pinned, vec!["gap 0.700 mm".to_string()]);
    let item = open.measure.items[0];
    let summary = super::facts::row_summary(i18n, LengthUnit::Mm, &open, &item);
    assert_eq!(summary, "C1-1 ↔ C2-1 · gap 0.700 mm");
    let copied = super::facts::copy_text(i18n, LengthUnit::Mm, &open).expect("selected");
    assert!(copied.contains("Edge to edge: 0.700 mm"), "{copied}");
    assert!(copied.contains("Centre to centre: 1.700 mm"), "{copied}");
}

/// The board view over `open`.
fn board(open: &OpenPackage) -> BoardView<'_> {
    BoardView {
        open,
        background: Color::BLACK,
        accent: Color::WHITE,
        slop: 5.0,
        line: 20.0,
        dash: [3.0, 2.0],
        notes: Notes::default(),
    }
}

/// The pixel of the file point `(x, y)` mm on the board view.
fn pixel(open: &OpenPackage, x: f64, y: f64) -> Point {
    let bounds = open.bounds().expect("a board");
    BoardFit::of(bounds, open.camera, BOARD, false).to_screen(mm(x, y))
}

/// The message the board publishes for `event` with the pointer at `at`.
fn publishes(
    view: &BoardView<'_>,
    gesture: &mut Gesture,
    event: mouse::Event,
    at: Point,
) -> Option<GerberViewerMsg> {
    let bounds = Rectangle::new(Point::ORIGIN, BOARD);
    let cursor = mouse::Cursor::Available(at);
    let event = canvas::Event::Mouse(event);
    canvas::Program::update(view, gesture, &event, bounds, cursor)
        .and_then(|action| action.into_inner().0)
}

/// A left click at `at`: press, then release in place.
fn click(view: &BoardView<'_>, gesture: &mut Gesture, at: Point) -> Option<GerberViewerMsg> {
    let down = mouse::Event::ButtonPressed(mouse::Button::Left);
    let _ = publishes(view, gesture, down, at);
    publishes(
        view,
        gesture,
        mouse::Event::ButtonReleased(mouse::Button::Left),
        at,
    )
}

#[test]
fn a_click_on_the_board_measures_while_measure_is_on_and_selects_when_off() {
    let mut open = measuring();
    let at = pixel(&open, 10.0, 0.0);
    let mut gesture = Gesture::default();
    let Some(GerberViewerMsg::Measure(MeasureMsg::Clicked { at: landed, .. })) =
        click(&board(&open), &mut gesture, at)
    else {
        panic!("a click measures while Measure is on");
    };
    assert!((landed.x - 10_000_000).abs() < 100_000, "{landed:?}");
    open.measure.active = false;
    assert!(matches!(
        click(&board(&open), &mut gesture, at),
        Some(GerberViewerMsg::BoardClicked { .. })
    ));
}

#[test]
fn moves_publish_only_after_a_first_point_and_right_click_cancels_it() {
    let mut open = measuring();
    let at = pixel(&open, 3.0, 3.0);
    let mut gesture = Gesture::default();
    let moved = mouse::Event::CursorMoved { position: at };
    let right = mouse::Event::ButtonPressed(mouse::Button::Right);
    let view = board(&open);
    assert!(publishes(&view, &mut gesture, moved, at).is_none());
    assert!(publishes(&view, &mut gesture, right, at).is_none());
    open.measure_update(MeasureMsg::Clicked {
        at: mm(0.0, 0.0),
        tolerance: TOLERANCE,
    });
    let view = board(&open);
    assert!(matches!(
        publishes(&view, &mut gesture, moved, at),
        Some(GerberViewerMsg::Measure(MeasureMsg::Moved { .. }))
    ));
    assert!(matches!(
        publishes(&view, &mut gesture, right, at),
        Some(GerberViewerMsg::Measure(MeasureMsg::Cancelled))
    ));
}
