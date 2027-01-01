//! The Exit confirm ("Quit" on macOS) when unsaved edits remain: the
//! question, one fact line, and the unsaved list grouped by project, then
//! files outside every project, then the libraries (drafts and Component
//! Preview rows), then Preferences (a kept keyboard shortcuts draft,
//! #3325). The intro and footer come from the shared unsaved-prompt
//! chrome, wrapped around the grouped list (mockup row 136): Discard All at
//! the left, Cancel and Save All at the right.

use std::path::{Path, PathBuf};

use super::*;
use iced::widget::{Space, container};
use iced::{Element, Length, Widget};
use signex_i18n::{I18n, Localized, MessageId, Translatable, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::graphite_list::{LIST_ROW_H, group_header, kind_cap, kind_code, list_box, list_row};
use crate::app::read_only_project;
use crate::app::state::{ModalId, NotSavedAtQuit, QuitProfileWrite};
use crate::library::modal_chrome::{UnsavedBody, unsaved_body, unsaved_footer_actions};
use crate::library::state::EditorAddress;
use crate::styles::{DialogIcon, chrome_px};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;

/// The widest a row's folder or library name gets before it is cut, so the
/// file name keeps room (240 px at the 12 px base).
const META_MAX_W: f32 = chrome_px(240.0 * 11.0 / 12.0);

/// The group an unsaved entry is listed under. The order of the variants is
/// the order of the groups: projects (in project order), then files outside
/// every project, then the libraries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum QuitGroupKey {
    /// The open project at this index of `DocumentState::projects`.
    Project(usize),
    /// A file no open project owns.
    Other,
    /// A symbol or footprint draft, or a Component Preview row.
    Libraries,
    /// The keyboard shortcuts draft kept from a failed write (#3325).
    Preferences,
}

/// One unsaved entry as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct QuitEntry {
    pub group: QuitGroupKey,
    /// The kind code (SCH, PCB, CMP, ...); `None` for another kind of file.
    pub kind: Option<MessageId>,
    /// File name, a draft's path in its library, or a row's part number.
    pub name: String,
    /// The muted right column: the folder of a file, the library of a
    /// draft or a row.
    pub meta: String,
    /// The library a draft or a row belongs to, counted once in the fact
    /// line.
    pub library: Option<PathBuf>,
}

/// One group of the list: its key and its entries, in list order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct QuitGroup {
    pub key: QuitGroupKey,
    pub entries: Vec<QuitEntry>,
}

/// `entries` grouped: one group per key that has entries, in key order;
/// the entries of a group keep the order they were given in.
pub(super) fn group_entries(mut entries: Vec<QuitEntry>) -> Vec<QuitGroup> {
    entries.sort_by_key(|entry| entry.group);
    let mut groups: Vec<QuitGroup> = Vec::new();
    for entry in entries {
        match groups.last_mut() {
            Some(group) if group.key == entry.group => group.entries.push(entry),
            _ => groups.push(QuitGroup {
                key: entry.group,
                entries: vec![entry],
            }),
        }
    }
    groups
}

/// What the fact line counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct QuitSummary {
    /// Every listed entry.
    pub count: usize,
    /// Component Preview rows are among them: "items", not "documents".
    pub has_rows: bool,
    /// Projects with unsaved documents.
    pub projects: usize,
    /// Libraries with unsaved drafts or rows.
    pub libraries: usize,
}

impl QuitSummary {
    pub(super) fn of(groups: &[QuitGroup], rows: usize) -> Self {
        let mut libraries: Vec<&Path> = groups
            .iter()
            .flat_map(|group| &group.entries)
            .filter_map(|entry| entry.library.as_deref())
            .collect();
        libraries.sort();
        libraries.dedup();
        Self {
            count: groups.iter().map(|group| group.entries.len()).sum(),
            has_rows: rows > 0,
            projects: groups
                .iter()
                .filter(|group| matches!(group.key, QuitGroupKey::Project(_)))
                .count(),
            libraries: libraries.len(),
        }
    }

