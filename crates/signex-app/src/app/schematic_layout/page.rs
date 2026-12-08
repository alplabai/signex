//! The ERC dialog's Layout page (#3666, mockup rows m232, m233): its edits
//! change a draft with the same `LayoutRules` edits the commands make, and
//! Apply stores the draft through the commands' path as one step of the
//! project's rule history. The canvas Drawing Policy menu sets a policy at
//! once through that path. Sheet rule cells: `sheet_cells`.

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::project::{LayoutRules, NetPolicy, PolicyTarget, SheetRuleScope};

use super::sheet_cells::{fold_cells, next_keepout_name};
use super::state::{
    ErcPage, LayoutFocus, LayoutPage, LayoutRulesMsg, LayoutSection, PolicyChoice, RowMenu,
};
use crate::app::state::ProjectId;
use crate::app::{ErcMsg, Message, Signex};

/// The policy a row added from Add net class… or Add net… starts with: the
/// default's, or Direct while the default checks nothing.
pub(crate) fn added_row_policy(rules: &LayoutRules) -> NetPolicy {
    match rules.net_policies.default {
        NetPolicy::None => NetPolicy::Direct,
        policy => policy,
    }
}

/// The layout rules project `id` stores; empty when it stores none.
fn stored_layout(app: &Signex, id: ProjectId) -> LayoutRules {
    app.document_state
        .project_by_id(id)
        .and_then(|p| p.data.rules.as_ref())
        .and_then(|rules| rules.layout.clone())
        .unwrap_or_default()
}

