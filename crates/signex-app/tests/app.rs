//! signex-app end-to-end tests that need no process of their own, as one
//! test binary (#3969): each file beside this one was its own binary and
//! linked the whole app again. A file whose first line says "Standalone
//! binary" stays a binary of its own; see Cargo.toml.

mod extension_api_doc;
mod extension_kit;
mod extension_view_context;
mod footprint_redundancy_pass;
mod headless_catalog;
mod headless_git;
