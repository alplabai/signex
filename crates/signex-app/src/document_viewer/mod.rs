//! A read-only view of a schematic sheet, a board (#3071), a library symbol
//! or a footprint (#4127), for extension surfaces and dialogs: zoom, pan,
//! highlighted objects, and a view that follows a selection. It borrows the
//! document immutably and publishes only
//! view gestures, so it can never change the document: a click, a drag or a
//! key that would edit on the editor canvas is a pan here, or nothing.
//!
//! The caller keeps a [`ViewerState`] in its model, draws
//! [`view`] and feeds the published [`ViewerMsg`] back to
//! [`ViewerState::update`]. Design: docs/EXTENSION_API.md, "Document viewer".

mod highlight;
mod overlays;
mod parts;
mod program;
mod sheet_frame;
mod style;

#[cfg(test)]
pub(crate) mod group_wash_tests;
#[cfg(test)]
mod parts_tests;
#[cfg(all(test, target_os = "linux"))]
mod plain_grid_timing_tests;
#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod tests;

use iced::widget::canvas;
use iced::{Element, Length, Widget as _};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::{LibSymbol, SchematicSheet};
use signex_types::theme::CanvasColors;
use uuid::Uuid;

use crate::canvas::WheelMode;
use crate::extension::points::{CanvasOverlay, MarkTone};
use crate::preview_gesture::{PreviewGesture, PreviewView};

pub use crate::library::editor::footprint::PreviewFootprint;
pub use highlight::highlight_boxes;
pub use parts::{footprints_from_file_text, symbols_from_file_text};
pub use style::{HighlightStyle, SheetStyle};

