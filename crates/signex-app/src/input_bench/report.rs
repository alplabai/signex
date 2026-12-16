//! From what was sent and what the event loop did to the table.

use iced::time::{Duration, Instant};
use iced_debug::timing::{Input, Moment, Stage};

use super::log::Sent;
use super::script::Action;

/// A frame at 60 Hz, in ms.
const FRAME_MS: f64 = 1000.0 / 60.0;
const STAGES: [(Stage, &str); 6] = [
    (Stage::Update, "update"),
    (Stage::View, "view"),
    (Stage::Layout, "layout"),
    (Stage::Interact, "interact"),
    (Stage::Draw, "draw"),
    (Stage::Present, "present"),
];

/// One step that the screen showed.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// From the step to the end of the first frame that has it.
    pub first: f64,
    /// To the end of the last frame before the app rested; the first one's
    /// for a step that others follow at once.
    pub last: f64,
    /// The work of each of [`STAGES`] until `first`.
    pub stages: [f64; 6],
}

/// One row of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: &'static str,
    pub shown: Vec<Shown>,
    /// Steps that changed nothing on the screen, so no frame followed.
    pub unseen: usize,
    /// How often the widgets of a window were built, laid out and drawn, over
    /// all steps. These do not depend on the speed of the computer.
    pub runs: [usize; 3],
    /// Frames given to the screen from each step to the next.
    pub drawn: usize,
    /// Frames from the first step to the last one shown, and that time in
    /// seconds. Only of steps that follow each other at once.
    pub frames: Option<(usize, f64)>,
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Whether the event is the one `action` causes. A position may be a pixel
/// off, since some systems take it in fractions of the screen.
fn causes(action: Action, input: Input) -> bool {
    match (action, input) {
        (Action::Move(to), Input::Moved(at)) => {
            (to.x - at.x).abs() <= 1.6 && (to.y - at.y).abs() <= 1.6
        }
        (Action::Press | Action::PressRight, Input::Pressed)
        | (Action::Release | Action::ReleaseRight, Input::Released)
        | (Action::Scroll { .. }, Input::Scrolled) => true,
        _ => false,
    }
}

/// When each of `count` steps was shown, if it caused a frame. `arrives`
/// tells which step an event is of.
fn shown_at(
    log: &[(Instant, Moment)],
    count: usize,
    mut arrives: impl FnMut(Instant, Input) -> Option<usize>,
) -> Vec<Option<Instant>> {
    let mut shown_at = vec![None; count];
    let (mut arrived, mut waiting) = (Vec::new(), Vec::new());
    for (at, moment) in log {
        match moment {
            Moment::Arrived(input) => arrived.extend(arrives(*at, *input)),
            Moment::Handled { redraws: true } => waiting.append(&mut arrived),
            Moment::Handled { redraws: false } => arrived.clear(),
            Moment::Presented => {
                for step in waiting.drain(..) {
                    shown_at[step] = Some(*at);
                }
            }
            Moment::Worked(..) => {}
        }
    }
    shown_at
}

/// The rows of the table for a script, in its order.
/// A step as the table needs it: when, its row, and whether the app rested
/// after it.
struct Timed {
    at: Instant,
    name: Option<&'static str>,
    settles: bool,
}

impl From<&Sent> for Timed {
    fn from(sent: &Sent) -> Self {
        Self {
            at: sent.at,
            name: sent.name,
            settles: sent.settles,
        }
    }
}

fn timed(sent: &[Sent]) -> Vec<Timed> {
    sent.iter().map(Timed::from).collect()
}

pub fn rows(sent: &[Sent], log: &[(Instant, Moment)]) -> Vec<Row> {
    let mut stands_for = vec![None; sent.len()];
    let mut arrived = 0;
    let mut shown = shown_at(log, sent.len(), |at, input| {
        let waiting = sent[arrived..].iter().take_while(|step| step.at <= at);
        let mut waiting = (arrived..arrived + waiting.count()).rev();
        let found = waiting.find(|index| causes(sent[*index].action, input))?;
        // A newer move may stand for older ones, which the system left out.
        stands_for[arrived..=found].fill(Some((found, at)));
        arrived = found + 1;
        Some(found)
    });
    for index in 0..sent.len() {
        shown[index] = stands_for[index].and_then(|(found, _)| shown[found]);
    }
    table(&timed(sent), &shown, log)
}

