//! The viewer's canvas: it reads gestures into [`ViewerMsg`]s and draws the
//! document fitted to its box under the state's zoom and pan, the
//! highlighted objects outlined on top. Nothing here writes the document.

use std::cell::{Cell, RefCell};

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use iced::widget::canvas::{self, Action, Frame, Geometry};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, mouse};
use signex_gfx::primitive::text::TextSizePolicy;
use signex_gfx::scene::{DirtyFlags, Scene};
use signex_renderer::pcb::{PcbRenderer, PcbSnapshot};
use signex_renderer::schematic::ViewRenderer;
use signex_renderer::theme::ResolvedTheme;
use signex_types::schematic::SchematicSheet;
use signex_types::theme::{CanvasColors, theme_tokens};

use super::highlight::{framed_boxes, group_boxes, highlight_boxes, union};
use super::sheet_frame::sheet_frame;
use super::style::{
    HighlightMark, HighlightStyle, SheetStyle, highlight_marks_tinted, paint_highlight_lines,
    paint_highlight_washes,
};
use super::{ViewedDocument, ViewerMsg, ViewerState};
use crate::canvas::grid::GRID_SIZES_MM;
use crate::canvas::paper::{
    FrameInk, PaperLook, paint_grid_over_canvas, paint_paper_and_grid, paint_sheet_frame,
};
use crate::canvas::{Camera, WheelMode};
use crate::canvas_marks::{GroupLook, MarkInk};
use crate::extension::points::MarkTone;
use crate::preview_gesture::{GestureInput, PreviewView};
use crate::renderer_scene_canvas::{SceneDrawOptions, draw_scene_with_world_to_screen};
use crate::schematic_runtime::{
    SceneOverrides, ScreenTransform, build_schematic_scene, draw_built_scene,
};
use crate::styles::Spacing;

/// Clear space kept around the fitted extent, px.
const FIT_MARGIN: f32 = Spacing::DEFAULT.l;
/// How far a highlight's outline stands off its object, px.
pub(super) const HIGHLIGHT_PAD: f32 = Spacing::DEFAULT.xs;
/// The extent a document with nothing to fit is shown at, mm.
const EMPTY_EXTENT_MM: [f64; 4] = [0.0, 0.0, 100.0, 100.0];

pub(super) struct DocumentViewer<'a> {
    pub(super) document: ViewedDocument<'a>,
    pub(super) state: &'a ViewerState,
    pub(super) colors: CanvasColors,
    pub(super) wheel_mode: WheelMode,
    /// The document's revision: a new one redraws it.
    pub(super) revision: u64,
}

/// What a drawing was made from, so the cache redraws only when it changes.
/// Every field is cheap to read: the extent, the highlight boxes and a
/// board's snapshot are built only when the drawing is redrawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DrawnAt {
    size: Size,
    view: PreviewView,
    follows: bool,
    centred_on: Option<([f64; 4], f32)>,
    colors: CanvasColors,
    document: usize,
    /// The sheet's file, so a Save As or a rename redraws the title block.
    path: u64,
    revision: u64,
    highlights: u64,
    highlight_style: HighlightStyle,
    highlight_tint_alpha: f32,
    highlight_ink: Option<Color>,
    highlight_tone: Option<MarkTone>,
    text_scale: Option<crate::styles::TextScale>,
    sheet_style: SheetStyle,
    overlays: u64,
}

/// A key of the highlighted uuids, so a new highlight redraws.
fn highlight_key(ids: &[uuid::Uuid]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ids.hash(&mut hasher);
    hasher.finish()
}

/// A key of the document's file path, so a new path redraws.
fn path_key(path: Option<&std::path::Path>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

/// What a framed box was worked out from: the document, its revision and the
/// followed uuids.
type FramedKey = (usize, u64, u64);

/// The box a followed change is framed in, kept per change: the nets it
/// touches are walked once, not on every redraw of a pan or a zoom. Part of
/// the widget's own state, like the drawing cache.
#[derive(Default)]
pub(super) struct FramedCache {
    slot: RefCell<Option<(FramedKey, Option<[f64; 4]>)>>,
    /// How many times the box was worked out.
    #[cfg(test)]
    pub(super) computed: Cell<usize>,
}

/// The widget's own state: the gesture being read and the drawing caches.
#[derive(Default)]
pub(super) struct ViewerInput {
    input: GestureInput,
    cache: canvas::Cache,
    drawn: Cell<Option<DrawnAt>>,
    framed: FramedCache,
}

/// Pixels per mm and the screen point of the world origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ViewCamera {
    pub(super) scale: f32,
    pub(super) offset: Point,
}

