//! Lay out a widget tree in a test and read back where its labels landed
//! (#623).
//!
//! The regression suite drives handlers through `Signex::update` and never
//! builds a laid-out widget tree, so no test could see a size or a position:
//! a button squeezed to a sliver with its label wrapped onto five lines
//! (#604) passed every gate. This lays an [`Element`] out against a window
//! size with a headless vello_cpu renderer, so text is measured with real
//! fonts, and reports the bounds of every text widget in it.
//!
//! The probe measures with the app's own fonts: the faces `main` registers
//! ([`crate::fonts::bundled::registered`]) are loaded once into iced's
//! global font system, and the default font is the UI font at its default
//! family (Inter), as `main` sets it when no other is saved. Widths do not
//! depend on the machine's fonts, so a layout that passes here passes on
//! CI. Still assert on relations rather than pixel counts: a label sits on
//! one line, a button is at least as wide as its label.

use std::sync::OnceLock;

use iced::advanced::widget::operation::{Text, TextInput};
use iced::advanced::widget::{Id, Operation, Tree};
use iced::advanced::{Layout, Widget as _, layout, renderer};
use iced::{Element, Pixels, Rectangle, Size, Theme};

/// One text widget as laid out: its content and its bounds in window
/// coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LaidOutText {
    pub text: String,
    pub bounds: Rectangle,
}

/// Every text widget of `element` laid out in a window of `window`, in
/// tree order.
pub(crate) fn lay_out_texts<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<LaidOutText> {
    let mut collect = CollectTexts(Vec::new());
    operate_laid_out(element, window, &mut collect);
    collect.0
}

/// Every text input of `element` laid out in a window of `window`, in tree
/// order, with what it shows: its value, or its placeholder while empty.
/// [`lay_out_texts`] does not list them: an input is not a text widget.
pub(crate) fn lay_out_inputs<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<LaidOutText> {
    let mut collect = CollectInputs(Vec::new());
    operate_laid_out(element, window, &mut collect);
    collect.0
}

/// Every container of `element` that carries an id, laid out in a window of
/// `window`, in tree order: its id and its bounds in window coordinates
/// (outside any scrolled content).
pub(crate) fn lay_out_containers<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<(Id, Rectangle)> {
    let mut collect = CollectContainers(Vec::new());
    operate_laid_out(element, window, &mut collect);
    collect.0
}

/// The bounds of every frame of `element` (a container or a button, with or
/// without an id) laid out in a window of `window`, in tree order.
pub(crate) fn lay_out_frames<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<Rectangle> {
    let mut collect = CollectFrames(Vec::new());
    operate_laid_out(element, window, &mut collect);
    collect.0
}

/// The smallest of `frames` around `inner` that is wider than it: the
/// button or the row a label sits in, not a box that only hugs the label.
/// A text widget's bounds can be as tall as its button, so only its ink
/// ([`ink_offset`]) says where its glyphs sit.
pub(crate) fn frame_around(frames: &[Rectangle], inner: Rectangle) -> Rectangle {
    let wider = frames.iter().filter(|f| f.width > inner.width + FRAME_EPS);
    smallest_holding(wider, inner)
        .unwrap_or_else(|| panic!("no frame around {inner:?} in {frames:#?}"))
}

/// The smallest of `frames` that holds `inner`, a frame that hugs it
/// exactly included.
pub(crate) fn smallest_frame_holding(frames: &[Rectangle], inner: Rectangle) -> Rectangle {
    smallest_holding(frames.iter(), inner)
        .unwrap_or_else(|| panic!("no frame around {inner:?} in {frames:#?}"))
}

/// The smallest of `frames` that holds `inner`, if one does.
fn smallest_holding<'a>(
    frames: impl Iterator<Item = &'a Rectangle>,
    inner: Rectangle,
) -> Option<Rectangle> {
    frames
        .filter(|f| {
            f.x <= inner.x + FRAME_EPS
                && f.y <= inner.y + FRAME_EPS
                && f.x + f.width + FRAME_EPS >= inner.x + inner.width
                && f.y + f.height + FRAME_EPS >= inner.y + inner.height
        })
        .min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
        .copied()
}

