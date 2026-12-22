//! Extension canvas marks (#3068) as the schematic and board canvases draw
//! them: anchored in document mm, placed in screen px with the canvas's own
//! camera every frame (so they follow zoom and pan), and drawn in the
//! Graphite status inks above the content and below the selection, a
//! group's wash under the content where the canvas draws it there (#4189).
//! Pure but for the drawing; nothing here reaches a document. Rules:
//! `docs/EXTENSION_API.md`, "Canvas marks".

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};
use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;
use uuid::Uuid;

use crate::extension::points::{CanvasMark, MarkAnchor, MarkStyle, MarkTone};
use crate::render_config::to_iced;
use crate::styles::tokens::resolve;
use crate::styles::typography::DEFAULT_BASE_SIZE;
use crate::styles::{Radii, TextScale};

mod group_area;

pub(crate) use group_area::{GroupBox, fill_group_washes, group_lines, stroke_group_lines};

/// Space between an object and its outline, in screen px.
pub(crate) const PAD_PX: f32 = 4.0;
/// The ring around a point, and the dot of a tinted point.
const RING_PX: f32 = 7.0;
const DOT_PX: f32 = 4.0;
const PIN_PX: f32 = 3.0;
pub(crate) const OUTLINE_PX: f32 = 1.5;
/// Dash and gap of a dashed outline (mockup row 205 draws 5 / 3).
pub(crate) const DASH_PX: [f32; 2] = [5.0, 3.0];
const RADIUS_PX: f32 = 3.0;
/// Alpha of a tint over its object, so the object still reads.
pub(crate) const TINT_ALPHA: f32 = 0.35;
/// Alpha of a ghost's wash: fainter than a tint, as nothing is under it.
pub(crate) const GHOST_WASH_ALPHA: f32 = 0.2;
/// Alpha of a group's wash (#4150): faint, so the objects read through it.
pub(crate) const GROUP_FILL_ALPHA: f32 = 0.09;
/// The width of a group's dashed line, px.
pub(crate) const GROUP_LINE_PX: f32 = 1.0;
/// Dash and gap of a group's line: finer than an outline's [`DASH_PX`].
pub(crate) const GROUP_DASH_PX: [f32; 2] = [4.0, 3.0];
/// The text size of a badge and a note, from the type scale.
const TEXT_PX: f32 = crate::styles::TypeScale::DEFAULT.caption;
/// The width of the library book before a device sheet symbol's link.
const BOOK_PX: f32 = TEXT_PX;

/// A box in document mm: `[min_x, min_y, max_x, max_y]`.
pub(crate) type WorldBox = [f64; 4];

/// The box of a group mark at one text size, in screen px: the room it
/// leaves around its object (the body and its designator and value) and its
/// corner radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GroupLook {
    pub(crate) pad: f32,
    pub(crate) radius: f32,
}

impl GroupLook {
    /// The look before a text size is given: an outline's pad and a tint's
    /// corners. A canvas layer sets the live one with [`MarkInk::at_scale`].
    const UNSIZED: Self = Self {
        pad: PAD_PX,
        radius: RADIUS_PX,
    };

    /// The look at `scale`: the widest spacing step around the object, and
    /// the button radius grown with the text.
    pub(crate) fn at(scale: TextScale) -> Self {
        Self {
            pad: scale.spacing.xl,
            radius: Radii::GRAPHITE.button * scale.base() / DEFAULT_BASE_SIZE,
        }
    }

    /// The look at `scale`, or before a text size is given with `None`.
    pub(crate) fn sized(scale: Option<TextScale>) -> Self {
        scale.map_or(Self::UNSIZED, Self::at)
    }
}

/// The Graphite inks a mark is drawn in, and the group box's look.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MarkInk {
    group: GroupLook,
    accent: (Color, Color),
    info: (Color, Color),
    warn: (Color, Color),
    err: (Color, Color),
    ok: (Color, Color),
    note_fill: Color,
    note_text: Color,
    badge_text: Color,
}

