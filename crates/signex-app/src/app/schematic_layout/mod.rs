//! Schematic layout rules and modules in the app (#3666, mockup rows
//! m232-m235): the ERC dialog's Layout page (`page`, `sheet_cells`), the
//! Modules panel (`modules`, `panel_view`), the Draw Keepout tool and the
//! keepout overlay (`keepout`). Every edit goes through the path the agent
//! commands take (`project_tab::layout`), so a press and a command leave
//! the same project and one undo step each. The views are
//! `view/dialogs/erc/layout_page/` and `panels/modules.rs`; the behaviour is
//! in `docs/ERC_RULES.md`, "Layout policy in the app".

mod keepout;
mod keepout_pick;
mod menu;
mod modules;
mod page;
mod panel_view;
mod sheet_cells;
mod state;

#[cfg(test)]
pub(crate) mod fixture_tests;
#[cfg(test)]
mod keepout_pick_tests;
#[cfg(test)]
mod keepout_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod modules_tests;
#[cfg(test)]
mod page_tests;

pub use keepout_pick::KeepoutPick;
pub(crate) use keepout_pick::PICKED_KEEPOUT_TONE;
pub(crate) use modules::designators_of;
pub(crate) use panel_view::passes_find;
pub use panel_view::{ModuleRow, ModulesPanelView};
pub(crate) use sheet_cells::{cell_takes, cell_text};
pub use state::{
    ErcPage, KeepoutField, LayoutFocus, LayoutMenu, LayoutPage, LayoutRulesMsg, LayoutSection,
    ModulesMsg, ModulesPanelState, PanelLayoutMsg, PolicyChoice, RowMenu, RowMenuTarget,
    SchematicLayoutState, SheetCell,
};
