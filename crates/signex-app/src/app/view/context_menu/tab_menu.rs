//! The document tab strip's menus (mockup row 5): the tab right-click menu,
//! the strip's marks, and the "+N" menu of the tabs the strip leaves out.
//! Data-to-view like the other context menus (see `menus`): the pure
//! [`tab_menu_entries`] builder carries the rows, the `&self` shims resolve
//! app state.

use super::*;

use super::items::{command_text, dd_disabled, dd_msg, text};
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::icons as ic;
use iced::widget::svg::Handle;
use signex_i18n::{I18n, menu_ids};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

impl Signex {
    /// Build the document-tab right-click menu. Resolves the tab title and
    /// undock state from `self`, then delegates to [`tab_menu_entries`].
    pub(in crate::app::view) fn view_tab_context_menu(
        &self,
        ctx: &crate::app::TabContextMenuState,
    ) -> Element<'_, Message> {
        view_tab_context_menu(self, ctx)
    }

    /// The marks of the tab strip in `window_id`. The strip and its "+N"
    /// menu read the same marks, so the menu lists exactly the tabs the
    /// strip leaves out.
    pub(in crate::app::view) fn tab_strip_marks<'p>(
        &'p self,
        window_id: iced::window::Id,
        dirty_paths: &'p std::collections::HashSet<std::path::PathBuf>,
        read_only_paths: &'p std::collections::HashSet<std::path::PathBuf>,
    ) -> crate::tab_bar::TabMarks<'p> {
        tab_strip_marks(self, window_id, dirty_paths, read_only_paths)
    }

    /// The tab strip's "+N" menu (mockup row 5): the click-outside layer, then the
    /// card under the button listing the hidden tabs. Only the main window's
    /// strip has the button; empty when the menu is closed or nothing hides.
    pub(in crate::app::view) fn tab_overflow_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        tab_overflow_menu_overlay(self, window_id)
    }
}

fn view_tab_context_menu<'app>(
    app: &'app Signex,
    ctx: &crate::app::TabContextMenuState,
) -> Element<'app, Message> {
    let Some(tab) = app.document_state.tabs.get(ctx.tab_idx) else {
        {
            use iced::widget::Widget as _;
            return container(iced::widget::Space::new().boxed()).boxed();
        }
    };
    // A tab can be undocked iff it's not already living in its own OS
    // window. Single-tab workspaces still show the row: undocking a
    // sole tab leaves the main window empty.
    let already_undocked = app.tab_is_undocked(&tab.path);
    let close_shortcut = app.keymap_shortcut_label("close_active_document");
    let entries = tab_menu_entries(
        &app.ui_state.i18n,
        app.ui_state.effective_theme_id(),
        &TabMenuFacts {
            title: crate::tab_bar::overflow::display_name(tab),
            tab_idx: ctx.tab_idx,
            total_tabs: app.document_state.tabs.len(),
            strip_tabs_to_the_right: !app.strip_tabs_right_of(ctx.tab_idx).is_empty(),
            // A Project tab stays docked (#1202): an undocked window
            // would take the main window's shortcuts.
            // The Gerber Viewer draws in the main window only.
            undock_unavailable: already_undocked
                || tab.kind.is_project_page()
                || tab.kind.is_gerber_viewer()
                || tab.kind.is_output_job()
                || tab.kind.is_block_diagram(),
            has_file: crate::tab_bar::tab_file_path(tab).is_some(),
            in_project: app.project_tree_key_of_file(&tab.path).is_some(),
            close_shortcut: &close_shortcut,
            pin: tab.kind.as_project().map(|_| app.is_pinned_tab(tab)),
        },
    );
    let panel_ctx = &app.document_view.panel_ctx;
    super::placement::menu_card(entries, &panel_ctx.tokens, &panel_ctx.ui_font_name).element
}

