//! A document view drawn to a PNG (#3075): line art in world mm, fitted
//! into a pixel size on a ground colour. Pure: nothing here reads or writes
//! a file; the caller writes the bytes. See `docs/CLI.md`, "Rendering a
//! view".

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke};

/// The longest side, in pixels, a render may ask for. 4096 x 4096 RGBA is
/// 64 MiB, the most one call allocates.
pub const MAX_VIEW_EDGE_PX: u32 = 4096;

/// Smallest radius a circle is drawn at, px, so a via stays visible.
const MIN_RADIUS_PX: f32 = 0.6;

/// A colour, each channel 0.0 to 1.0.
pub type Rgb = (f32, f32, f32);

/// A rectangle in world mm, `min` at the smaller x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewRect {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl ViewRect {
    /// The rectangle with corners `a` and `b`, in any order.
    pub fn from_corners(a: [f64; 2], b: [f64; 2]) -> Self {
        Self {
            min: [a[0].min(b[0]), a[1].min(b[1])],
            max: [a[0].max(b[0]), a[1].max(b[1])],
        }
    }

    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    pub fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    /// Finite and of some size in both directions.
    pub fn has_area(&self) -> bool {
        self.min.iter().chain(&self.max).all(|v| v.is_finite())
            && self.width() > 0.0
            && self.height() > 0.0
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: [self.min[0].min(other.min[0]), self.min[1].min(other.min[1])],
            max: [self.max[0].max(other.max[0]), self.max[1].max(other.max[1])],
        }
    }

    /// Grown by `fraction` of its longer side on every edge, and to at least
    /// `floor` mm on a side, so line art at its edge is not cut and a single
    /// line still has an area.
    pub fn padded(self, fraction: f64, floor: f64) -> Self {
        let pad = self.width().max(self.height()) * fraction;
        let grow = |lo: f64, hi: f64| {
            let extra = ((floor - (hi - lo)) / 2.0).max(0.0);
            (lo - pad - extra, hi + pad + extra)
        };
        let (x0, x1) = grow(self.min[0], self.max[0]);
        let (y0, y1) = grow(self.min[1], self.max[1]);
        Self {
            min: [x0, y0],
            max: [x1, y1],
        }
    }
}

/// The shape of one stroke, in world mm.
#[derive(Debug, Clone, PartialEq)]
pub enum ArtShape {
    Polyline { points: Vec<[f64; 2]>, closed: bool },
    Circle { center: [f64; 2], radius: f64 },
}

impl ArtShape {
    fn bounds(&self) -> Option<ViewRect> {
        match self {
            Self::Polyline { points, .. } => {
                let (first, rest) = points.split_first()?;
                Some(
                    rest.iter()
                        .fold(ViewRect::from_corners(*first, *first), |acc, point| {
                            acc.union(ViewRect::from_corners(*point, *point))
                        }),
                )
            }
            Self::Circle { center, radius } => Some(ViewRect::from_corners(
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
            )),
        }
    }

    fn is_finite(&self) -> bool {
        match self {
            Self::Polyline { points, .. } => points.iter().flatten().all(|v| v.is_finite()),
            Self::Circle { center, radius } => {
                center.iter().all(|v| v.is_finite()) && radius.is_finite()
            }
        }
    }
}

/// One stroke (or filled area) of the line art, in paint order.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtStroke {
    pub shape: ArtShape,
    pub rgb: Rgb,
    /// Drawn as an area (pads, vias) rather than an outline.
    pub filled: bool,
    /// Line width in pixels, whatever the scale.
    pub width_px: f32,
}

/// The box round every finite stroke of `art`; `None` when there is none.
pub fn art_bounds(art: &[ArtStroke]) -> Option<ViewRect> {
    art.iter()
        .filter(|stroke| stroke.shape.is_finite())
        .filter_map(|stroke| stroke.shape.bounds())
        .reduce(ViewRect::union)
}

/// Why a view was not drawn.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ViewRasterError {
    /// A side is 0 or above [`MAX_VIEW_EDGE_PX`].
    #[error("{width} x {height} pixels is outside 1 to {MAX_VIEW_EDGE_PX} on a side")]
    Size { width: u32, height: u32 },
    /// The region has no area or is not finite.
    #[error("the region has no area")]
    EmptyRegion,
    #[error("the image could not be encoded: {0}")]
    Encode(String),
}

