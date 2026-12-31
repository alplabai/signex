//! Ids of `locales/en-US/drc_dsl.ftl`: what the DRC rule language says about
//! rule text (#3681). `signex-drc-dsl` returns them as `Translatable` values;
//! the app and `signex-batch` render them.

define_ids! {
    DRC_DSL;
    DRC_DSL_LAYER_PROFILE = "drc-dsl-layer-profile";
    DRC_DSL_LAYER_PROJECT = "drc-dsl-layer-project";
    DRC_DSL_TEXT_NOT_APPLIED = "drc-dsl-text-not-applied";
    DRC_DSL_RULE_SKIPPED = "drc-dsl-rule-skipped";
    DRC_DSL_WARNING = "drc-dsl-warning";
    DRC_DSL_CAUTION = "drc-dsl-caution";
    DRC_DSL_WARNING_NOT_APPLIED = "drc-dsl-warning-not-applied";
    DRC_DSL_SET_LIMIT_NOT_CHECKED = "drc-dsl-set-limit-not-checked";
    DRC_DSL_SET_LIMIT_BOARD_WIDE = "drc-dsl-set-limit-board-wide";
    DRC_DSL_SET_LIMIT_NOT_BETWEEN = "drc-dsl-set-limit-not-between";
    DRC_DSL_AT = "drc-dsl-at";
    DRC_DSL_AT_RULE = "drc-dsl-at-rule";
    DRC_DSL_OR_LIST = "drc-dsl-or-list";
    DRC_DSL_NAME_TAKEN = "drc-dsl-name-taken";
    DRC_DSL_UNKNOWN_TARGET = "drc-dsl-unknown-target";
    DRC_DSL_BETWEEN_CLEARANCE_ONLY = "drc-dsl-between-clearance-only";
    DRC_DSL_OBJECT_NOT_CHECKED = "drc-dsl-object-not-checked";
    DRC_DSL_UNKNOWN_OBJECT = "drc-dsl-unknown-object";
    DRC_DSL_SIDE_ONLY = "drc-dsl-side-only";
    DRC_DSL_SKEW_NO_LAYER = "drc-dsl-skew-no-layer";
    DRC_DSL_BOARD_WIDE = "drc-dsl-board-wide";
    DRC_DSL_ONE_OTHER_CLASS = "drc-dsl-one-other-class";
    DRC_DSL_ONE_LAYER = "drc-dsl-one-layer";
    DRC_DSL_IS_NOT_MATCHES = "drc-dsl-is-not-matches";
    DRC_DSL_NO_REGION = "drc-dsl-no-region";
    DRC_DSL_UNKNOWN_CONDITION = "drc-dsl-unknown-condition";
    DRC_DSL_ONE_NET_SCOPE = "drc-dsl-one-net-scope";
    DRC_DSL_OTHER_CLASS_CLEARANCE_ONLY = "drc-dsl-other-class-clearance-only";
    DRC_DSL_OTHER_CLASS_NEEDS_CLASS = "drc-dsl-other-class-needs-class";
    DRC_DSL_NOT_COPPER = "drc-dsl-not-copper";
    DRC_DSL_MINIMUM_ONLY = "drc-dsl-minimum-only";
    DRC_DSL_MAXIMUM_ONLY = "drc-dsl-maximum-only";
    DRC_DSL_UNKNOWN_FIELD = "drc-dsl-unknown-field";
    DRC_DSL_LIMITED_TWICE = "drc-dsl-limited-twice";
    DRC_DSL_MIN_ABOVE_MAX = "drc-dsl-min-above-max";
    DRC_DSL_MAX_TRACK_ZERO = "drc-dsl-max-track-zero";
    DRC_DSL_MAX_HOLE_ZERO = "drc-dsl-max-hole-zero";
    DRC_DSL_ZERO_CHECKS_NOTHING = "drc-dsl-zero-checks-nothing";
    DRC_DSL_CLEARANCE_OVER_MAX = "drc-dsl-clearance-over-max";
    DRC_DSL_CLEARANCE_OVER_WARN = "drc-dsl-clearance-over-warn";
    DRC_DSL_NEEDS_UNIT = "drc-dsl-needs-unit";
    DRC_DSL_UNKNOWN_UNIT = "drc-dsl-unknown-unit";
    DRC_DSL_NOT_A_LENGTH = "drc-dsl-not-a-length";
}
