//! Right-click menu of a Start screen project row (#2305, mockup row 3).
//! Every menu has one shape: the open or recover action first, then the
//! file actions, then the removing row last after a separator (#2696). A
//! recent row offers Open, Pin, Show in Folder, Copy Path and Remove from
//! Recent; a pinned row Open, Unpin, Show in Folder, Copy Path and, while it
//! is on the recent list, Remove from Recent. A project missing on disk
//! offers Locate… and its removing row only: Remove for a pin, Remove from
//! Recent for a recent project. Every row has its glyph in the icon column;
//! Remove and Remove from Recent keep the neutral ink. A Libraries page
//! row's ⋯ menu (#2592) holds Remove from Signex.

use super::*;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::items::dd_msg;
use crate::pinned_projects::PinnedProjects;
use crate::recent_projects::RecentProjects;
use crate::start_screen::{StartRowKind, StartScreenMsg, is_project_missing, message};
use signex_i18n::{I18n, MessageId, ids};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

/// Menu rows for `path`: pure data, so the labels, glyphs and messages are
/// tested without a renderer. `missing_recent` holds the recent projects
/// found missing on disk.
pub(super) fn start_row_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    path: &Path,
    pinned: &PinnedProjects,
    recent: &RecentProjects,
    missing_recent: &BTreeSet<PathBuf>,
) -> Vec<DropdownEntry<Message>> {
    let row = |icon: iced::widget::svg::Handle, id: MessageId, event| {
        dd_msg(
            Some(icon),
            &i18n.message(id, &[]).into_string(),
            "",
            message(event),
        )
    };
    let owned = path.to_path_buf();
    let pin = crate::icons::icon_start_pin(tid);
    let remove = crate::icons::icon_start_remove(tid);
    if is_project_missing(path, pinned, missing_recent) {
        let (label, event) = if pinned.contains(path) {
            (
                ids::START_REMOVE,
                StartScreenMsg::ProjectUnpinned(owned.clone()),
            )
        } else {
            (
                ids::START_REMOVE_FROM_RECENT,
                StartScreenMsg::RemoveFromRecentClicked(owned.clone()),
            )
        };
        return vec![
            row(
                crate::icons::icon_start_folder(tid),
                ids::START_LOCATE,
                StartScreenMsg::LocateClicked(owned),
            ),
            DropdownEntry::Separator,
            row(remove, label, event),
        ];
    }
    let mut rows = if pinned.contains(path) {
        vec![
            row(
                crate::icons::icon_start_folder(tid),
                ids::START_OPEN_PROJECT,
                StartScreenMsg::PinnedProjectClicked(owned.clone()),
            ),
            row(
                pin,
                ids::START_UNPIN,
                StartScreenMsg::ProjectUnpinned(owned.clone()),
            ),
        ]
    } else {
        vec![
            row(
                crate::icons::icon_start_folder(tid),
                ids::START_OPEN_PROJECT,
                StartScreenMsg::RecentProjectClicked(owned.clone()),
            ),
            row(
                pin,
                ids::START_PIN,
                StartScreenMsg::ProjectPinned(owned.clone()),
            ),
        ]
    };
    // Open and Pin, then the file actions, then Remove (mockup row 3).
    rows.push(DropdownEntry::Separator);
    rows.push(row(
        crate::icons::icon_chrome_external_link(tid),
        ids::START_SHOW_IN_FOLDER,
        StartScreenMsg::ShowInFolderClicked(owned.clone()),
    ));
    rows.push(row(
        crate::icons::icon_dd_copy(tid),
        ids::START_COPY_PATH,
        StartScreenMsg::CopyPathClicked(owned.clone()),
    ));
    if recent.entries().iter().any(|entry| entry == path) {
        rows.push(DropdownEntry::Separator);
        rows.push(row(
            remove,
            ids::START_REMOVE_FROM_RECENT,
            StartScreenMsg::RemoveFromRecentClicked(owned),
        ));
    }
    rows
}

/// Menu rows of the Libraries page row for the library file `path`: Remove
/// from Signex, which asks first.
pub(super) fn library_row_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    path: &Path,
) -> Vec<DropdownEntry<Message>> {
    vec![dd_msg(
        Some(crate::icons::icon_start_remove(tid)),
        &i18n.message(ids::START_LIBRARY_REMOVE, &[]).into_string(),
        "",
        message(StartScreenMsg::LibraryRemoveRequested(path.to_path_buf())),
    )]
}

impl Signex {
    /// The open row menu with its click-outside backdrop; empty when no
    /// menu is open. The Start screen shows in the main window only.
    pub(in crate::app::view) fn start_row_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        start_row_context_menu_overlay(self, window_id)
    }
}

