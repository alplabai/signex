//! Properties panel for a single selected schematic element (HI-22 / MD-20).
//!
//! Extracted from `panels/mod.rs`. Pure view code — zero behaviour change.
//! Routes between Symbol / Label / TextNote / Drawing / ChildSheet
//! contexts; the per-shape Drawing surface and per-child-sheet style
//! editor live in sibling submodules split out of the former
//! single-file module.

mod annotation;
mod bezier;
mod body_row;
mod channel_naming_menu;
mod channel_variant;
#[cfg(test)]
mod channel_variant_tests;
mod channel_view;
mod child_sheet;
mod child_sheet_repeat;
#[cfg(test)]
mod child_sheet_repeat_tests;
mod curve;
mod design_notes;
mod device_sheet;
mod dimension;
mod directive;
mod drawing;
pub(in crate::panels) mod font_row;
mod footprint_card;
mod footprint_section;
mod harness_connector;
mod harness_definitions;
mod harness_wire;
pub(in crate::panels) mod header;
mod illustrations;
mod image;
#[cfg(test)]
mod image_tests;
mod label;
mod library_rows;
#[cfg(test)]
mod narrow_dock_tests;
mod net_tie;
mod no_erc;
mod note_style;
mod parameter_field;
mod part_panel;
mod pins;
mod placed_kinds;
mod placed_rows;
#[cfg(test)]
mod placed_rows_tests;
mod power_port;
mod rich_note;
pub(in crate::panels) mod rows;
mod selected;
mod supply_rows;
mod symbol;
mod symbol_field;
mod table;
mod text_note;
// #3522 W5: a timing diagram's Properties and what they keep.
mod timing;
mod timing_state;

pub(super) use annotation::view_dimension_tool_properties;
pub use annotation::{
    AnnotationField, AnnotationPanelMsg, AnnotationPanelState, DIMENSION_OVERRIDE_INPUT,
    DIMENSION_TEXT_SECTION, DimensionToolForm,
};
pub(crate) use body_row::{
    BODY_ALTERNATE, BODY_ALTERNATE_MISSING, BODY_NORMAL, BODY_NORMAL_CAN_SWITCH,
};
pub(super) use channel_view::channel_view_properties;
pub(crate) use child_sheet::sheet_file_missing;
pub(super) use child_sheet::view_child_sheet_properties;
pub use directive::BlanketEdit;
pub(in crate::panels) use directive::format_value;
pub use image::{ImagePanelField, ImagePanelState};
pub use timing_state::{TimingFacts, TimingField, TimingPanelState, TimingReadOnly, TimingSource};
// #1281, #1489: the Net Parameters and Net Blanket surfaces.
mod blanket;
// #2664: a Net Blanket's board pour.
mod blanket_pour;
// #3397: a directive's Display row.
mod directive_display;
#[cfg(test)]
mod net_directive_tests;
mod net_parameters;
pub use directive::{
    BlanketNetRow, DirectivePanel, DirectivePanelMsg, DraftField, NetParametersEdit, NetRule,
    OutlineField,
};
pub(super) use drawing::view_drawing_properties;
pub(super) use font_row::font_family_row;
pub use footprint_card::{
    FootprintCardFacts, FootprintCardKey, FootprintCardStatus, FootprintCardView, FootprintCards,
};
pub use harness_connector::{HarnessField, HarnessMismatchRow, HarnessPanel, HarnessPanelMsg};
pub(super) use harness_definitions::view_harness_definitions;
pub use no_erc::NoErcRuleEdit;
pub(crate) use part_panel::open_part_menu;
pub use part_panel::{PartPanelEffect, PartPanelMsg, PartPanelState};
pub(super) use selected::view_selected_element_properties;
// #3522 W6: Properties ▸ Lanes and nets of a timing diagram.
pub(crate) mod timing_lanes;
