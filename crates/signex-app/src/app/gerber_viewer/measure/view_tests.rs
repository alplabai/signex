//! Measure on the laid-out tab and the board view (#3310, mockup row
//! 193c): the measure bar, the Measurements list, units following the
//! toolbar, and the mouse on the board (click, live move, right-click).

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::canvas;
use iced::{Color, Point, Rectangle, Size, mouse};
use signex_gerber::{assemble, read_file};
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
        "Snap to centres and edges",
        "Clear all",
        "Done",
        "Measurements",
        "M1 · Point to point",
        "10.000 mm",
        "Kept in this tab only. Nothing is written to a file.",
        "M1 details",
        "Copy",
        "dX",
        "Angle",
    ] {
        assert!(shows(&app, text), "{text}: {:?}", shown(&app));
    }
    // The readout corner over the board, for the selected result: its dX
    // and Angle sit on the board, left of the list whose details card holds
    // them too (#3519).
    let laid = crate::layout_probe::lay_out_texts(app.view_gerber_viewer_tab(), TAB);
    for key in ["dX", "Angle"] {
        let on_board = laid
            .iter()
            .any(|t| t.text == key && t.bounds.x < TAB.width / 2.0);
        assert!(on_board, "{key} in the readout corner: {laid:?}");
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
    // Each pinned label names its result: "M1 393.7 mil".
    assert_eq!(
        notes(i18n, viewer.unit, open).pinned,
        vec!["M1 393.7 mil".to_string()]
    );
    assert_eq!(
        notes(i18n, LengthUnit::Mm, open).pinned,
        vec!["M1 10.000 mm".to_string()]
    );
}

#[test]
fn the_readout_reads_the_selected_result_then_the_live_one() {
    let mut open = measuring();
    let i18n = I18n::en_us_ref();
    assert_eq!(super::facts::readout(i18n, LengthUnit::Mm, &open), None);
    for (x, y) in [(0.0, 0.0), (10.0, 0.0)] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, y),
            tolerance: TOLERANCE,
        });
    }
    let selected = super::facts::readout(i18n, LengthUnit::Mm, &open).expect("M1");
    assert_eq!(selected.value, "10.000 mm");
    assert_eq!(selected.tag, "M1");
    assert!(
        selected.ends.starts_with("C1-1 centre → "),
        "{}",
        selected.ends
    );
    let names: Vec<_> = selected.facts.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        vec![
            signex_i18n::ids::GERBER_MEASURE_FACT_DX,
            signex_i18n::ids::GERBER_MEASURE_FACT_DY,
            signex_i18n::ids::GERBER_MEASURE_FACT_ANGLE,
        ]
    );
    // A first point placed and the pointer moved: the live one wins.
    open.measure_update(MeasureMsg::Clicked {
        at: mm(0.0, 0.0),
        tolerance: TOLERANCE,
    });
    open.measure_update(MeasureMsg::Moved {
        at: mm(1.7, 0.0),
        tolerance: TOLERANCE,
    });
    let live = super::facts::readout(i18n, LengthUnit::Mm, &open).expect("live");
    assert_eq!(
        (live.tag.as_str(), live.value.as_str()),
        ("Live", "1.700 mm")
    );
    assert_eq!(live.ends, "C1-1 centre → C2-1 centre");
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
    assert_eq!(pinned, vec!["M1 gap 0.700 mm".to_string()]);
    let item = open.measure.items[0];
    // The list row: its head, the two objects by pin, and the gap.
    assert_eq!(
        super::facts::row_head(i18n, 0, &item),
        "M1 · Object to object"
    );
    assert_eq!(super::facts::row_ends(i18n, &open, &item), "C1-1 ↔ C2-1");
    assert_eq!(
        super::facts::row_value(i18n, LengthUnit::Mm, &item),
        "gap 0.700 mm"
    );
    let copied = super::facts::copy_text(i18n, LengthUnit::Mm, &open).expect("selected");
    assert!(copied.contains("Edge to edge: 0.700 mm"), "{copied}");
    assert!(copied.contains("Centre to centre: 1.700 mm"), "{copied}");
}

/// The ruler, the name and the M key cap on the toolbar button (mockup row
/// 193c): the cap sits on the button's line, after its name.
#[test]
fn the_measure_button_carries_its_m_key_cap() {
    let app = app_measuring();
    let laid = crate::layout_probe::lay_out_texts(app.view_gerber_viewer_tab(), TAB);
    let name = laid
        .iter()
        .find(|text| text.text == "Measure")
        .expect("the button's name");
    let cap = laid
        .iter()
        .find(|text| text.text == "M" && text.bounds.x > name.bounds.x)
        .expect("the M key cap after the name");
    let (name_mid, cap_mid) = (name.bounds.center_y(), cap.bounds.center_y());
    assert!(
        (name_mid - cap_mid).abs() < name.bounds.height,
        "{name:?} {cap:?}"
    );
}

/// #3519: a row's trash removes that row while the Delete key removes the
/// selected one, so the trash's tip names no key.
#[test]
fn the_row_trash_tip_names_no_key() {
    let tip = signex_i18n::t!(
        I18n::en_us_ref(),
        signex_i18n::ids::GERBER_MEASURE_REMOVE_TIP
    )
    .into_string();
    assert_eq!(tip, "Remove this measurement");
    assert!(!tip.contains("Delete"), "{tip}");
}

/// A drill hit carries no pin: a point snapped to it reads the pin of the
/// copper pad it is drilled through, not "Hole".
#[test]
fn a_point_on_a_drill_hit_under_a_pinned_pad_reads_the_pin() {
    let copper = "%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,Copper,L1,Top*%\n\
                  %ADD10C,1.600000*%\nD10*\n%TO.P,J1,1*%\nX0Y0D03*\n%TD*%\nM02*\n";
    let drill = "M48\n; #@! TF.FileFunction,Plated,1,2,PTH\nFMAT,2\nMETRIC\nT1C0.800\n%\n\
                 G90\nG05\nT1\nX0.0Y0.0\nT0\nM30\n";
    let package = assemble(vec![
        read_file("h-L1.gbr", copper.as_bytes()),
        read_file("h-PTH.drl", drill.as_bytes()),
    ]);
    let mut open = OpenPackage::new(Arc::new(package), vec![PathBuf::from("/fab/h")]);
    open.measure.active = true;
    // The pad hidden, so the click can only snap to the hole.
    let copper_layer = open.layer_of_file("h-L1.gbr").expect("the copper layer");
    open.toggle_visible(copper_layer);
    for (x, y) in [(0.02, 0.01), (3.0, 0.0)] {
        open.measure_update(MeasureMsg::Clicked {
            at: mm(x, y),
            tolerance: TOLERANCE,
        });
    }
    let i18n = I18n::en_us_ref();
    let readout = super::facts::readout(i18n, LengthUnit::Mm, &open).expect("M1");
    assert!(
        readout.ends.starts_with("J1-1 centre → "),
        "{}",
        readout.ends
    );
    assert!(!readout.ends.contains("Hole"), "{}", readout.ends);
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
        compare_notes: crate::app::gerber_viewer::compare::Notes::default(),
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
