//! Message ids by catalog area, one file per `signex-i18n/locales/en-US/` file, for ids
//! added after the list in `lib.rs` reached the file-size cap. `ids`
//! re-exports them, so callers write `ids::NAME` either way.

mod annotations;
mod assign_footprints;
mod block_diagram;
mod block_diagram_export;
mod board_checks;
mod board_output;
mod board_panel;
mod board_query;
mod board_sketch;
mod board_status;
mod board_view;
mod bom;
mod bom_studio;
mod checklist;
mod chrome;
mod command_log;
mod command_needs;
mod command_operands;
mod compare_board;
mod dialog;
mod dialog_text;
mod drc_dsl;
mod drc_notes;
mod drc_rules;
mod editors;
mod fab_outputs;
mod file_dialog;
mod find;
mod fp_props;
mod gerber_compare;
mod gerber_measure;
mod gerber_viewer;
mod images;
mod library;
mod new_project;
mod notebook_cells;
mod notebook_measurements;
mod notebook_pdf;
mod notebook_references;
mod notebook_tab;
mod notice;
mod output_job;
mod overlay;
mod panel_body;
mod panels;
mod parameter_io;
mod passive_calculator;
mod pcb;
mod pcb_board;
mod pcb_component;
mod pcb_graphics;
mod pcb_primitive;
mod pcb_stack;
mod pdf_preview;
mod pin_import;
mod placeholder;
mod preferences;
mod project;
mod properties;
mod render_view;
mod requirements;
mod rooms;
mod route_page;
mod rule_source;
mod rules;
mod sheet_sync;
mod sketch_bake;
mod sketch_canvas;
mod sketch_parameters;
mod sketch_snap;
mod sketch_tools;
mod sketch_warnings;
mod timing;
mod timing_lanes;
mod update_pcb;
mod workspace_layouts;

// Ids split out of `lib.rs` (#2566).
mod back_annotate;
mod cross_probe;
mod dialog_annotate;
mod dialog_assign_footprints;
mod dialog_erc_profile;
mod dialog_misc;
mod dialog_new_project;
mod dialog_sheet_numbering;
mod drc_panel;
mod editors_component;
mod editors_footprint;
mod editors_symbol;
mod library_browser;
mod library_preview;
mod overlay_palette;
mod panels_components;
mod panels_dock;
mod panels_erc;
mod panels_libraries;
mod panels_messages;
mod panels_net_classes;
mod panels_pcb_filters;
mod panels_project_summary;
mod panels_properties;
mod pcb_layers;
mod pcb_pad_shapes;
mod pcb_properties;
mod pcb_reannotate;
mod preferences_appearance;
mod preferences_pages;
mod project_agent_journals;
mod properties_library;
mod setup_profiles;
mod sketch_board;
mod start_page;
mod update_pcb_dialog;

pub use annotations::*;
pub use assign_footprints::*;
pub use block_diagram::*;
pub use block_diagram_export::*;
pub use board_checks::*;
pub use board_output::*;
pub use board_panel::*;
pub use board_query::*;
pub use board_sketch::*;
pub use board_status::*;
pub use board_view::*;
pub use bom::*;
pub use bom_studio::*;
pub use checklist::*;
pub use chrome::*;
pub use command_log::*;
pub use command_needs::*;
pub use command_operands::*;
pub use compare_board::*;
pub use dialog::*;
pub use dialog_text::*;
pub use drc_dsl::*;
pub use drc_notes::*;
pub use drc_rules::*;
pub use editors::*;
pub use fab_outputs::*;
pub use file_dialog::*;
pub use find::*;
pub use fp_props::*;
pub use gerber_compare::*;
pub use gerber_measure::*;
pub use gerber_viewer::*;
pub use images::*;
pub use library::*;
pub use new_project::*;
pub use notebook_cells::*;
pub use notebook_measurements::*;
pub use notebook_pdf::*;
pub use notebook_references::*;
pub use notebook_tab::*;
pub use notice::*;
pub use output_job::*;
pub use overlay::*;
pub use panel_body::*;
pub use panels::*;
pub use parameter_io::*;
pub use passive_calculator::*;
pub use pcb::*;
pub use pcb_board::*;
pub use pcb_component::*;
pub use pcb_graphics::*;
pub use pcb_primitive::*;
pub use pcb_stack::*;
pub use pdf_preview::*;
pub use pin_import::*;
pub use placeholder::*;
pub use preferences::*;
pub use project::*;
pub use properties::*;
pub use render_view::*;
pub use requirements::*;
pub use rooms::*;
pub use route_page::*;
pub use rule_source::*;
pub use rules::*;
pub use sheet_sync::*;
pub use sketch_bake::*;
pub use sketch_canvas::*;
pub use sketch_parameters::*;
pub use sketch_snap::*;
pub use sketch_tools::*;
pub use sketch_warnings::*;
pub use timing::*;
pub use timing_lanes::*;
pub use update_pcb::*;
pub use workspace_layouts::*;