impl MarkInk {
    pub(crate) fn from_tokens(tokens: &ThemeTokens) -> Self {
        let r = resolve(tokens);
        Self {
            group: GroupLook::UNSIZED,
            // An accent mark is drawn copper on the canvas, like the canvas
            // highlights, not a selected row or a chip (#3245).
            // ast-grep-ignore: no-copper-wash
            accent: (to_iced(&tokens.accent), r.accent_soft),
            info: (r.info, r.info_soft),
            warn: (to_iced(&tokens.warning), r.warn_soft),
            err: (to_iced(&tokens.error), r.err_soft),
            ok: (to_iced(&tokens.success), r.ok_soft),
            note_fill: r.raised,
            note_text: to_iced(&tokens.text),
            // The ink on a strong fill: the accent text ink is copper on
            // copper there and cannot be read.
            badge_text: r.primary_ink,
        }
    }

    /// These inks with the group box sized for `scale`.
    #[must_use]
    pub(crate) fn at_scale(self, scale: TextScale) -> Self {
        Self {
            group: GroupLook::at(scale),
            ..self
        }
    }

    /// The text ink on a strong fill (a badge's).
    pub(crate) fn on_strong(&self) -> Color {
        self.badge_text
    }

    /// The strong and the soft ink of `tone`.
    pub(crate) fn of(&self, tone: MarkTone) -> (Color, Color) {
        match tone {
            MarkTone::Info => self.info,
            MarkTone::Warning => self.warn,
            MarkTone::Error => self.err,
            MarkTone::Success => self.ok,
            MarkTone::Accent => self.accent,
        }
    }
}

/// What a mark draws, its text in the window's language.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MarkKind {
    Outline,
    /// A dashed line around the object: the host's mark on text drawn in a
    /// stand-in font (#3401). Extensions do not draw it.
    DashedOutline,
    Tint,
    Badge(String),
    Note(String),
    /// A faint wash in a dashed box around the object (#4150).
    Group,
    /// A line above the object's left edge with the library book before
    /// it: a device sheet symbol's link (#3511). Extensions do not draw it.
    Link(String),
    /// A pill under the object's left edge in the soft ink: a device sheet
    /// symbol whose library sheet changed (#3511). Extensions do not draw it.
    Pill(String),
    /// A dashed box of `w_mm` by `h_mm` from a point anchor, its top-left
    /// corner, unpadded: a sheet keepout (#3666). Extensions do not draw it.
    Area {
        w_mm: f64,
        h_mm: f64,
    },
}

/// A mark ready for a canvas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkInput {
    pub anchor: MarkAnchor,
    pub kind: MarkKind,
    pub tone: MarkTone,
}

/// The marks one canvas draws this frame and the inks it draws them in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkLayer {
    pub inputs: Vec<MarkInput>,
    pub ink: MarkInk,
    /// The sheet's edit preview, drawn over its content (schematic only).
    pub pending: Option<crate::canvas::preview_layer::PendingGhost>,
}

impl MarkLayer {
    /// The marks `marks` hold, in `i18n`'s language, `tokens`' inks and the
    /// sizes of `scale`; `None` when there are none, so a canvas with no
    /// mark draws no layer.
    pub(crate) fn of<'a>(
        marks: impl IntoIterator<Item = &'a CanvasMark>,
        i18n: &I18n,
        tokens: &ThemeTokens,
        scale: TextScale,
    ) -> Option<Self> {
        let inputs = inputs(marks, i18n);
        (!inputs.is_empty()).then(|| Self {
            inputs,
            ink: MarkInk::from_tokens(tokens).at_scale(scale),
            pending: None,
        })
    }
}

/// `marks` with their texts rendered in `i18n`'s language.
pub(crate) fn inputs<'a>(
    marks: impl IntoIterator<Item = &'a CanvasMark>,
    i18n: &I18n,
) -> Vec<MarkInput> {
    marks
        .into_iter()
        .map(|mark| MarkInput {
            anchor: mark.anchor.clone(),
            kind: match &mark.style {
                MarkStyle::Tint => MarkKind::Tint,
                MarkStyle::Badge(text) => MarkKind::Badge(text.render(i18n)),
                MarkStyle::Note(text) => MarkKind::Note(text.render(i18n)),
                MarkStyle::Group => MarkKind::Group,
                _ => MarkKind::Outline,
            },
            tone: mark.tone,
        })
        .collect()
}