impl ViewCamera {
    pub(super) fn to_screen(self, x: f64, y: f64) -> Point {
        Point::new(
            x as f32 * self.scale + self.offset.x,
            y as f32 * self.scale + self.offset.y,
        )
    }
}

/// The camera that frames `extent` (mm) in a box of `size`.
pub(super) fn fit(extent: [f64; 4], size: Size) -> ViewCamera {
    let w = (extent[2] - extent[0]).max(f64::EPSILON) as f32;
    let h = (extent[3] - extent[1]).max(f64::EPSILON) as f32;
    let room_w = (size.width - 2.0 * FIT_MARGIN).max(1.0);
    let room_h = (size.height - 2.0 * FIT_MARGIN).max(1.0);
    let scale = (room_w / w).min(room_h / h);
    let centre = (
        (extent[0] + extent[2]) as f32 / 2.0,
        (extent[1] + extent[3]) as f32 / 2.0,
    );
    ViewCamera {
        scale,
        offset: Point::new(
            size.width / 2.0 - centre.0 * scale,
            size.height / 2.0 - centre.1 * scale,
        ),
    }
}

/// The camera that frames a followed `selection` (mm), the change with the
/// items it touches, in a box of `size`: the box the editor's
/// zoom-to-selection frames (`fit_rect`, so a lone item is not a dot), never
/// zoomed in past `most` px/mm, the closer of the editor's opening zoom and
/// the document's own fit.
pub(super) fn framed_selection(selection: [f64; 4], size: Size, most: f32) -> ViewCamera {
    let framed = crate::app::fit_rect(selection);
    let extent = [
        f64::from(framed.x),
        f64::from(framed.y),
        f64::from(framed.x + framed.width),
        f64::from(framed.y + framed.height),
    ];
    let fitted = fit(extent, size);
    if fitted.scale > most {
        centred(extent, size, most)
    } else {
        fitted
    }
}

/// The camera that centres `bounds` (mm) in a box of `size` at `zoom` px
/// per mm. The zoom is the caller's: what lies past the box is cut off.
pub(super) fn centred(bounds: [f64; 4], size: Size, zoom: f32) -> ViewCamera {
    let centre = (
        (bounds[0] + bounds[2]) as f32 / 2.0,
        (bounds[1] + bounds[3]) as f32 / 2.0,
    );
    ViewCamera {
        scale: zoom,
        offset: Point::new(
            size.width / 2.0 - centre.0 * zoom,
            size.height / 2.0 - centre.1 * zoom,
        ),
    }
}

