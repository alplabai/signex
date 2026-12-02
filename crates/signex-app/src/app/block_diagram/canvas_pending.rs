//! The connections a pending Re-sync would add or remove, on the canvas
//! (#3227, after the sync check of #3179): an add is drawn dashed in the
//! amber "changed" ink along the route it would take, a remove in the same
//! ink faded with a slash through it. They come from the check's change list
//! (`SyncStatus::changes`), the one list the banner shows, and are view state
//! only: nothing is written to the `.snxblk` until Re-sync. Hovering a mark
//! shows its line of the list; a click names its change (`ChangeClicked`).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::{Color, Point, Size, alignment};
use signex_types::block_diagram::{
    BlockDiagram, Connection, DiagramChange, Endpoint, Interface, RoutedConnection,
    distance_to_segment,
};
use signex_types::schematic::Point as MmPoint;
use uuid::Uuid;

use super::canvas::{CanvasLook, Fit, arrow_head};

/// The worded line of each change that has a mark, by its place in the list.
pub type PendingTips = BTreeMap<usize, String>;

/// Which way a pending change goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    Add,
    Remove,
}

/// One pending connection: its change in the list and its route.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingMark {
    /// The place of its change in `SyncStatus::changes`.
    pub change: usize,
    pub kind: PendingKind,
    pub connection: Uuid,
    pub routed: RoutedConnection,
    /// The text drawn on it: the net it is made from, or the label it has.
    pub label: String,
    /// A ground connection to remove, which Show GND hides.
    ground: bool,
}

/// The marks of one diagram and its change list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PendingMarks(pub Vec<PendingMark>);

impl PendingMarks {
    /// The marks `changes` make on `diagram`. An add is routed in a copy of
    /// the diagram that holds it, so it takes the lane Re-sync would give it
    /// (#3181); one whose blocks are not in the diagram, or whose connection
    /// already is, has no mark. A remove marks the connection it names.
    pub fn of(diagram: &BlockDiagram, changes: &[DiagramChange]) -> Self {
        let mut wanted: Vec<(usize, PendingKind, Connection)> = Vec::new();
        for (change, entry) in changes.iter().enumerate() {
            match entry {
                DiagramChange::ConnectionAdded {
                    connection,
                    derived_from,
                    from,
                    to,
                } if diagram.connection(*connection).is_none()
                    && diagram.block(*from).is_some()
                    && diagram.block(*to).is_some() =>
                {
                    let end = |block| Endpoint { block, port: None };
                    let link = Connection {
                        id: *connection,
                        from: end(*from),
                        to: end(*to),
                        interface: Interface::Signal,
                        label: derived_from.clone(),
                        derived_from: Some(derived_from.clone()),
                    };
                    wanted.push((change, PendingKind::Add, link));
                }
                DiagramChange::ConnectionRemoved { connection, .. } => {
                    if let Some(link) = diagram.connection(*connection) {
                        wanted.push((change, PendingKind::Remove, link.clone()));
                    }
                }
                _ => {}
            }
        }
        if wanted.is_empty() {
            return Self::default();
        }
        let mut scratch = diagram.clone();
        let added = wanted
            .iter()
            .filter(|(_, kind, _)| *kind == PendingKind::Add);
        scratch
            .connections
            .extend(added.map(|(_, _, link)| link.clone()));
        let marks = wanted.into_iter().filter_map(|(change, kind, link)| {
            let points = scratch.route(&link)?;
            let label = scratch.route_label_point(&points);
            Some(PendingMark {
                change,
                kind,
                connection: link.id,
                routed: RoutedConnection {
                    id: link.id,
                    points,
                    label,
                },
                ground: kind == PendingKind::Remove && super::is_ground_link(&link),
                label: link.label,
            })
        });
        Self(marks.collect())
    }

    /// The marks drawn and picked: a removed ground only with Show GND.
    fn shown(&self, show_ground: bool) -> impl Iterator<Item = &PendingMark> {
        self.0.iter().filter(move |m| show_ground || !m.ground)
    }

    /// Whether connection `id` is one a pending change removes: its mark
    /// draws it, so the canvas does not draw it twice.
    pub fn removes(&self, id: Uuid) -> bool {
        (self.0.iter()).any(|m| m.kind == PendingKind::Remove && m.connection == id)
    }