/// A mark placed on the screen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScreenMark {
    Outline {
        rect: Rectangle,
        ink: Color,
    },
    DashedOutline {
        rect: Rectangle,
        ink: Color,
    },
    Tint {
        rect: Rectangle,
        ink: Color,
    },
    /// A wash of `ink` at [`GROUP_FILL_ALPHA`] in a dashed box of `ink`
    /// with corners of `radius`; the group boxes of one ink are drawn as
    /// one area ([`fill_group_washes`], [`stroke_group_lines`]).
    Group {
        rect: Rectangle,
        ink: Color,
        radius: f32,
    },
    Ring {
        at: Point,
        ink: Color,
    },
    Dot {
        at: Point,
        ink: Color,
    },
    Badge {
        at: Point,
        text: String,
        fill: Color,
        ink: Color,
    },
    Note {
        pin: Point,
        text: String,
        edge: Color,
        fill: Color,
        ink: Color,
    },
    /// `at` is the object's top-left corner; the line sits above it.
    Link {
        at: Point,
        text: String,
        ink: Color,
    },
    /// `at` is the object's bottom-left corner; the pill hangs below it.
    Pill {
        at: Point,
        text: String,
        fill: Color,
        ink: Color,
    },
    /// Where a removed object was (#3896): a dashed, crossed box in `edge`
    /// over a faint `wash`.
    Ghost {
        rect: Rectangle,
        edge: Color,
        wash: Color,
    },
}

/// Place `marks`: an object anchor by `object_box` (`None`: the document
/// does not hold it, and the mark is not drawn), a several-object anchor by
/// the union of its objects' boxes, each corner of a box and a
/// point through `to_screen`, the canvas's camera now.
pub(crate) fn place(
    marks: &[MarkInput],
    object_box: impl Fn(Uuid) -> Option<WorldBox>,
    to_screen: impl Fn(f64, f64) -> Point,
    ink: &MarkInk,
) -> Vec<ScreenMark> {
    place_with_group_boxes(marks, &object_box, &object_box, to_screen, ink)
}