fn tab_strip_marks<'p>(
    app: &'p Signex,
    window_id: iced::window::Id,
    dirty_paths: &'p std::collections::HashSet<std::path::PathBuf>,
    read_only_paths: &'p std::collections::HashSet<std::path::PathBuf>,
) -> crate::tab_bar::TabMarks<'p> {
    let ui = &app.ui_state;
    let document = &app.document_state;
    let document_view = &app.document_view;
    let is_main = ui.main_window_id == Some(window_id);
    let overflow_open = is_main && ui.tab_overflow_menu_open;
    // Find a tab (mockup row 5): typed in the "+N" menu, filters the
    // main strip only.
    let query = ui.tab_find.query.as_str();
    let find_query = (is_main && !query.is_empty()).then_some(query);
    crate::tab_bar::TabMarks {
        dirty_paths,
        read_only_paths,
        // A tooltip hangs below the tab and would cover an open menu.
        tooltips_enabled: app.interaction_state.tab_context_menu.is_none() && !overflow_open,
        project_name: project_of_sheet_in_view(app).map(|p| p.data.name.as_str()),
        i18n: &ui.i18n,
        projects: &document.projects,
        ui_font: crate::fonts::iced_font_for_family(&document_view.panel_ctx.ui_font_name),
        theme_id: ui.effective_theme_id(),
        strip_width: ui.size_of_window(window_id).0,
        overflow_open,
        find_query,
        pinned_tabs: (0..document.tabs.len())
            .filter(|&i| app.is_pinned_tab(&document.tabs[i]))
            .collect(),
    }
}

fn tab_overflow_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let ui = &app.ui_state;
    let Some(main) = ui.main_window_id.filter(|main| *main == window_id) else {
        return Vec::new();
    };
    if !ui.tab_overflow_menu_open {
        return Vec::new();
    }
    let document = &app.document_state;
    let document_view = &app.document_view;
    let tabs = &document.tabs;
    let visible = app.main_strip_tab_indices();
    let dirty = crate::tab_bar::dirty_tab_paths(app, tabs);
    let read_only = crate::tab_bar::read_only_tab_paths(tabs, &document.engines);
    let marks = app.tab_strip_marks(window_id, &dirty, &read_only);
    // The strip shows only the tabs Find a tab matches; so does the menu.
    let visible = match marks.find_query {
        Some(query) => {
            crate::tab_bar::find::filter_tabs(tabs, &visible, query, &document.projects, &ui.i18n)
        }
        None => visible,
    };
    let fit = crate::tab_bar::overflow::strip_split(tabs, &visible, document.active_tab, &marks);
    // A filter that matches only shown tabs keeps the menu open, so the
    // field the user is typing in stays.
    if fit.hidden.is_empty() && marks.find_query.is_none() {
        return Vec::new();
    }
    let tokens = &document_view.panel_ctx.tokens;
    let titled = (tabs.as_slice(), document.projects.as_slice());
    use iced::Widget as _;
    let find = crate::tab_bar::find::find_row(
        ui.tab_find.query.as_str(),
        marks.theme_id,
        tokens,
        &ui.i18n,
    )
    .map(move |msg| Message::Tab {
        window_id: main,
        msg,
    })
    .boxed();
    let entries = crate::tab_bar::overflow::hidden_tab_entries(
        titled,
        &fit.hidden,
        &ui.i18n,
        tokens,
        |i| Message::Tab {
            window_id: main,
            msg: crate::tab_bar::TabMessage::OverflowTabPicked(i),
        },
        find,
    );
    let width =
        crate::tab_bar::overflow::hidden_menu_width(titled, &fit.hidden, &ui.i18n, marks.ui_font);
    let anchor = (
        crate::tab_bar::overflow::button_left(fit.hidden.len(), &marks),
        super::super::canvas_region::chrome_top(tokens),
    );
    let card = signex_widgets::active_bar_dropdown::view(entries, tokens, Some(width));
    Signex::menu_overlay(
        Message::Tab {
            window_id: main,
            msg: crate::tab_bar::TabMessage::OverflowMenuDismissed,
        },
        card,
        anchor,
    )
}