/// The document a viewer draws. Borrowed: the viewer only reads it.
#[derive(Debug, Clone, Copy)]
pub enum ViewedDocument<'a> {
    Schematic(&'a SchematicSheet),
    /// A sheet and the file it was read from; see [`ViewedDocument::with_path`].
    SchematicAt(&'a SchematicSheet, &'a std::path::Path),
    Board(&'a PcbBoard),
    /// A library symbol, drawn as the Components panel's Symbol preview
    /// draws it: unit 1, normal body, on the paper over the grid. From a
    /// `.snxsym` file through [`symbols_from_file_text`], or one the caller
    /// holds and has not saved.
    Symbol(&'a LibSymbol),
    /// A footprint, drawn as the Components panel's footprint preview draws
    /// it, without its size readout and scale bar. From a `.snxfpt` file
    /// through [`footprints_from_file_text`], or built from one the caller
    /// holds with [`PreviewFootprint::build`].
    Footprint(&'a PreviewFootprint),
}

impl<'a> ViewedDocument<'a> {
    /// The document with the path of its file, so a sheet's title block shows
    /// its file name as the editor's does. A board, a symbol and a footprint
    /// have no title block and stay as they are.
    #[must_use]
    pub fn with_path(self, path: &'a std::path::Path) -> Self {
        match self {
            Self::Schematic(sheet) | Self::SchematicAt(sheet, _) => Self::SchematicAt(sheet, path),
            other @ (Self::Board(_) | Self::Symbol(_) | Self::Footprint(_)) => other,
        }
    }

    fn path(self) -> Option<&'a std::path::Path> {
        match self {
            Self::SchematicAt(_, path) => Some(path),
            Self::Schematic(_) | Self::Board(_) | Self::Symbol(_) | Self::Footprint(_) => None,
        }
    }
}

/// What the user did on a viewer: a zoom, a pan or a request to fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerMsg(PreviewGesture);

impl ViewerMsg {
    /// Pan the view by `dx`, `dy` screen px, for a host that drives the
    /// viewer from keys or its own buttons. A non-finite amount counts as 0.
    #[must_use]
    pub fn pan_by(dx: f32, dy: f32) -> Self {
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        Self(PreviewGesture::Dragged(iced::Vector::new(
            finite(dx),
            finite(dy),
        )))
    }

    /// Zoom the view by `factor` about `point` (px in the viewer's box):
    /// above 1 zooms in, below 1 out, and the document point under `point`
    /// stays under it. A factor is held to 0.5 ..= 2.0 per message, as one
    /// pinch event is; a factor that is not finite changes nothing.
    #[must_use]
    pub fn zoom_at(point: iced::Point, factor: f32) -> Self {
        Self(PreviewGesture::Pinched {
            anchor: point,
            delta: factor - 1.0,
        })
    }
}

/// One viewer's view, kept in its owner's model: the zoom and pan on top of
/// the fit, the highlighted objects and whether the fit follows them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewerState {
    view: PreviewView,
    highlighted: Vec<Uuid>,
    follows: bool,
    /// The bounds (mm) and zoom (px per mm) of [`Self::centre_on`], if set.
    centred_on: Option<([f64; 4], f32)>,
    highlight_style: HighlightStyle,
    /// The review tint's alpha [`Self::set_highlight_tint_alpha`] set.
    highlight_tint_alpha: Option<f32>,
    /// The highlight ink [`Self::set_highlight_ink`] set.
    highlight_ink: Option<iced::Color>,
    /// The highlight tone [`Self::set_highlight_tone`] set.
    highlight_tone: Option<MarkTone>,
    /// The text scale [`Self::set_text_scale`] set.
    text_scale: Option<crate::styles::TextScale>,
    sheet_style: SheetStyle,
    /// The overlays [`Self::set_overlay`] drew, in document mm.
    overlays: Vec<CanvasOverlay>,
    /// Counts each [`Self::set_overlay`], so the drawing is redrawn.
    overlay_revision: u64,
}

/// The zoom (px per mm) the editor opens a document at, for
/// [`ViewerState::centre_on`]: the editor camera's own default.
pub fn default_zoom() -> f32 {
    crate::canvas::Camera::default().scale
}

impl ViewerState {
    pub fn new() -> Self {
        Self::default()
    }

    /// The objects drawn highlighted, by uuid.
    pub fn highlighted(&self) -> &[Uuid] {
        &self.highlighted
    }

    /// Whether the fit frames the highlighted objects.
    pub fn follows_selection(&self) -> bool {
        self.follows
    }

    /// How the highlighted objects are drawn.
    pub fn highlight_style(&self) -> HighlightStyle {
        self.highlight_style
    }

    /// Draw the highlights in `style`; the objects and the view stay.
    pub fn set_highlight_style(&mut self, style: HighlightStyle) {
        self.highlight_style = style;
    }

    /// The alpha of the tint an [`HighlightStyle::AwaitingReview`]
    /// highlight fills its box with: the one set, else the canvas marks'
    /// tint (0.35).
    pub fn highlight_tint_alpha(&self) -> f32 {
        self.highlight_tint_alpha
            .unwrap_or(crate::canvas_marks::TINT_ALPHA)
    }

    /// Fill review highlights with their colour at `alpha` (0 to 1; about
    /// 0.09 matches the canvas group mark, #4150). A value outside 0 to 1
    /// is held to it; one that is not a number changes nothing. The objects
    /// and the view stay.
    pub fn set_highlight_tint_alpha(&mut self, alpha: f32) {
        if alpha.is_finite() {
            self.highlight_tint_alpha = Some(alpha.clamp(0.0, 1.0));
        }
    }

    /// The ink the highlights are drawn in, when one is set; `None` draws
    /// them in the [`Self::highlight_tone`]'s ink, else the canvas
    /// selection colour.
    pub fn highlight_ink(&self) -> Option<iced::Color> {
        self.highlight_ink
    }

    /// Draw the highlights in `ink` (any style; a review group's wash is
    /// that ink, faint), or in the selection colour again with `None`. The
    /// objects and the view stay.
    pub fn set_highlight_ink(&mut self, ink: Option<iced::Color>) {
        self.highlight_ink = ink;
    }

    /// The tone the highlights are drawn in when no ink is set, if one is.
    pub fn highlight_tone(&self) -> Option<MarkTone> {
        self.highlight_tone
    }

    /// Draw the highlights in the theme's ink of `tone` (any style; a
    /// review group's wash is that ink, faint), worked out when they are
    /// drawn, as the editor canvas's marks are: the viewer's canvas colours
    /// pick the theme, so a theme change recolours them with no new call.
    /// An ink [`Self::set_highlight_ink`] set wins over the tone; with
    /// neither, the canvas selection colour. The objects and the view stay.
    pub fn set_highlight_tone(&mut self, tone: Option<MarkTone>) {
        self.highlight_tone = tone;
    }

    /// The text scale a [`HighlightStyle::ReviewGroup`] box is sized at:
    /// pass the view's `cx.text_scale()` so its pad and corners match the
    /// editor canvas's group mark at the Text size preference. Until one is
    /// set the box keeps an outline's pad and corners.
    pub fn set_text_scale(&mut self, scale: crate::styles::TextScale) {
        self.text_scale = Some(scale);
    }

    /// The text scale [`Self::set_text_scale`] set.
    pub(crate) fn text_scale(&self) -> Option<crate::styles::TextScale> {
        self.text_scale
    }

    /// How a viewed sheet is drawn.
    pub fn sheet_style(&self) -> SheetStyle {
        self.sheet_style
    }

    /// Draw a sheet in `style`; the objects and the view stay.
    pub fn set_sheet_style(&mut self, style: SheetStyle) {
        self.sheet_style = style;
    }

    /// Highlight the objects `ids` names, leaving the view where it is. A
    /// uuid the document does not hold highlights nothing.
    pub fn highlight(&mut self, ids: impl IntoIterator<Item = Uuid>) {
        self.highlighted = ids.into_iter().collect();
    }

    /// Follow a selection: highlight `ids` and frame them, as the fit does
    /// from now on until [`Self::stop_following`]. An empty selection frames
    /// the whole document: the drawn content, or the paper of an empty sheet.
    pub fn follow_selection(&mut self, ids: impl IntoIterator<Item = Uuid>) {
        self.highlight(ids);
        self.follows = true;
        self.centred_on = None;
        self.view = PreviewView::default();
    }

    /// The fit frames the whole document (its drawn content) again; the
    /// highlight stays.
    pub fn stop_following(&mut self) {
        self.follows = false;
        self.centred_on = None;
        self.view = PreviewView::default();
    }

    /// Centre the view on `bounds` (`[min_x, min_y, max_x, max_y]`, mm in
    /// the document's own coordinates) at `zoom` pixels per mm, instead of
    /// on the whole document or the selection. It never changes the zoom to
    /// fit the bounds: they sit in the middle of the view at the zoom given,
    /// and what does not fit the box at that zoom is cut off at its edges,
    /// evenly. Pass [`default_zoom`] to open at the zoom the editor opens
    /// at. The zoom and pan gestures work from this view, and Fit returns to
    /// it, until [`Self::follow_selection`] or [`Self::stop_following`]
    /// replaces it. A `zoom` that is not a positive number changes nothing.
    pub fn centre_on(&mut self, bounds: [f64; 4], zoom: f32) {
        if !zoom.is_finite() || zoom <= 0.0 {
            return;
        }
        self.centred_on = Some((bounds, zoom));
        self.follows = false;
        self.view = PreviewView::default();
    }

    /// The overlays drawn above the document.
    pub fn overlay(&self) -> &[CanvasOverlay] {
        &self.overlays
    }

    /// Draw `overlays` above the document and its highlights, as an editor
    /// canvas draws a layer of canvas overlays, replacing the ones drawn
    /// before; an empty list draws none. Pointer labels are shown in
    /// English. The view stays where it is.
    pub fn set_overlay(&mut self, overlays: Vec<CanvasOverlay>) {
        self.overlays = overlays;
        self.overlay_revision = self.overlay_revision.wrapping_add(1);
    }

    /// Apply a gesture the viewer published. `zoom_step` is the wheel's zoom
    /// step (Preferences ▸ Mouse), as on the editor canvases.
    pub fn update(&mut self, message: ViewerMsg, zoom_step: f32) {
        self.view = self.view.after(message.0, zoom_step);
    }

    /// The zoom and pan on top of the fit.
    pub(crate) fn view(&self) -> PreviewView {
        self.view
    }
}

/// The viewer of `document` with `state`, in the canvas `colors`. The
/// drawing is kept until the view, the highlight or `revision` changes, so a
/// caller showing a document that changes passes its revision (one that
/// never changes passes 0). Under the Scroll wheel preference a plain wheel
/// is left to the surface around it.
pub fn view<'a>(
    document: ViewedDocument<'a>,
    revision: u64,
    state: &'a ViewerState,
    colors: CanvasColors,
    wheel_mode: WheelMode,
) -> Element<'a, ViewerMsg> {
    canvas(program::DocumentViewer {
        document,
        state,
        colors,
        wheel_mode,
        revision,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}
