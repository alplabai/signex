use iced::time::{Duration, Instant};
use iced::{Point, Rectangle, Size};
use iced_debug::timing::{Input, Moment, Stage};

use super::check::{Facts, Picture, Shown, checks};
use super::log::Sent;
use super::report::{csv_text, recorded_rows, rows, table_text};
use super::script::{Action, Targets, script};
use super::{ENV_DOCUMENT, ENV_RECORD, InputBenchConfig, SAMPLE, Source};

const HANDLED: Moment = Moment::Handled { redraws: true };

/// A step named `name` at `at` ms.
fn sent(begin: Instant, at: u64, name: &'static str, action: Action, settles: bool) -> Sent {
    Sent {
        at: begin + Duration::from_millis(at),
        name: Some(name),
        action,
        settles,
    }
}

fn log(begin: Instant, moments: &[(u64, Moment)]) -> Vec<(Instant, Moment)> {
    let at = |ms: &u64| begin + Duration::from_millis(*ms);
    moments
        .iter()
        .map(|(ms, moment)| (at(ms), *moment))
        .collect()
}

#[test]
fn a_press_counts_until_the_first_frame_that_has_it() {
    let begin = Instant::now();
    let sent = [
        sent(begin, 10, "press", Action::Press, true),
        sent(begin, 200, "press", Action::Press, true),
    ];
    let worked = |stage, ms| Moment::Worked(stage, Duration::from_millis(ms));
    let log = log(
        begin,
        &[
            (12, Moment::Arrived(Input::Pressed)),
            // Drawn before the press was handled.
            (14, Moment::Presented),
            (20, worked(Stage::Update, 5)),
            (21, HANDLED),
            (22, worked(Stage::Layout, 1)),
            (23, worked(Stage::Draw, 1)),
            (30, worked(Stage::Present, 8)),
            (30, Moment::Presented),
            (31, worked(Stage::Draw, 1)),
            (60, worked(Stage::Present, 8)),
            (60, Moment::Presented),
            // The second one changes nothing on the screen.
            (203, Moment::Arrived(Input::Pressed)),
            (204, Moment::Handled { redraws: false }),
        ],
    );
    let rows = rows(&sent, &log);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].unseen, 1);
    let [shown] = &rows[0].shown[..] else {
        panic!("{rows:?}");
    };
    assert_eq!((shown.first, shown.last), (20.0, 50.0));
    assert_eq!(shown.stages[0], 5.0, "update");
    assert_eq!(shown.stages[5], 8.0, "the second frame is not the first's");
    assert_eq!(rows[0].runs, [0, 1, 2], "over both steps");
}

/// The system sends one move for several, and one frame shows several.
#[test]
fn a_newer_move_stands_for_the_older_ones() {
    let begin = Instant::now();
    let to = |x: f32| Action::Move(Point::new(x, 5.0));
    let moves: Vec<_> = (0..4)
        .map(|n| sent(begin, n, "move", to(n as f32 * 4.0), false))
        .collect();
    let log = log(
        begin,
        &[
            (2, Moment::Arrived(Input::Moved(Point::new(4.9, 5.0)))),
            (3, HANDLED),
            (6, Moment::Arrived(Input::Moved(Point::new(12.0, 5.0)))),
            (10, Moment::Presented),
            (11, HANDLED),
            (19, Moment::Presented),
        ],
    );
    let rows = rows(&moves, &log);
    let first: Vec<_> = rows[0].shown.iter().map(|shown| shown.first).collect();
    assert_eq!(first, [10.0, 9.0, 17.0, 16.0]);
    assert_eq!(rows[0].frames, Some((2, 0.019)));
}

/// A pointer that somebody else moves is no step of ours.
#[test]
fn a_move_to_another_place_is_not_counted() {
    let begin = Instant::now();
    let to = Action::Move(Point::new(50.0, 50.0));
    let sent = [sent(begin, 0, "move", to, true)];
    let log = log(
        begin,
        &[
            (2, Moment::Arrived(Input::Moved(Point::new(300.0, 5.0)))),
            (3, HANDLED),
            (6, Moment::Presented),
        ],
    );
    let rows = rows(&sent, &log);
    assert_eq!((rows[0].shown.len(), rows[0].unseen), (0, 1));
}

