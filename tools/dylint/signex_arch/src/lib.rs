//! Signex architecture lints (ADR-0006). The library is mechanism only: it
//! resolves code by type and reports facts. What the facts mean (which
//! callee is IO, which crate is an adapter, baselines, verdicts) is policy
//! and lives in data: `dylint.toml` at the repo root and the scripts that
//! read the facts. See docs/architecture/io-census.md, "The type-resolved
//! callers".
#![feature(rustc_private)]

extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;

mod config;
mod io_call_sites;

dylint_linting::dylint_library!();

#[allow(clippy::no_mangle_with_rust_abi)]
#[unsafe(no_mangle)]
pub fn register_lints(sess: &rustc_session::Session, lint_store: &mut rustc_lint::LintStore) {
    dylint_linting::init_config(sess);
    let config = config::Config::load(sess);
    lint_store.register_lints(&[io_call_sites::IO_CALL_SITES]);
    dylint_linting::__register_late_lint_pass!(lint_store, move |_| Box::new(
        io_call_sites::IoCallSites::new(config.clone())
    ));
}

#[test]
fn ui() {
    let dir = env!("CARGO_MANIFEST_DIR");
    dylint_testing::ui::Test::src_base(env!("CARGO_PKG_NAME"), "ui")
        .dylint_toml(format!(
            r#"[signex_arch.roles]
adapter = ["main::confine"]
app = ["main"]
[signex_arch.io_call_sites]
catalogue = "{dir}/ui/catalogue.txt"
paths = ["std::fs::"]
"#
        ))
        .run();
}
