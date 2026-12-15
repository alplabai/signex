//! Before the script counts anything it shows that its actions do what their
//! rows are called, and that the screen has what the app knows: a window that
//! takes no mouse at all gives the best numbers of all (#3946).

use std::path::Path;
use std::time::{Duration, Instant};

use iced::{Point, Rectangle, Size, Vector};

use super::script::{Action, Step, Targets};
use super::{Player, log, wait_for_rest};

/// What an action has to change.
#[derive(Debug, Clone, PartialEq)]
pub enum Expects {
    /// The place in the status bar.
    Cursor,
    Selected(bool),
    Zoom,
    /// One part, and nothing else, is selected.
    PartSelected,
    /// The one part selected has a new place.
    PartMoved,
    /// The picture in this part of the window, in logical pixels.
    Picture(Rectangle),
    /// Nothing that can be told from outside.
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub steps: Vec<Step>,
    pub expects: Expects,
}

/// What the app knows about what the script does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub cursor: (f64, f64),
    pub selected: bool,
    pub zoom: f64,
    /// Where the one selected part is, if one part is all that is selected.
    pub part: Option<(f64, f64)>,
}

impl Check {
    /// Why the action did not do what it should, if so.
    pub fn failure(&self, before: &Facts, after: &Facts, shown: &Shown) -> Option<String> {
        let part = |facts: &Facts| facts.part.is_some();
        let needs_before = self.expects == Expects::PartMoved;
        let needs_part = matches!(self.expects, Expects::PartMoved | Expects::PartSelected);
        if needs_part && (!part(after) || needs_before && !part(before)) {
            return Some(format!(
                "\"{}\" picked the wrong thing: no part alone is selected",
                self.name
            ));
        }
        let done = match &self.expects {
            Expects::PartSelected => true,
            Expects::PartMoved => before.part != after.part,
            Expects::Cursor => before.cursor != after.cursor,
            Expects::Selected(selected) => after.selected == *selected,
            Expects::Zoom => before.zoom != after.zoom,
            Expects::Picture(part) => {
                let part = Some(*part * shown.scale);
                shown.before.difference(&shown.after, part).is_some()
            }
            Expects::Nothing => true,
        };
        (!done).then(|| {
            format!(
                "\"{}\" did not change {:?}: {before:?}, then {after:?}",
                self.name, self.expects
            )
        })
    }
}

