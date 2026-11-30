//! Variables named after a constant of expressions (`pi`, #2684) in a file
//! being opened. Expressions read the constant, so such a variable is never
//! read; a new one is refused where it is defined. One a file already has
//! keeps its stored value, so nothing is dropped, and Messages says so once
//! per open.

use std::collections::BTreeMap;
use std::path::Path;

use signex_i18n::{Arg, I18n, ids};
use signex_types::variables::reserved_variable_names;

/// The Messages lines for the reserved names among the variables of the
/// sheet opened from `path`, in name order.
pub(crate) fn sheet_lines(
    path: &Path,
    variables: &BTreeMap<String, String>,
    i18n: &I18n,
) -> Vec<String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let line = |name: &str| {
        let id = ids::PROPERTIES_SHEET_VARIABLE_RESERVED_ON_OPEN;
        let args = [
            ("file", Arg::from(file.to_string())),
            ("name", Arg::from(name.to_string())),
        ];
        i18n.message_plain(id, &args)
    };
    reserved_variable_names(variables)
        .into_iter()
        .map(line)
        .collect()
}

/// The Messages lines for the reserved names among the parameters of the
/// project named `project`, in name order.
pub(crate) fn project_lines(
    project: &str,
    parameters: &BTreeMap<String, String>,
    i18n: &I18n,
) -> Vec<String> {
    let line = |name: &str| {
        let id = ids::PROJECT_PARAMETER_RESERVED_ON_OPEN;
        let args = [
            ("project", Arg::from(project.to_string())),
            ("name", Arg::from(name.to_string())),
        ];
        i18n.message_plain(id, &args)
    };
    reserved_variable_names(parameters)
        .into_iter()
        .map(line)
        .collect()
}

/// Write `lines` to Messages as warnings; how many there were.
pub(crate) fn report(lines: Vec<String>) -> usize {
    let count = lines.len();
    for line in lines {
        crate::diagnostics::log_warning(line);
    }
    count
}

#[cfg(test)]
#[path = "reserved_variables_tests.rs"]
mod tests;