/// What the document-tab menu is built from: the clicked tab and the facts
/// that grey its rows.
pub(super) struct TabMenuFacts<'a> {
    pub(super) title: &'a str,
    pub(super) tab_idx: usize,
    pub(super) total_tabs: usize,
    /// A tab after this one is on the main tab strip; an undocked tab has
    /// its own window and does not count.
    pub(super) strip_tabs_to_the_right: bool,
    /// The tab already has its own OS window, or it is a Project tab.
    pub(super) undock_unavailable: bool,
    /// The tab names a file (a Component Preview tab does not).
    pub(super) has_file: bool,
    /// The file is a row of an open project's tree.
    pub(super) in_project: bool,
    /// The active keymap's hint for `close_active_document` (empty: none).
    pub(super) close_shortcut: &'a str,
    /// A Project tab's pin, `Some(pinned)`: the menu offers Pin Tab or Unpin
    /// Tab. `None` for every other tab, which cannot be pinned.
    pub(super) pin: Option<bool>,
}

/// Pure tab-menu data builder (mockup row 5). The per-tab "Close [title]" row carries
/// the live tab title and the Close shortcut; a bulk-close row greys when it
/// would close nothing; "Open In New Window" greys when the tab cannot be
/// undocked; Copy Path greys for a tab with no file, Reveal in Projects for
/// a file that is not in an open project. Every row has a glyph.
pub(super) fn tab_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    facts: &TabMenuFacts<'_>,
) -> Vec<DropdownEntry<Message>> {
    use crate::app::TabContextAction as A;
    let idx = facts.tab_idx;
    let pick = |action| Message::ContextMenu(ContextMenuMsg::TabAction(action));
    let gated = |icon: Option<Handle>, label: String, live: bool, action| {
        if live {
            dd_msg(icon, &label, "", pick(action))
        } else {
            dd_disabled(icon, &label, None)
        }
    };
    let mut rows = vec![
        dd_msg(
            Some(ic::icon_dd_close(tid)),
            &i18n.message_plain(menu_ids::CTX_TAB_CLOSE, &[("title", facts.title.into())]),
            facts.close_shortcut,
            pick(A::Close(idx)),
        ),
        gated(
            Some(ic::icon_dd_close_others(tid)),
            text(i18n, menu_ids::CTX_TAB_CLOSE_OTHERS),
            facts.total_tabs > 1,
            A::CloseAllOthers(idx),
        ),
        gated(
            Some(ic::icon_dd_close_right(tid)),
            text(i18n, menu_ids::CTX_TAB_CLOSE_RIGHT),
            facts.strip_tabs_to_the_right,
            A::CloseToTheRight(idx),
        ),
        dd_msg(
            Some(ic::icon_dd_close_all(tid)),
            &command_text(i18n, "close_all_documents"),
            "",
            pick(A::CloseAll),
        ),
        DropdownEntry::Separator,
        gated(
            Some(ic::icon_dd_undock(tid)),
            text(i18n, menu_ids::CTX_TAB_OPEN_IN_NEW_WINDOW),
            !facts.undock_unavailable,
            A::Undock(idx),
        ),
    ];
    // A Project tab pins under Open In New Window, in the same group.
    if let Some(pinned) = facts.pin {
        let label = if pinned {
            menu_ids::CTX_TAB_UNPIN
        } else {
            menu_ids::CTX_TAB_PIN
        };
        rows.push(dd_msg(
            Some(ic::icon_start_pin(tid)),
            &text(i18n, label),
            "",
            pick(A::TogglePin(idx)),
        ));
    }
    rows.extend([
        DropdownEntry::Separator,
        gated(
            Some(ic::icon_dd_copy(tid)),
            text(i18n, menu_ids::CTX_TAB_COPY_PATH),
            facts.has_file,
            A::CopyPath(idx),
        ),
        gated(
            Some(ic::icon_dd_folder(tid)),
            text(i18n, menu_ids::CTX_TAB_REVEAL_IN_PROJECTS),
            facts.in_project,
            A::RevealInProjects(idx),
        ),
    ]);
    rows
}