#[test]
fn the_table_has_a_line_for_each_action() {
    let begin = Instant::now();
    let steps: Vec<_> = (0..20)
        .map(|n| sent(begin, n * 200, "press", Action::Press, true))
        .collect();
    let mut moments = Vec::new();
    for n in 0..20 {
        moments.push((n * 200 + 1, Moment::Arrived(Input::Pressed)));
        moments.push((n * 200 + 1, HANDLED));
        moments.push((n * 200 + 10 + n * 2, Moment::Presented));
    }
    let rows = rows(&steps, &log(begin, &moments));
    let text = table_text("here", &rows, true);
    // Of 10, 12, ... 48 ms; 34 and above are over two frames at 60 Hz.
    assert!(
        text.contains(
            "| press | 20 | 0 | 20 | 28.0 | 46.0 | 48.0 | 8 | 28.0 | | 0.00, 0.00, 0.00 |"
        ),
        "{text}"
    );
    assert_eq!(csv_text(&rows).lines().count(), 21);
}

/// A step is found again by its place, so the ones near it in time must not
/// be near it on the screen.
#[test]
fn moves_that_follow_each_other_are_apart() {
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle {
            x: 300.0,
            y: 80.0,
            width: 900.0,
            height: 700.0,
        },
        part: Some(Point::new(700.0, 400.0)),
        drags: true,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let steps = script(&targets);
    let moves: Vec<_> = steps
        .iter()
        .filter_map(|step| match step.action {
            Action::Move(to) if !step.settles() => Some((step.name, to)),
            _ => None,
        })
        .collect();
    assert!(moves.len() > 3000, "{}", moves.len());
    for (at, (name, to)) in moves.iter().enumerate() {
        for (other, next) in moves[at + 1..].iter().take(90) {
            let apart = to.distance(*next);
            assert!(other != name || apart > 3.0, "{name:?}: {apart}");
        }
    }
    let held = steps.iter().fold(0, |held, step| match step.action {
        Action::Press => held + 1,
        Action::Release => held - 1,
        _ => held,
    });
    assert_eq!(held, 0, "every press is released");
}

/// What a person does, told apart by the buttons. What changes nothing on the
/// screen is counted, and the next frame is not taken for its own.
#[test]
fn a_persons_use_is_sorted_by_kind() {
    let begin = Instant::now();
    let moved = |x: f32| Moment::Arrived(Input::Moved(Point::new(x, 5.0)));
    let rows = recorded_rows(&log(
        begin,
        &[
            (0, moved(1.0)),
            (1, Moment::Handled { redraws: false }),
            (100, moved(2.0)),
            (101, HANDLED),
            (105, Moment::Presented),
            (200, Moment::Arrived(Input::Pressed)),
            (201, moved(3.0)),
            (202, HANDLED),
            (220, Moment::Presented),
            (300, Moment::Arrived(Input::Released)),
            (301, Moment::Arrived(Input::Scrolled)),
            (302, HANDLED),
            (307, Moment::Presented),
        ],
    ));
    let first = |row: &super::Row| {
        row.shown
            .iter()
            .map(|shown| shown.first)
            .collect::<Vec<_>>()
    };
    let told: Vec<_> = rows
        .iter()
        .map(|row| (row.name, row.unseen, first(row)))
        .collect();
    assert_eq!(
        told,
        [
            ("move", 1, vec![5.0]),
            ("press", 0, vec![20.0]),
            ("drag", 0, vec![19.0]),
            ("release", 0, vec![7.0]),
            ("scroll", 0, vec![6.0]),
        ]
    );
}

/// 10 x 10 pixels, black but for those of `marks`.
fn picture(marks: &[(usize, usize)]) -> Picture {
    let mut pixels = vec![0; 400];
    for (x, y) in marks {
        pixels[(y * 10 + x) * 4] = 255;
    }
    Picture {
        width: 10,
        height: 10,
        pixels,
    }
}