fn start_row_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let Some(menu_ctx) = app.interaction_state.start_row_menu.as_ref() else {
        return Vec::new();
    };
    // The menu belongs to the Start screen; it never paints over a
    // project or tab opened while it was up.
    if !app.start_screen_shown() {
        return Vec::new();
    }
    if !app.overlay_belongs_to(None, window_id) {
        return Vec::new();
    }
    let panel_ctx = &app.document_view.panel_ctx;
    let (i18n, tid) = (&app.ui_state.i18n, app.ui_state.effective_theme_id());
    let entries = match menu_ctx.kind {
        StartRowKind::Project => start_row_menu_entries(
            i18n,
            tid,
            &menu_ctx.path,
            &app.ui_state.pinned_projects,
            &app.ui_state.recent_projects,
            &app.ui_state.start_screen.missing_recent,
        ),
        StartRowKind::Library => library_row_menu_entries(i18n, tid, &menu_ctx.path),
    };
    let menu = super::placement::menu_card(entries, &panel_ctx.tokens, &panel_ctx.ui_font_name);
    Signex::menu_overlay(
        message(StartScreenMsg::RowMenuDismissed),
        menu.element,
        (menu_ctx.x, menu_ctx.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TID: ThemeId = ThemeId::GraphiteLight;

    /// The rows of `path`'s menu, `path` on the recent list as a recent row's
    /// project always is.
    fn items(path: &Path, pinned: &PinnedProjects) -> Vec<DropdownItemFacts> {
        let recent = RecentProjects::from_paths([path.to_path_buf()]);
        items_with(path, pinned, &recent)
    }

    fn items_with(
        path: &Path,
        pinned: &PinnedProjects,
        recent: &RecentProjects,
    ) -> Vec<DropdownItemFacts> {
        items_missing(path, pinned, recent, &BTreeSet::new())
    }

    fn items_missing(
        path: &Path,
        pinned: &PinnedProjects,
        recent: &RecentProjects,
        missing_recent: &BTreeSet<PathBuf>,
    ) -> Vec<DropdownItemFacts> {
        start_row_menu_entries(&I18n::en_us(), TID, path, pinned, recent, missing_recent)
            .into_iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) => Some(DropdownItemFacts {
                    label: item.label,
                    icon: item.icon,
                    message: item.on_press?,
                }),
                _ => None,
            })
            .collect()
    }

    struct DropdownItemFacts {
        label: String,
        icon: Option<iced::widget::svg::Handle>,
        message: Message,
    }

    fn labels(rows: &[DropdownItemFacts]) -> Vec<&str> {
        rows.iter().map(|row| row.label.as_str()).collect()
    }

    fn icons(rows: &[DropdownItemFacts]) -> Vec<Option<iced::widget::svg::Handle>> {
        rows.iter().map(|row| row.icon.clone()).collect()
    }

    #[test]
    fn a_library_row_menu_offers_remove_from_signex() {
        let path = PathBuf::from("passives.snxlib");
        let rows: Vec<_> = library_row_menu_entries(&I18n::en_us(), TID, &path)
            .into_iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) => Some((item.label, item.icon, item.on_press?)),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "Remove from Signex");
        assert_eq!(rows[0].1, Some(crate::icons::icon_start_remove(TID)));
        assert!(matches!(
            &rows[0].2,
            Message::Project(crate::app::ProjectMsg::StartScreen(
                StartScreenMsg::LibraryRemoveRequested(p)
            )) if *p == path
        ));
    }

    fn start(msg: &Message) -> Option<&StartScreenMsg> {
        match msg {
            Message::Project(crate::app::ProjectMsg::StartScreen(msg)) => Some(msg),
            _ => None,
        }
    }

    #[test]
    fn a_recent_row_offers_open_and_pin() {
        let path = PathBuf::from("a.snxprj");
        let rows = items(&path, &PinnedProjects::default());
        assert_eq!(
            labels(&rows),
            [
                "Open",
                "Pin",
                "Show in Folder",
                "Copy Path",
                "Remove from Recent",
            ]
        );
        // Open goes through the Start screen so the menu closes first.
        assert!(matches!(
            &rows[0].message,
            Message::Project(crate::app::ProjectMsg::StartScreen(StartScreenMsg::RecentProjectClicked(p))) if *p == path
        ));
        assert!(matches!(
            &rows[1].message,
            Message::Project(crate::app::ProjectMsg::StartScreen(StartScreenMsg::ProjectPinned(p))) if *p == path
        ));
    }

    /// #2696, mockup row 3: the file actions and Remove from Recent, each
    /// sending its own event for the row's project.
    #[test]
    fn a_recent_row_offers_the_file_actions_and_remove_from_recent() {
        let path = PathBuf::from("a.snxprj");
        let rows = items(&path, &PinnedProjects::default());
        assert_eq!(
            start(&rows[2].message),
            Some(&StartScreenMsg::ShowInFolderClicked(path.clone()))
        );
        assert_eq!(
            start(&rows[3].message),
            Some(&StartScreenMsg::CopyPathClicked(path.clone()))
        );
        assert_eq!(
            start(&rows[4].message),
            Some(&StartScreenMsg::RemoveFromRecentClicked(path.clone()))
        );
        // The removing row sits after a separator.
        let entries = start_row_menu_entries(
            &I18n::en_us(),
            TID,
            &path,
            &PinnedProjects::default(),
            &RecentProjects::from_paths([path.clone()]),
            &BTreeSet::new(),
        );
        let before_last = &entries[entries.len() - 2];
        assert!(matches!(before_last, DropdownEntry::Separator));
    }

    #[test]
    fn a_pinned_row_offers_open_and_unpin_and_a_missing_one_remove() {
        let path = PathBuf::from("a.snxprj");
        let mut pinned = PinnedProjects::default();
        pinned.pin(&path);
        let off_recent = RecentProjects::default();
        let present = items_with(&path, &pinned, &off_recent);
        assert_eq!(
            labels(&present),
            ["Open", "Unpin", "Show in Folder", "Copy Path"]
        );
        assert!(matches!(
            &present[0].message,
            Message::Project(crate::app::ProjectMsg::StartScreen(StartScreenMsg::PinnedProjectClicked(p))) if *p == path
        ));
        // A pinned project on the recent list can leave it and stay pinned.
        assert_eq!(
            labels(&items(&path, &pinned)),
            [
                "Open",
                "Unpin",
                "Show in Folder",
                "Copy Path",
                "Remove from Recent",
            ]
        );

        pinned.set_missing(&path, true);
        let missing = items(&path, &pinned);
        assert_eq!(labels(&missing), ["Locate\u{2026}", "Remove"]);
        assert_eq!(
            start(&missing[0].message),
            Some(&StartScreenMsg::LocateClicked(path.clone()))
        );
        assert!(matches!(
            &missing[1].message,
            Message::Project(crate::app::ProjectMsg::StartScreen(StartScreenMsg::ProjectUnpinned(p))) if *p == path
        ));
    }

    /// #2696: "a project missing on disk also offers Locate...". A project
    /// only on the recent list, found missing, offers Locate… and Remove from
    /// Recent, and no Open, Pin or file action for a file that is not there;
    /// one on disk keeps the full menu.
    #[test]
    fn a_missing_recent_row_offers_locate_and_remove_from_recent() {
        let path = PathBuf::from("a.snxprj");
        let other = PathBuf::from("b.snxprj");
        let recent = RecentProjects::from_paths([path.clone(), other.clone()]);
        let missing = BTreeSet::from([path.clone()]);
        let rows = items_missing(&path, &PinnedProjects::default(), &recent, &missing);
        assert_eq!(labels(&rows), ["Locate\u{2026}", "Remove from Recent"]);
        assert_eq!(
            start(&rows[0].message),
            Some(&StartScreenMsg::LocateClicked(path.clone()))
        );
        assert_eq!(
            start(&rows[1].message),
            Some(&StartScreenMsg::RemoveFromRecentClicked(path.clone()))
        );
        assert_eq!(
            icons(&rows),
            [
                Some(crate::icons::icon_start_folder(TID)),
                Some(crate::icons::icon_start_remove(TID)),
            ]
        );
        let entries = start_row_menu_entries(
            &I18n::en_us(),
            TID,
            &path,
            &PinnedProjects::default(),
            &recent,
            &missing,
        );
        assert!(matches!(entries[1], DropdownEntry::Separator));

        let present = items_missing(&other, &PinnedProjects::default(), &recent, &missing);
        assert_eq!(
            labels(&present),
            [
                "Open",
                "Pin",
                "Show in Folder",
                "Copy Path",
                "Remove from Recent",
            ],
            "a project on disk keeps the full menu"
        );

        // A pin's own mark decides for a pinned project, not the recent check.
        let mut pinned = PinnedProjects::default();
        pinned.pin(&path);
        let pinned_rows = items_missing(&path, &pinned, &recent, &missing);
        assert_eq!(labels(&pinned_rows)[0], "Open");
    }

    /// Mockup row 3: every row has its glyph in the icon column, so the labels line
    /// up: Open a folder, Pin and Unpin a pin, Show in Folder a link, Copy
    /// Path the copy glyph, Remove from Recent and Remove a cross, Locate…
    /// a folder.
    #[test]
    fn every_menu_row_has_its_glyph() {
        let path = PathBuf::from("a.snxprj");
        let folder = Some(crate::icons::icon_start_folder(TID));
        let pin = Some(crate::icons::icon_start_pin(TID));
        let link = Some(crate::icons::icon_chrome_external_link(TID));
        let copy = Some(crate::icons::icon_dd_copy(TID));
        let remove = Some(crate::icons::icon_start_remove(TID));
        let mut pinned = PinnedProjects::default();
        assert_eq!(
            icons(&items(&path, &pinned)),
            [
                folder.clone(),
                pin.clone(),
                link.clone(),
                copy.clone(),
                remove.clone(),
            ]
        );
        pinned.pin(&path);
        assert_eq!(
            icons(&items(&path, &pinned)),
            [folder.clone(), pin, link, copy, remove.clone()]
        );
        pinned.set_missing(&path, true);
        assert_eq!(icons(&items(&path, &pinned)), [folder, remove]);
    }
}