/// How far a frame may miss what it holds and still hold it.
const FRAME_EPS: f32 = 0.01;

/// How far the ink in the columns `cols` of `frame` sits below the frame's
/// vertical centre (negative: above), in `pixels` drawn `width` px wide by
/// [`draw_pixels`]. Ink is a pixel that differs by more than 40 in a channel
/// from the frame's own fill, read 3 px in from its left edge at its centre.
pub(crate) fn ink_offset(
    pixels: &[u8],
    width: usize,
    frame: Rectangle,
    cols: std::ops::Range<usize>,
) -> f32 {
    let at = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let paper = at(frame.x as usize + 3, frame.center_y() as usize);
    let (y0, y1) = (frame.y.ceil() as usize, frame.y + frame.height);
    let inked: Vec<usize> = (y0..y1 as usize)
        .filter(|&y| {
            cols.clone().any(|x| {
                let got = at(x, y);
                (0..3).any(|c| got[c].abs_diff(paper[c]) > 40)
            })
        })
        .collect();
    let (Some(top), Some(bottom)) = (inked.first(), inked.last()) else {
        panic!("no ink in {cols:?} of {frame:?}");
    };
    (*top as f32 + *bottom as f32 + 1.0) / 2.0 - frame.center_y()
}

/// How many columns the ink inside `bounds` spans, from its first inked
/// column to its last, in `pixels` drawn `width` px wide by
/// [`draw_pixels`]. Ink is a pixel that differs by more than 40 in a
/// channel from the one at the top-left corner of `bounds`, which must be
/// paper. A text in a box of fixed width has the box's bounds whatever its
/// face; the width of its ink still tells the faces apart.
pub(crate) fn ink_width(pixels: &[u8], width: usize, bounds: Rectangle) -> usize {
    let at = |x: usize, y: usize| {
        let i = (y * width + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let (x0, y0) = (bounds.x.floor() as usize, bounds.y.floor() as usize);
    let x1 = ((bounds.x + bounds.width).ceil() as usize).min(width);
    let y1 = ((bounds.y + bounds.height).ceil() as usize).min(pixels.len() / 4 / width);
    let paper = at(x0, y0);
    let inked: Vec<usize> = (x0..x1)
        .filter(|&x| {
            (y0..y1).any(|y| {
                let got = at(x, y);
                (0..3).any(|c| got[c].abs_diff(paper[c]) > 40)
            })
        })
        .collect();
    let (Some(first), Some(last)) = (inked.first(), inked.last()) else {
        panic!("no ink in {bounds:?}");
    };
    last - first + 1
}

/// The texts of the overlays `element` shows laid out in a window of
/// `window` with no cursor over it: an open drop-down's list, not a
/// tooltip, which opens only on hover.
pub(crate) fn lay_out_overlay_texts<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<LaidOutText> {
    let mut texts = CollectTexts(Vec::new());
    operate_overlays(element, window, &mut texts);
    texts.0
}

/// The frames (containers and buttons) of the overlays `element` shows laid
/// out in a window of `window` with no cursor over it, in window
/// coordinates and tree order: an open drop-down's card comes first.
pub(crate) fn lay_out_overlay_frames<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<Rectangle> {
    let mut frames = CollectFrames(Vec::new());
    operate_overlays(element, window, &mut frames);
    frames.0
}

/// The scrollables of the overlays `element` shows laid out in a window of
/// `window` with no cursor over it, in window coordinates and tree order.
pub(crate) fn lay_out_overlay_scrollables<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<LaidOutScroll> {
    let mut scrolls = CollectScrollables(Vec::new());
    operate_overlays(element, window, &mut scrolls);
    scrolls.0
}

/// Lay `element` out in a window of `window` and run `operation` over the
/// overlays it shows with no cursor over it.
fn operate_overlays<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    operation: &mut dyn Operation,
) {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let viewport = Rectangle::with_size(window);
    let layout = Layout::new(tree.size);
    let overlays = element.overlay(
        &mut tree,
        layout,
        &renderer,
        &viewport,
        iced::Vector::ZERO,
        window,
    );
    for mut overlay in overlays {
        overlay.as_overlay_mut().operate(&renderer, operation);
    }
}

/// Lay `element` out in a window of `window` and run `operation` over it.
pub(crate) fn operate_laid_out<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    operation: &mut dyn Operation,
) {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    // The fork's widgets build their child trees in `diff`, not in
    // `Tree::new`: lay out only after reconciling.
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let size = tree.size;
    element.operate(
        &mut tree,
        Layout::new(size),
        &Rectangle::with_size(size),
        &renderer,
        operation,
    );
}

