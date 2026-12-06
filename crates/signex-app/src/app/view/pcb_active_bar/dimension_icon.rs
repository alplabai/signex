//! The glyph of each dimension kind on the PCB Active Bar and its Dimensions
//! dropdown (#2507, #2906). The #2906 kinds borrow the nearest glyph of the
//! existing set until they have their own.

use iced::widget::svg;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::theme::ThemeId;

use crate::icons as ic;

/// The glyph of the Dimension tool of `kind`.
pub(super) fn dimension_icon(kind: DimensionKind, tid: ThemeId) -> svg::Handle {
    use DimensionKind as K;
    match kind {
        K::Aligned | K::Horizontal | K::Vertical | K::Radial => ic::icon_pcb_dimension(tid),
        K::Diameter => ic::icon_sk_c_equal_radius(tid),
        K::Angular => ic::icon_sk_c_angle(tid),
        K::Baseline => ic::icon_dd_align_left(tid),
        K::Datum => ic::icon_sk_c_fixed(tid),
        K::Leader => ic::icon_dd_comment(tid),
        K::CenterMark => ic::icon_sk_c_coincident(tid),
    }
}
