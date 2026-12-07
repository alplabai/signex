//! The pages a project declares, confined to the project folder (#3638).
//!
//! The rule is `signex_net::assemble::resolve_declared_page`, shared with the
//! headless `signex-batch`. A page it refuses is not read: the whole-project
//! operations drop it from the page list, and opening the project says so in
//! Messages, once, naming the entry and the project.

use std::path::{Path, PathBuf};

use signex_net::assemble::{DeclaredPageRefusal, resolve_declared_page};
use signex_types::project::ProjectData;

const REFUSED_PAGE: &str = "Declared page refused";

/// The file a declared page `entry` names inside `dir`, or `None` when it
/// leaves the project folder. Says nothing: for a caller that asks often.
pub(crate) fn declared_page_path(dir: &Path, entry: &str) -> Option<PathBuf> {
    resolve_declared_page(dir, entry).ok()
}

/// Every page and the root `data` declares that the project folder `dir` does
/// not hold, in file order (root first).
pub(crate) fn declared_page_refusals(data: &ProjectData, dir: &Path) -> Vec<DeclaredPageRefusal> {
    data.schematic_root
        .iter()
        .chain(data.sheets.iter().map(|s| &s.filename))
        .filter_map(|entry| resolve_declared_page(dir, entry).err())
        .collect()
}

/// The Messages line for `refusal` of the project `name`.
pub(crate) fn refusal_line(name: &str, refusal: &DeclaredPageRefusal) -> String {
    format!("{REFUSED_PAGE}: project '{name}': {refusal}; it was not read")
}

/// Say each refused declared page of `data` in Messages (the app side of the
/// shared check; the line names the entry and the project).
pub(crate) fn log_declared_page_refusals(data: &ProjectData, dir: &Path) {
    for refusal in declared_page_refusals(data, dir) {
        crate::diagnostics::log_error_line(refusal_line(&data.name, &refusal));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_outside_the_folder_is_dropped_and_said_naming_entry_and_project() {
        let dir = Path::new("/p");
        assert_eq!(declared_page_path(dir, "../x.snxsch"), None);
        assert_eq!(declared_page_path(dir, "/x.snxsch"), None);
        assert_eq!(
            declared_page_path(dir, "sub/x.snxsch"),
            Some(PathBuf::from("/p/sub/x.snxsch"))
        );
        let refusal = resolve_declared_page(dir, "../x.snxsch").unwrap_err();
        let line = refusal_line("Demo", &refusal);
        assert!(line.contains("../x.snxsch"), "{line}");
        assert!(line.contains("'Demo'") && line.contains("/p"), "{line}");
    }

    #[test]
    fn opening_a_project_with_an_outside_page_says_so_and_does_not_list_the_page() {
        use crate::app::path_ops::settle;
        use crate::app::{FileMsg, Message, Signex};

        let _ = crate::diagnostics::init_logging();
        let dir = tempfile::TempDir::new().expect("tempdir");
        let prj = dir.path().join("Outside3638.snxprj");
        let body = serde_json::json!({
            "name": "Outside3638",
            "dir": "",
            "schematic_root": "root.snxsch",
            "pcb_file": null,
            "sheets": [
                { "name": "root", "filename": "root.snxsch" },
                { "name": "out", "filename": "../outside-3638/sheet.snxsch" },
                { "name": "nested", "filename": "sub/nested.snxsch" },
            ],
        });
        std::fs::write(&prj, serde_json::to_vec(&body).expect("encodes")).expect("writes");

        let (mut app, _boot) = Signex::new();
        settle(&mut app, Message::File(FileMsg::Opened(Some(prj))));

        let project = &app.document_state.projects[0];
        let pages = crate::app::project_sheets::project_pages(Some(project));
        assert_eq!(
            pages,
            [
                project.dir().join("root.snxsch"),
                project.dir().join("sub/nested.snxsch")
            ]
        );
        let said = crate::diagnostics::recent_entries().iter().any(|e| {
            e.message.contains("../outside-3638/sheet.snxsch")
                && e.message.contains("Outside3638")
                && e.message.contains("not read")
        });
        assert!(said, "the refusal is in Messages");
    }
}