pub use back_annotate::*;
pub use cross_probe::*;
pub use dialog_annotate::*;
pub use dialog_assign_footprints::*;
pub use dialog_erc_profile::*;
pub use dialog_misc::*;
pub use dialog_new_project::*;
pub use dialog_sheet_numbering::*;
pub use drc_panel::*;
pub use editors_component::*;
pub use editors_footprint::*;
pub use editors_symbol::*;
pub use library_browser::*;
pub use library_preview::*;
pub use overlay_palette::*;
pub use panels_components::*;
pub use panels_dock::*;
pub use panels_erc::*;
pub use panels_libraries::*;
pub use panels_messages::*;
pub use panels_net_classes::*;
pub use panels_pcb_filters::*;
pub use panels_project_summary::*;
pub use panels_properties::*;
pub use pcb_layers::*;
pub use pcb_pad_shapes::*;
pub use pcb_properties::*;
pub use pcb_reannotate::*;
pub use preferences_appearance::*;
pub use preferences_pages::*;
pub use project_agent_journals::*;
pub use properties_library::*;
pub use setup_profiles::*;
pub use sketch_board::*;
pub use start_page::*;
pub use update_pcb_dialog::*;

/// Every id of every area list.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn area_lists() -> Vec<crate::MessageId> {
    [
        annotations::ANNOTATIONS,
        assign_footprints::ASSIGN_FOOTPRINTS,
        block_diagram::BLOCK_DIAGRAM,
        block_diagram_export::BLOCK_DIAGRAM_EXPORT,
        board_checks::BOARD_CHECKS,
        board_output::BOARD_OUTPUT,
        board_panel::BOARD_PANEL,
        board_query::BOARD_QUERY,
        board_status::BOARD_STATUS,
        board_view::BOARD_VIEW,
        bom::BOM,
        bom_studio::BOM_STUDIO,
        checklist::CHECKLIST,
        chrome::CHROME,
        command_log::COMMAND_LOG,
        command_needs::COMMAND_NEEDS,
        command_operands::COMMAND_OPERANDS,
        compare_board::COMPARE_BOARD,
        dialog::DIALOG,
        dialog_text::DIALOG_TEXT,
        drc_dsl::DRC_DSL,
        drc_notes::DRC_NOTES,
        drc_rules::DRC_RULES,
        editors::EDITORS,
        fab_outputs::FAB_OUTPUTS,
        file_dialog::FILE_DIALOG,
        find::FIND,
        gerber_measure::GERBER_MEASURE,
        gerber_compare::GERBER_COMPARE,
        gerber_viewer::GERBER_VIEWER,
        fp_props::FP_PROPS,
        images::IMAGES,
        library::LIBRARY,
        new_project::NEW_PROJECT,
        notebook_cells::NOTEBOOK_CELLS,
        notebook_measurements::NOTEBOOK_MEASUREMENTS,
        notebook_pdf::NOTEBOOK_PDF,
        notebook_references::NOTEBOOK_REFERENCES,
        notebook_tab::NOTEBOOK_TAB,
        notice::NOTICE,
        output_job::OUTPUT_JOB,
        overlay::OVERLAY,
        panel_body::PANEL_BODY,
        panels::PANELS,
        parameter_io::PARAMETER_IO,
        passive_calculator::PASSIVE_CALCULATOR,
        pin_import::PIN_IMPORT,
        pcb::PCB,
        pcb_board::PCB_BOARD,
        pcb_component::PCB_COMPONENT,
        pcb_graphics::PCB_GRAPHICS,
        pcb_primitive::PCB_PRIMITIVE,
        pcb_stack::PCB_STACK,
        pdf_preview::PDF_PREVIEW,
        placeholder::PLACEHOLDER,
        preferences::PREFERENCES,
        project::PROJECT,
        properties::PROPERTIES,
        render_view::RENDER_VIEW,
        requirements::REQUIREMENTS,
        rooms::ROOMS,
        route_page::ROUTE_PAGE,
        rule_source::RULE_SOURCE,
        rules::RULES,
        sheet_sync::SHEET_SYNC,
        sketch_snap::SKETCH_SNAP,
        update_pcb::UPDATE_PCB,
        workspace_layouts::WORKSPACE_LAYOUTS,
        sketch_parameters::SKETCH_PARAMETERS,
        sketch_canvas::SKETCH_CANVAS,
        board_sketch::BOARD_SKETCH,
        sketch_bake::SKETCH_BAKE,
        sketch_tools::SKETCH_TOOLS,
        sketch_warnings::SKETCH_WARNINGS,
        timing::TIMING,
        timing_lanes::TIMING_LANES,
        back_annotate::BACK_ANNOTATE,
        cross_probe::CROSS_PROBE,
        dialog_annotate::DIALOG_ANNOTATE,
        dialog_assign_footprints::DIALOG_ASSIGN_FOOTPRINTS,
        dialog_erc_profile::DIALOG_ERC_PROFILE,
        dialog_misc::DIALOG_MISC,
        dialog_new_project::DIALOG_NEW_PROJECT,
        dialog_sheet_numbering::DIALOG_SHEET_NUMBERING,
        drc_panel::DRC_PANEL,
        editors_component::EDITORS_COMPONENT,
        editors_footprint::EDITORS_FOOTPRINT,
        editors_symbol::EDITORS_SYMBOL,
        library_browser::LIBRARY_BROWSER,
        library_preview::LIBRARY_PREVIEW,
        overlay_palette::OVERLAY_PALETTE,
        panels_components::PANELS_COMPONENTS,
        panels_dock::PANELS_DOCK,
        panels_erc::PANELS_ERC,
        panels_libraries::PANELS_LIBRARIES,
        panels_messages::PANELS_MESSAGES,
        panels_net_classes::PANELS_NET_CLASSES,
        panels_pcb_filters::PANELS_PCB_FILTERS,
        panels_project_summary::PANELS_PROJECT_SUMMARY,
        panels_properties::PANELS_PROPERTIES,
        pcb_layers::PCB_LAYERS,
        pcb_pad_shapes::PCB_PAD_SHAPES,
        pcb_properties::PCB_PROPERTIES,
        pcb_reannotate::PCB_REANNOTATE,
        preferences_appearance::PREFERENCES_APPEARANCE,
        preferences_pages::PREFERENCES_PAGES,
        project_agent_journals::PROJECT_AGENT_JOURNALS,
        properties_library::PROPERTIES_LIBRARY_IDS,
        setup_profiles::SETUP_PROFILES,
        sketch_board::SKETCH_BOARD,
        start_page::START_PAGE,
        update_pcb_dialog::UPDATE_PCB_DIALOG,
    ]
    .concat()
}
