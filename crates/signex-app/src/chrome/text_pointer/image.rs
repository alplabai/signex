//! The text pointer's picture: an I-beam drawn from its geometry for any
//! pixel size, in three exact colours, so it has no blurred edge at any scale.

/// The stem and serifs.
pub(crate) const DARK: [u8; 4] = [0, 0, 0, 255];
/// The outline round them.
pub(crate) const LIGHT: [u8; 4] = [255, 255, 255, 255];
/// Everything else.
pub(crate) const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// The smallest and largest pointer drawn, in pixels.
pub(crate) const MIN_PX: u16 = 16;
pub(crate) const MAX_PX: u16 = 256;

/// The size the proportions of [`Beam::for_size`] are given at (100 %).
const DESIGN_PX: f32 = 32.0;

/// A square RGBA picture, row by row, and the pixel that points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointerImage {
    pub size: u16,
    pub rgba: Vec<u8>,
    pub hotspot: (u16, u16),
}

/// Where the dark parts of the I-beam lie, in whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Beam {
    /// Left column and top row of the stem.
    pub left: u16,
    pub top: u16,
    /// Width of the stem, also the thickness of the serifs.
    pub stem: u16,
    /// How far each serif reaches past the stem on either side.
    pub arm: u16,
    /// Height of the stem, serifs included.
    pub height: u16,
    /// Width of the light outline.
    pub outline: u16,
}

impl Beam {
    /// The I-beam for a `size` px pointer: at 32 px a 1 px stem 18 px tall,
    /// serifs 7 px wide and a 1 px outline, every length scaled and rounded
    /// to whole pixels, centred in the square.
    pub(crate) fn for_size(size: u16) -> Self {
        let size = size.clamp(MIN_PX, MAX_PX);
        let unit = f32::from(size) / DESIGN_PX;
        let px = |design: f32, least: u16| ((design * unit).round() as u16).max(least);
        let stem = px(1.0, 1);
        let serif = px(7.0, stem + 2);
        let height = px(18.0, 3 * stem);
        Self {
            left: (size - stem) / 2,
            top: (size - height) / 2,
            stem,
            arm: (serif - stem) / 2,
            height,
            outline: px(1.0, 1),
        }
    }

    /// The stem and the two serifs.
    fn parts(&self) -> [Rect; 3] {
        let serif_left = i32::from(self.left) - i32::from(self.arm);
        let serif_width = i32::from(self.stem + 2 * self.arm);
        let (top, stem) = (i32::from(self.top), i32::from(self.stem));
        let bottom = top + i32::from(self.height);
        [
            Rect::new(i32::from(self.left), top, stem, i32::from(self.height)),
            Rect::new(serif_left, top, serif_width, stem),
            Rect::new(serif_left, bottom - stem, serif_width, stem),
        ]
    }

    /// The colour of the pixel at (`x`, `y`).
    pub(crate) fn colour_at(&self, x: u16, y: u16) -> [u8; 4] {
        let (x, y) = (i32::from(x), i32::from(y));
        let parts = self.parts();
        if parts.iter().any(|part| part.contains(x, y)) {
            DARK
        } else if parts
            .iter()
            .any(|part| part.grown(i32::from(self.outline)).contains(x, y))
        {
            LIGHT
        } else {
            CLEAR
        }
    }

    /// The pixel at the middle of the stem.
    pub(crate) fn hotspot(&self) -> (u16, u16) {
        (self.left + self.stem / 2, self.top + self.height / 2)
    }
}

/// The text pointer, `size` px square.
pub(crate) fn draw(size: u16) -> PointerImage {
    let size = size.clamp(MIN_PX, MAX_PX);
    let beam = Beam::for_size(size);
    let mut rgba = Vec::with_capacity(usize::from(size) * usize::from(size) * 4);
    for y in 0..size {
        for x in 0..size {
            rgba.extend_from_slice(&beam.colour_at(x, y));
        }
    }
    PointerImage {
        size,
        rgba,
        hotspot: beam.hotspot(),
    }
}

/// A rectangle of whole pixels.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Rect {
    const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    fn grown(&self, by: i32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + 2 * by,
            self.height + 2 * by,
        )
    }
}