/// The messages a left click on the centre of the text `label` publishes,
/// from a press and a release delivered to the laid-out `element`.
pub(crate) fn messages_on_click<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    label: &str,
) -> Vec<M> {
    messages_on_click_at(element, window, Some(label), iced::Point::ORIGIN)
}

/// [`messages_on_click`] at the centre of `label`, or at `point` when no
/// label is given.
pub(crate) fn messages_on_click_at<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    label: Option<&str>,
    point: iced::Point,
) -> Vec<M> {
    use iced::advanced::mouse;
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    // The fork's widgets build their child trees in `diff`, not in
    // `Tree::new`: lay out only after reconciling.
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let size = tree.size;
    let layout = Layout::new(size);
    let mut collect = CollectTexts(Vec::new());
    element.operate(
        &mut tree,
        layout,
        &Rectangle::with_size(size),
        &renderer,
        &mut collect,
    );
    let at = label.map_or(point, |label| find(&collect.0, label).bounds.center());
    deliver(
        &mut element,
        &mut tree,
        &renderer,
        window,
        at,
        &[
            mouse::Event::CursorMoved { position: at },
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ]
        .map(iced::Event::Mouse),
    )
}

/// The messages left clicks on the centres of `labels` publish, in order,
/// over one laid-out `element`, so a widget's state carries from one click
/// to the next (a control a click left open takes the following press).
pub(crate) fn messages_on_clicks<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    labels: &[&str],
) -> Vec<M> {
    use iced::advanced::mouse;
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let size = tree.size;
    let mut collect = CollectTexts(Vec::new());
    element.operate(
        &mut tree,
        Layout::new(size),
        &Rectangle::with_size(size),
        &renderer,
        &mut collect,
    );
    let mut published = Vec::new();
    for label in labels {
        let at = find(&collect.0, label).bounds.center();
        let click = [
            mouse::Event::CursorMoved { position: at },
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ]
        .map(iced::Event::Mouse);
        published.extend(deliver(
            &mut element,
            &mut tree,
            &renderer,
            window,
            at,
            &click,
        ));
    }
    published
}

/// The messages one wheel `delta` at `point` publishes from the laid-out
/// `element`.
pub(crate) fn messages_on_scroll_at<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    point: iced::Point,
    delta: iced::mouse::ScrollDelta,
) -> Vec<M> {
    messages_for_events(
        element,
        window,
        point,
        &[iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta,
        })],
    )
}

/// The messages `events` publish from the laid-out `element`, delivered in
/// one tree with the cursor at `point` (moved there first), so a widget's
/// state carries from one event to the next (a held modifier, a press).
pub(crate) fn messages_for_events<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    point: iced::Point,
    events: &[iced::Event],
) -> Vec<M> {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: point });
    let events: Vec<iced::Event> = std::iter::once(moved)
        .chain(events.iter().cloned())
        .collect();
    deliver(&mut element, &mut tree, &renderer, window, point, &events)
}