/// [`place`], a group mark framing its object by `group_box`: the object
/// with the texts that belong to it (a part's designator, value and shown
/// parameters), where `object_box` is the object alone.
pub(crate) fn place_with_group_boxes(
    marks: &[MarkInput],
    object_box: impl Fn(Uuid) -> Option<WorldBox>,
    group_box: impl Fn(Uuid) -> Option<WorldBox>,
    to_screen: impl Fn(f64, f64) -> Point,
    ink: &MarkInk,
) -> Vec<ScreenMark> {
    marks
        .iter()
        .filter_map(|mark| {
            let (strong, soft) = ink.of(mark.tone);
            let pad = match mark.kind {
                MarkKind::Group => ink.group.pad,
                _ => PAD_PX,
            };
            let framed = |id: Uuid| match mark.kind {
                MarkKind::Group => group_box(id),
                _ => object_box(id),
            };
            let rect = match &mark.anchor {
                MarkAnchor::Object(id) => Some(screen_box(framed(*id)?, &to_screen, pad)),
                MarkAnchor::Objects(ids) => {
                    let all = union_box(ids.iter().filter_map(|id| framed(*id)))?;
                    Some(screen_box(all, &to_screen, pad))
                }
                MarkAnchor::Ghost { .. } => {
                    Some(screen_box(ghost_box(&mark.anchor)?, &to_screen, pad))
                }
                _ => None,
            };
            let at = match mark.anchor {
                MarkAnchor::Point { x_mm, y_mm } => to_screen(x_mm, y_mm),
                _ => rect.map(|r| Point::new(r.x + r.width, r.y))?,
            };
            if let Some(ghost) = place_ghost(mark, rect, (strong, soft)) {
                return Some(ghost);
            }
            Some(match (&mark.kind, rect) {
                (MarkKind::Outline, Some(rect)) => ScreenMark::Outline { rect, ink: strong },
                (MarkKind::Outline | MarkKind::DashedOutline | MarkKind::Group, None) => {
                    ScreenMark::Ring { at, ink: strong }
                }
                (MarkKind::Group, Some(rect)) => ScreenMark::Group {
                    rect,
                    ink: strong,
                    radius: ink.group.radius,
                },
                (MarkKind::DashedOutline, Some(rect)) => {
                    ScreenMark::DashedOutline { rect, ink: strong }
                }
                (MarkKind::Tint, Some(rect)) => ScreenMark::Tint { rect, ink: soft },
                (MarkKind::Tint, None) => ScreenMark::Dot { at, ink: strong },
                (MarkKind::Badge(text), _) => ScreenMark::Badge {
                    at,
                    text: text.clone(),
                    fill: strong,
                    ink: ink.badge_text,
                },
                (MarkKind::Note(text), _) => ScreenMark::Note {
                    pin: at,
                    text: text.clone(),
                    edge: strong,
                    fill: ink.note_fill,
                    ink: ink.note_text,
                },
                (MarkKind::Link(text), rect) => ScreenMark::Link {
                    at: rect.map_or(at, |r| r.position()),
                    text: text.clone(),
                    ink: strong,
                },
                (MarkKind::Pill(text), rect) => ScreenMark::Pill {
                    at: rect.map_or(at, |r| Point::new(r.x, r.y + r.height)),
                    text: text.clone(),
                    fill: soft,
                    ink: strong,
                },
                (MarkKind::Area { w_mm, h_mm }, _) => {
                    let MarkAnchor::Point { x_mm, y_mm } = mark.anchor else {
                        return None;
                    };
                    let far = to_screen(x_mm + w_mm, y_mm + h_mm);
                    let corner = Point::new(at.x.min(far.x), at.y.min(far.y));
                    let size = Size::new((far.x - at.x).abs(), (far.y - at.y).abs());
                    ScreenMark::DashedOutline {
                        rect: Rectangle::new(corner, size),
                        ink: strong,
                    }
                }
            })
        })
        .collect()
}

/// The box a ghost anchor holds; `None` for any other anchor and for a box
/// with a non-finite corner, which is not drawn.
fn ghost_box(anchor: &MarkAnchor) -> Option<WorldBox> {
    let MarkAnchor::Ghost {
        min_x_mm,
        min_y_mm,
        max_x_mm,
        max_y_mm,
    } = *anchor
    else {
        return None;
    };
    let world = [min_x_mm, min_y_mm, max_x_mm, max_y_mm];
    world.iter().all(|v| v.is_finite()).then_some(world)
}

/// The box around every box of `boxes`; `None` for no box.
pub(crate) fn union_box(boxes: impl IntoIterator<Item = WorldBox>) -> Option<WorldBox> {
    boxes.into_iter().reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

/// An `Outline` or `Tint` on a ghost anchor, placed at `rect`: the ghost;
/// `None` for any other mark, which places as on a live object.
fn place_ghost(
    mark: &MarkInput,
    rect: Option<Rectangle>,
    (strong, soft): (Color, Color),
) -> Option<ScreenMark> {
    let ghostly = matches!(mark.kind, MarkKind::Outline | MarkKind::Tint);
    let rect = rect.filter(|_| ghostly && matches!(mark.anchor, MarkAnchor::Ghost { .. }))?;
    Some(ScreenMark::Ghost {
        rect,
        edge: strong,
        wash: soft,
    })
}

/// The screen box around `world`, padded by [`PAD_PX`].
pub(crate) fn screen_rect(world: WorldBox, to_screen: &impl Fn(f64, f64) -> Point) -> Rectangle {
    screen_box(world, to_screen, PAD_PX)
}

/// The screen box around `world`, `pad` px out on every side: all four
/// corners go through `to_screen`, since a turned board view turns the box.
fn screen_box(world: WorldBox, to_screen: &impl Fn(f64, f64) -> Point, pad: f32) -> Rectangle {
    let [x0, y0, x1, y1] = world;
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| to_screen(x, y));
    let min_x = corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let min_y = corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    Rectangle::new(
        Point::new(min_x - pad, min_y - pad),
        Size::new(max_x - min_x + 2.0 * pad, max_y - min_y + 2.0 * pad),
    )
}

