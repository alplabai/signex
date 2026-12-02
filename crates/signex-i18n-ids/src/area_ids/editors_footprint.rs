//! Footprint editor ids (status, layers, pad kinds, DOF), split out of `lib.rs` (#2566).

define_ids! {
    EDITORS_FOOTPRINT;
    EDITORS_FOOTPRINT_STATUS_PAD_SELECTED = "editors-footprint-status-pad-selected";
    EDITORS_FOOTPRINT_STATUS_PAD_COUNT = "editors-footprint-status-pad-count";
    EDITORS_LAYERS_NO_FOOTPRINT = "editors-layers-no-footprint";
    EDITORS_LAYERS_SHOW_ALL = "editors-layers-show-all";
    EDITORS_LAYERS_TOP_SIDE_ONLY = "editors-layers-top-side-only";
    EDITORS_LAYERS_SIDE_TOP = "editors-layers-side-top";
    EDITORS_LAYERS_SIDE_BOTTOM = "editors-layers-side-bottom";
    EDITORS_LAYERS_SIDE_BOARD = "editors-layers-side-board";
    EDITORS_LAYERS_EYE_SHOWN = "editors-layers-eye-shown";
    EDITORS_LAYERS_EYE_HIDDEN = "editors-layers-eye-hidden";
    EDITORS_FOOTPRINT_DRAW_LAYER_TIP = "editors-footprint-draw-layer-tip";
    EDITORS_FOOTPRINT_DRAW_LAYER_COPPER_REFUSED = "editors-footprint-draw-layer-copper-refused";
    EDITORS_LAYER_TOP = "editors-layer-top";
    EDITORS_LAYER_BOTTOM = "editors-layer-bottom";
    EDITORS_LAYER_TOP_OVERLAY = "editors-layer-top-overlay";
    EDITORS_LAYER_BOTTOM_OVERLAY = "editors-layer-bottom-overlay";
    EDITORS_LAYER_TOP_ASSEMBLY = "editors-layer-top-assembly";
    EDITORS_LAYER_BOTTOM_ASSEMBLY = "editors-layer-bottom-assembly";
    EDITORS_LAYER_KEEP_OUT = "editors-layer-keep-out";
    EDITORS_FOOTPRINT_NAME_PADS = "editors-footprint-name-pads";
    EDITORS_FOOTPRINT_PAD_HEADING = "editors-footprint-pad-heading";
    EDITORS_FOOTPRINT_PADS_SELECTED = "editors-footprint-pads-selected";
    EDITORS_PAD_KIND_SMD = "editors-pad-kind-smd";
    EDITORS_PAD_KIND_THROUGH_HOLE = "editors-pad-kind-through-hole";
    EDITORS_PAD_KIND_NPT_HOLE = "editors-pad-kind-npt-hole";
    EDITORS_PAD_KIND_CONNECTOR = "editors-pad-kind-connector";
    EDITORS_PAD_KIND_CASTELLATED = "editors-pad-kind-castellated";
    EDITORS_PAD_KIND_FIDUCIAL = "editors-pad-kind-fiducial";
    EDITORS_PAD_KIND_UNKNOWN = "editors-pad-kind-unknown";
    EDITORS_FOOTPRINT_DOF = "editors-footprint-dof";
    EDITORS_FOOTPRINT_DOF_FULLY_CONSTRAINED = "editors-footprint-dof-fully-constrained";
    EDITORS_FOOTPRINT_UNLINK_CORNER_RADIUS = "editors-footprint-unlink-corner-radius";
    EDITORS_FOOTPRINT_ROLE_PAD_HINT = "editors-footprint-role-pad-hint";
    EDITORS_FOOTPRINT_SILK_FROM_SKETCH = "editors-footprint-silk-from-sketch";
    EDITORS_PAD_PLACEMENT_PAUSED = "editors-pad-placement-paused";
    EDITORS_PAD_PLACEMENT_PAUSE_HINT = "editors-pad-placement-pause-hint";
    EDITORS_PAD_TESTPOINT = "editors-pad-testpoint";
}