/// Each thing the script does, once. It leaves the app as it was, except for
/// the zoom by a rounding.
pub fn checks(targets: &Targets) -> Vec<Check> {
    const REST: Duration = Duration::from_millis(150);
    const MOVE: Duration = Duration::from_millis(8);
    let step = |action, then| Step {
        name: None,
        action,
        then,
    };
    let go = |to| step(Action::Move(to), REST);
    let press = || step(Action::Press, REST);
    let release = || step(Action::Release, REST);
    let click = |at| vec![go(at), press(), release()];
    let around = |at: Point, size: Size| {
        let corner = Point::new(at.x - size.width / 2.0, at.y - size.height / 2.0);
        Rectangle::new(corner, size)
    };
    let mut checks = Vec::new();
    let mut add = |name, steps, expects| {
        checks.push(Check {
            name,
            steps,
            expects,
        });
    };

    let canvas = targets.canvas;
    let empty = targets.empty;
    let [first, second, _] = targets.menu;
    // Where the app tells nothing, the picture shows that the canvas took
    // the input.
    let whole = |done| {
        if targets.knows_view {
            done
        } else {
            Expects::Picture(canvas)
        }
    };
    let moved = if targets.knows_view {
        Expects::Cursor
    } else {
        Expects::Nothing
    };
    add(
        "move on the canvas",
        vec![go(canvas.center()), go(empty)],
        moved,
    );
    add(
        "hover a button",
        vec![go(first), go(second)],
        Expects::Picture(around(second, Size::new(40.0, 20.0))),
    );
    if let Some([other, back]) = targets.buttons {
        let panel = Rectangle {
            x: 0.0,
            width: canvas.x,
            ..canvas
        };
        add("press a button", click(other), Expects::Picture(panel));
        add("press it back", click(back), Expects::Picture(panel));
    }
    let list = Rectangle {
        x: first.x - 10.0,
        y: first.y + 30.0,
        width: 160.0,
        height: 120.0,
    };
    if let (Some([components, projects]), Some((_, panel))) = (
        targets.buttons,
        targets
            .quiet
            .iter()
            .find(|(name, _)| *name == "move on a panel"),
    ) {
        let mut steps = click(components);
        steps.extend([go(panel.center()), step(Action::Scroll { up: false }, REST)]);
        add("scroll a list", steps, Expects::Picture(*panel));
        let mut steps = vec![step(Action::Scroll { up: true }, REST)];
        steps.extend(click(projects));
        add("scroll back", steps, Expects::Picture(*panel));
    }
    if let Some([other, front]) = targets.tabs {
        add("switch tab", click(other), Expects::Picture(canvas));
        add("switch back", click(front), Expects::Picture(canvas));
    }
    add("open a menu", click(first), Expects::Picture(list));
    add("close it", click(first), Expects::Picture(list));
    if let Some(part) = targets.part {
        add("select a part", click(part), Expects::PartSelected);
    }
    if let Some(part) = targets.part.filter(|_| targets.drags) {
        let drag = [step(Action::Move(part), REST), press()];
        let moves = (1..=20).map(|n| {
            let way = Vector::new(n as f32 * 3.0, n as f32 * 2.0);
            step(Action::Move(part + way), MOVE)
        });
        let away = part + Vector::new(60.0, 40.0);
        add(
            "drag it",
            drag.into_iter().chain(moves).chain([go(away)]).collect(),
            Expects::Picture(around(away, Size::new(60.0, 40.0))),
        );
        add("drop it", vec![release()], Expects::PartMoved);
        let back = (1..=20).rev().map(|n| {
            let way = Vector::new(n as f32 * 3.0, n as f32 * 2.0);
            step(Action::Move(part + way), MOVE)
        });
        let steps = [go(away), press()].into_iter().chain(back);
        add(
            "put it back",
            steps.chain([go(part), release()]).collect(),
            Expects::PartMoved,
        );
    }
    if targets.part.is_some() {
        add("deselect", click(empty), Expects::Selected(false));
        // These only show the release reaches the app; a box or a drag notice
        // left drawn is seen in the timed rows, as releases with no change.
        let small = vec![
            go(empty),
            press(),
            go(empty + Vector::new(4.0, -4.0)),
            release(),
        ];
        add("small marquee", small, Expects::Nothing);
    }
    if let Some(part) = targets.part.filter(|_| targets.drags) {
        let away = part + Vector::new(40.0, 30.0);
        let back = vec![go(part), press(), go(away), go(part), release()];
        add("move back", back, Expects::Nothing);
        add("deselect again", click(empty), Expects::Selected(false));
    }
    if let Some(orbit) = targets.orbit {
        let turn =
            (1..=20).map(|n| step(Action::Move(orbit + Vector::new(n as f32 * 4.0, 0.0)), MOVE));
        let steps = [go(orbit), press()]
            .into_iter()
            .chain(turn)
            .chain([release()]);
        add("orbit", steps.collect(), Expects::Picture(canvas));
    }
    if let Some(edge) = targets.dock_edge {
        // The dock grows as its edge moves left, and goes back after: one
        // press held across both checks, so the way back grips the edge
        // wherever the dock let it stop.
        let out =
            (1..=10).map(|n| step(Action::Move(edge - Vector::new(n as f32 * 4.0, 0.0)), MOVE));
        let steps = [go(edge), press()].into_iter().chain(out);
        add("dock resize", steps.collect(), Expects::Picture(canvas));
        let back = (0..10)
            .rev()
            .map(|n| step(Action::Move(edge - Vector::new(n as f32 * 4.0, 0.0)), MOVE));
        let steps = back.chain([release()]);
        add("dock back", steps.collect(), Expects::Picture(canvas));
    }
    if targets.knows_view {
        // A right drag moves the drawing on the canvas.
        let from = canvas.center();
        let turn =
            (1..=20).map(|n| step(Action::Move(from + Vector::new(n as f32 * 4.0, 0.0)), MOVE));
        let steps = [go(from), step(Action::PressRight, REST)]
            .into_iter()
            .chain(turn)
            .chain([step(Action::ReleaseRight, REST)]);
        add("pan", steps.collect(), Expects::Picture(canvas));
    }
    let wheels = if targets.wheels {
        [("wheel up", true), ("wheel down", false)].as_slice()
    } else {
        &[]
    };
    for &(name, up) in wheels {
        let steps = vec![go(canvas.center()), step(Action::Scroll { up }, REST)];
        add(name, steps, whole(Expects::Zoom));
    }
    for (name, place) in &targets.quiet {
        let moves = (0..20).map(|n| place.position() + Vector::new(n as f32 * 4.0, 4.0));
        add(
            *name,
            moves.map(|to| step(Action::Move(to), MOVE)).collect(),
            Expects::Nothing,
        );
    }
    checks
}

