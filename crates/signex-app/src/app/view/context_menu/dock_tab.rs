//! Right-click menu of a dock panel tab (Projects, Library, Properties, ...):
//! float it, move it to another dock region, or close it. The same slot
//! holds a panel's title-bar ⋯ menu (mockup rows 154 and 158).

use super::*;

use super::items::{dd_cmd, dd_cmd_disabled, dd_disabled, dd_msg, text};
use crate::dock::{DockMenuRows, DockMessage, DockTabAction, PanelPosition, PanelTitleRow};
use crate::icons as ic;
use crate::panels::PanelKind;
use signex_i18n::{I18n, menu_ids};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

/// Pure row data for the menu of a tab docked in `from`: Undock / Float
/// first, the Dock rows (the region it is already in is left out), and
/// Close last, after a separator, so it is not hit by accident (mockup row 5).
pub(super) fn dock_tab_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    from: PanelPosition,
) -> Vec<DropdownEntry<Message>> {
    let pick = |action| Message::Dock(DockMessage::TabMenuActionPicked(action));
    let mut entries = vec![
        dd_msg(
            Some(ic::icon_dd_undock(tid)),
            &text(i18n, menu_ids::CTX_DOCK_FLOAT),
            "",
            pick(DockTabAction::Float),
        ),
        DropdownEntry::Separator,
    ];
    for (position, label) in [
        (PanelPosition::Left, menu_ids::CTX_DOCK_LEFT),
        (PanelPosition::Right, menu_ids::CTX_DOCK_RIGHT),
        (PanelPosition::Bottom, menu_ids::CTX_DOCK_BOTTOM),
    ] {
        if position != from {
            entries.push(dd_msg(
                None,
                &text(i18n, label),
                "",
                pick(DockTabAction::MoveTo(position)),
            ));
        }
    }
    entries.extend([
        DropdownEntry::Separator,
        dd_msg(
            Some(ic::icon_dd_close(tid)),
            &text(i18n, menu_ids::CTX_DOCK_CLOSE),
            "",
            pick(DockTabAction::Close),
        ),
    ]);
    entries
}

/// What a panel's ⋯ menu needs to know to grey its rows: whether its
/// command row can run, whether there is anything to expand or collapse,
/// and the command row's shortcut hint.
#[derive(Debug, Clone, Default)]
pub(super) struct TitleMenuFacts {
    pub(super) command_live: bool,
    pub(super) can_fold: bool,
    pub(super) hint: String,
}

/// The rows of `kind`'s title-bar ⋯ menu (mockup rows 154 and 158): its
/// command (Compile Project, Create Union…) then Expand All and Collapse
/// All. Empty for a panel with no such menu.
pub(super) fn title_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    kind: PanelKind,
    facts: &TitleMenuFacts,
) -> Vec<DropdownEntry<Message>> {
    let (command, row, icon) = match kind {
        PanelKind::CompiledDesign => (
            "compile_project",
            PanelTitleRow::CompileProject,
            ic::icon_menu_sync(tid),
        ),
        PanelKind::Unions => (
            "create_union",
            PanelTitleRow::CreateUnion,
            ic::icon_menu_plus(tid),
        ),
        _ => return Vec::new(),
    };
    let pick = |row| Message::Dock(DockMessage::TitleMenuRowPicked(row));
    let command_row = if facts.command_live {
        dd_cmd(i18n, Some(icon), command, &facts.hint, pick(row))
    } else {
        dd_cmd_disabled(i18n, Some(icon), command, &facts.hint)
    };
    let fold_row = |label, row| {
        let label = text(i18n, label);
        if facts.can_fold {
            dd_msg(None, &label, "", pick(row))
        } else {
            dd_disabled(None, &label, None)
        }
    };
    vec![
        command_row,
        DropdownEntry::Separator,
        fold_row(menu_ids::CTX_TREE_EXPAND_ALL, PanelTitleRow::ExpandAll),
        fold_row(menu_ids::CTX_TREE_COLLAPSE_ALL, PanelTitleRow::CollapseAll),
    ]
}

impl Signex {
    /// The open dock tab or title-bar ⋯ menu, or an empty element when none
    /// is open.
    pub(in crate::app::view) fn view_dock_tab_context_menu(&self) -> Element<'_, Message> {
        view_dock_tab_context_menu(self)
    }

    /// [`TitleMenuFacts`] of `kind` in `window` (`None`: the main window):
    /// the command row follows the title-bar button it stands beside and the
    /// command's own rule; the fold rows need a compile, or sheet groups in
    /// Project scope.
    pub(super) fn title_menu_facts(
        &self,
        kind: PanelKind,
        window: Option<iced::window::Id>,
    ) -> TitleMenuFacts {
        title_menu_facts(self, kind, window)
    }
}

fn view_dock_tab_context_menu(app: &Signex) -> Element<'_, Message> {
    let Some(menu) = app.document_view.dock.tab_menu else {
        return iced::widget::Space::new().boxed();
    };
    let panel_ctx = &app.document_view.panel_ctx;
    let i18n = &app.ui_state.i18n;
    let tid = app.ui_state.effective_theme_id();
    let entries = match menu.rows {
        DockMenuRows::Tab(position) => dock_tab_menu_entries(i18n, tid, position),
        DockMenuRows::Title => {
            let facts = app.title_menu_facts(menu.kind, menu.window);
            title_menu_entries(i18n, tid, menu.kind, &facts)
        }
    };
    super::placement::menu_card(entries, &panel_ctx.tokens, &panel_ctx.ui_font_name).element
}

fn title_menu_facts(
    app: &Signex,
    kind: PanelKind,
    window: Option<iced::window::Id>,
) -> TitleMenuFacts {
    use crate::panels::compiled_design::CompiledStatus;
    let ctx = window.map_or(&app.document_view.panel_ctx, |w| app.panel_ctx_for(w));
    let (command, applies, can_fold) = match kind {
        PanelKind::CompiledDesign => {
            let status = ctx.compiled_design.panel.status;
            (
                "compile_project",
                status != CompiledStatus::NoProject,
                status == CompiledStatus::Ready,
            )
        }
        PanelKind::Unions => (
            "create_union",
            ctx.unions.has_sheet && ctx.unions.can_create,
            ctx.unions.groups.iter().any(|g| g.title.is_some()),
        ),
        _ => return TitleMenuFacts::default(),
    };
    let context = app.command_context(window);
    let gate = crate::app::command::CommandGate::of(app, &context);
    let allowed = crate::keymap::AppCommandId::new(command).is_ok_and(|id| gate.allows(&id));
    TitleMenuFacts {
        command_live: applies && allowed,
        can_fold,
        hint: app.keymap_shortcut_label(command),
    }
}