/// Is `width` x `height` a size a render may have?
pub fn check_size(width: u32, height: u32) -> Result<(), ViewRasterError> {
    let fits = |side: u32| (1..=MAX_VIEW_EDGE_PX).contains(&side);
    if fits(width) && fits(height) {
        Ok(())
    } else {
        Err(ViewRasterError::Size { width, height })
    }
}

/// How `region` sits in a `width` x `height` image: pixels per mm and the
/// pixel offset of world (0, 0). The region is centred and keeps its
/// aspect, so one direction shows more than it asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    scale: f64,
    offset: [f64; 2],
}

impl Fit {
    fn new(region: ViewRect, width: u32, height: u32) -> Self {
        let (w, h) = (f64::from(width), f64::from(height));
        let scale = (w / region.width()).min(h / region.height());
        let offset = [
            (w - region.width() * scale) / 2.0 - region.min[0] * scale,
            (h - region.height() * scale) / 2.0 - region.min[1] * scale,
        ];
        Self { scale, offset }
    }

    fn pixel(&self, [x, y]: [f64; 2]) -> (f32, f32) {
        (
            (x * self.scale + self.offset[0]) as f32,
            (y * self.scale + self.offset[1]) as f32,
        )
    }
}

/// The world rectangle a `width` x `height` image of `region` shows: the
/// region, widened in one direction to the image's aspect.
pub fn image_bounds(
    region: ViewRect,
    width: u32,
    height: u32,
) -> Result<ViewRect, ViewRasterError> {
    check_size(width, height)?;
    if !region.has_area() {
        return Err(ViewRasterError::EmptyRegion);
    }
    let fit = Fit::new(region, width, height);
    let world = |px: f64, axis: usize| (px - fit.offset[axis]) / fit.scale;
    Ok(ViewRect {
        min: [world(0.0, 0), world(0.0, 1)],
        max: [world(f64::from(width), 0), world(f64::from(height), 1)],
    })
}

fn colour((r, g, b): Rgb) -> Color {
    Color::from_rgba(r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), 1.0)
        .unwrap_or(Color::BLACK)
}

/// `art` drawn over `ground`, `region` fitted into `width` x `height`, as
/// PNG bytes.
pub fn render_png(
    art: &[ArtStroke],
    region: ViewRect,
    width: u32,
    height: u32,
    ground: Rgb,
) -> Result<Vec<u8>, ViewRasterError> {
    check_size(width, height)?;
    if !region.has_area() {
        return Err(ViewRasterError::EmptyRegion);
    }
    let mut pixmap = Pixmap::new(width, height).ok_or(ViewRasterError::Size { width, height })?;
    pixmap.fill(colour(ground));
    let fit = Fit::new(region, width, height);
    for stroke in art.iter().filter(|stroke| stroke.shape.is_finite()) {
        draw(&mut pixmap, &fit, stroke);
    }
    pixmap
        .encode_png()
        .map_err(|error| ViewRasterError::Encode(error.to_string()))
}

fn draw(pixmap: &mut Pixmap, fit: &Fit, stroke: &ArtStroke) {
    let path = match &stroke.shape {
        ArtShape::Polyline { points, closed } => {
            let mut builder = PathBuilder::new();
            let mut pixels = points.iter().map(|point| fit.pixel(*point));
            let Some((x, y)) = pixels.next() else {
                return;
            };
            builder.move_to(x, y);
            for (x, y) in pixels {
                builder.line_to(x, y);
            }
            if *closed {
                builder.close();
            }
            builder.finish()
        }
        ArtShape::Circle { center, radius } => {
            let (x, y) = fit.pixel(*center);
            let r = ((*radius * fit.scale) as f32).max(MIN_RADIUS_PX);
            PathBuilder::from_circle(x, y, r)
        }
    };
    let Some(path) = path else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(colour(stroke.rgb));
    paint.anti_alias = true;
    if stroke.filled {
        pixmap.fill_path(&path, &paint, FillRule::Winding, Default::default(), None);
    } else {
        let line = Stroke {
            width: stroke.width_px.max(0.5),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &line, Default::default(), None);
    }
}

#[cfg(test)]
mod tests;
