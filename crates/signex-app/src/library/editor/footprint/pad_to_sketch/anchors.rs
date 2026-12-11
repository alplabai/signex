//! Pad-frame anchor tables shared by mint and the post-solve mirrors, so
//! the two cannot place the same Point differently. Every position is in
//! the pad frame, off the pad's `bbox_mm`; callers take them out through
//! `EditorPad::local_to_world_mm`.

/// `(xmin, ymin, xmax, ymax)`, as `EditorPad::bbox_mm` returns it.
pub(super) type Bbox = (f64, f64, f64, f64);

/// The `shape_params` sidecar keys of each chamfered corner's two
/// anchors, `[ne, se, sw, nw]`.
pub(super) const CHAMFER_ANCHOR_KEYS: [(&str, &str); 4] = [
    ("chamfer_ne_anchor1", "chamfer_ne_anchor2"),
    ("chamfer_se_anchor1", "chamfer_se_anchor2"),
    ("chamfer_sw_anchor1", "chamfer_sw_anchor2"),
    ("chamfer_nw_anchor1", "chamfer_nw_anchor2"),
];

/// One chamfered corner's two anchors, in outline order, for the corners
/// `[ne, se, sw, nw]`.
pub(super) fn chamfer_anchor_positions(bbox: Bbox, r: f64) -> [[(f64, f64); 2]; 4] {
    let (xmin, ymin, xmax, ymax) = bbox;
    [
        [(xmax - r, ymin), (xmax, ymin + r)],
        [(xmax, ymax - r), (xmax - r, ymax)],
        [(xmin + r, ymax), (xmin, ymax - r)],
        [(xmin, ymin + r), (xmin + r, ymin)],
    ]
}

/// The eight round-rect arc anchors: per corner `[ne, se, sw, nw]` the
/// two edge anchors, in the order an arc runs from start to end.
pub(super) fn round_rect_anchor_positions(bbox: Bbox, r: f64) -> [(f64, f64); 8] {
    let (xmin, ymin, xmax, ymax) = bbox;
    [
        (xmax - r, ymin),
        (xmax, ymin + r),
        (xmax, ymax - r),
        (xmax - r, ymax),
        (xmin + r, ymax),
        (xmin, ymax - r),
        (xmin, ymin + r),
        (xmin + r, ymin),
    ]
}

/// The four round-rect arc centres, `[ne, se, sw, nw]`.
pub(super) fn round_rect_centre_positions(bbox: Bbox, r: f64) -> [(f64, f64); 4] {
    let (xmin, ymin, xmax, ymax) = bbox;
    [
        (xmax - r, ymin + r),
        (xmax - r, ymax - r),
        (xmin + r, ymax - r),
        (xmin + r, ymin + r),
    ]
}

/// Oval edge anchors (four) and arc centres (two).
pub(super) type OvalPositions = ([(f64, f64); 4], [(f64, f64); 2]);

/// The four oval edge anchors and two arc centres. `wide` lays the
/// stadium out along x, otherwise along y; `inset` is half the
/// difference between the long and the short axis.
pub(super) fn oval_positions(bbox: Bbox, wide: bool, inset: f64) -> OvalPositions {
    let (xmin, ymin, xmax, ymax) = bbox;
    let (xmid, ymid) = ((xmin + xmax) / 2.0, (ymin + ymax) / 2.0);
    if wide {
        (
            [
                (xmin + inset, ymin),
                (xmax - inset, ymin),
                (xmax - inset, ymax),
                (xmin + inset, ymax),
            ],
            [(xmin + inset, ymid), (xmax - inset, ymid)],
        )
    } else {
        (
            [
                (xmax, ymin + inset),
                (xmax, ymax - inset),
                (xmin, ymax - inset),
                (xmin, ymin + inset),
            ],
            [(xmid, ymin + inset), (xmid, ymax - inset)],
        )
    }
}