/// Draw `marks`: the group washes first ([`draw_washes`]), then
/// [`draw_over`]. A canvas that draws its content between the two calls
/// them itself.
pub(crate) fn draw(frame: &mut Frame, marks: &[ScreenMark]) {
    draw_washes(frame, marks);
    draw_over(frame, marks);
}

/// The washes of the group marks in `marks`, joined per ink
/// ([`fill_group_washes`]): drawn under the content (#4189).
pub(crate) fn draw_washes<R: GeometryRenderer>(frame: &mut canvas::Frame<R>, marks: &[ScreenMark]) {
    fill_group_washes(frame, &group_boxes(marks));
}

/// Draw `marks` in order but for the group washes: the group lines, joined
/// per ink ([`group_lines`]), each take the place of its last group.
pub(crate) fn draw_over(frame: &mut Frame, marks: &[ScreenMark]) {
    let font = crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT);
    let line = |ink: Color| Stroke::default().with_color(ink).with_width(OUTLINE_PX);
    let areas = group_lines(&group_boxes(marks), frame.size());
    let mut nth_group = 0;
    for mark in marks {
        match mark {
            ScreenMark::Outline { rect, ink } => {
                let path = Path::rounded_rectangle(rect.position(), rect.size(), RADIUS_PX.into());
                frame.stroke(&path, line(*ink));
            }
            ScreenMark::DashedOutline { rect, ink } => {
                let path = Path::rectangle(rect.position(), rect.size());
                frame.stroke(&path, dashed(*ink, OUTLINE_PX));
            }
            ScreenMark::Group { .. } => {
                for area in areas.iter().filter(|a| a.last == nth_group) {
                    area.stroke(frame);
                }
                nth_group += 1;
            }
            ScreenMark::Tint { rect, ink } => {
                let path = Path::rounded_rectangle(rect.position(), rect.size(), RADIUS_PX.into());
                frame.fill(
                    &path,
                    Color {
                        a: TINT_ALPHA,
                        ..*ink
                    },
                );
            }
            ScreenMark::Ring { at, ink } => frame.stroke(&Path::circle(*at, RING_PX), line(*ink)),
            ScreenMark::Dot { at, ink } => frame.fill(&Path::circle(*at, DOT_PX), *ink),
            ScreenMark::Badge {
                at,
                text,
                fill,
                ink,
            } => {
                let size = text_box(text);
                let top_left = Point::new(at.x - size.width / 2.0, at.y - size.height / 2.0);
                let pill = Path::rounded_rectangle(top_left, size, (size.height / 2.0).into());
                frame.fill(&pill, *fill);
                frame.fill_text(label(text, top_left, *ink, font));
            }
            ScreenMark::Note {
                pin,
                text,
                edge,
                fill,
                ink,
            } => {
                frame.fill(&Path::circle(*pin, PIN_PX), *edge);
                let size = text_box(text);
                let top_left = Point::new(pin.x + 2.0 * PAD_PX, pin.y - size.height - PAD_PX);
                let card = Path::rounded_rectangle(top_left, size, RADIUS_PX.into());
                frame.fill(&card, *fill);
                frame.stroke(&card, line(*edge));
                frame.fill_text(label(text, top_left, *ink, font));
            }
            ScreenMark::Link { at, text, ink } => {
                let top_left = Point::new(at.x, at.y - text_box(text).height);
                let book = Point::new(top_left.x, top_left.y + PAD_PX / 2.0);
                draw_book(frame, book, *ink);
                let after_book = Point::new(top_left.x + BOOK_PX, top_left.y);
                frame.fill_text(label(text, after_book, *ink, font));
            }
            ScreenMark::Pill {
                at,
                text,
                fill,
                ink,
            } => {
                let top_left = Point::new(at.x, at.y + PAD_PX);
                let pill = Path::rounded_rectangle(top_left, text_box(text), RADIUS_PX.into());
                frame.fill(&pill, *fill);
                frame.fill_text(label(text, top_left, *ink, font));
            }
            ScreenMark::Ghost { rect, edge, wash } => draw_ghost(frame, *rect, *edge, *wash),
        }
    }
}

