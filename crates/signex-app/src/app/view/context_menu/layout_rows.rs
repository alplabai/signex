//! The canvas menu's schematic layout flyouts (#3666, mockup rows m232-m234):
//! Drawing Policy on a net, Module on parts, Sheet Rules on the sheet. Each
//! row sends the message its dialog or panel row sends, so a pick is one
//! step of the project's history through the commands' path.

use std::path::PathBuf;

use signex_i18n::{I18n, ids, menu_ids};
use signex_types::project::{NetPolicy, PolicyTarget};
use signex_widgets::active_bar_dropdown::DropdownEntry;

use signex_types::schematic::SelectedKind;

use super::items::{dd_disabled, dd_msg, text};
use crate::app::schematic_layout::{
    LayoutFocus, LayoutRulesMsg, LayoutSection, ModulesMsg, PolicyChoice, designators_of,
};
use crate::app::{EditMsg, ErcMsg, Message, Signex};

/// Which layout flyouts the canvas menu shows; all off by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct LayoutMenuFacts {
    /// The sheet belongs to a project: Sheet Rules ›.
    pub(super) sheet_rules: bool,
    /// Parts of a project are selected: Module ›.
    pub(super) module: bool,
    /// The selection is on a net of a project: Drawing Policy ›.
    pub(super) drawing_policy: bool,
}

impl Signex {
    /// The layout flyouts the canvas menu opened in `window_id` shows.
    pub(super) fn layout_menu_facts(&self, window_id: iced::window::Id) -> LayoutMenuFacts {
        layout_menu_facts(self, window_id)
    }

    /// The parts selected on the sheet `window_id` shows, by designator.
    pub(super) fn window_part_designators(&self, window_id: iced::window::Id) -> Vec<String> {
        window_part_designators(self, window_id)
    }

    /// The net a Drawing Policy pick sets: the first net the selection sits
    /// on in the project's net index, else the first selected label's text.
    pub(super) fn policy_net_of_selection(&self, window_id: iced::window::Id) -> Option<String> {
        policy_net_of_selection(self, window_id)
    }

    /// The project's modules as Module › lists them, by id and title, and
    /// whether a selected part is in one.
    pub(super) fn module_menu_rows(
        &self,
        window_id: iced::window::Id,
    ) -> (Vec<(String, String)>, bool) {
        module_menu_rows(self, window_id)
    }
}

fn layout_menu_facts(app: &Signex, window_id: iced::window::Id) -> LayoutMenuFacts {
    let docs = &app.document_state;
    let in_project = docs
        .sheet_path_for_window(window_id, &app.ui_state)
        .is_some_and(|path| docs.document_project(path).is_some());
    if !in_project {
        return LayoutMenuFacts::default();
    }
    LayoutMenuFacts {
        sheet_rules: true,
        module: !app.window_part_designators(window_id).is_empty(),
        drawing_policy: app.policy_net_of_selection(window_id).is_some(),
    }
}

fn window_part_designators(app: &Signex, window_id: iced::window::Id) -> Vec<String> {
    let canvas = app.interaction_state.canvas_for_window(window_id);
    app.document_state
        .engine_for_window(window_id, &app.ui_state)
        .map(|engine| designators_of(engine.document(), &canvas.selected))
        .unwrap_or_default()
}

fn policy_net_of_selection(app: &Signex, window_id: iced::window::Id) -> Option<String> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state)?;
    let canvas = app.interaction_state.canvas_for_window(window_id);
    if let Some(net) = app
        .net_names_of_selection(path, &canvas.selected)
        .into_iter()
        .next()
    {
        return Some(net);
    }
    let sheet = app.document_state.engines.get(path)?.document();
    canvas
        .selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Label)
        .find_map(|item| sheet.labels.iter().find(|label| label.uuid == item.uuid))
        .map(|label| label.text.trim().to_string())
        .filter(|text| !text.is_empty())
}

fn module_menu_rows(app: &Signex, window_id: iced::window::Id) -> (Vec<(String, String)>, bool) {
    let parts = app.window_part_designators(window_id);
    let docs = &app.document_state;
    let layout = docs
        .sheet_path_for_window(window_id, &app.ui_state)
        .and_then(|path| docs.document_project(path))
        .and_then(|project| project.data.layout.as_ref());
    let Some(layout) = layout else {
        return (Vec::new(), false);
    };
    let rows = (layout.modules.iter())
        .map(|m| (m.id.clone(), m.title.clone()))
        .collect();
    let in_a_module =
        (layout.modules.iter()).any(|m| m.members.iter().any(|member| parts.contains(member)));
    (rows, in_a_module)
}

