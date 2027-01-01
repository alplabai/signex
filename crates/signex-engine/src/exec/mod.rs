//! `Engine::execute` command handlers, grouped by command family.
//!
//! The public `execute` in the crate root is a thin dispatcher: it clones
//! the pre-image once and routes each `Command` to one of these grouped
//! handlers. Splitting the giant match keeps every file under the
//! line-count cap while preserving the exact arm-to-body mapping.

mod batch;
mod break_wire;
mod bus_style;
pub(crate) mod change_component;
pub(crate) mod change_component_pins;
mod child_sheet_size;
mod designator_in;
mod directives;
mod drawings;
mod edits;
mod field_text;
mod font_family;
pub(crate) mod guarded;
pub(crate) mod live_edit;
pub(crate) mod net_parameters;
#[cfg(test)]
mod net_parameters_tests;
mod ownership;
pub(crate) mod pin_changes;
mod place;
mod replace_lib_symbol;
pub(crate) mod sheet_text;
mod structure;
mod symbol_body;
mod text_note_props;
pub(crate) mod text_style;
pub(crate) mod transaction;
mod unions;
mod wire_end;

#[cfg(test)]
mod change_component_pin_map_tests;
#[cfg(test)]
mod change_component_tests;
#[cfg(test)]
mod designator_follow_tests;
#[cfg(test)]
mod designator_in_tests;
#[cfg(test)]
mod directives_tests;
#[cfg(test)]
mod drawings_tests;
#[cfg(test)]
mod field_text_select_tests;
#[cfg(test)]
mod field_text_tests;
#[cfg(test)]
mod font_family_tests;
#[cfg(test)]
mod footprint_binding_tests;
mod harness;
mod harness_entry_slide;
#[cfg(test)]
mod harness_entry_slide_tests;
#[cfg(test)]
mod harness_tests;
#[cfg(test)]
mod net_parameters_connectivity_tests;
#[cfg(test)]
mod page_template_tests;
#[cfg(test)]
mod patch_exactness_tests;
#[cfg(test)]
mod port_text_tests;
#[cfg(test)]
mod register_lib_symbol_tests;
#[cfg(test)]
mod reorder_tests;
#[cfg(test)]
mod replace_lib_symbol_tests;
#[cfg(test)]
mod sheet_frame_tests;
#[cfg(test)]
mod sheet_page_tests;
#[cfg(test)]
mod sheet_variable_tests;
#[cfg(test)]
mod symbol_body_tests;
#[cfg(test)]
mod text_prop_tests;
#[cfg(test)]
mod text_style_tests;
#[cfg(test)]
mod unions_tests;