impl DocumentViewer<'_> {
    /// A board's render snapshot, built once per drawing; `None` for a sheet.
    fn board_snapshot(&self) -> Option<PcbSnapshot> {
        match self.document {
            ViewedDocument::Schematic(_)
            | ViewedDocument::SchematicAt(..)
            | ViewedDocument::Symbol(_)
            | ViewedDocument::Footprint(_) => None,
            ViewedDocument::Board(board) => Some(PcbSnapshot::from_board(board)),
        }
    }

    /// The whole document's extent, mm: for a sheet, what the editor's Fit
    /// frames (`SchematicSheet::content_bounds`, its paper when nothing is
    /// drawn); for a board, the drawn extent of `board`, the board's snapshot;
    /// for a symbol, its body with its pins; for a footprint, its pads,
    /// courtyard, silk and fab.
    fn document_extent(&self, board: Option<&PcbSnapshot>) -> Option<[f64; 4]> {
        match self.document {
            ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
                let content = sheet
                    .content_bounds()
                    .map(|b| [b.min_x, b.min_y, b.max_x, b.max_y]);
                let (w, h) = sheet.paper_mm();
                Some(content.unwrap_or([0.0, 0.0, w, h]))
            }
            ViewedDocument::Board(_) => {
                let bounds = crate::pcb_canvas::renderer_snapshot_bounds(board?)?;
                Some([
                    f64::from(bounds.x),
                    f64::from(bounds.y),
                    f64::from(bounds.x + bounds.width),
                    f64::from(bounds.y + bounds.height),
                ])
            }
            ViewedDocument::Symbol(lib) => Some(super::parts::symbol_extent(lib)),
            ViewedDocument::Footprint(model) => super::parts::footprint_extent(model),
        }
    }

    /// The fit of the whole document in a box of `size`: what the viewer opens
    /// at, and what the Changes-tab preview shows the same content at.
    pub(super) fn content_fit(
        &self,
        size: Size,
        highlights: &[[f64; 4]],
        board: Option<&PcbSnapshot>,
    ) -> ViewCamera {
        let extent = self
            .document_extent(board)
            .or_else(|| union(highlights))
            .unwrap_or(EMPTY_EXTENT_MM);
        fit(extent, size)
    }

    /// The box a followed change is framed in: the change with the items it
    /// touches; `None` when not following or when nothing is highlighted.
    fn followed_extent(&self, highlights: &[[f64; 4]], cache: &FramedCache) -> Option<[f64; 4]> {
        if !self.state.follows || union(highlights).is_none() {
            return None;
        }
        let key = (
            self.document_key(),
            self.revision,
            highlight_key(&self.state.highlighted),
        );
        let kept = cache
            .slot
            .borrow()
            .as_ref()
            .filter(|(kept_key, _)| *kept_key == key)
            .map(|(_, framed)| *framed);
        if let Some(framed) = kept {
            return framed;
        }
        #[cfg(test)]
        cache.computed.set(cache.computed.get() + 1);
        let framed = union(&framed_boxes(self.document, &self.state.highlighted));
        *cache.slot.borrow_mut() = Some((key, framed));
        framed
    }

    /// [`Self::camera_cached`] with a cache of its own.
    #[cfg(test)]
    pub(super) fn camera(&self, size: Size, highlights: &[[f64; 4]]) -> ViewCamera {
        self.camera_cached(size, highlights, &FramedCache::default())
    }

    /// [`Self::camera_over`] with a board snapshot of its own.
    #[cfg(test)]
    pub(super) fn camera_cached(
        &self,
        size: Size,
        highlights: &[[f64; 4]],
        cache: &FramedCache,
    ) -> ViewCamera {
        self.camera_over(size, highlights, self.board_snapshot().as_ref(), cache)
    }

    /// The camera the view draws with in a box of `size`: the fit (of the
    /// highlighted objects while following, else of the drawn content) under the
    /// state's zoom and pan. `board` is the board's snapshot.
    fn camera_over(
        &self,
        size: Size,
        highlights: &[[f64; 4]],
        board: Option<&PcbSnapshot>,
        cache: &FramedCache,
    ) -> ViewCamera {
        let fitted = match self.state.centred_on {
            Some((bounds, zoom)) => centred(bounds, size, zoom),
            None => match self.followed_extent(highlights, cache) {
                Some(selection) => {
                    // Never closer than the closer of the editor's opening zoom
                    // and the document's own fit: a small drawing is held to
                    // its fit, a big sheet to the opening zoom.
                    let most = self
                        .content_fit(size, highlights, board)
                        .scale
                        .max(super::default_zoom());
                    framed_selection(selection, size, most)
                }
                None => self.content_fit(size, highlights, board),
            },
        };
        let (scale, offset) = self.state.view().place(fitted.scale, fitted.offset);
        ViewCamera { scale, offset }
    }

    /// The cache key of a drawing in a box of `size`.
    pub(super) fn drawn_at(&self, size: Size) -> DrawnAt {
        DrawnAt {
            size,
            view: self.state.view(),
            follows: self.state.follows,
            centred_on: self.state.centred_on,
            colors: self.colors,
            document: self.document_key(),
            path: path_key(self.document.path()),
            revision: self.revision,
            highlights: highlight_key(&self.state.highlighted),
            highlight_style: self.state.highlight_style,
            highlight_tint_alpha: self.state.highlight_tint_alpha(),
            highlight_ink: self.state.highlight_ink(),
            highlight_tone: self.state.highlight_tone(),
            text_scale: self.state.text_scale(),
            sheet_style: self.state.sheet_style,
            overlays: self.state.overlay_revision,
        }
    }

    fn document_key(&self) -> usize {
        match self.document {
            ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
                std::ptr::from_ref(sheet) as usize
            }
            ViewedDocument::Board(board) => std::ptr::from_ref(board) as usize,
            ViewedDocument::Symbol(lib) => std::ptr::from_ref(lib) as usize,
            ViewedDocument::Footprint(model) => std::ptr::from_ref(model) as usize,
        }
    }

    /// [`Self::scene_over`] with a board snapshot of its own.
    #[cfg(test)]
    pub(super) fn scene(&self, camera: ViewCamera, size: Size) -> Option<Scene> {
        self.scene_over(camera, size, self.board_snapshot().as_ref())
    }

    /// The document's scene in world mm; `board` is the board's snapshot.
    fn scene_over(
        &self,
        camera: ViewCamera,
        size: Size,
        board: Option<&PcbSnapshot>,
    ) -> Option<Scene> {
        match self.document {
            ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
                build_schematic_scene(
                    sheet,
                    &transform(camera),
                    &self.colors,
                    Rectangle::new(Point::ORIGIN, size),
                    None,
                    SceneOverrides::default(),
                )
            }
            ViewedDocument::Board(_) => {
                let mut scene = Scene::default();
                PcbRenderer::build_scene(
                    board?,
                    &ResolvedTheme::from_canvas_colors(self.colors),
                    DirtyFlags::LINES
                        | DirtyFlags::CIRCLES
                        | DirtyFlags::POLYGONS
                        | DirtyFlags::OVERLAY,
                    &mut scene,
                );
                Some(scene)
            }
            ViewedDocument::Symbol(lib) => {
                crate::library::primitive_scene::symbol_scene(lib, &self.colors)
            }
            ViewedDocument::Footprint(model) => Some(model.scene()),
        }
    }

    /// Draw the document and its highlights: run only when the cache is
    /// empty, so the board snapshot is built once per drawing.
    fn paint(&self, frame: &mut Frame, framed: &FramedCache) {
        let size = frame.size();
        let boxes = highlight_boxes(self.document, &self.state.highlighted);
        let board = self.board_snapshot();
        let camera = self.camera_over(size, &boxes, board.as_ref(), framed);
        let marks = self.marks(camera, &self.mark_boxes(boxes));
        match self.document {
            ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
                let scene = self.scene_over(camera, size, board.as_ref());
                let path = self.document.path();
                let style = self.state.sheet_style;
                paint_sheet_backdrop(frame, sheet, path, camera, &self.colors, style);
                // Group washes under the objects (#4189).
                paint_highlight_washes(frame, &marks);
                if let Some(scene) = &scene {
                    draw_built_scene(frame, scene, &transform(camera), Point::ORIGIN);
                }
            }
            ViewedDocument::Board(_) => {
                let scene = self.scene_over(camera, size, board.as_ref());
                frame.fill_rectangle(Point::ORIGIN, size, color(self.colors.background));
                paint_highlight_washes(frame, &marks);
                paint_board(frame, scene.as_ref(), camera);
            }
            // A library symbol takes no highlight (`highlight_boxes`).
            ViewedDocument::Symbol(lib) => {
                let style = self.state.sheet_style;
                super::parts::paint_viewed_symbol(frame, lib, &self.colors, style, camera);
            }
            // A footprint is painted with its backdrop in one call, so its
            // group washes go on top.
            ViewedDocument::Footprint(model) => {
                super::parts::paint_viewed_footprint(frame, model, &self.colors, camera);
                paint_highlight_washes(frame, &marks);
            }
        }
        paint_highlight_lines(frame, &marks);
        let overlays =
            super::overlays::placed(self.document, &self.state.overlays, camera, &self.colors);
        crate::canvas_overlays::draw(frame, &overlays);
    }

    /// The boxes the highlights frame: `boxes`, the objects' own, or with
    /// their texts under a style that frames them.
    pub(super) fn mark_boxes(&self, boxes: Vec<[f64; 4]>) -> Vec<[f64; 4]> {
        if self.state.highlight_style.frames_texts() {
            group_boxes(self.document, &self.state.highlighted)
        } else {
            boxes
        }
    }

    /// The highlights of `boxes` (mm) as the state's style draws them.
    pub(super) fn marks(&self, camera: ViewCamera, boxes: &[[f64; 4]]) -> Vec<HighlightMark> {
        let selection = color(self.colors.selection);
        let ink = self
            .state
            .highlight_ink()
            .or_else(|| self.tone_ink())
            .unwrap_or(selection);
        let (style, alpha) = (
            self.state.highlight_style,
            self.state.highlight_tint_alpha(),
        );
        let group = GroupLook::sized(self.state.text_scale());
        highlight_marks_tinted(boxes, camera, style, ink, alpha, group)
    }

    /// The strong ink of the state's highlight tone in the theme the canvas
    /// colours belong to, as the editor canvas's marks take it.
    fn tone_ink(&self) -> Option<Color> {
        let tone = self.state.highlight_tone()?;
        let theme = super::overlays::theme_of(&self.colors);
        Some(MarkInk::from_tokens(&theme_tokens(theme)).of(tone).0)
    }
}