/// The messages the cursor publishes moving through `points` in order over
/// one laid-out `element`, so a widget's state carries from one point to
/// the next (a cursor that was inside and now is not).
pub(crate) fn messages_for_moves<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    points: &[iced::Point],
) -> Vec<M> {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    points
        .iter()
        .flat_map(|&at| {
            let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at });
            deliver(&mut element, &mut tree, &renderer, window, at, &[moved])
        })
        .collect()
}

/// The messages a left click on the centre of the overlay text `label`
/// publishes, from a press and a release delivered to the overlays the
/// laid-out `element` holds open.
pub(crate) fn messages_on_overlay_click<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    label: &str,
    texts: &[LaidOutText],
) -> Vec<M> {
    use iced::advanced::Shell;
    use iced::advanced::mouse;
    use iced::advanced::shell::{Bus, Waker};
    let mut element = element;
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let at = find(texts, label).bounds.center();
    let cursor = mouse::Cursor::Available(at);
    let viewport = Rectangle::with_size(window);
    let mut bus = Bus::new();
    let events = [
        mouse::Event::CursorMoved { position: at },
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ]
    .map(iced::Event::Mouse);
    for event in &events {
        let layout = Layout::new(tree.size);
        let mut shell = Shell::new(&iced::window::Headless, Waker::noop(), &mut bus);
        for mut overlay in element.overlay(
            &mut tree,
            layout,
            &renderer,
            &viewport,
            iced::Vector::ZERO,
            window,
        ) {
            overlay
                .as_overlay_mut()
                .update(event, cursor, &renderer, &mut shell);
        }
    }
    bus.drain().map(|(message, _)| message).collect()
}

/// What the cursor finds at one point: the texts of the overlays a hover
/// there opens (its tooltips) and the messages a left click there publishes.
pub(crate) struct PointProbe<M> {
    pub tips: Vec<String>,
    pub clicked: Vec<M>,
}

/// Hover, then click, at each of `points` in turn over one laid-out
/// `element`. Moving on closes the tooltip the last hover opened, as the
/// cursor does in the app.
pub(crate) fn probe_points<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
    points: &[iced::Point],
) -> Vec<PointProbe<M>> {
    use iced::advanced::mouse;
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    let viewport = Rectangle::with_size(window);
    let mut probes = Vec::with_capacity(points.len());
    for &at in points {
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved { position: at });
        // A hover publishes nothing the probe asks about.
        let _ = deliver(&mut element, &mut tree, &renderer, window, at, &[moved]);
        let mut tips = CollectTexts(Vec::new());
        let layout = Layout::new(tree.size);
        let overlays = element.overlay(
            &mut tree,
            layout,
            &renderer,
            &viewport,
            iced::Vector::ZERO,
            window,
        );
        for mut overlay in overlays {
            overlay.as_overlay_mut().operate(&renderer, &mut tips);
        }
        let click = [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ]
        .map(iced::Event::Mouse);
        let clicked = deliver(&mut element, &mut tree, &renderer, window, at, &click);
        probes.push(PointProbe {
            tips: tips.0.into_iter().map(|text| text.text).collect(),
            clicked,
        });
    }
    probes
}

/// Deliver `events` with the cursor at `at` to a laid-out `element` and
/// collect what it publishes.
fn deliver<M>(
    element: &mut Element<'_, M, Theme, iced::Renderer>,
    tree: &mut Tree,
    renderer: &iced::Renderer,
    window: Size,
    at: iced::Point,
    events: &[iced::Event],
) -> Vec<M> {
    let cursor = iced::advanced::mouse::Cursor::Available(at);
    deliver_with(element, tree, renderer, window, cursor, events)
}

