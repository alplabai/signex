//! Where a project stores a sheet's custom prefix (#3458), and how it
//! follows the sheet to another name.

use std::path::Path;

use signex_types::project::ProjectData;

use super::CaseFold;
use crate::app::project_sheets::sheet_key_with;

/// The key a sheet file's custom prefix is stored under: the project's own
/// sheet key from its folder under its `CaseFold`. `None` for a file outside
/// the folder (or a never-saved sheet), which gets no prefix.
pub(crate) fn sheet_prefix_key(project_dir: &Path, path: &Path, fold: CaseFold) -> Option<String> {
    if path.as_os_str().is_empty() || path.strip_prefix(project_dir).is_err() {
        return None;
    }
    Some(
        sheet_key_with(path, Some(project_dir), fold)
            .as_str()
            .to_owned(),
    )
}

/// Carry a renamed or moved sheet's stored prefix to its new key (#3458).
/// `false` when the sheet had none. A sheet moved out of the project folder
/// keeps no prefix: the stored entry stays as it was and Messages says why.
pub(crate) fn rekey_sheet_prefix(
    data: &mut ProjectData,
    dir: &Path,
    fold: CaseFold,
    from: &Path,
    to: &Path,
) -> bool {
    let Some(from_key) = sheet_prefix_key(dir, from, fold) else {
        return false;
    };
    let stored = data.annotation.as_ref().and_then(|settings| {
        settings
            .sheet_prefixes
            .keys()
            .find(|stored| {
                sheet_prefix_key(dir, &dir.join(stored), fold).as_deref() == Some(from_key.as_str())
            })
            .cloned()
    });
    let Some(stored) = stored else {
        return false;
    };
    match sheet_prefix_key(dir, to, fold) {
        Some(to_key) => data.rename_sheet_prefix(&stored, &to_key),
        None => {
            crate::diagnostics::log_warning(format!(
                "Annotate: {} moved out of the project folder, so its sheet prefix no longer \
                 applies; move it back or set a prefix for it in the Annotate dialog.",
                to.display()
            ));
            false
        }
    }
}