    /// The change whose mark passes within `tolerance` mm of `p`, nearest
    /// first.
    pub fn at(&self, p: MmPoint, tolerance: f64, show_ground: bool) -> Option<usize> {
        self.shown(show_ground)
            .map(|m| {
                let near = (m.routed.points.windows(2))
                    .map(|w| distance_to_segment(p, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                (m.change, near)
            })
            .filter(|(_, near)| *near <= tolerance)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(change, _)| change)
    }
}

/// The marks of the last diagram and change list the canvas drew, kept in
/// its widget state as `RouteMemo` keeps routes: a pan or a zoom redraws
/// without changing either.
#[derive(Debug, Default)]
pub(super) struct PendingMemo(RefCell<Option<MemoEntry>>);

type MemoEntry = (BlockDiagram, Vec<DiagramChange>, Rc<PendingMarks>);

impl PendingMemo {
    pub(super) fn of(&self, diagram: &BlockDiagram, changes: &[DiagramChange]) -> Rc<PendingMarks> {
        if changes.is_empty() {
            return Rc::default();
        }
        let mut kept = self.0.borrow_mut();
        if let Some((seen, listed, marks)) = kept.as_ref()
            && seen == diagram
            && listed == changes
        {
            return Rc::clone(marks);
        }
        let marks = Rc::new(PendingMarks::of(diagram, changes));
        *kept = Some((diagram.clone(), changes.to_vec(), Rc::clone(&marks)));
        marks
    }
}

/// Draw `marks`; the one of change `hover` heavier, with its line of `tips`.
pub fn draw_pending(
    frame: &mut Frame,
    fit: Fit,
    marks: &PendingMarks,
    look: CanvasLook,
    tips: &PendingTips,
    hover: Option<usize>,
) {
    let mut tip = None;
    for mark in marks.shown(look.show_ground) {
        let hovered = hover == Some(mark.change);
        let at = fit.to_screen(mark.routed.label);
        draw_mark(frame, fit, mark, look, hovered);
        if hovered && let Some(line) = tips.get(&mark.change) {
            tip = Some((at, line));
        }
    }
    if let Some((at, line)) = tip {
        draw_tip(frame, at, line, look);
    }
}

fn draw_mark(frame: &mut Frame, fit: Fit, mark: &PendingMark, look: CanvasLook, hovered: bool) {
    let points: Vec<Point> = (mark.routed.points.iter())
        .map(|p| fit.to_screen(*p))
        .collect();
    let path = Path::new(|b| {
        if let Some(first) = points.first() {
            b.move_to(*first);
            for point in &points[1..] {
                b.line_to(*point);
            }
        }
    });
    let heavier = if hovered { 1.0 } else { 0.0 };
    let at = fit.to_screen(mark.routed.label);
    let word = |frame: &mut Frame, ink: Color| {
        let above = Point::new(at.x, at.y - look.text_size * 0.7);
        frame.fill_text(canvas::Text {
            content: mark.label.clone(),
            position: above,
            color: ink,
            size: iced::Pixels(look.text_size * 0.85),
            align_x: iced::advanced::text::Alignment::Center,
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    };
    match mark.kind {
        PendingKind::Add => {
            let dash = [look.slop * 1.2, look.slop * 0.8];
            let stroke = Stroke {
                line_dash: LineDash {
                    segments: &dash,
                    offset: 0,
                },
                ..Stroke::default()
                    .with_color(look.pending)
                    .with_width(2.0 + heavier)
            };
            frame.stroke(&path, stroke);
            if let [.., before, last] = points.as_slice() {
                frame.fill(&arrow_head(*before, *last, look.slop * 0.8), look.pending);
            }
            word(frame, look.pending);
        }
        PendingKind::Remove => {
            let faded = Color {
                a: 0.5,
                ..look.pending
            };
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(faded)
                    .with_width(1.5 + heavier),
            );
            let reach = look.slop * 1.2;
            let slash = Path::line(
                Point::new(at.x - reach, at.y + reach),
                Point::new(at.x + reach, at.y - reach),
            );
            frame.stroke(
                &slash,
                Stroke::default()
                    .with_color(look.pending)
                    .with_width(2.5 + heavier),
            );
            word(frame, faded);
        }
    }
}

/// The hovered mark's line of the change list, in a pill under the mark.
fn draw_tip(frame: &mut Frame, at: Point, line: &str, look: CanvasLook) {
    let height = look.text_size * 1.5;
    let width = look.text_size * 0.55 * line.chars().count() as f32 + look.text_size;
    let top_left = Point::new(at.x - width / 2.0, at.y + look.text_size * 0.9);
    let pill = Path::rectangle(top_left, Size::new(width, height));
    frame.fill(&pill, look.background);
    frame.fill(
        &pill,
        Color {
            a: 0.18,
            ..look.pending
        },
    );
    frame.stroke(
        &pill,
        Stroke::default().with_color(look.pending).with_width(1.0),
    );
    frame.fill_text(canvas::Text {
        content: line.to_string(),
        position: Point::new(at.x, top_left.y + height / 2.0),
        color: look.text,
        size: iced::Pixels(look.text_size * 0.9),
        align_x: iced::advanced::text::Alignment::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}