/// [`deliver`] with `cursor` as it is, which may be unavailable.
fn deliver_with<M>(
    element: &mut Element<'_, M, Theme, iced::Renderer>,
    tree: &mut Tree,
    renderer: &iced::Renderer,
    window: Size,
    cursor: iced::advanced::mouse::Cursor,
    events: &[iced::Event],
) -> Vec<M> {
    use iced::advanced::Shell;
    use iced::advanced::shell::{Bus, Waker};
    let layout = Layout::new(tree.size);
    let mut bus = Bus::new();
    let viewport = Rectangle::with_size(window);
    for event in events {
        // One shell per event, as the runtime does: a captured press would
        // otherwise mask the release.
        let mut shell = Shell::new(&iced::window::Headless, Waker::noop(), &mut bus);
        element.update(tree, event, layout, cursor, renderer, &mut shell, &viewport);
    }
    bus.drain().map(|(message, _)| message).collect()
}

/// The size the root of `element` lays out to in a window of `window`.
pub(crate) fn root_size<M>(
    mut element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Size {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    // The fork's widgets build their child trees in `diff`, not in
    // `Tree::new`: lay out only after reconciling.
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    tree.size
}

/// `element` drawn by the headless software renderer into RGBA pixels, for
/// comparing what two views look like (a selected control, not just a label).
pub(crate) fn draw_pixels<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<u8> {
    Capture::new(element, window).pixels()
}

/// One laid-out `element` kept from event to event and drawn when asked,
/// so a widget's own state (a canvas's camera, the snap it found under the
/// pointer) carries from the events delivered to it into what it draws: a
/// headless capture of a state only the pointer reaches (#2932).
pub(crate) struct Capture<'a, M> {
    element: Element<'a, M, Theme, iced::Renderer>,
    tree: Tree,
    renderer: iced::Renderer,
    window: Size,
    cursor: iced::advanced::mouse::Cursor,
}

impl<'a, M> Capture<'a, M> {
    /// `element` laid out in a window of `window`, the cursor outside it.
    pub(crate) fn new(mut element: Element<'a, M, Theme, iced::Renderer>, window: Size) -> Self {
        let renderer = headless_renderer();
        let mut tree = Tree::new(&element);
        // The fork's widgets build their child trees in `diff`, not in
        // `Tree::new`: lay out only after reconciling.
        tree.diff(&mut element);
        element.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, window),
        );
        Self {
            element,
            tree,
            renderer,
            window,
            cursor: iced::advanced::mouse::Cursor::Unavailable,
        }
    }

    /// The redraw the runtime sends before every frame, and what it
    /// publishes (a canvas places its camera on its first event).
    pub(crate) fn redraw(&mut self) -> Vec<M> {
        let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(
            std::time::Instant::now(),
        ));
        self.deliver(&[redraw])
    }

    /// The cursor moved to `at`, and what that publishes; the cursor stays
    /// there for the next draw.
    pub(crate) fn move_to(&mut self, at: iced::Point) -> Vec<M> {
        self.cursor = iced::advanced::mouse::Cursor::Available(at);
        let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at });
        self.deliver(&[moved])
    }

    /// `events` delivered with the cursor where [`Self::move_to`] left it,
    /// and what they publish.
    pub(crate) fn send(&mut self, events: &[iced::Event]) -> Vec<M> {
        self.deliver(events)
    }

    /// The texts of the overlays open now: the tooltip of what the pointer
    /// rests on after [`Self::move_to`], an open drop-down's list.
    pub(crate) fn overlay_texts(&mut self) -> Vec<LaidOutText> {
        let viewport = Rectangle::with_size(self.window);
        let mut texts = CollectTexts(Vec::new());
        let layout = Layout::new(self.tree.size);
        let overlays = self.element.overlay(
            &mut self.tree,
            layout,
            &self.renderer,
            &viewport,
            iced::Vector::ZERO,
            self.window,
        );
        for mut overlay in overlays {
            overlay.as_overlay_mut().operate(&self.renderer, &mut texts);
        }
        texts.0
    }

    fn deliver(&mut self, events: &[iced::Event]) -> Vec<M> {
        deliver_with(
            &mut self.element,
            &mut self.tree,
            &self.renderer,
            self.window,
            self.cursor,
            events,
        )
    }

    /// The frame as the headless software renderer draws it now, in RGBA
    /// pixels, for comparing what two views look like (a selected control,
    /// not just a label).
    pub(crate) fn pixels(&mut self) -> Vec<u8> {
        self.pixels_at(1.0)
    }

    /// The next view of the same window, its widgets' state kept, as the
    /// runtime rebuilds the view after a message; `window` may be resized.
    pub(crate) fn replace(
        &mut self,
        mut element: Element<'a, M, Theme, iced::Renderer>,
        window: Size,
    ) {
        self.tree.diff(&mut element);
        element.layout(
            &mut self.tree,
            &self.renderer,
            &layout::Limits::new(Size::ZERO, window),
        );
        self.element = element;
        self.window = window;
    }

    /// [`Self::pixels`] at `scale` device pixels a logical pixel.
    pub(crate) fn pixels_at(&mut self, scale: f32) -> Vec<u8> {
        use iced::advanced::renderer::Headless as _;
        // As the runtime does before every frame: a redraw sets each
        // widget's status (a button that never saw one draws as disabled).
        // What it publishes is the frame's business, not the picture's.
        let _published = self.redraw();
        let viewport = Rectangle::with_size(self.window);
        // As the compositor does before every frame.
        iced::advanced::Renderer::reset(&mut self.renderer, viewport);
        self.element.draw(
            &self.tree,
            &mut self.renderer,
            &Theme::Dark,
            &PROBE_STYLE,
            Layout::new(self.tree.size),
            self.cursor,
            &viewport,
        );
        let iced::Renderer::Secondary(software) = &mut self.renderer else {
            panic!("the probe renderer is the software one");
        };
        software.screenshot(
            Size::new(
                (self.window.width * scale) as u32,
                (self.window.height * scale) as u32,
            ),
            scale,
            iced::Color::BLACK,
        )
    }
}

