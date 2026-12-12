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
    BlockDiagram, Connection, DiagramChange, Endpoint, Interface, LabelSide, RoutedConnection,
    distance_to_segment,
};
use signex_types::schematic::Point as MmPoint;
use uuid::Uuid;

use super::canvas::{CanvasLook, Fit, arrow_head};
use super::canvas_routes::label_anchor;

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
    /// already is, has no mark. A remove marks the connection it names. A
    /// mark's label side counts only the lanes `drawn` keeps, as the
    /// canvas's own routes do (#3466).
    pub fn of(
        diagram: &BlockDiagram,
        changes: &[DiagramChange],
        drawn: &dyn Fn(&Connection) -> bool,
    ) -> Self {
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
            Some(PendingMark {
                change,
                kind,
                connection: link.id,
                routed: scratch.routed_drawn(&link, drawn)?,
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
/// without changing either, nor Show GND.
#[derive(Debug, Default)]
pub(super) struct PendingMemo(RefCell<Option<MemoEntry>>);

type MemoEntry = (BlockDiagram, Vec<DiagramChange>, bool, Rc<PendingMarks>);

impl PendingMemo {
    /// The marks of `changes` on `diagram` as `look` draws it, labels
    /// sided by the lanes `look` shows.
    pub(super) fn of(
        &self,
        diagram: &BlockDiagram,
        changes: &[DiagramChange],
        look: CanvasLook,
    ) -> Rc<PendingMarks> {
        if changes.is_empty() {
            return Rc::default();
        }
        let mut kept = self.0.borrow_mut();
        if let Some((seen, listed, ground, marks)) = kept.as_ref()
            && seen == diagram
            && listed == changes
            && *ground == look.show_ground
        {
            return Rc::clone(marks);
        }
        let marks = Rc::new(drawn_marks(diagram, changes, look));
        let ground = look.show_ground;
        *kept = Some((diagram.clone(), changes.to_vec(), ground, Rc::clone(&marks)));
        marks
    }
}

/// The marks of `changes` on `diagram`, labels sided by the lanes `look`
/// shows.
pub(super) fn drawn_marks(
    diagram: &BlockDiagram,
    changes: &[DiagramChange],
    look: CanvasLook,
) -> PendingMarks {
    PendingMarks::of(diagram, changes, &|link| look.shows(link))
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
        let beside = word_anchor(at, mark.routed.label_side, mark.kind, look);
        frame.fill_text(canvas::Text {
            content: mark.label.clone(),
            position: beside,
            color: ink,
            size: iced::Pixels(word_size(look)),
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
            let (from, to) = strike(at, look);
            let slash = Path::line(from, to);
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

/// The text size of the word on a mark, px.
fn word_size(look: CanvasLook) -> f32 {
    look.text_size * 0.85
}

/// The height of the word's line, in text sizes. Not iced's: its
/// `canvas::Text` default is 1.2 and `LineHeight::default()` 1.375, and
/// neither is a const; 1.3 is kept so the marks do not move.
const LINE_HEIGHT: f32 = 1.3;

/// The slash through a removed connection's mark: across its label point
/// `at`, from bottom left to top right, px.
fn strike(at: Point, look: CanvasLook) -> (Point, Point) {
    let reach = look.slop * 1.2;
    (
        Point::new(at.x - reach, at.y + reach),
        Point::new(at.x + reach, at.y - reach),
    )
}

/// Where the word on a mark is centred, px: off its label point `at` on
/// the label's side, as a connection's label is; a removed one's further
/// off, so the slash keeps clear of it (#3466).
fn word_anchor(at: Point, side: LabelSide, kind: PendingKind, look: CanvasLook) -> Point {
    let label_off = look.text_size * 0.7;
    let off = match kind {
        PendingKind::Add => label_off,
        PendingKind::Remove => {
            let (_, top) = strike(at, look);
            let half_line = word_size(look) * LINE_HEIGHT / 2.0;
            label_off.max(at.y - top.y + half_line + look.slop * 0.25)
        }
    };
    label_anchor(at, side, off)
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

#[cfg(test)]
mod tests {
    use iced::Rectangle;

    use super::*;

    fn look(text_size: f32, slop: f32) -> CanvasLook {
        CanvasLook {
            background: Color::WHITE,
            block_fill: Color::WHITE,
            edge: Color::BLACK,
            text: Color::BLACK,
            text_secondary: Color::BLACK,
            accent: Color::BLACK,
            power: Color::BLACK,
            unlinked: Color::BLACK,
            added: Color::BLACK,
            moved: Color::BLACK,
            pending: Color::BLACK,
            text_size,
            slop,
            show_ground: false,
        }
    }

    /// The box the word `text` takes on a mark at `at`, px: a line tall and
    /// a generous 0.6 em a character wide.
    fn word_box(
        at: Point,
        side: LabelSide,
        kind: PendingKind,
        text: &str,
        look: CanvasLook,
    ) -> Rectangle {
        let centre = word_anchor(at, side, kind, look);
        let size = word_size(look);
        let (width, height) = (size * 0.6 * text.chars().count() as f32, size * LINE_HEIGHT);
        Rectangle {
            x: centre.x - width / 2.0,
            y: centre.y - height / 2.0,
            width,
            height,
        }
    }

    #[test]
    fn the_slash_through_a_removed_mark_keeps_off_its_word() {
        // #3466: the removed Regulator to MCU "+3V3" was struck through its
        // faded word. The slash still crosses the route at the label point.
        let at = Point::new(200.0, 150.0);
        for text_size in [11.0, 13.0, 16.0, 24.0] {
            for slop in [4.0, text_size * 0.4, text_size] {
                let look = look(text_size, slop);
                let (from, to) = strike(at, look);
                let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
                assert!(middle.distance(at) < 1e-3, "{middle:?}");
                let slash = Rectangle {
                    x: from.x.min(to.x),
                    y: from.y.min(to.y),
                    width: (to.x - from.x).abs(),
                    height: (to.y - from.y).abs(),
                };
                for side in [LabelSide::Above, LabelSide::Below] {
                    let word = word_box(at, side, PendingKind::Remove, "+3V3", look);
                    let meet = slash.x < word.x + word.width
                        && word.x < slash.x + slash.width
                        && slash.y < word.y + word.height
                        && word.y < slash.y + slash.height;
                    assert!(
                        !meet,
                        "{text_size} px, slop {slop}, {side:?}: {slash:?} meets {word:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_added_mark_keeps_its_word_where_a_label_sits() {
        let (at, look) = (Point::new(200.0, 150.0), look(13.0, 5.2));
        let added = word_anchor(at, LabelSide::Above, PendingKind::Add, look);
        assert_eq!(added, label_anchor(at, LabelSide::Above, 13.0 * 0.7));
    }

    /// #3466: with Show GND off, the removed "+5V" whose only partner lane
    /// is a hidden ground keeps its faded word above, as the canvas's own
    /// label would sit; with Show GND on it is the lower lane, word below.
    #[test]
    fn a_removed_mark_beside_a_hidden_ground_keeps_its_word_above() {
        use signex_types::block_diagram::BlockFields;
        use signex_types::object_id::SequentialIds;
        let mut ids = SequentialIds::default();
        let mut d = BlockDiagram::new();
        let a = d.add_block(&mut ids, BlockFields::named("A", MmPoint::new(0.0, 0.0)));
        let b = d.add_block(&mut ids, BlockFields::named("B", MmPoint::new(60.0, 0.0)));
        let (a, b) = (a.expect("A"), b.expect("B"));
        let edge = |block| Endpoint { block, port: None };
        let mut connect = |label| {
            d.connect(&mut ids, edge(a), edge(b), Interface::Power, label)
                .expect("connects")
        };
        let five = connect("+5V");
        connect("GND");
        let changes = vec![DiagramChange::ConnectionRemoved {
            connection: five,
            derived_from: "+5V".into(),
        }];
        let memo = PendingMemo::default();
        let side = |show_ground| {
            let drawn = CanvasLook {
                show_ground,
                ..look(13.0, 5.2)
            };
            let marks = memo.of(&d, &changes, drawn);
            let mark = marks.0.iter().find(|m| m.connection == five);
            mark.expect("a mark on +5V").routed.label_side
        };
        assert_eq!(side(false), LabelSide::Above);
        assert_eq!(side(true), LabelSide::Below);
    }
}