/// A ghost: a faint wash, a dashed box and its two diagonals, so it reads
/// as gone next to a live object's solid, rounded outline.
fn draw_ghost(frame: &mut Frame, rect: Rectangle, edge: Color, wash: Color) {
    let box_path = Path::rectangle(rect.position(), rect.size());
    frame.fill(
        &box_path,
        Color {
            a: GHOST_WASH_ALPHA,
            ..wash
        },
    );
    let dashed = dashed(edge, OUTLINE_PX);
    let (x0, y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
    let cross = Path::new(|p| {
        p.move_to(Point::new(x0, y0));
        p.line_to(Point::new(x1, y1));
        p.move_to(Point::new(x1, y0));
        p.line_to(Point::new(x0, y1));
    });
    frame.stroke(&box_path, dashed);
    frame.stroke(&cross, dashed);
}

/// A group: its faint wash over `rect`, then the thin dashed line around
/// it, both with corners of `radius`.
#[cfg(test)]
pub(crate) fn draw_group<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    rect: Rectangle,
    ink: Color,
    radius: f32,
) {
    let group = [GroupBox { rect, ink, radius }];
    fill_group_washes(frame, &group);
    stroke_group_lines(frame, &group);
}

/// The boxes of the group marks in `marks`, in order.
fn group_boxes(marks: &[ScreenMark]) -> Vec<GroupBox> {
    marks
        .iter()
        .filter_map(|mark| match *mark {
            ScreenMark::Group { rect, ink, radius } => Some(GroupBox { rect, ink, radius }),
            _ => None,
        })
        .collect()
}

/// A `width` px line of `ink` in the marks' dash ([`DASH_PX`]).
pub(crate) fn dashed(ink: Color, width: f32) -> Stroke<'static> {
    dashed_in(ink, width, &DASH_PX)
}

/// A group's line: [`GROUP_LINE_PX`] of `ink` in [`GROUP_DASH_PX`].
pub(crate) fn group_line(ink: Color) -> Stroke<'static> {
    dashed_in(ink, GROUP_LINE_PX, &GROUP_DASH_PX)
}

fn dashed_in(ink: Color, width: f32, dash: &'static [f32]) -> Stroke<'static> {
    Stroke {
        line_dash: canvas::LineDash {
            segments: dash,
            offset: 0,
        },
        ..Stroke::default().with_color(ink).with_width(width)
    }
}

/// The wash a group mark fills its box with: `ink` at [`GROUP_FILL_ALPHA`].
pub(crate) fn group_wash(ink: Color) -> Color {
    Color {
        a: GROUP_FILL_ALPHA,
        ..ink
    }
}

/// The library book glyph before a link: two pages meeting at the spine,
/// `BOOK_PX` wide, from `top_left`.
fn draw_book(frame: &mut Frame, top_left: Point, ink: Color) {
    let page = Size::new(BOOK_PX / 2.0, TEXT_PX - 1.0);
    let right = Point::new(top_left.x + page.width, top_left.y);
    let stroke = Stroke::default().with_color(ink).with_width(1.0);
    frame.stroke(&Path::rectangle(top_left, page), stroke);
    frame.stroke(&Path::rectangle(right, page), stroke);
}

/// The box a one-line text takes, with room around it; the width is
/// estimated from the caption size, as the canvas has no text measure.
pub(crate) fn text_box(text: &str) -> Size {
    let chars = text.chars().count() as f32;
    Size::new(chars * TEXT_PX * 0.6 + 2.0 * PAD_PX, TEXT_PX + PAD_PX)
}

pub(crate) fn label(text: &str, top_left: Point, ink: Color, font: iced::Font) -> canvas::Text {
    canvas::Text {
        content: text.to_string(),
        position: Point::new(top_left.x + PAD_PX, top_left.y + PAD_PX / 2.0),
        color: ink,
        size: iced::Pixels(TEXT_PX),
        font,
        ..canvas::Text::default()
    }
}

#[cfg(test)]
#[path = "canvas_marks_tests.rs"]
mod tests;