/// The text widget whose content is exactly `label`.
pub(crate) fn find<'t>(texts: &'t [LaidOutText], label: &str) -> &'t LaidOutText {
    texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("no text {label:?} in the laid-out tree: {texts:#?}"))
}

/// How `label` lays out on its own with no width limit: one line, at its
/// natural width. Build it the way the view does (same size, same font)
/// so the comparison is like for like.
pub(crate) fn natural<M>(element: Element<'_, M, Theme, iced::Renderer>, label: &str) -> Rectangle {
    let texts = lay_out_texts(element, Size::new(100_000.0, 100_000.0));
    find(&texts, label).bounds
}

/// Load the app's faces into iced's global font system, which the vello_cpu
/// renderer draws with and every paragraph is measured with. Once per test
/// process.
pub(crate) fn load_app_fonts() {
    static LOADED: OnceLock<()> = OnceLock::new();
    LOADED.get_or_init(|| {
        // Before the lock below: the start-up fonts take it themselves.
        let faces = crate::fonts::bundled::start_up_fonts();
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system");
        for face in faces {
            fonts.load_font(std::borrow::Cow::Borrowed(face));
        }
    });
}

/// The headless software renderer, with the app's fonts loaded and the UI
/// font as its default.
pub(crate) fn headless_renderer() -> iced::Renderer {
    load_app_fonts();
    iced::Renderer::Secondary(iced_vello_cpu::Renderer::new(renderer::Settings {
        font: signex_widgets::ui_font::regular(),
        text_size: Pixels(16.0),
        ..renderer::Settings::default()
    }))
}