    /// "5 unsaved items in 1 project and 1 library." The project and the
    /// library clause are each left out when they count none.
    pub(super) fn line(&self, i18n: &I18n) -> Localized {
        let kind = if self.has_rows { "items" } else { "documents" };
        let scope = match (self.projects > 0, self.libraries > 0) {
            (true, true) => "both",
            (true, false) => "projects",
            (false, true) => "libraries",
            (false, false) => "none",
        };
        let unsaved = Translatable::new(ids::DIALOG_QUIT_UNSAVED_COUNT)
            .arg("count", self.count)
            .arg("kind", kind);
        let projects =
            Translatable::new(ids::DIALOG_QUIT_PROJECT_COUNT).arg("count", self.projects);
        let libraries =
            Translatable::new(ids::DIALOG_QUIT_LIBRARY_COUNT).arg("count", self.libraries);
        t!(
            i18n,
            ids::DIALOG_QUIT_SUMMARY,
            "scope" => scope,
            "unsaved" => unsaved,
            "projects" => projects,
            "libraries" => libraries
        )
    }
}

/// The folder of `path`, as the muted column shows it.
fn folder_of(path: &Path) -> String {
    path.parent()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default()
}

/// A row's muted folder or library at the right, on one line. One too wide
/// for its column is cut at the start with an ellipsis, so the folder's own
/// name stays in view (mockup row 16).
fn meta_cell<'a, M: 'a>(meta: &str, muted: iced::Color) -> Element<'a, M> {
    container(
        text(UserText::new(meta.to_owned()))
            .size(TS.caption)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::Start),
    )
    .width(Length::Fit.max(META_MAX_W))
    .clip(true)
    .boxed()
}

/// The file name of `path`, or the whole path when it has none.
fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl Signex {
    /// Every entry of the quit confirm, classified: drafts and rows under the
    /// libraries, a file under the open project that owns it (its sheets,
    /// its board, the Export Jobs in its folder, the project file itself),
    /// any other file under Other.
    pub(super) fn quit_entries(&self, paths: &[PathBuf], rows: &[EditorAddress]) -> Vec<QuitEntry> {
        quit_entries(self, paths, rows)
    }

    /// A symbol or footprint draft: listed under the libraries, by its path
    /// in the library that owns it.
    fn quit_draft_entry(&self, path: &Path, roots: &[PathBuf]) -> QuitEntry {
        quit_draft_entry(self, path, roots)
    }

    /// A file: under the open project that owns it (its sheets, its board,
    /// the Export Jobs in its folder, the project file itself), else under
    /// Other.
    fn quit_file_entry(&self, path: &Path) -> QuitEntry {
        quit_file_entry(self, path)
    }

    /// A Component Preview row: under the libraries, by its part number.
    fn quit_row_entry(&self, address: &EditorAddress) -> QuitEntry {
        quit_row_entry(self, address)
    }

    /// Every entry of the Exit confirm: [`Self::quit_entries`], then the
    /// keyboard shortcuts draft kept from a failed write (#3325).
    pub(super) fn app_quit_entries(&self, st: &crate::app::AppQuitConfirmState) -> Vec<QuitEntry> {
        app_quit_entries(self, st)
    }

    /// `(group headings, rows)` of the quit confirm's list, for its window
    /// height (`modal_sizing`).
    pub(crate) fn quit_list_shape(&self, st: &crate::app::AppQuitConfirmState) -> (usize, usize) {
        quit_list_shape(self, st)
    }

    /// `(group headings, rows)` of the grouped unsaved list of `paths` and
    /// `rows`, as the Exit and the Close Project confirm show it.
    pub(crate) fn unsaved_list_shape(
        &self,
        paths: &[PathBuf],
        rows: &[EditorAddress],
    ) -> (usize, usize) {
        unsaved_list_shape(self, paths, rows)
    }

    /// The heading of a group: the project's name, or the catalog's.
    fn quit_group_title(&self, key: QuitGroupKey) -> String {
        quit_group_title(self, key)
    }

    /// The list box: each group's heading, then its rows. The Close Project
    /// confirm shows its unsaved list this way too (mockup row 16).
    pub(super) fn unsaved_list<'a>(
        &self,
        groups: &[QuitGroup],
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        unsaved_list(self, groups, tokens)
    }

    /// The Esc and Enter of the open confirm, while it paints in the main
    /// window: Esc cancels and Enter is swallowed, so it never saves or
    /// discards by accident.
    pub(crate) fn app_quit_confirm_keys(&self) -> Option<crate::kit::modal::ModalKeys<Message>> {
        app_quit_confirm_keys(self)
    }

    pub(in crate::app::view) fn view_app_quit_confirm(&self) -> Element<'_, Message> {
        view_app_quit_confirm(self)
    }

    pub(in crate::app::view) fn view_app_quit_confirm_body(&self) -> Element<'_, Message> {
        view_app_quit_confirm_body(self)
    }

    /// The confirm's spec (title, size, drag, footer) and its body; `None`
    /// while it is closed.
    fn app_quit_confirm_parts(
        &self,
    ) -> Option<(
        crate::kit::modal::ModalSpec<'_, Message>,
        Element<'_, Message>,
    )> {
        app_quit_confirm_parts(self)
    }
}

