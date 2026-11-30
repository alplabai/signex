use std::sync::OnceLock;

use iced::widget::svg;

const X_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-width="1.2" fill="none"/></svg>"#;

/// The warning triangle an issue chip leads with, drawn in `currentColor`.
const WARN_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M7 1.8l5.6 10H1.4z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M7 5.6v3M7 10v.6" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/></svg>"#;

/// The error disc an issue chip leads with, drawn in `currentColor`.
const ERROR_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="5.4" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5 5l4 4M9 5l-4 4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/></svg>"#;

pub(crate) fn x_handle() -> svg::Handle {
    static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| svg::Handle::from_memory(X_SVG))
        .clone()
}

pub(crate) fn warn_handle() -> svg::Handle {
    static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| svg::Handle::from_memory(WARN_SVG))
        .clone()
}

pub(crate) fn error_handle() -> svg::Handle {
    static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
    HANDLE
        .get_or_init(|| svg::Handle::from_memory(ERROR_SVG))
        .clone()
}
