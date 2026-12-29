//! The tests of the board's layout plan commands (#2942) through the headless
//! path and the window. The plan is board data (`BoardOptions::layout_plan`,
//! `signex_types::pcb_layout_plan`), read and changed in the core
//! (`state/queries/layout_plan.rs`, `state/commands/board_layout_plan.rs`);
//! the status is `signex_drc::layout_plan`. See `docs/CLI.md`, "Layout plan".

#[cfg(test)]
mod tests;