#[test]
fn a_difference_is_found_where_it_is() {
    let (none, some) = (picture(&[]), picture(&[(2, 3), (4, 8)]));
    let part = |x, y| {
        let corner = Point::new(x, y);
        Some(Rectangle::new(corner, Size::new(2.0, 2.0)))
    };
    assert_eq!(none.difference(&picture(&[]), None), None);
    let all = Rectangle {
        x: 2,
        y: 3,
        width: 3,
        height: 6,
    };
    assert_eq!(none.difference(&some, None), Some(all));
    assert_eq!(none.difference(&some, part(6.0, 0.0)), None);
    assert!(none.difference(&some, part(1.0, 2.0)).is_some());
    // The fourth byte has no meaning, and a step or two of a colour is none.
    let mut other = picture(&[]);
    other.pixels[3] = 9;
    other.pixels[4] = 2;
    assert_eq!(none.difference(&other, None), None);
    other.pixels[4] = 3;
    assert!(none.difference(&other, None).is_some());
}

/// A window that takes no mouse has to stop the run at each of them.
#[test]
fn an_action_that_does_nothing_is_noticed() {
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: Some([Point::new(80.0, 790.0), Point::new(30.0, 790.0)]),
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: Some(Point::new(700.0, 400.0)),
        drags: true,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let dead = Facts {
        cursor: (0.0, 210.0),
        selected: false,
        zoom: 81.0,
        part: None,
    };
    let shown = Shown {
        before: picture(&[]),
        after: picture(&[]),
        scale: 1.0,
    };
    let checks = checks(&targets);
    let passes: Vec<_> = checks
        .iter()
        .filter(|check| check.failure(&dead, &dead, &shown).is_none())
        .map(|check| check.name)
        .collect();
    // Nothing was selected before it either; "select a part" stands for it.
    // The checks judged by the screen afterwards pass here: the comparison
    // with a fresh drawing that follows them stops a dead window instead.
    assert_eq!(
        passes,
        ["deselect", "small marquee", "move back", "deselect again"]
    );
    // A pad picked in place of the part says so.
    for name in ["select a part", "drop it"] {
        let check = checks.iter().find(|check| check.name == name);
        let why = check.and_then(|check| check.failure(&dead, &dead, &shown));
        assert!(
            why.is_some_and(|why| why.contains("picked the wrong thing")),
            "{name}"
        );
    }
    let held = checks
        .iter()
        .flat_map(|check| &check.steps)
        .fold(0, |held, step| match step.action {
            Action::Press => held + 1,
            Action::Release => held - 1,
            _ => held,
        });
    assert_eq!(held, 0, "every press is released");
}

#[test]
fn the_environment_turns_it_on() {
    let here = tempfile::tempdir().expect("a folder");
    std::fs::write(here.path().join("a.snxsch"), "x").expect("a file");
    let config = |key: &'static str, value: &'static str| {
        InputBenchConfig::from_vars(|asked| (asked == key).then(|| value.into()), here.path())
    };
    let source = |key, value| config(key, value).expect("on").map(|config| config.source);
    assert_eq!(config(ENV_DOCUMENT, ""), None);
    assert_eq!(source(ENV_DOCUMENT, SAMPLE), Ok(Source::Sample));
    let document = here.path().join("a.snxsch");
    assert_eq!(
        source(ENV_DOCUMENT, "a.snxsch"),
        Ok(Source::Document(document))
    );
    // The name is not repeated: the output may go into an issue.
    let missing = source(ENV_DOCUMENT, "secret.snxsch").expect_err("no file");
    assert!(!missing.contains("secret"), "{missing}");
    let minute = Source::Person(Duration::from_secs(60));
    assert_eq!(source(ENV_RECORD, "60"), Ok(minute));
    for odd in ["0", "x", "1.5", "99999"] {
        assert!(source(ENV_RECORD, odd).is_err(), "{odd}");
    }
}

