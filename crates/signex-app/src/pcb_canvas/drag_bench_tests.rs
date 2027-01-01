//! #4002: the time one pointer move of a drag takes on the 10,000-track
//! board, from the canvas event through `Signex::update`: the via drag
//! preview with grid snap on and off and the ratsnest hidden, then a via
//! and a footprint drag with the ratsnest drawn, which refills the pours
//! the carried copper can change and rebuilds the ratsnest on every new
//! offset, on the board with its pours and without them. No timing is
//! asserted: each case prints one line to paste.
//!
//! ```text
//! scripts/bench_drag.sh
//! ```

use std::time::{Duration, Instant};

use iced::widget::canvas;
use iced::{Event, Rectangle, mouse};
use pcb_geom::ItemRef;
use signex_types::pcb::{PcbBoard, Point};

use super::PcbCanvasState;
use super::frame_bench_tests::fixture;
use crate::app::{Message, PcbMsg, PcbViewMsg, Signex, app_workspace};

/// Timed pointer moves a case.
const MOVES: usize = 200;
/// Pointer step a move, px: a steady hand drag.
const STEP_PX: (f32, f32) = (3.0, 1.0);
/// The first move from the press, px: past the canvas's 4 px drag
/// threshold, so it lifts the grabbed item.
const LIFT_PX: (f32, f32) = (6.0, 2.0);
const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1600.0,
    height: 1300.0,
};

/// What a case drags.
#[derive(Clone, Copy)]
enum Grab {
    Via,
    Footprint,
}

struct Case {
    name: &'static str,
    grab: Grab,
    snap: bool,
    ratsnest: bool,
    pours: bool,
}

struct Rig {
    app: Signex,
    state: PcbCanvasState,
    _dir: tempfile::TempDir,
}

impl Rig {
    fn new(board: PcbBoard, case: &Case) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        app.ui_state.first_run_tour_open = false;
        let path = dir.path().join("board.snxpcb");
        app.open_pcb_tab(path, "board".into(), board);
        let snap = &mut app.ui_state.pcb_snap;
        snap.to_grids = case.snap;
        snap.objects.clear();
        snap.to_guides = false;
        snap.to_axes = false;
        let path = app.active_tab_path().expect("the board tab");
        if app.pcb_layer_view(&path).ratsnest_drawn() != case.ratsnest {
            let toggle = PcbMsg::View(PcbViewMsg::RatsnestVisibilityToggled);
            let _ = app.update(Message::Pcb(toggle));
        }
        assert_eq!(app.pcb_layer_view(&path).ratsnest_drawn(), case.ratsnest);
        app.refresh_pcb_highlight();
        let mut rig = Rig {
            app,
            state: PcbCanvasState::default(),
            _dir: dir,
        };
        // The first event settles the view's fit: the whole board.
        rig.send(Event::Mouse(mouse::Event::CursorLeft), None);
        rig
    }

    fn pixel(&self, at: Point) -> iced::Point {
        let camera = self.app.interaction_state.pcb_canvas.camera_ref();
        camera.world_to_screen(iced::Point::new(at.x as f32, at.y as f32))
    }

    /// One pointer event through the canvas, its message through the app.
    fn send(&mut self, event: Event, pixel: Option<iced::Point>) {
        let cursor = pixel.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
        let action = canvas::Program::update(
            &self.app.interaction_state.pcb_canvas,
            &mut self.state,
            &event,
            BOUNDS,
            cursor,
        );
        if let Some(message) = action.and_then(|action| action.into_inner().0) {
            let _ = self.app.update(message);
        }
    }

    fn move_to(&mut self, pixel: iced::Point) {
        let moved = mouse::Event::CursorMoved { position: pixel };
        self.send(Event::Mouse(moved), Some(pixel));
    }

    fn press(&mut self, pixel: iced::Point) {
        self.move_to(pixel);
        let pressed = mouse::Event::ButtonPressed(mouse::Button::Left);
        self.send(Event::Mouse(pressed), Some(pixel));
    }

    fn delta(&self) -> Option<(i64, i64)> {
        let carry = self.app.interaction_state.pcb_carry.as_ref()?;
        let nm = |mm: f64| (mm * 1e6).round() as i64;
        Some((nm(carry.delta.x), nm(carry.delta.y)))
    }
}