fn quit_entries(app: &Signex, paths: &[PathBuf], rows: &[EditorAddress]) -> Vec<QuitEntry> {
    let roots = app.draft_library_roots();
    let drafts: std::collections::HashSet<PathBuf> =
        app.document_state.unsaved_drafts().into_iter().collect();
    let files = paths.iter().map(|path| {
        if drafts.contains(path) {
            app.quit_draft_entry(path, &roots)
        } else {
            app.quit_file_entry(path)
        }
    });
    let rows = rows.iter().map(|address| app.quit_row_entry(address));
    files.chain(rows).collect()
}

fn quit_draft_entry(app: &Signex, path: &Path, roots: &[PathBuf]) -> QuitEntry {
    let fold = app.draft_fold(path);
    let library = crate::app::state::scope::owning_libraries(path, roots, fold)
        .first()
        .map(|lib| (*lib).clone());
    let dir = library.as_deref().and_then(Path::parent);
    QuitEntry {
        group: QuitGroupKey::Libraries,
        kind: kind_code(path),
        name: crate::library::close_prompt::dirty_path_label(path, dir),
        meta: library
            .as_deref()
            .map_or_else(|| folder_of(path), |lib| app.library.library_label(lib)),
        library: library.or_else(|| path.parent().map(Path::to_path_buf)),
    }
}

fn quit_file_entry(app: &Signex, path: &Path) -> QuitEntry {
    let projects = &app.document_state.projects;
    let owner = app
        .document_state
        .document_project(path)
        .map(|project| project.id)
        .or_else(|| {
            projects
                .iter()
                .find(|project| project.path == *path)
                .map(|project| project.id)
        });
    let group = owner
        .and_then(|id| projects.iter().position(|project| project.id == id))
        .map_or(QuitGroupKey::Other, QuitGroupKey::Project);
    QuitEntry {
        group,
        kind: kind_code(path),
        name: file_name_of(path),
        meta: folder_of(path),
        library: None,
    }
}

fn quit_row_entry(app: &Signex, address: &EditorAddress) -> QuitEntry {
    QuitEntry {
        group: QuitGroupKey::Libraries,
        kind: Some(ids::PANELS_TAB_KIND_COMPONENT),
        name: app.row_editor(address).map_or_else(
            || address.row_id.to_string(),
            |editor| editor.draft.row.internal_pn.as_str().to_string(),
        ),
        meta: app.library.library_label(&address.library_path),
        library: Some(address.library_path.clone()),
    }
}

fn app_quit_entries(app: &Signex, st: &crate::app::AppQuitConfirmState) -> Vec<QuitEntry> {
    let mut entries = app.quit_entries(&st.dirty_paths, &st.dirty_rows);
    if st.keymap_draft {
        let i18n = app.ui_state.i18n.as_ref();
        entries.push(QuitEntry {
            group: QuitGroupKey::Preferences,
            kind: None,
            name: t!(i18n, ids::PREFERENCES_PAGE_KEYBOARD).into_string(),
            meta: t!(i18n, ids::DIALOG_QUIT_KEYMAP_DRAFT_META).into_string(),
            library: None,
        });
    }
    entries.extend(profile_write_entries(app));
    entries
}

