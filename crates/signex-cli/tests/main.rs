//! The end-to-end tests of `signex-cli`, one test binary (#3969). Each file
//! beside this one was its own binary, and each linked the whole crate again;
//! as modules of one binary they link it once. None of them sets process-wide
//! state (environment, working directory, globals), so they run as threads of
//! one process under `cargo test` as they did alone.

mod support;

mod agent_edits;
mod agent_journals;
mod agent_log_read;
mod attach;
mod block_diagram;
mod block_diagram_export;
mod board_against_schematic;
mod board_areas;
mod board_route;
mod board_route_coverage;
mod bom;
mod catalog_text;
mod check_baseline_coverage;
mod check_drc;
mod check_erc;
mod check_requirements;
mod cross_refs;
mod design_checklist;
mod fab_outputs;
mod fix_drc;
mod flags;
mod footprint_open;
mod footprint_place;
mod footprint_unlisted_library;
mod git_and_honesty;
mod layout_plan;
mod library_check;
mod library_render;
mod library_rows;
mod library_textconv;
mod notebook_results;
mod numbering;
mod output_job;
mod pin_refs;
mod place_dimension;
mod place_part;
mod power_tree;
mod project_fonts;
mod public_api;
mod rail_budget;
mod render_view;
mod rooms;
mod rule_source;
mod run_binary;
mod schematic_layout;
mod security;
mod user_config;
mod variant_edits;