/// The row `name` for work the app gave itself at each of `marks`: from the
/// mark to the first frame after it. Each mark rests before the next.
pub fn app_row(name: &'static str, marks: &[Instant], log: &[(Instant, Moment)]) -> Vec<Row> {
    let steps: Vec<Timed> = marks
        .iter()
        .map(|at| Timed {
            at: *at,
            name: Some(name),
            settles: true,
        })
        .collect();
    let shown: Vec<Option<Instant>> = marks
        .iter()
        .enumerate()
        .map(|(index, mark)| {
            let next = marks.get(index + 1);
            log.iter()
                .filter(|(at, _)| at > mark && next.is_none_or(|next| at < next))
                .find(|(_, moment)| *moment == Moment::Presented)
                .map(|(at, _)| *at)
        })
        .collect();
    table(&steps, &shown, log)
}

/// The rows for what a person did, from the arrival of each event on.
pub fn recorded_rows(log: &[(Instant, Moment)]) -> Vec<Row> {
    let mut held = 0_u32;
    let mut steps = Vec::new();
    let shown = {
        let arrivals = log.iter().filter_map(|(at, moment)| match moment {
            Moment::Arrived(input) => Some((*at, *input)),
            _ => None,
        });
        for (at, input) in arrivals {
            let (name, action) = match input {
                Input::Moved(to) if held > 0 => ("drag", Action::Move(to)),
                Input::Moved(to) => ("move", Action::Move(to)),
                Input::Pressed => ("press", Action::Press),
                Input::Released => ("release", Action::Release),
                Input::Scrolled => ("scroll", Action::Scroll { up: true }),
            };
            match input {
                Input::Pressed => held += 1,
                Input::Released => held = held.saturating_sub(1),
                _ => {}
            }
            steps.push(Sent {
                at,
                name: Some(name),
                action,
                settles: false,
            });
        }
        let mut next = 0..;
        shown_at(log, steps.len(), |_, _| next.next())
    };
    let mut rows = table(&timed(&steps), &shown, log);
    // Frames are only counted while one thing follows another at once.
    rows.iter_mut().for_each(|row| row.frames = None);
    rows
}

fn table(steps: &[Timed], shown_at: &[Option<Instant>], log: &[(Instant, Moment)]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let Some(name) = step.name else { continue };
        let row = match rows.iter().position(|row| row.name == name) {
            Some(at) => &mut rows[at],
            None => {
                rows.push(Row {
                    name,
                    shown: Vec::new(),
                    unseen: 0,
                    runs: [0; 3],
                    drawn: 0,
                    frames: None,
                });
                rows.last_mut().expect("just added")
            }
        };
        let next = steps.get(index + 1).map(|next| next.at);
        let from = log.partition_point(|(at, _)| *at < step.at);
        let until = next.map_or(log.len(), |next| log.partition_point(|(at, _)| *at < next));
        for (_, moment) in &log[from..until] {
            if *moment == Moment::Presented {
                row.drawn += 1;
            }
            let run = match moment {
                Moment::Worked(Stage::View, _) => 0,
                Moment::Worked(Stage::Layout, _) => 1,
                Moment::Worked(Stage::Draw, _) => 2,
                _ => continue,
            };
            row.runs[run] += 1;
        }
        let Some(first) = shown_at[index] else {
            row.unseen += 1;
            continue;
        };
        let mut stages = [0.0; 6];
        let mut last = first;
        for (at, moment) in &log[from..] {
            if *at > first && (!step.settles || next.is_some_and(|next| *at > next)) {
                break;
            }
            match moment {
                Moment::Worked(stage, took) if *at <= first => {
                    let place = STAGES.iter().position(|(known, _)| known == stage);
                    stages[place.expect("every stage is listed")] += ms(*took);
                }
                Moment::Presented => last = *at,
                _ => {}
            }
        }
        row.shown.push(Shown {
            first: ms(first - step.at),
            last: ms(last - step.at),
            stages,
        });
    }
    for row in &mut rows {
        let of_row = |(step, _): &(&Timed, _)| step.name == Some(row.name) && !step.settles;
        let mut of_row = steps.iter().zip(shown_at).filter(of_row);
        let Some((began, _)) = of_row.next() else {
            continue;
        };
        let Some(last) = of_row.filter_map(|(_, at)| *at).next_back() else {
            continue;
        };
        let frames = log
            .iter()
            .filter(|(at, _)| (began.at..=last).contains(at))
            .filter(|(_, moment)| *moment == Moment::Presented);
        row.frames = Some((frames.count(), (last - began.at).as_secs_f64()));
    }
    rows
}