/// The middle row's middle via, and a resistor of the middle row by its
/// ground pad (no track ends there).
fn grab_point(board: &PcbBoard, grab: Grab) -> (Point, ItemRef) {
    match grab {
        Grab::Via => {
            let via = &board.vias[board.vias.len() / 2 + 5];
            (via.position, ItemRef::Via(via.uuid))
        }
        Grab::Footprint => {
            let part = &board.footprints[board.footprints.len() / 2];
            let pad = (part.pads.iter())
                .find(|p| p.net.as_ref().is_some_and(|n| n.name == "GND"))
                .unwrap_or(&part.pads[0]);
            let at = Point::new(
                part.position.x + pad.position.x,
                part.position.y + pad.position.y,
            );
            (at, ItemRef::Footprint(part.uuid))
        }
    }
}

fn carries(app: &Signex, item: &ItemRef) -> bool {
    let Some(carry) = app.interaction_state.pcb_carry.as_ref() else {
        return false;
    };
    match item {
        ItemRef::Via(id) => carry.vias.contains(id),
        ItemRef::Footprint(id) => carry.footprints.contains(id),
        _ => false,
    }
}

/// `(median, p95)` in ms.
fn stats(times: &[Duration]) -> (f64, f64) {
    let mut v = times.to_vec();
    v.sort();
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize].as_secs_f64() * 1e3;
    (at(0.5), at(0.95))
}

fn run(case: &Case) {
    let mut board = fixture::board_10k_tracks();
    if !case.pours {
        board.zones.clear();
    }
    let (at, item) = grab_point(&board, case.grab);
    let mut rig = Rig::new(board, case);
    let start = rig.pixel(at);
    rig.press(start);

    // The first move anchors the carry and builds the board under it once.
    let mut pixel = iced::Point::new(start.x + LIFT_PX.0, start.y + LIFT_PX.1);
    let t = Instant::now();
    rig.move_to(pixel);
    let first = t.elapsed();
    assert!(
        carries(&rig.app, &item),
        "{}: the press at {at:?} did not carry {item:?}",
        case.name
    );

    let mut times = Vec::with_capacity(MOVES);
    let mut offsets = std::collections::BTreeSet::new();
    for _ in 0..MOVES {
        pixel = iced::Point::new(pixel.x + STEP_PX.0, pixel.y + STEP_PX.1);
        let t = Instant::now();
        rig.move_to(pixel);
        times.push(t.elapsed());
        offsets.extend(rig.delta());
    }
    let (median, p95) = stats(&times);
    println!(
        "BENCH-DRAG case={} n={MOVES} median_ms={median:.3} p95_ms={p95:.3} \
         first_ms={:.3} offsets={}",
        case.name,
        first.as_secs_f64() * 1e3,
        offsets.len(),
    );
}

#[test]
#[ignore = "benchmark: run by scripts/bench_drag.sh in a release build"]
fn pcb_drag_bench() {
    let cases = [
        Case {
            name: "via-preview-snap",
            grab: Grab::Via,
            snap: true,
            ratsnest: false,
            pours: true,
        },
        Case {
            name: "via-preview-nosnap",
            grab: Grab::Via,
            snap: false,
            ratsnest: false,
            pours: true,
        },
        Case {
            name: "via-fill-ratsnest-pours",
            grab: Grab::Via,
            snap: false,
            ratsnest: true,
            pours: true,
        },
        Case {
            name: "via-fill-ratsnest-nopours",
            grab: Grab::Via,
            snap: false,
            ratsnest: true,
            pours: false,
        },
        Case {
            name: "footprint-fill-ratsnest-pours",
            grab: Grab::Footprint,
            snap: false,
            ratsnest: true,
            pours: true,
        },
        Case {
            name: "footprint-fill-ratsnest-nopours",
            grab: Grab::Footprint,
            snap: false,
            ratsnest: true,
            pours: false,
        },
    ];
    let only = std::env::var("SIGNEX_BENCH_CASES").ok();
    let picked = |name: &str| {
        only.as_deref()
            .is_none_or(|o| o.split(',').any(|c| c == name))
    };
    let mut ran = 0;
    for case in cases.iter().filter(|c| picked(c.name)) {
        run(case);
        ran += 1;
    }
    assert!(ran > 0, "SIGNEX_BENCH_CASES picked nothing");
}
