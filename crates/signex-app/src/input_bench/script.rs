//! What the bench does with the mouse.

use std::time::Duration;

use iced::{Point, Rectangle, Vector};

/// One thing the mouse does. Points are in the window, logical in the script
/// and physical once sent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Move(Point),
    Press,
    Release,
    /// The right button, which pans a canvas.
    PressRight,
    ReleaseRight,
    /// One notch, up or down.
    Scroll {
        up: bool,
    },
}

impl Action {
    /// The release that lets go of the button this press holds.
    pub fn release(self) -> Option<Self> {
        match self {
            Self::Press => Some(Self::Release),
            Self::PressRight => Some(Self::ReleaseRight),
            _ => None,
        }
    }

    pub fn in_pixels(self, scale: f32) -> Self {
        match self {
            Self::Move(to) => {
                Self::Move(Point::new((to.x * scale).round(), (to.y * scale).round()))
            }
            other => other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The row of the table it counts in; `None` only gets the pointer to
    /// where the next step needs it.
    pub name: Option<&'static str>,
    pub action: Action,
    /// Until the next step.
    pub then: Duration,
}

/// Long enough for the app to come to rest.
const REST: Duration = Duration::from_millis(150);
/// Between two moves of an ordinary mouse (125 Hz).
const MOVE: Duration = Duration::from_millis(8);
/// Between two moves of a fast mouse (1000 Hz).
const FAST: Duration = Duration::from_millis(1);

impl Step {
    /// The app comes to rest before the next step.
    pub fn settles(&self) -> bool {
        self.then >= REST
    }
}

/// Where things are, in logical pixels of the window.
#[derive(Debug, Clone, PartialEq)]
pub struct Targets {
    /// Three titles of the menu bar.
    pub menu: [Point; 3],
    /// A button that shows something else in a panel, and the one back.
    pub buttons: Option<[Point; 2]>,
    /// Places where a move changes nothing.
    pub quiet: Vec<(&'static str, Rectangle)>,
    pub canvas: Rectangle,
    /// A part on the sheet or the board.
    pub part: Option<Point>,
    /// Whether the part is dragged: not on a board for now (#3946).
    pub drags: bool,
    /// A place on the canvas where a click selects nothing.
    pub empty: Point,
    /// The app tells the bench where the pointer is and how far it zooms:
    /// on a sheet or a board. Elsewhere the checks look at the picture.
    pub knows_view: bool,
    /// Where a drag turns the 3D view.
    pub orbit: Option<Point>,
    /// The wheel zooms the canvas: not in the library, which has no zoom.
    pub wheels: bool,
    /// The moves over the window run with the part selected.
    pub keeps_selected: bool,
    /// The middle of the handle between the canvas and the right dock, if
    /// a right dock is open.
    pub dock_edge: Option<Point>,
    /// The tab of the second document, then the one in front, when two
    /// documents are open.
    pub tabs: Option<[Point; 2]>,
}

struct Script(Vec<Step>);

impl Script {
    fn add(&mut self, name: impl Into<Option<&'static str>>, action: Action, then: Duration) {
        let name = name.into();
        self.0.push(Step { name, action, then });
    }

    /// The pointer goes there and rests.
    fn go(&mut self, to: Point) {
        self.add(None, Action::Move(to), REST);
    }

    fn click(&mut self) {
        self.add(None, Action::Press, REST);
        self.add(None, Action::Release, REST);
    }

    /// A right drag from `start` in circles: `count` moves, `every` apart.
    fn pan(&mut self, start: Point, name: &'static str, count: usize, every: Duration) {
        self.go(start);
        self.add(None, Action::PressRight, REST);
        for to in circles(start, count) {
            self.add(name, Action::Move(to), every);
        }
        self.go(start);
        self.add(None, Action::ReleaseRight, 4 * REST);
    }
}

pub fn script(targets: &Targets) -> Vec<Step> {
    let mut script = Script(Vec::new());
    let [first, second, third] = targets.menu;

    script.go(first);
    for _ in 0..10 {
        for title in [second, third] {
            script.add("hover a button", Action::Move(title), REST);
        }
    }
    if let Some(buttons) = targets.buttons {
        for _ in 0..5 {
            for button in buttons {
                script.go(button);
                script.add("press a button", Action::Press, REST);
                script.add("release it", Action::Release, REST);
            }
        }
    }
    for _ in 0..10 {
        script.go(first);
        script.add("menu: press", Action::Press, REST);
        script.add("menu: release", Action::Release, REST);
        // Closed again.
        script.click();
    }

    // The Components panel's list of library parts, scrolled down and up.
    if let (Some([components, projects]), Some((_, panel))) = (
        targets.buttons,
        targets
            .quiet
            .iter()
            .find(|(name, _)| *name == "move on a panel"),
    ) {
        script.go(components);
        script.click();
        script.go(panel.center());
        for up in std::iter::repeat_n(false, 10).chain(std::iter::repeat_n(true, 10)) {
            script.add("tree scroll", Action::Scroll { up }, REST);
        }
        script.go(projects);
        script.click();
    }
    if let Some([other, front]) = targets.tabs {
        for _ in 0..10 {
            for tab in [other, front] {
                script.go(tab);
                script.add("tab switch: press", Action::Press, REST);
                script.add("tab switch: release", Action::Release, REST);
            }
        }
    }

    let canvas = targets.canvas;
    let empty = targets.empty;
    if let Some(part) = targets.part {
        for _ in 0..10 {
            script.go(part);
            script.add("select: press", Action::Press, REST);
            script.add("select: release", Action::Release, REST);
            script.go(empty);
            script.click();
        }
        // A box too small to select with, let go of: what it drew goes.
        for _ in 0..10 {
            script.go(empty);
            script.add(None, Action::Press, REST);
            script.add(None, Action::Move(empty + Vector::new(4.0, -4.0)), REST);
            script.add("small marquee: release", Action::Release, REST);
        }
        // A part dragged away and back onto its place: nothing moves. A
        // press on a part that is not selected only selects it, so it is
        // selected first, and the press comes after the double-click time.
        if targets.drags {
            for _ in 0..10 {
                script.go(part);
                script.click();
                script.add(None, Action::Move(part), Duration::from_millis(400));
                script.add(None, Action::Press, REST);
                script.add(None, Action::Move(part + Vector::new(40.0, 30.0)), REST);
                script.add(None, Action::Move(part), REST);
                script.add("move back: release", Action::Release, REST);
                script.go(empty);
                script.click();
            }
        }
        let drags = if targets.drags {
            [("drag", 120, MOVE), ("drag, fast mouse", 1500, FAST)].as_slice()
        } else {
            &[]
        };
        for &(name, count, every) in drags {
            script.go(part);
            script.click();
            script.add(None, Action::Press, REST);
            for to in circles(part, count) {
                script.add(name, Action::Move(to), every);
            }
            script.go(part);
            script.add(None, Action::Release, 4 * REST);
            script.go(empty);
            script.click();
        }
    }
    if targets.part.is_none() {
        for _ in 0..10 {
            script.go(empty);
            script.add("canvas: press", Action::Press, REST);
            script.add("canvas: release", Action::Release, REST);
        }
    }
    if let Some(orbit) = targets.orbit {
        for (name, count, every) in [("orbit", 120, MOVE), ("orbit, fast mouse", 1500, FAST)] {
            script.go(orbit);
            script.add(None, Action::Press, REST);
            for to in circles(orbit, count) {
                script.add(name, Action::Move(to), every);
            }
            script.add(None, Action::Release, 4 * REST);
        }
    }
    if targets.wheels {
        script.go(canvas.center());
        for up in [true, false].into_iter().cycle().take(20) {
            script.add("wheel step", Action::Scroll { up }, REST);
        }
    }
    if let Some(part) = targets.part.filter(|_| targets.keeps_selected) {
        script.go(part);
        script.click();
    }
    for (name, place) in &targets.quiet {
        for to in sweeps(*place, 200) {
            script.add(*name, Action::Move(to), MOVE);
        }
    }
    for to in sweeps(canvas.shrink(60.0), 200) {
        script.add("move on the canvas", Action::Move(to), MOVE);
    }
    for to in sweeps(canvas.shrink(60.0), 2000) {
        script.add("the same, fast mouse", Action::Move(to), FAST);
    }
    if let Some(edge) = targets.dock_edge {
        // Drag the dock's edge left and back: the panel and the canvas both
        // take the new width at each move.
        script.go(edge);
        script.add(None, Action::Press, REST);
        let out = (1..=30).map(|n| edge - Vector::new(n as f32 * 4.0, 0.0));
        let back = (0..30)
            .rev()
            .map(|n| edge - Vector::new(n as f32 * 4.0, 0.0));
        for to in out.chain(back) {
            script.add("dock resize", Action::Move(to), MOVE);
        }
        script.add(None, Action::Release, 4 * REST);
    }
    if targets.knows_view {
        let centre = canvas.center();
        // A right drag pans a sheet or a board: an ordinary and a fast mouse.
        script.pan(centre, "pan", 120, MOVE);
        script.pan(centre, "pan, fast mouse", 1500, FAST);
        // All the way out, where the whole document is drawn small.
        script.go(centre);
        for _ in 0..25 {
            script.add("zoom out", Action::Scroll { up: false }, REST);
        }
        for to in sweeps(canvas.shrink(60.0), 200) {
            script.add("move, zoomed out", Action::Move(to), MOVE);
        }
        script.pan(centre, "pan, zoomed out", 120, MOVE);
    }
    script.go(empty);
    script.0
}

/// Circles through `start`, whose points near each other in time are apart.
fn circles(start: Point, count: usize) -> impl Iterator<Item = Point> {
    (1..=count).map(move |n| {
        let angle = n as f32 * 0.06;
        // Wider with each turn, so that no turn repeats the one before.
        let radius = 70.0 + n as f32 * 0.04;
        start + Vector::new(radius * (angle.cos() - 1.0), radius * angle.sin())
    })
}

/// To and fro over the place, each time a little lower.
fn sweeps(inside: Rectangle, count: usize) -> impl Iterator<Item = Point> {
    const STEP: f32 = 4.0;
    let across = (inside.width / STEP).max(1.0) as usize;
    let down = (inside.height / 6.0).max(1.0) as usize;
    (0..count).map(move |n| {
        let (row, column) = (n / across, n % across);
        let column = if row % 2 == 0 {
            column
        } else {
            across - 1 - column
        };
        Point::new(
            inside.x + column as f32 * STEP,
            inside.y + (row % down) as f32 * 6.0,
        )
    })
}
