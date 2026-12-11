//! Whether an object lies inside an area such as a sheet's inner border:
//! the one test ERC's `object_outside_border` (#3665) and the canvas's
//! off-sheet cue (#3845) share, so the two always agree.

use super::{Aabb, Point};

/// How far boxes and points may miss each other and still meet, in mm:
/// 1 µm, the `signex_net::pt_key` step. Float noise on a border line never
/// reads as outside, and boxes that only touch never read as overlapping.
pub const LAYOUT_TOUCH_MM: f64 = 1e-3;

impl Aabb {
    /// Whether `p` lies inside this area, its edge included.
    pub fn holds_point(&self, p: &Point) -> bool {
        p.x >= self.min_x - LAYOUT_TOUCH_MM
            && p.x <= self.max_x + LAYOUT_TOUCH_MM
            && p.y >= self.min_y - LAYOUT_TOUCH_MM
            && p.y <= self.max_y + LAYOUT_TOUCH_MM
    }

    /// Whether `b` lies inside this area, its edge included.
    pub fn holds_box(&self, b: &Aabb) -> bool {
        self.holds_point(&Point::new(b.min_x, b.min_y))
            && self.holds_point(&Point::new(b.max_x, b.max_y))
    }
}
