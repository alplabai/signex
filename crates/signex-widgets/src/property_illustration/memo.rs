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

/// Everything the drawing depends on.
#[derive(PartialEq)]
pub(super) struct DrawKey {
    pub illustration: Illustration,
    pub hover: IllustrationHover,
    pub palette: Palette,
    pub metrics: Metrics,
    pub size: Size,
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

    /// Forgets the cached drawing unless it shows `key`; whether it forgot.
    pub(super) fn keep_if_same(&self, key: DrawKey) -> bool {
        let mut drawn = self.drawn.borrow_mut();
        if drawn.as_ref() == Some(&key) {
            return false;
        }
        self.cache.clear();
        *drawn = Some(key);
        true
    }
}

#[cfg(test)]
#[path = "memo_tests.rs"]
mod tests;