/// What `draw` paints on the headless software renderer, as RGBA rows of a
/// `size` window at one device pixel a logical pixel, over black.
pub(crate) fn software_picture(size: Size, draw: impl FnOnce(&mut iced::Renderer)) -> Vec<u8> {
    use iced::advanced::renderer::Headless as _;
    let mut renderer = headless_renderer();
    iced::advanced::Renderer::reset(&mut renderer, Rectangle::with_size(size));
    draw(&mut renderer);
    let iced::Renderer::Secondary(software) = &mut renderer else {
        panic!("the probe renderer is the software one");
    };
    let pixels = Size::new(size.width as u32, size.height as u32);
    software.screenshot(pixels, 1.0, iced::Color::BLACK)
}

/// The RGBA pixel at `x`, `y` of a picture `width` pixels across.
pub(crate) fn pixel_at(picture: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    [picture[i], picture[i + 1], picture[i + 2], picture[i + 3]]
}

/// The software renderer's picture of `element` laid out in a `size`
/// window ([`software_picture`]).
pub(crate) fn software_pixels<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    size: Size,
) -> Vec<u8> {
    use iced_runtime::UserInterface;
    use iced_runtime::user_interface::Cache;
    software_picture(size, |target| {
        let mut ui = UserInterface::build(element, size, Cache::default(), target);
        ui.draw(
            target,
            &Theme::Dark,
            &PROBE_STYLE,
            iced::mouse::Cursor::Unavailable,
        );
    })
}

/// The default style a probe draws with: white text, as on the dark theme.
const PROBE_STYLE: renderer::Style = renderer::Style {
    text_color: iced::Color::WHITE,
};

struct CollectTexts(Vec<LaidOutText>);

impl<T> Operation<T> for CollectTexts {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &mut dyn Text) {
        self.0.push(LaidOutText {
            text: text.text().into_owned(),
            bounds,
        });
    }
}

/// One scrollable as laid out: its id, its viewport bounds and the size of
/// its content.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LaidOutScroll {
    pub id: Option<Id>,
    pub bounds: Rectangle,
    pub content: Size,
}

impl LaidOutScroll {
    /// How far it scrolls sideways at most: content width over viewport width.
    pub fn max_x(&self) -> f32 {
        (self.content.width - self.bounds.width).max(0.0)
    }
}

/// Every scrollable of `element` laid out in a window of `window`, in tree
/// order.
pub(crate) fn lay_out_scrollables<M>(
    element: Element<'_, M, Theme, iced::Renderer>,
    window: Size,
) -> Vec<LaidOutScroll> {
    let mut collect = CollectScrollables(Vec::new());
    operate_laid_out(element, window, &mut collect);
    collect.0
}

struct CollectScrollables(Vec<LaidOutScroll>);

impl<T> Operation<T> for CollectScrollables {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        _translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.0.push(LaidOutScroll {
            id: id.cloned(),
            bounds,
            content,
        });
    }
}

struct CollectContainers(Vec<(Id, Rectangle)>);

impl<T> Operation<T> for CollectContainers {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        if let Some(id) = id {
            self.0.push((id.clone(), bounds));
        }
    }
}

struct CollectFrames(Vec<Rectangle>);

impl<T> Operation<T> for CollectFrames {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, _id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        self.0.push(bounds);
    }
}

struct CollectInputs(Vec<LaidOutText>);

impl<T> Operation<T> for CollectInputs {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn text_input(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn TextInput) {
        self.0.push(LaidOutText {
            text: state.text().into_owned(),
            bounds,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Widget as _;
    use signex_widgets::{raw, text};

    #[test]
    fn a_label_reports_its_bounds_and_wraps_when_squeezed() {
        let single = natural::<()>(
            text(raw("Start a fresh preferences file")).boxed(),
            "Start a fresh preferences file",
        );
        assert!(single.width > 50.0 && single.height > 0.0, "{single:?}");

        let narrow = lay_out_texts::<()>(
            text(raw("Start a fresh preferences file")).boxed(),
            Size::new(single.width / 3.0, 500.0),
        );
        let narrow = find(&narrow, "Start a fresh preferences file").bounds;
        assert!(
            narrow.height > single.height * 1.5,
            "squeezed text wraps: {narrow:?}"
        );
    }
}