impl Signex {
    pub(crate) fn handle_layout_rules_message(&mut self, msg: LayoutRulesMsg) -> Task<Message> {
        // A canvas menu row sent it: the menu closes.
        self.interaction_state.context_menu = None;
        self.interaction_state.context_submenu = None;
        match msg {
            LayoutRulesMsg::PageOpened { section, focus } => {
                return self.open_layout_page(section, focus);
            }
            LayoutRulesMsg::ErcPagePicked(page) => {
                self.ui_state.schematic_layout.erc_page = page;
                if page == ErcPage::Layout && self.ui_state.schematic_layout.page.is_none() {
                    self.start_layout_page(None);
                }
            }
            LayoutRulesMsg::KeepoutsToggled => {
                let shown = &mut self.ui_state.schematic_layout.keepouts_shown;
                *shown = !*shown;
                self.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
            LayoutRulesMsg::DrawKeepoutRequested => return self.start_keepout_tool(),
            LayoutRulesMsg::RowMenuOpened(target) => {
                // One menu is open at a time; this one opens at the press.
                self.close_all_context_menus();
                let at = self.interaction_state.last_mouse_pos;
                // Run for an undocked window's panel, the menu is that
                // window's, as the Projects tree's is.
                let window = self.interaction_state.acting_window;
                let menu = RowMenu { target, at, window };
                self.ui_state.schematic_layout.row_menu = Some(menu);
            }
            LayoutRulesMsg::RowMenuPicked(message) => {
                let menu = self.ui_state.schematic_layout.row_menu.take();
                // A pick in an undocked window acts on that window's sheet.
                match menu.and_then(|menu| menu.window) {
                    Some(window) if self.is_document_window(window) => {
                        return self.run_in_window_document(window, |app| app.update(*message));
                    }
                    _ => return self.update(*message),
                }
            }
            LayoutRulesMsg::RowMenuDismissed => self.ui_state.schematic_layout.row_menu = None,
            LayoutRulesMsg::PolicyChosen { target, choice } => {
                self.set_policy_from_menu(&target, choice);
            }
            LayoutRulesMsg::Applied => {
                self.apply_layout_page();
            }
            LayoutRulesMsg::Cancelled => {
                self.ui_state.schematic_layout.page = None;
                self.ui_state.schematic_layout.erc_page = ErcPage::Rules;
                return self.handle_close_erc_dialog();
            }
            LayoutRulesMsg::RunRequested => {
                if self.apply_layout_page() {
                    return self.dispatch_erc_message(ErcMsg::Run);
                }
            }
            LayoutRulesMsg::DrawOnSheetRequested => {
                if self.apply_layout_page() {
                    self.ui_state.schematic_layout.page = None;
                    self.ui_state.schematic_layout.erc_page = ErcPage::Rules;
                    let close = self.handle_close_erc_dialog();
                    let tool = self.start_keepout_tool();
                    return Task::batch([close, tool]);
                }
            }
            other => self.edit_layout_page(other),
        }
        Task::none()
    }

    /// A draft edit of the shown page; nothing while no page is shown.
    fn edit_layout_page(&mut self, msg: LayoutRulesMsg) {
        let i18n = self.ui_state.i18n.clone();
        let Some(page) = self.ui_state.schematic_layout.page.as_mut() else {
            return;
        };
        let mut close_menu = true;
        match msg {
            LayoutRulesMsg::SectionPicked(section) => page.section = section,
            LayoutRulesMsg::MenuToggled(menu) => {
                close_menu = false;
                page.menu = (page.menu.as_ref() != Some(&menu)).then_some(menu);
            }
            LayoutRulesMsg::MenuClosed => {}
            LayoutRulesMsg::DefaultPolicyPicked(policy) => {
                page.draft.set_net_policy(&PolicyTarget::Default, policy);
            }
            LayoutRulesMsg::RowPolicyPicked(target, policy) => {
                page.draft.set_net_policy(&target, policy);
            }
            LayoutRulesMsg::RowRemoved(target) => {
                page.draft.set_net_policy(&target, NetPolicy::None);
            }
            LayoutRulesMsg::RowAdded(target) => {
                let policy = added_row_policy(&page.draft);
                page.draft.set_net_policy(&target, policy);
                page.focus = Some(target);
            }
            LayoutRulesMsg::FindEdited(text) => {
                close_menu = false;
                page.find = text;
            }
            LayoutRulesMsg::ScopePicked(scope) => {
                let _ = fold_cells(page);
                page.cells.clear();
                page.scope = scope;
            }
            LayoutRulesMsg::ScopeAdded(scope) => {
                let _ = fold_cells(page);
                page.cells.clear();
                if !page.added_scopes.contains(&scope) {
                    page.added_scopes.push(scope.clone());
                }
                page.scope = scope;
            }
            LayoutRulesMsg::CellEdited(cell, text) => {
                close_menu = false;
                page.cells.insert(cell, text);
            }
            LayoutRulesMsg::KeepoutAdded => {
                let _ = fold_cells(page);
                page.cells.clear();
                let scope = page.scope.clone();
                let name = next_keepout_name(&page.draft, &scope, |n| {
                    i18n.message_plain(ids::DIALOG_ERC_LAYOUT_KEEPOUT_NAME, &[("n", n.into())])
                });
                let keepout = signex_types::project::Keepout {
                    name,
                    x: 0.0,
                    y: 0.0,
                    w: 20.0,
                    h: 10.0,
                    unknown: Default::default(),
                };
                if let Err(why) = page.draft.add_keepout(&scope, keepout) {
                    crate::diagnostics::log_warning(why.to_string());
                }
            }
            LayoutRulesMsg::KeepoutRemoved(index) => {
                let _ = fold_cells(page);
                page.cells.clear();
                let scope = page.scope.clone();
                let name = page
                    .draft
                    .sheet
                    .iter()
                    .find(|rule| rule.applies == scope)
                    .and_then(|rule| rule.keepouts.get(index))
                    .map(|keepout| keepout.name.clone());
                if let Some(name) = name
                    && let Err(why) = page.draft.remove_keepout(&scope, &name)
                {
                    crate::diagnostics::log_warning(why.to_string());
                }
            }
            LayoutRulesMsg::ResetToShipped => {
                let shipped = signex_erc::project_rules::profile::builtin_profile().layout;
                page.draft = shipped.unwrap_or_default();
                page.cells.clear();
                page.added_scopes.clear();
            }
            // Handled by `handle_layout_rules_message`.
            LayoutRulesMsg::PageOpened { .. }
            | LayoutRulesMsg::ErcPagePicked(_)
            | LayoutRulesMsg::KeepoutsToggled
            | LayoutRulesMsg::DrawKeepoutRequested
            | LayoutRulesMsg::RowMenuOpened(_)
            | LayoutRulesMsg::RowMenuPicked(_)
            | LayoutRulesMsg::RowMenuDismissed
            | LayoutRulesMsg::PolicyChosen { .. }
            | LayoutRulesMsg::Applied
            | LayoutRulesMsg::Cancelled
            | LayoutRulesMsg::RunRequested
            | LayoutRulesMsg::DrawOnSheetRequested => {}
        }
        if close_menu {
            page.menu = None;
        }
    }

    /// Open the ERC dialog on the Layout page, on `section`, at `focus`.
    fn open_layout_page(
        &mut self,
        section: LayoutSection,
        focus: Option<LayoutFocus>,
    ) -> Task<Message> {
        let project = match &focus {
            Some(LayoutFocus::Sheet(path)) => self.document_state.document_project(path),
            _ => self.document_state.active_document_project(),
        }
        .map(|p| p.id);
        let Some(project) = project else {
            let line = t!(self.ui_state.i18n, ids::DIALOG_ERC_LAYOUT_NO_PROJECT);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        };
        self.start_layout_page(Some(project));
        let scope = match &focus {
            Some(LayoutFocus::Sheet(path)) => self.sheet_rule_scope_of(path),
            _ => None,
        };
        if let Some(page) = self.ui_state.schematic_layout.page.as_mut() {
            page.section = section;
            match focus {
                Some(LayoutFocus::Net(name)) => {
                    page.find = name.clone();
                    page.focus = Some(PolicyTarget::Net(name));
                }
                Some(LayoutFocus::Sheet(_)) => {
                    if let Some(scope) = scope {
                        if !page.scopes().contains(&scope) {
                            page.added_scopes.push(scope.clone());
                        }
                        page.scope = scope;
                    }
                }
                None => {}
            }
        }
        self.ui_state.schematic_layout.erc_page = ErcPage::Layout;
        self.handle_open_erc_dialog()
    }

    /// A fresh page on the rules project `project` (the active document's
    /// when `None`) stores. Nothing without a project.
    fn start_layout_page(&mut self, project: Option<ProjectId>) {
        let project =
            project.or_else(|| self.document_state.active_document_project().map(|p| p.id));
        let page = project.map(|id| LayoutPage::new(id, stored_layout(self, id)));
        self.ui_state.schematic_layout.page = page;
    }

    /// The scope of the rule the sheet at `path` is checked with, else the
    /// most specific one it can have.
    pub(crate) fn sheet_rule_scope_of(&self, path: &std::path::Path) -> Option<SheetRuleScope> {
        let sheet = self.document_state.engines.get(path)?.document();
        let project = self.document_state.document_project(path)?;
        let layout = project.data.rules.as_ref().and_then(|r| r.layout.as_ref());
        let size = SheetRuleScope::size_token(&sheet.paper_size);
        let ruled = layout
            .and_then(|rules| rules.sheet_rule_for(sheet.page_template.as_deref(), &size))
            .map(|rule| rule.applies.clone());
        Some(ruled.unwrap_or_else(|| SheetRuleScope::of_sheet(sheet)))
    }

    /// Apply: the draft, its typed cells folded in, stored as one step of
    /// the project's rule history. False (with a line in Messages) when a
    /// cell holds a value the rules cannot take or the edit was refused.
    pub(crate) fn apply_layout_page(&mut self) -> bool {
        let i18n = self.ui_state.i18n.clone();
        let Some(page) = self.ui_state.schematic_layout.page.as_mut() else {
            return true;
        };
        let refused = fold_cells(page);
        if !refused.is_empty() {
            let line = t!(i18n, ids::DIALOG_ERC_LAYOUT_CELL_REFUSED);
            crate::diagnostics::log_warning(line.into_string());
            return false;
        }
        page.cells.clear();
        let (project, draft) = (page.project, page.draft.clone());
        match self.edit_layout_rules_from_ui(project, |rules| {
            *rules = draft.clone();
            Ok(())
        }) {
            Ok(_) => {
                if let Some(page) = self.ui_state.schematic_layout.page.as_mut() {
                    page.base = draft;
                }
                true
            }
            Err(why) => {
                crate::diagnostics::log_warning(why);
                false
            }
        }
    }

    /// The canvas Drawing Policy menu: `choice` on `target`, at once, one
    /// step of the active project's rule history.
    fn set_policy_from_menu(&mut self, target: &PolicyTarget, choice: PolicyChoice) {
        let Some(project) = self.document_state.active_document_project().map(|p| p.id) else {
            let line = t!(self.ui_state.i18n, ids::DIALOG_ERC_LAYOUT_NO_PROJECT);
            crate::diagnostics::log_info(line.into_string());
            return;
        };
        let default = stored_layout(self, project).net_policies.default;
        let policy = match (choice, target) {
            (PolicyChoice::Set(policy), _) => policy,
            (PolicyChoice::UseNetClass, _) => NetPolicy::None,
            // A net row at the default's policy keeps the net off its class's.
            (PolicyChoice::UseDefault, PolicyTarget::Net(_)) => default,
            (PolicyChoice::UseDefault, _) => NetPolicy::None,
        };
        let target = target.clone();
        if let Err(why) = self.edit_layout_rules_from_ui(project, |rules| {
            rules.set_net_policy(&target, policy);
            Ok(())
        }) {
            crate::diagnostics::log_warning(why);
        }
    }
}