/// A board's `scene` through `camera`, over its backdrop.
fn paint_board(frame: &mut Frame, scene: Option<&Scene>, camera: ViewCamera) {
    let Some(scene) = scene else {
        return;
    };
    let text = TextSizePolicy::UNCLAMPED;
    let options = SceneDrawOptions {
        scale_px_per_mm: camera.scale,
        device_px_per_logical_px: 1.0,
        text_min_px: text.min_px,
        text_max_px: text.max_px,
        frame_origin: Point::ORIGIN,
    };
    draw_scene_with_world_to_screen(
        frame,
        scene,
        |p| camera.to_screen(f64::from(p[0]), f64::from(p[1])),
        options,
    );
}

/// The sheet under its objects, as the schematic editor paints it: backdrop,
/// paper, border, grid, then the sheet frame and title block, unless the
/// `style` leaves them out. A plain sheet is the backdrop and a grid over
/// the whole viewer (#4188).
pub(super) fn paint_sheet_backdrop<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    sheet: &SchematicSheet,
    path: Option<&std::path::Path>,
    camera: ViewCamera,
    colors: &CanvasColors,
    style: SheetStyle,
) {
    let size = frame.size();
    let bounds = Rectangle::new(Point::ORIGIN, size);
    let editor_camera = Camera {
        offset: camera.offset,
        scale: camera.scale,
    };
    let (w, h) = sheet.paper_mm();
    let (backdrop, paper) = (color(colors.background), color(colors.paper));
    let look = PaperLook {
        backdrop,
        paper,
        grid: color(colors.grid),
        grid_visible: true,
        grid_mm: GRID_SIZES_MM[1],
        grid_style: style.grid_style(),
        device_px_per_logical_px: 1.0,
        border: paper != backdrop,
        fine_dots: true,
    };
    let paper_mm = (w as f32, h as f32);
    if style.shows_paper() {
        paint_paper_and_grid(frame, &editor_camera, bounds, paper_mm, &look);
    } else {
        paint_grid_over_canvas(frame, &editor_camera, bounds, paper_mm, &look);
    }
    if !style.shows_frame() {
        return;
    }
    let ink = FrameInk {
        line: frame_line_ink(colors),
        text: color(colors.body),
    };
    let primitives = sheet_frame(sheet, path);
    paint_sheet_frame(frame, &editor_camera, bounds, &primitives, ink, 1.0);
}