/// The rule-profile writes a quit waited for that did not save, while the
/// Exit confirm asks about them (#4269): one row per write, under
/// Preferences, saying whether it failed or was still running.
fn profile_write_entries(app: &Signex) -> Vec<QuitEntry> {
    let writes = app.ui_state.quit_profile_writes.as_deref();
    let Some(writes) = writes.filter(|writes| writes.is_asking()) else {
        return Vec::new();
    };
    let i18n = app.ui_state.i18n.as_ref();
    let row = |(write, how): &(QuitProfileWrite, NotSavedAtQuit)| {
        let name = match write.profile_name() {
            Some(name) => t!(i18n, ids::DIALOG_QUIT_RULE_PROFILE_ROW, "name" => name),
            None => t!(i18n, ids::DIALOG_QUIT_MACHINE_RULES_ROW),
        };
        let meta = match how {
            NotSavedAtQuit::Failed => ids::DIALOG_QUIT_KEYMAP_DRAFT_META,
            NotSavedAtQuit::StillRunning => ids::DIALOG_QUIT_PROFILE_WRITE_TIMED_OUT_META,
        };
        QuitEntry {
            group: QuitGroupKey::Preferences,
            kind: None,
            name: name.into_string(),
            meta: t!(i18n, meta).into_string(),
            library: None,
        }
    };
    writes.rows.iter().map(row).collect()
}

fn quit_list_shape(app: &Signex, st: &crate::app::AppQuitConfirmState) -> (usize, usize) {
    let groups = group_entries(app.app_quit_entries(st));
    let rows = groups.iter().map(|group| group.entries.len()).sum();
    (groups.len(), rows)
}

fn unsaved_list_shape(app: &Signex, paths: &[PathBuf], rows: &[EditorAddress]) -> (usize, usize) {
    let groups = group_entries(app.quit_entries(paths, rows));
    let rows = groups.iter().map(|group| group.entries.len()).sum();
    (groups.len(), rows)
}

fn quit_group_title(app: &Signex, key: QuitGroupKey) -> String {
    let i18n = app.ui_state.i18n.as_ref();
    match key {
        QuitGroupKey::Project(index) => app
            .document_state
            .projects
            .get(index)
            .map(|project| project.data.name.clone())
            .unwrap_or_default(),
        QuitGroupKey::Other => t!(i18n, ids::DIALOG_QUIT_GROUP_OTHER).into_string(),
        QuitGroupKey::Libraries => t!(i18n, ids::DIALOG_QUIT_GROUP_LIBRARIES).into_string(),
        QuitGroupKey::Preferences => t!(i18n, ids::DIALOG_QUIT_GROUP_PREFERENCES).into_string(),
    }
}

fn unsaved_list<'a>(
    app: &Signex,
    groups: &[QuitGroup],
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n = app.ui_state.i18n.as_ref();
    let ink = crate::styles::ti(tokens.text);
    let muted = crate::styles::tokens::resolve(tokens).ink4;
    let mut items: Vec<Element<'a, Message>> = Vec::new();
    for group in groups {
        items.push(group_header(
            i18n,
            &app.quit_group_title(group.key),
            group.entries.len(),
            tokens,
        ));
        for entry in &group.entries {
            let mut cells: Vec<Element<'a, Message>> = Vec::new();
            if let Some(code) = entry.kind {
                cells.push(kind_cap(i18n, code, tokens));
            }
            cells.push(
                container(
                    text(UserText::new(entry.name.clone()))
                        .size(TS.body)
                        .color(ink)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fill)
                .clip(true)
                .boxed(),
            );
            cells.push(meta_cell(&entry.meta, muted));
            items.push(list_row(cells, LIST_ROW_H));
        }
    }
    list_box(items, tokens)
}

fn app_quit_confirm_keys(app: &Signex) -> Option<crate::kit::modal::ModalKeys<Message>> {
    app.ui_state.app_quit_confirm.as_ref()?;
    let cancel = Message::Project(ProjectMsg::AppQuitConfirm(
        crate::app::ProjectCloseChoice::Cancel,
    ));
    app.kit_dialog_keys("app-quit-confirm", ModalId::AppQuitConfirm, cancel)
}

