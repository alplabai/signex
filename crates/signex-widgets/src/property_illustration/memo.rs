//! What an illustration worked out for its last frame (#3946): the height
//! its labels need and the drawing itself. Both are worked out again only
//! when something they depend on changes, so a frame the panel did not
//! change (a hover move over the canvas) costs a comparison, not a fresh
//! label layout and drawing.

use std::cell::RefCell;

use iced::Size;
use iced::widget::canvas;

use super::callout_layout::fitted_height;
use super::hover::IllustrationHover;
use super::illustration::Illustration;
use super::metrics::Metrics;
use super::palette::Palette;

/// The canvas state of an illustration; [`super::label_room::LabelRoom`]
/// shares it, since it lays out that canvas.
#[derive(Default)]
pub(super) struct Memo {
    /// The height for (illustration, metrics, width).
    height: RefCell<Option<(HeightKey, f32)>>,
    /// What the cached drawing shows.
    drawn: RefCell<Option<DrawKey>>,
    pub(super) cache: canvas::Cache,
}

#[derive(PartialEq)]
struct HeightKey {
    illustration: Illustration,
    metrics: Metrics,
    width: f32,
}

/// Everything the drawing depends on, as the cached drawing showed it.
struct DrawKey {
    illustration: Illustration,
    hover: IllustrationHover,
    palette: Palette,
    metrics: Metrics,
    size: Size,
}

/// Everything the drawing depends on, for this frame; borrowed, so a frame
/// that keeps the drawing copies nothing.
#[derive(Clone, Copy)]
pub(super) struct DrawInputs<'a> {
    pub illustration: &'a Illustration,
    pub hover: &'a IllustrationHover,
    pub palette: Palette,
    pub metrics: Metrics,
    pub size: Size,
}

impl DrawKey {
    fn shows(&self, inputs: DrawInputs<'_>) -> bool {
        self.size == inputs.size
            && self.metrics == inputs.metrics
            && self.palette == inputs.palette
            && self.hover == *inputs.hover
            && self.illustration == *inputs.illustration
    }
}

impl Memo {
    /// [`fitted_height`], worked out again only for new inputs.
    pub(super) fn fitted_height(
        &self,
        illustration: &Illustration,
        width: f32,
        metrics: &Metrics,
    ) -> f32 {
        let mut height = self.height.borrow_mut();
        if let Some((key, known)) = height.as_ref()
            && key.width == width
            && key.metrics == *metrics
            && key.illustration == *illustration
        {
            return *known;
        }
        let known = fitted_height(illustration, width, metrics);
        let key = HeightKey {
            illustration: illustration.clone(),
            metrics: *metrics,
            width,
        };
        *height = Some((key, known));
        known
    }

    /// Forgets the cached drawing unless it shows `inputs`; whether it
    /// forgot. Only a forgotten drawing copies the inputs.
    pub(super) fn keep_if_same(&self, inputs: DrawInputs<'_>) -> bool {
        let mut drawn = self.drawn.borrow_mut();
        if drawn.as_ref().is_some_and(|key| key.shows(inputs)) {
            return false;
        }
        self.cache.clear();
        *drawn = Some(DrawKey {
            illustration: inputs.illustration.clone(),
            hover: inputs.hover.clone(),
            palette: inputs.palette,
            metrics: inputs.metrics,
            size: inputs.size,
        });
        true
    }
}

#[cfg(test)]
#[path = "memo_tests.rs"]
mod tests;