/// So far apart two colours may be and still count as the same: a graphics
/// path that works on several threads draws a picture a step differently
/// from one time to the next.
const SAME: u8 = 2;

/// A part of the screen, 4 bytes a pixel, the last one without a meaning.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red.
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

impl Picture {
    /// The smallest rectangle with all that differs, within `part` if given.
    pub fn difference(&self, other: &Self, part: Option<Rectangle>) -> Option<Rectangle<u32>> {
        if (self.width, self.height) != (other.width, other.height) {
            return Some(Rectangle {
                x: 0,
                y: 0,
                width: self.width.max(other.width),
                height: self.height.max(other.height),
            });
        }
        let (ours, theirs) = (self.pixels.as_chunks::<4>(), other.pixels.as_chunks::<4>());
        let pixels = ours.0.iter().zip(theirs.0);
        let mut found: Option<(u32, u32, u32, u32)> = None;
        for (at, (one, two)) in (0..).zip(pixels) {
            let (x, y) = (at % self.width, at / self.width);
            let inside = part.is_none_or(|part| part.contains(Point::new(x as f32, y as f32)));
            let apart = (one[..3].iter().zip(&two[..3])).any(|(a, b)| a.abs_diff(*b) > SAME);
            if apart && inside {
                let (left, top, right, bottom) = found.unwrap_or((x, y, x, y));
                found = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
            }
        }
        found.map(|(left, top, right, bottom)| Rectangle {
            x: left,
            y: top,
            width: right - left + 1,
            height: bottom - top + 1,
        })
    }

    fn save(&self, file: &Path) -> Result<(), String> {
        let pixels: Vec<u8> = (self.pixels.as_chunks::<4>().0.iter())
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
            .collect();
        let (width, height) = (self.width, self.height);
        image::save_buffer(file, &pixels, width, height, image::ColorType::Rgb8)
            .map_err(|error| error.to_string())
    }
}

/// The screen before an action and once the app rested after it.
#[derive(Debug, Clone)]
pub struct Shown {
    pub before: Picture,
    pub after: Picture,
    pub scale: f32,
}

/// Does `check`, and keeps what it left on the screen in `file`. Blocking.
pub fn act(player: &mut Player, check: &Check, file: Option<&Path>) -> Result<Shown, String> {
    wait_for_rest();
    let before = player.picture()?;
    player.play(&check.steps)?;
    wait_for_rest();
    let after = player.picture()?;
    if let Some(file) = file {
        after.save(file)?;
    }
    Ok(Shown {
        before,
        after,
        scale: player.scale,
    })
}

/// Compares what was `left` on the screen with the same state drawn anew. The
/// caller counted `frames` and then let the app draw everything, which any
/// message does. Blocking.
pub fn compare(
    player: &mut Player,
    name: &str,
    left: &Picture,
    frames: usize,
    file: Option<&Path>,
) -> Result<(), String> {
    let give_up = Instant::now() + Duration::from_secs(10);
    while log::frames() == frames {
        if Instant::now() > give_up {
            return Err(format!("nothing was drawn anew after \"{name}\""));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    wait_for_rest();
    let anew = player.picture()?;
    let Some(stale) = left.difference(&anew, None) else {
        return Ok(());
    };
    if let Some(file) = file {
        anew.save(&file.with_extension("anew.png"))?;
    }
    Err(format!(
        "after \"{name}\" the screen was out of date at {},{}, {}x{} pixels",
        stale.x, stale.y, stale.width, stale.height
    ))
}
