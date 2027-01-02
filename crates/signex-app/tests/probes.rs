//! The tests that run each scenario in a child process of this binary, as
//! one test binary (#3969). Each child is called by its full test name,
//! `<file>::probe`, and its parent checks that it ran exactly one test.

mod example_extension;
mod headless_config_root;
mod headless_core_settings;
mod headless_default_rule_profile;
mod headless_documents;
mod headless_entry;
mod headless_fonts;
mod headless_new_project;
mod headless_pour_shape;
mod headless_refusal_log_level;
mod headless_session;
mod headless_undo_group;
mod window_boot_stack;
