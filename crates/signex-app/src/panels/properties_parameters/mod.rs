//! Properties panel — General + Parameters tabs (HI-22 / MD-20).
//!
//! Extracted from `panels/mod.rs`. Pure view code, zero behaviour change.
//! Split into concern-sibling submodules:
//!
//! - `general`   — the General tab (General, Page Options, Net Classes)
//!   and the Properties button chrome.
//! - `page_options` — the Page Options section of the General tab.
//! - `doc_rows` — the General tab's row builders (label column, segmented
//!   choice, enable box, typed pairs).
//! - `document_options` — Document Options view state and messages: the
//!   Parameters filter, the zone drafts and the illustration hover.
//! - `grid_illustration` / `sheet_illustration` — the General tab's two
//!   line-art illustrations, built as data.
//! - `parameters_tab` — the Parameters tab: title-block fields, sheet
//!   variables and the built-in special strings, in groups.
//! - `form_rows` — generic form-field row builders shared by every
//!   Properties surface.
//! - `net_params` — the empty-state row and the justification-grid pickers.
//! - `port_net_params` — a power port's Net Parameters section.
//! - `page_template` — Page Options ▸ Template: the frame template menu.

mod doc_rows;
mod document_options;
#[cfg(test)]
mod document_options_layout_tests;
#[cfg(test)]
mod drawing_hover_tests;
mod form_rows;
mod general;
mod graphite_table;
mod grid_illustration;
mod net_params;
mod page_options;
mod page_template;
#[cfg(test)]
mod page_template_tests;
mod parameters_tab;
mod port_net_params;
#[cfg(test)]
mod port_net_params_tests;
mod sheet_illustration;
mod sheet_variables;
mod title_block;

#[cfg(test)]
pub(crate) use document_options::ParametersFilter;
pub use document_options::{DocumentOptionsMsg, DocumentOptionsUi, ZoneAxis, ZoneTake};
#[cfg(test)]
pub(crate) use form_rows::check_state_color;
pub(crate) use form_rows::form_choice_row;
pub use form_rows::{
    PaperEdge, PaperEdgeDraft, form_check_row, form_check_row_shortcut, form_edit_row,
    form_edit_row_leaving, form_edit_row_placeholder, form_edit_row_refusable, form_input_row,
    form_label, form_pick_row, thin_sep, typed_mm,
};
pub(crate) use general::seg_text;
pub use general::view_properties_general;
pub use net_params::{justification_grid, label_anchor};
pub use page_template::{
    PageTemplateFacts, PageTemplateGroup, PageTemplateGroupKind, PageTemplateMsg, PageTemplateRow,
};
pub use parameters_tab::{BuiltinParameter, view_properties_parameters};
#[cfg(test)]
pub(crate) use port_net_params::orphan_parameters_section;
pub use port_net_params::{
    NetParametersRow, NetParamsTab, OrphanNetParameters, ParameterRowView, PortNetParams,
    PortNetParamsMsg, net_of_object, net_params_section, net_params_section_for_net,
    orphan_parameters,
};
pub use sheet_variables::SheetVariableMsg;
pub use title_block::{
    TitleBlockDraft, TitleBlockField, TitleBlockSource, shown_title_block_value, title_block_source,
};