/// A stream of fast steps checks the window every 50 ms, not at each step;
/// after a rest it always checks.
#[test]
fn a_stream_checks_the_window_now_and_then() {
    let start = std::time::Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    assert!(super::check_due(false, None, start), "the first step");
    assert!(!super::check_due(false, Some(start), after(1)));
    assert!(!super::check_due(false, Some(start), after(49)));
    assert!(super::check_due(false, Some(start), after(50)));
    assert!(
        super::check_due(true, Some(start), after(1)),
        "after a rest"
    );
}

/// In an editor or the 3D view the app tells no zoom: a window that takes no
/// mouse still stops the run, at every check that changes the picture.
#[test]
fn a_dead_3d_view_is_noticed() {
    let canvas = Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0));
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas,
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: false,
        orbit: Some(canvas.center()),
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let moving = Facts {
        cursor: (0.0, 210.0),
        selected: false,
        zoom: 81.0,
        part: None,
    };
    let zoomed = Facts {
        cursor: (5.0, 1.0),
        zoom: 90.0,
        ..moving
    };
    let shown = Shown {
        before: picture(&[]),
        after: picture(&[]),
        scale: 1.0,
    };
    let checks = checks(&targets);
    let passes: Vec<_> = checks
        .iter()
        .filter(|check| check.failure(&moving, &zoomed, &shown).is_none())
        .map(|check| check.name)
        .collect();
    // Facts that change do not count where the app tells nothing.
    assert_eq!(passes, ["move on the canvas"]);
    let steps = script(&targets);
    for row in [
        "orbit",
        "orbit, fast mouse",
        "canvas: press",
        "canvas: release",
    ] {
        assert!(steps.iter().any(|step| step.name == Some(row)), "{row}");
    }
    assert!(!steps.iter().any(|step| step.name == Some("select: press")));
}

/// The library has no zoom: no wheel row and no wheel check there.
#[test]
fn without_a_zoom_the_wheel_is_left_out() {
    let canvas = Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0));
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas,
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: false,
        orbit: None,
        wheels: false,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    assert!(
        !script(&targets)
            .iter()
            .any(|step| matches!(step.action, Action::Scroll { .. }))
    );
    assert!(
        !checks(&targets)
            .iter()
            .any(|check| check.name.starts_with("wheel"))
    );
}

/// With the part kept selected, a click on it comes before the moves.
#[test]
fn the_moves_can_run_with_the_part_selected() {
    let part = Point::new(700.0, 400.0);
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: Some(part),
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: true,
        dock_edge: None,
        tabs: None,
    };
    let steps = script(&targets);
    let first_move = steps
        .iter()
        .position(|step| step.name == Some("move on the canvas"))
        .expect("moves");
    let before = &steps[..first_move];
    let last_press = before
        .iter()
        .rposition(|step| step.action == Action::Press)
        .expect("a press");
    assert!(
        matches!(before[last_press - 1].action, Action::Move(at) if at == part),
        "the last click before the moves is on the part"
    );
}

/// A sheet or a board is panned with the right button and zoomed all the way
/// out; every right press is let go of again. An editor gets neither.
#[test]
fn a_sheet_or_board_is_panned_and_zoomed_out() {
    let make = |knows_view| Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let steps = script(&make(true));
    let named = |row: &str| steps.iter().filter(|step| step.name == Some(row)).count();
    assert_eq!(named("pan"), 120);
    assert_eq!(named("pan, fast mouse"), 1500);
    assert_eq!(named("zoom out"), 25);
    assert_eq!(named("move, zoomed out"), 200);
    assert_eq!(named("pan, zoomed out"), 120);
    let first = |row: &str| steps.iter().position(|step| step.name == Some(row));
    assert!(first("zoom out") < first("move, zoomed out"));
    let held = steps.iter().try_fold(0i32, |held, step| {
        let held = match step.action {
            Action::PressRight => held + 1,
            Action::ReleaseRight => held - 1,
            _ => held,
        };
        (0..=1).contains(&held).then_some(held)
    });
    assert_eq!(held, Some(0), "a right press without its release");
    let editor = script(&make(false));
    assert!(!editor.iter().any(|step| step.action == Action::PressRight));
    assert!(checks(&make(true)).iter().any(|check| check.name == "pan"));
    assert!(!checks(&make(false)).iter().any(|check| check.name == "pan"));
}