/// The value that `part` of the values are at or below.
fn rank(values: &[f64], part: f64) -> f64 {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let at = (values.len() as f64 * part).ceil() as usize;
    values
        .get(at.saturating_sub(1))
        .copied()
        .unwrap_or_default()
}

/// The table for a reader, as Markdown.
///
/// `present` is the graphics; without a graphics processor (`has_gpu`) it
/// says nothing about a real computer and stays out.
pub fn table_text(context: &str, rows: &[Row], has_gpu: bool) -> String {
    let stages = if has_gpu { &STAGES[..] } else { &STAGES[..5] };
    let mut text = format!("INPUT-BENCH {context}\n\n");
    text.push_str(
        "| Action | n | no change | frames | median | p95 | longest | over 33 ms | at rest | fps | views, layouts, draws each |",
    );
    for (_, stage) in stages {
        text.push_str(&format!(" {stage} |"));
    }
    text.push_str("\n| --- |");
    text.push_str(&" --- |".repeat(10 + stages.len()));
    text.push('\n');
    for row in rows {
        let of = |value: fn(&Shown) -> f64| row.shown.iter().map(value).collect::<Vec<_>>();
        let first = of(|shown| shown.first);
        let late = first.iter().filter(|ms| **ms > 2.0 * FRAME_MS).count();
        text.push_str(&format!(
            "| {} | {} | {} | {} | {:.1} | {:.1} | {:.1} | {late} |",
            row.name,
            first.len(),
            row.unseen,
            row.drawn,
            rank(&first, 0.5),
            rank(&first, 0.95),
            rank(&first, 1.0),
        ));
        match row.frames {
            Some((frames, seconds)) => {
                text.push_str(&format!(" | {:.0} |", frames as f64 / seconds.max(0.001)));
            }
            None => {
                text.push_str(&format!(" {:.1} | |", rank(&of(|shown| shown.last), 0.5)));
            }
        }
        let steps = (first.len() + row.unseen).max(1);
        let [views, layouts, draws] = row.runs.map(|runs| runs as f64 / steps as f64);
        text.push_str(&format!(" {views:.2}, {layouts:.2}, {draws:.2} |"));
        for at in 0..stages.len() {
            let values: Vec<_> = row.shown.iter().map(|shown| shown.stages[at]).collect();
            text.push_str(&format!(" {:.1} |", rank(&values, 0.5)));
        }
        text.push('\n');
    }
    text
}

/// Every step that was shown, one line each.
pub fn csv_text(rows: &[Row]) -> String {
    let mut text = String::from("action,first_ms,last_ms");
    for (_, stage) in STAGES {
        text.push_str(&format!(",{stage}_ms"));
    }
    text.push('\n');
    for row in rows {
        for shown in &row.shown {
            let (first, last) = (shown.first, shown.last);
            text.push_str(&format!("\"{}\",{first:.3},{last:.3}", row.name));
            for stage in shown.stages {
                text.push_str(&format!(",{stage:.3}"));
            }
            text.push('\n');
        }
    }
    text
}
