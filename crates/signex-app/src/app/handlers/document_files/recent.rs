//! File ▸ Open Recent handlers: record on a successful project open,
//! reopen an entry, clear the list.

use std::path::{Path, PathBuf};

use super::super::super::*;

impl Signex {
    /// Remember `path` as the most recent project. Called only after a
    /// project actually loaded, so a failed open never enters the list.
    /// It is listed as given at once; the list's spelling of it is read on
    /// a worker (#3749) and [`Self::finish_recent_project_spelled`] puts it
    /// in place and persists the list.
    pub(super) fn record_recent_project(&mut self, path: &Path) -> iced::Task<Message> {
        // Opened now, by the app's clock port (ADR-0006).
        let opened_at = self.ui_state.io.clock.now().timestamp();
        self.ui_state
            .recent_projects
            .record_as_given(path, opened_at);
        self.ui_state.start_screen.missing_recent.remove(path);
        let given = path.to_path_buf();
        iced::Task::perform(
            async move {
                let read = given.clone();
                let spelled = crate::app::path_op_jobs::run_blocking(move || {
                    crate::recent_projects::RecentProjects::spelling_of(&read)
                })
                .await;
                (given, spelled)
            },
            |(given, spelled)| {
                Message::File(crate::app::FileMsg::RecentProjectSpelled { given, spelled })
            },
        )
    }

    /// The worker read how the list spells the project opened as `given`.
    /// It just opened, so it is on disk: that spelling is not missing. A
    /// worker that died leaves the given spelling listed, as a path that
    /// cannot be canonicalised is.
    pub(crate) fn finish_recent_project_spelled(
        &mut self,
        given: &Path,
        spelled: Result<PathBuf, String>,
    ) -> iced::Task<Message> {
        let spelled = spelled.unwrap_or_else(|reason| {
            tracing::warn!(target: "signex::recent", %reason, "recent project spelling not read");
            given.to_path_buf()
        });
        if !self
            .ui_state
            .recent_projects
            .respell(given, spelled.clone())
        {
            return iced::Task::none();
        }
        self.ui_state.start_screen.missing_recent.remove(&spelled);
        self.persist_recent_projects()
    }

    /// A project was renamed or moved: its Open Recent entry (as the list
    /// spelled it, see `RecentProjects::spelling_of`) follows it, in place.
    /// A pinned entry follows it too (#2305), and so do its "missing on disk"
    /// mark, dropped, and its preview (#2696, #2694).
    pub(crate) fn replace_recent_project(&mut self, old: &Path, new: &Path) -> iced::Task<Message> {
        // One disk read for both lists (#3749).
        let listed = crate::recent_projects::RecentProjects::spelling_of(new);
        let pinned = self.replace_pinned_project(old, &listed);
        let recent = if self
            .ui_state
            .recent_projects
            .replace_spelled(old, listed.clone())
        {
            self.persist_recent_projects()
        } else {
            iced::Task::none()
        };
        let missing = &mut self.ui_state.start_screen.missing_recent;
        missing.remove(old);
        missing.remove(&listed);
        let preview = if self.is_listed_project(&listed) {
            self.move_project_thumbnail(old, listed)
        } else {
            iced::Task::none()
        };
        iced::Task::batch([recent, pinned, preview])
    }

    /// The `Task` that writes the list, with its last-opened times, to
    /// `prefs.json` off the UI thread (#1351), and prunes the previews of
    /// the projects no longer listed (#2694).
    pub(super) fn persist_recent_projects(&self) -> iced::Task<Message> {
        let entries: Vec<_> = self.ui_state.recent_projects.entries().to_vec();
        let opened = self.ui_state.recent_projects.opened_times().clone();
        let write = crate::fonts::background_pref_write("recent_projects", move || {
            crate::fonts::write_recent_projects_and_times(&entries, &opened)
        });
        iced::Task::batch([write, self.prune_project_thumbnails()])
    }

    /// File ▸ Open Recent ▸ `<project>`. Reuses the File ▸ Open path for a
    /// project that still exists; a vanished one is dropped from the list
    /// and reported, and nothing is opened.
    pub(crate) fn handle_open_recent_project(&mut self, path: PathBuf) -> iced::Task<Message> {
        if path.is_file() {
            return self.handle_document_file_opened(Some(path));
        }
        let persist = if self.ui_state.recent_projects.remove(&path) {
            self.persist_recent_projects()
        } else {
            iced::Task::none()
        };
        self.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
            signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RECENT_GONE)
                .arg("path", path.display().to_string()),
        ));
        persist
    }

    /// File ▸ Open Recent ▸ Clear Recent.
    pub(crate) fn handle_clear_recent_projects(&mut self) -> iced::Task<Message> {
        self.ui_state.recent_projects.clear();
        self.persist_recent_projects()
    }
}
