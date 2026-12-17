//! The project's sheet numbering (#1081) as one export scope derived it
//! (`signex_output::context::ScopeNumbering`), and its issues logged as
//! Messages lines.

pub(crate) use signex_output::context::ScopeNumbering;

/// Log the numbering lines as-is — from the PDF export and the print-preview
/// open, the two user actions that print numbers.
pub(super) fn log_numbering_issues(numbering: Option<&ScopeNumbering>) {
    for line in numbering.map(ScopeNumbering::messages).unwrap_or_default() {
        crate::diagnostics::log_warning(line);
    }
}