fn view_app_quit_confirm(app: &Signex) -> Element<'_, Message> {
    let Some((spec, body)) = app.app_quit_confirm_parts() else {
        return container(Space::new()).boxed();
    };
    crate::kit::modal::modal(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn view_app_quit_confirm_body(app: &Signex) -> Element<'_, Message> {
    let Some((spec, body)) = app.app_quit_confirm_parts() else {
        return container(Space::new()).boxed();
    };
    crate::kit::modal::modal_card(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn app_quit_confirm_parts(
    app: &Signex,
) -> Option<(
    crate::kit::modal::ModalSpec<'_, Message>,
    Element<'_, Message>,
)> {
    use crate::app::ProjectCloseChoice;
    let st = app.ui_state.app_quit_confirm.as_ref()?;

    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();

    // macOS says "Quit", other systems "Exit".
    let macos = cfg!(target_os = "macos");
    let pick = |quit: MessageId, exit: MessageId| if macos { quit } else { exit };
    let choose = |choice| Message::Project(ProjectMsg::AppQuitConfirm(choice));

    // An extension's unreviewed work asks first, in this place (#3897).
    let stage = unreviewed_work::Stage {
        target: crate::extension::close_check::CloseTarget::App,
        id: "app-quit-confirm",
        modal: ModalId::AppQuitConfirm,
        title: pick(
            ids::DIALOG_UNREVIEWED_WORK_QUIT_TITLE,
            ids::DIALOG_UNREVIEWED_WORK_EXIT_TITLE,
        ),
        question: pick(
            ids::DIALOG_UNREVIEWED_WORK_QUIT_QUESTION,
            ids::DIALOG_UNREVIEWED_WORK_EXIT_QUESTION,
        ),
        design: super::sizes::APP_QUIT_CONFIRM,
    };
    if let Some(parts) = unreviewed_work::unreviewed_parts(app, stage, choose) {
        return Some(parts);
    }

    // A kept keyboard shortcuts draft is an item, not a document.
    let groups = group_entries(app.app_quit_entries(st));
    let items =
        st.dirty_rows.len() + usize::from(st.keymap_draft) + profile_write_entries(app).len();
    let summary = QuitSummary::of(&groups, items);

    // The list changed since the user last saw it: say so above it.
    let mut above = Vec::new();
    if app.ui_state.quit_confirm_refreshed {
        above.push(super::graphite::callout(
            DialogIcon::Warn,
            t!(i18n, ids::DIALOG_QUIT_LIST_CHANGED),
            tokens,
        ));
    }
    let list = container(app.unsaved_list(&groups, tokens))
        .height(Length::Fit.max(
            crate::app::handlers::modal_sizing::LIST_MAX_HEIGHT
                + crate::app::handlers::modal_sizing::LIST_BOX_CHROME,
        ))
        .boxed();
    // A read-only project's settings are never written: Save All saves
    // the rest, and the discard drops only that project's (#2904).
    let read_only = app.read_only_offer(&st.dirty_paths, st.dirty_rows.len());
    let note = (read_only.as_ref()).map(|offer| read_only_project::read_only_note(i18n, offer));
    let body = unsaved_body(
        UnsavedBody {
            title: t!(
                i18n,
                pick(ids::DIALOG_QUIT_QUESTION, ids::DIALOG_EXIT_QUESTION)
            )
            .into_string(),
            detail: summary.line(i18n).into_string(),
            above,
            list,
            below: note
                .map(|line| super::graphite::callout(DialogIcon::Warn, line, tokens))
                .into_iter()
                .collect(),
        },
        tokens,
    );

    // Mockup row 136: the discard at the left; Cancel, then Save All, at
    // the right.
    let mut spec = app.kit_dialog_spec(
        "app-quit-confirm",
        ModalId::AppQuitConfirm,
        t!(
            i18n,
            pick(
                ids::DIALOG_QUIT_UNSAVED_TITLE,
                ids::DIALOG_EXIT_UNSAVED_TITLE
            )
        )
        .into(),
        choose(ProjectCloseChoice::Cancel),
        super::sizes::APP_QUIT_CONFIRM,
    );
    let mut actions = read_only_project::unsaved_actions(i18n, read_only.as_ref(), true, choose);
    // Save All cannot write a kept keyboard shortcuts draft (#3325) or a
    // rule-profile change (#4269): not offered when that is all that is
    // unsaved.
    if st.dirty_paths.is_empty() && st.dirty_rows.is_empty() {
        actions.save_all = None;
    }
    spec.actions = unsaved_footer_actions(i18n, actions);
    Some((spec, body))
}

/// The extension stage both confirms draw first (#3897).
#[path = "unreviewed_work.rs"]
pub(super) mod unreviewed_work;

#[cfg(test)]
#[path = "quit_confirm_tests.rs"]
mod tests;