/// With a right dock open, its edge is dragged out and back, and the press
/// is let go of again.
#[test]
fn a_dock_edge_is_dragged_out_and_back() {
    let edge = Point::new(1202.5, 430.0);
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: Some(edge),
        tabs: None,
    };
    let steps = script(&targets);
    let rows: Vec<_> = steps
        .iter()
        .filter(|step| step.name == Some("dock resize"))
        .collect();
    assert_eq!(rows.len(), 60);
    assert_eq!(
        rows.last().map(|step| step.action),
        Some(Action::Move(edge)),
        "back at the start"
    );
    let at = steps
        .iter()
        .position(|step| step.name == Some("dock resize"))
        .expect("rows");
    assert_eq!(steps[at - 1].action, Action::Press);
    let checks = checks(&targets);
    assert!(checks.iter().any(|check| check.name == "dock resize"));
    assert!(checks.iter().any(|check| check.name == "dock back"));
}

/// With two documents open, the bench clicks the other tab and back, and its
/// checks look for the canvas to change both ways.
#[test]
fn two_tabs_are_switched_between() {
    let (other, front) = (Point::new(400.0, 50.0), Point::new(300.0, 50.0));
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: Some([other, front]),
    };
    let steps = script(&targets);
    let presses: Vec<_> = steps
        .windows(2)
        .filter(|pair| pair[1].name == Some("tab switch: press"))
        .map(|pair| pair[0].action)
        .collect();
    assert_eq!(presses.len(), 20);
    assert!(
        presses
            .chunks(2)
            .all(|pair| pair == [Action::Move(other), Action::Move(front)])
    );
    let checks = checks(&targets);
    assert!(checks.iter().any(|check| check.name == "switch tab"));
    assert!(checks.iter().any(|check| check.name == "switch back"));
}

/// The Components list is opened, scrolled ten steps down and ten up, and
/// left for the Projects panel again.
#[test]
fn the_components_list_is_scrolled_down_and_up() {
    let (components, projects) = (Point::new(80.0, 790.0), Point::new(30.0, 790.0));
    let panel = Rectangle::new(Point::new(12.0, 430.0), Size::new(260.0, 330.0));
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: Some([components, projects]),
        quiet: vec![("move on a panel", panel)],
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: None,
        drags: false,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let steps = script(&targets);
    let rows: Vec<_> = steps
        .iter()
        .filter(|step| step.name == Some("tree scroll"))
        .collect();
    assert_eq!(rows.len(), 20);
    let downs = rows
        .iter()
        .filter(|step| step.action == Action::Scroll { up: false })
        .count();
    assert_eq!(downs, 10);
    let first = steps
        .iter()
        .position(|step| step.name == Some("tree scroll"))
        .expect("rows");
    let before = &steps[..first];
    let opened = before
        .iter()
        .rposition(|step| step.action == Action::Move(components));
    assert!(
        opened.is_some_and(|at| before[at + 1].action == Action::Press),
        "Components first"
    );
    let checks = checks(&targets);
    assert!(checks.iter().any(|check| check.name == "scroll a list"));
}