/// The frame's line ink: the canvas colours' `frame_line`, else the body ink.
pub(super) fn frame_line_ink(colors: &CanvasColors) -> Color {
    colors.frame_line.map_or_else(|| color(colors.body), color)
}

fn transform(camera: ViewCamera) -> ScreenTransform {
    ScreenTransform {
        offset_x: camera.offset.x,
        offset_y: camera.offset.y,
        scale: camera.scale,
        device_px_per_logical_px: 1.0,
    }
}

fn color(c: signex_types::theme::Color) -> Color {
    crate::styles::ti(c)
}

impl canvas::Program<ViewerMsg> for DocumentViewer<'_> {
    type State = ViewerInput;

    /// Only zoom, pan and fit come out of here: a click, a drag or a key
    /// that would edit on the editor canvas never reaches the document.
    fn update(
        &self,
        state: &mut ViewerInput,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<ViewerMsg>> {
        let action = state.input.read(event, bounds, cursor, self.wheel_mode)?;
        let (gesture, _, status) = action.into_inner();
        let mapped = gesture.map_or_else(Action::none, |g| Action::publish(ViewerMsg(g)));
        Some(if status == iced::event::Status::Captured {
            mapped.and_capture()
        } else {
            mapped
        })
    }

    fn draw(
        &self,
        state: &ViewerInput,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let drawn = self.drawn_at(bounds.size());
        if state.drawn.replace(Some(drawn)) != Some(drawn) {
            state.cache.clear();
        }
        vec![state.cache.draw(renderer, bounds.size(), |frame| {
            self.paint(frame, &state.framed)
        })]
    }

    fn mouse_interaction(
        &self,
        state: &ViewerInput,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        state.input.interaction(bounds, cursor)
    }
}