fn layout(msg: LayoutRulesMsg) -> Message {
    Message::Erc(ErcMsg::Layout(msg))
}

fn modules(msg: ModulesMsg) -> Message {
    Message::Edit(EditMsg::Modules(msg))
}

/// The catalog label of a drawing policy.
pub(crate) fn policy_label(policy: NetPolicy) -> signex_i18n::MessageId {
    match policy {
        NetPolicy::None => ids::DIALOG_ERC_LAYOUT_POLICY_NONE,
        NetPolicy::Direct => ids::DIALOG_ERC_LAYOUT_POLICY_DIRECT,
        NetPolicy::Label => ids::DIALOG_ERC_LAYOUT_POLICY_LABEL,
        NetPolicy::Power => ids::DIALOG_ERC_LAYOUT_POLICY_POWER,
        NetPolicy::Port => ids::DIALOG_ERC_LAYOUT_POLICY_PORT,
    }
}

/// Drawing Policy on the net `net`: the four policies, Use net class, Use
/// default, then the Layout page on the net's row.
pub(super) fn drawing_policy_entries(i18n: &I18n, net: &str) -> Vec<DropdownEntry<Message>> {
    let target = PolicyTarget::Net(net.to_string());
    let pick = |choice| {
        layout(LayoutRulesMsg::PolicyChosen {
            target: target.clone(),
            choice,
        })
    };
    let mut rows: Vec<DropdownEntry<Message>> = [
        NetPolicy::Direct,
        NetPolicy::Label,
        NetPolicy::Power,
        NetPolicy::Port,
    ]
    .into_iter()
    .map(|policy| {
        let label = text(i18n, policy_label(policy));
        dd_msg(None, &label, "", pick(PolicyChoice::Set(policy)))
    })
    .collect();
    rows.extend([
        DropdownEntry::Separator,
        dd_msg(
            None,
            &text(i18n, menu_ids::CTX_POLICY_USE_CLASS),
            "",
            pick(PolicyChoice::UseNetClass),
        ),
        dd_msg(
            None,
            &text(i18n, menu_ids::CTX_POLICY_USE_DEFAULT),
            "",
            pick(PolicyChoice::UseDefault),
        ),
        DropdownEntry::Separator,
        dd_msg(
            None,
            &text(i18n, menu_ids::CTX_EDIT_DRAWING_POLICY),
            "",
            layout(LayoutRulesMsg::PageOpened {
                section: LayoutSection::NetPolicies,
                focus: Some(LayoutFocus::Net(net.to_string())),
            }),
        ),
    ]);
    rows
}

/// Module on the selected parts: Add to each module (by id and title),
/// Remove from Module while a selected part is in one, New Module from
/// Selection.
pub(super) fn module_entries(
    i18n: &I18n,
    modules_by_title: &[(String, String)],
    in_a_module: bool,
) -> Vec<DropdownEntry<Message>> {
    let mut rows: Vec<DropdownEntry<Message>> = modules_by_title
        .iter()
        .map(|(id, title)| {
            let label = i18n.message_plain(
                menu_ids::CTX_MODULE_ADD_TO,
                &[("module", title.clone().into())],
            );
            dd_msg(
                None,
                &label,
                "",
                modules(ModulesMsg::SelectedAddedTo(id.clone())),
            )
        })
        .collect();
    if !rows.is_empty() {
        rows.push(DropdownEntry::Separator);
    }
    let remove = text(i18n, menu_ids::CTX_MODULE_REMOVE);
    rows.push(if in_a_module {
        dd_msg(None, &remove, "", modules(ModulesMsg::SelectedRemoved))
    } else {
        dd_disabled(None, &remove, None)
    });
    rows.push(dd_msg(
        None,
        &text(i18n, menu_ids::CTX_MODULE_NEW),
        "",
        modules(ModulesMsg::NewFromSelectionRequested),
    ));
    rows
}

/// Sheet Rules on the sheet at `sheet`: Draw Keepout, then the Layout page
/// on the rule the sheet is checked with.
pub(super) fn sheet_rules_entries(i18n: &I18n, sheet: PathBuf) -> Vec<DropdownEntry<Message>> {
    vec![
        dd_msg(
            None,
            &text(i18n, menu_ids::CTX_SHEET_DRAW_KEEPOUT),
            "",
            layout(LayoutRulesMsg::DrawKeepoutRequested),
        ),
        dd_msg(
            None,
            &text(i18n, menu_ids::CTX_EDIT_SHEET_RULES),
            "",
            layout(LayoutRulesMsg::PageOpened {
                section: LayoutSection::SheetRules,
                focus: Some(LayoutFocus::Sheet(sheet)),
            }),
        ),
    ]
}
