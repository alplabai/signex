//! How big the shared textures are and how long they are kept. No GPU here.

/// Width and height in pixels.
pub(super) type Size = [u32; 2];

/// Frames with a smaller need before the textures shrink to it, or go.
pub(super) const SPAN_FRAMES: u32 = 120;

/// Frames after a failed allocation before the next one is tried.
pub(super) const RETRY_FRAMES: u32 = 600;

/// What a layer that needs textures gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// The textures there are.
    Keep,
    /// New ones of this size, in place of those.
    Allocate(Size),
    /// None: it must do without.
    Refuse,
}

#[derive(Debug)]
pub(super) struct TargetPlan {
    size: Option<Size>,
}

impl TargetPlan {
    /// `limit`: the largest texture edge.
    pub(super) fn new(_limit: u32) -> Self {
        Self { size: None }
    }

    /// A layer needs `wanted` in this frame.
    pub(super) fn reserve(&mut self, wanted: Size) -> Step {
        match self.size {
            Some(size) if size == wanted => Step::Keep,
            _ => Step::Allocate(wanted),
        }
    }

    /// The textures of [`Step::Allocate`] were made.
    pub(super) fn allocated(&mut self, size: Size, _wanted: Size) {
        self.size = Some(size);
    }

    /// The textures of [`Step::Allocate`] could not be made.
    pub(super) fn failed(&mut self) {}

    /// A frame is over. `true`: give the textures back now.
    pub(super) fn end_frame(&mut self) -> bool {
        false
    }
}

/// How the samples are used: in memory of the tile only, where that saves any.
pub(super) fn samples_usage(_transient_saves_memory: Option<bool>) -> wgpu::TextureUsages {
    wgpu::TextureUsages::RENDER_ATTACHMENT
}

#[cfg(test)]
mod tests;
