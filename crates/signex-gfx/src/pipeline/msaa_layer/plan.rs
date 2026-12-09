//! How big the shared textures are and how long they are kept. No GPU here.

/// Width and height in pixels.
pub(super) type Size = [u32; 2];

/// Frames with a smaller need before the textures shrink to it, or go.
pub(super) const SPAN_FRAMES: u32 = 120;

/// Frames after a failed allocation before the next one is tried.
pub(super) const RETRY_FRAMES: u32 = 600;

/// What textures there are grow to a multiple of this many pixels, so that a
/// resize drag does not make new ones every frame.
const GROWTH_STEP: u32 = 256;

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
    /// The largest texture edge.
    limit: u32,
    /// Of the textures there are.
    size: Option<Size>,
    /// The largest need since the last frame that filled `size`.
    peak: Size,
    /// Frames since then.
    smaller_for: u32,
    /// The least size of the next textures: the need the last ones shrank to.
    floor: Size,
    /// Frames until an allocation may be tried again.
    retry_in: u32,
}

impl TargetPlan {
    /// `limit`: the largest texture edge.
    pub(super) fn new(limit: u32) -> Self {
        Self {
            limit,
            size: None,
            peak: [0; 2],
            smaller_for: 0,
            floor: [0; 2],
            retry_in: 0,
        }
    }

    /// A layer needs `wanted` in this frame.
    pub(super) fn reserve(&mut self, wanted: Size) -> Step {
        if self.size.is_some_and(|size| fits(wanted, size)) {
            self.peak = larger(self.peak, wanted);
            return Step::Keep;
        }
        if self.retry_in > 0 || !fits(wanted, [self.limit; 2]) {
            return Step::Refuse;
        }
        Step::Allocate(match self.size {
            Some(size) => self.grown(size, wanted),
            None => larger(self.floor, wanted),
        })
    }

    fn grown(&self, size: Size, wanted: Size) -> Size {
        [0, 1].map(|axis| {
            if wanted[axis] <= size[axis] {
                size[axis]
            } else {
                wanted[axis].next_multiple_of(GROWTH_STEP).min(self.limit)
            }
        })
    }

    /// The textures of [`Step::Allocate`] were made, for a need of `wanted`.
    pub(super) fn allocated(&mut self, size: Size, wanted: Size) {
        self.size = Some(size);
        self.peak = larger(self.peak, wanted);
        self.smaller_for = 0;
        self.floor = [0; 2];
    }

    /// The textures of [`Step::Allocate`] could not be made.
    pub(super) fn failed(&mut self) {
        self.retry_in = RETRY_FRAMES;
        self.floor = [0; 2];
    }

    /// A frame is over. `true`: give the textures back now; the next layer
    /// that needs any gets new ones.
    pub(super) fn end_frame(&mut self) -> bool {
        self.retry_in = self.retry_in.saturating_sub(1);
        let Some(size) = self.size else {
            return false;
        };
        if fits(size, self.peak) {
            self.peak = [0; 2];
            self.smaller_for = 0;
            return false;
        }
        self.smaller_for += 1;
        if self.smaller_for < SPAN_FRAMES {
            return false;
        }
        self.floor = std::mem::take(&mut self.peak);
        self.smaller_for = 0;
        self.size = None;
        true
    }
}

fn fits(inner: Size, outer: Size) -> bool {
    inner[0] <= outer[0] && inner[1] <= outer[1]
}

fn larger(a: Size, b: Size) -> Size {
    [a[0].max(b[0]), a[1].max(b[1])]
}

/// How the samples are used: in tile memory only, where that saves any
/// (`wgpu::AdapterInfo::transient_saves_memory`). wgpu then takes no other
/// usage, and no pass that loads or stores them.
pub(super) fn samples_usage(transient_saves_memory: Option<bool>) -> wgpu::TextureUsages {
    if transient_saves_memory == Some(true) {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    }
}

#[cfg(test)]
mod tests;