/// A box too small to select with, and a part dragged away and back, are let
/// go of ten times each: what they drew must go with the release.
#[test]
fn small_marquees_and_moves_back_are_let_go_of() {
    let part = Point::new(700.0, 400.0);
    let targets = Targets {
        menu: [20.0, 60.0, 100.0].map(|x| Point::new(x, 12.0)),
        buttons: None,
        quiet: Vec::new(),
        canvas: Rectangle::new(Point::new(300.0, 80.0), Size::new(900.0, 700.0)),
        part: Some(part),
        drags: true,
        empty: Point::new(324.0, 756.0),
        knows_view: true,
        orbit: None,
        wheels: true,
        keeps_selected: false,
        dock_edge: None,
        tabs: None,
    };
    let steps = script(&targets);
    let releases = |row: &str| {
        steps
            .iter()
            .filter(|step| step.name == Some(row))
            .map(|step| step.action)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        releases("small marquee: release"),
        vec![Action::Release; 10]
    );
    assert_eq!(releases("move back: release"), vec![Action::Release; 10]);
    let at = steps
        .iter()
        .position(|step| step.name == Some("move back: release"))
        .expect("rows");
    assert_eq!(
        steps[at - 1].action,
        Action::Move(part),
        "let go of where it began"
    );
    let pressed = steps[..at]
        .iter()
        .rposition(|step| step.action == Action::Press)
        .expect("a press");
    assert_eq!(
        steps[pressed - 2].action,
        Action::Release,
        "a click selects the part before the press"
    );
    assert!(
        steps[pressed - 1].then >= std::time::Duration::from_millis(300),
        "the press is no double click"
    );
}

/// The theme switches the app makes are timed from each mark to the first
/// frame after it; a switch that drew nothing counts as unseen.
#[test]
fn an_app_row_is_timed_from_its_mark_to_the_next_frame() {
    let start = Instant::now();
    let after = |ms: u64| start + Duration::from_millis(ms);
    let log = vec![
        (
            after(1),
            Moment::Worked(Stage::Update, Duration::from_millis(1)),
        ),
        (after(2), Moment::Handled { redraws: true }),
        (
            after(3),
            Moment::Worked(Stage::Draw, Duration::from_millis(1)),
        ),
        (after(5), Moment::Presented),
        (after(101), Moment::Handled { redraws: false }),
    ];
    let rows = super::report::app_row("theme", &[start, after(100)], &log);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!((row.shown.len(), row.unseen, row.drawn), (1, 1, 1));
    assert!(
        (row.shown[0].first - 5.0).abs() < 0.01,
        "{}",
        row.shown[0].first
    );
    assert!(
        (row.shown[0].stages[0] - 1.0).abs() < 0.01,
        "the update counts"
    );
    assert_eq!(row.frames, None, "each switch rests");
}

/// A recording lets the bench go once its table is asked for; a table it
/// could not write still reaches the Messages panel.
#[test]
fn a_table_a_recording_could_not_write_is_told() {
    let (mut app, _task) = crate::app::Signex::new();
    assert!(app.benches.input.is_none(), "a recording that ended");
    let why = "the bench test's disk is full";
    // The result is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let _ = app.update(crate::app::Message::InputBench(
        super::InputBenchMsg::Written(Err(why.into())),
    ));
    assert_eq!(caught.count(why), 1);
}

/// What only a script reads is refused without one, and a second document
/// is refused while recording.
#[test]
fn script_settings_without_a_script_are_refused() {
    let cwd = std::env::temp_dir();
    let with = |pairs: &[(&str, &str)]| {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        InputBenchConfig::from_vars(
            move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.into()),
            &cwd,
        )
    };
    assert!(with(&[]).is_none(), "no bench");
    for key in crate::input_bench_env::SCRIPT_ONLY {
        let refused = with(&[(key, "1")]).expect("refused").expect_err("refused");
        assert!(
            refused.contains(key) && refused.contains(ENV_DOCUMENT),
            "{refused}"
        );
    }
    // A recording plays no script.
    let script = crate::input_bench_env::SCRIPT_ONLY
        .into_iter()
        .chain([ENV_DOCUMENT]);
    for key in script {
        let refused = with(&[(ENV_RECORD, "10"), (key, "1")])
            .expect("refused")
            .expect_err("refused");
        assert!(
            refused.contains(key) && refused.contains(ENV_RECORD),
            "{refused}"
        );
    }
    assert!(with(&[(ENV_RECORD, "10")]).expect("a recording").is_ok());
}
