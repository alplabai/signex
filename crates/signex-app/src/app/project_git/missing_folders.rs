//! Folders whose history could not be read because they are not there, as
//! after a drive was unplugged. The History panel and the Project tab share
//! this list, so Messages names an unplugged drive's folder once, not once
//! per read.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::panels::history::folder_missing_words;

#[derive(Debug, Clone, Default)]
pub(super) struct MissingFolders {
    told: BTreeSet<PathBuf>,
}

impl MissingFolders {
    /// Whether `folder` is news: no folder around it or inside it was told.
    fn is_news(&mut self, folder: &Path) -> bool {
        let related = |told: &PathBuf| told.starts_with(folder) || folder.starts_with(told);
        !self.told.iter().any(related) && self.told.insert(folder.to_path_buf())
    }

    /// `folder` was looked into, so it and every folder around it are there.
    fn reached(&mut self, folder: &Path) {
        self.told.retain(|told| !folder.starts_with(told));
    }
}

/// Say once in Messages that `folder` is not there.
pub(in crate::app) fn tell_folder_missing(app: &mut Signex, folder: &Path) {
    if app.ui_state.project_git.missing.is_news(folder) {
        let words = folder_missing_words(&app.ui_state.i18n, folder);
        crate::diagnostics::log_worded_warning(words.into_string());
        app.sync_diagnostics_panel_ctx();
    }
}

/// A read found `folder` there: when it goes away again, that is told again.
pub(in crate::app) fn folder_reached(app: &mut Signex, folder: &Path) {
    app.ui_state.project_git.missing.reached(folder);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_missing_drive_is_news_once_until_its_folder_is_reached() {
        let (project, sheets) = (Path::new("/usb/board"), Path::new("/usb/board/sheets"));
        let mut missing = MissingFolders::default();

        assert!(missing.is_news(sheets));
        assert!(!missing.is_news(sheets));
        assert!(!missing.is_news(project), "the folder around it");
        assert!(missing.is_news(Path::new("/usb/other")));

        missing.reached(project);
        assert!(
            !missing.is_news(sheets),
            "the folder inside may still be gone"
        );
        missing.reached(sheets);
        assert!(missing.is_news(project));
    }
}
