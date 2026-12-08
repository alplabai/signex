//! The Layout page's Net drawing policies (#3666, mockup row m232): the
//! default policy, the net class and net rows with Find and the Add lists,
//! and the precedence note.

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::project::{NetPolicy, PolicyTarget};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::{SP, TS, caption, lm};
use crate::app::schematic_layout::{LayoutMenu, LayoutPage, LayoutRulesMsg};
use crate::app::view::context_menu::policy_label;
use crate::app::{Message, Signex};
use crate::kit::{DropdownItem, DropdownMenu, dropdown_menu};
use crate::styles::DialogIcon;

/// Width of a policy dropdown: 150 px at the 12 px body.
const POLICY_W: f32 = TS.body * 150.0 / 12.0;
/// Width of the Kind column.
const KIND_W: f32 = TS.body * 90.0 / 12.0;
/// Width of the Checked by column.
const CHECKED_W: f32 = TS.body * 170.0 / 12.0;
/// The policies a dropdown lists, in the mockup's order.
const ORDER: [NetPolicy; 5] = [
    NetPolicy::Direct,
    NetPolicy::Label,
    NetPolicy::Power,
    NetPolicy::Port,
    NetPolicy::None,
];

/// The Checked by column: the ERC rule a policy feeds, named by the policy;
/// blank for None, which nothing checks.
fn checked_by<'a>(i18n: &I18n, policy: NetPolicy) -> signex_widgets::Label<'a> {
    if policy == NetPolicy::None {
        return UserText::new(String::new()).into();
    }
    let name = i18n.message_plain(policy_label(policy), &[]);
    t!(i18n, ids::DIALOG_ERC_LAYOUT_CHECKED_BY_RULE, "policy" => name).into()
}

/// A policy dropdown showing `current`, open while `menu` is the page's.
fn policy_dropdown<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    page: &LayoutPage,
    menu: LayoutMenu,
    current: NetPolicy,
    on_pick: impl Fn(NetPolicy) -> Message + 'a,
    with_none: bool,
) -> Element<'a, Message> {
    let items = ORDER
        .into_iter()
        .filter(|policy| with_none || *policy != NetPolicy::None)
        .map(|policy| DropdownItem::entry(policy, t!(i18n, policy_label(policy))))
        .collect();
    let field = dropdown_menu(
        tokens,
        DropdownMenu {
            items,
            shown: t!(i18n, policy_label(current)).into(),
            is_open: page.menu.as_ref() == Some(&menu),
            on_toggle: lm(LayoutRulesMsg::MenuToggled(menu)),
            on_close: lm(LayoutRulesMsg::MenuClosed),
        },
        on_pick,
    );
    container(field).width(Length::Fixed(POLICY_W)).boxed()
}

/// An Add list over `names`, opening as `menu`; a pick adds a row through
/// `target`. Greyed with nothing to add.
fn add_list<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    page: &LayoutPage,
    menu: LayoutMenu,
    label: signex_i18n::MessageId,
    names: Vec<String>,
    target: fn(String) -> PolicyTarget,
) -> Element<'a, Message> {
    if names.is_empty() {
        return crate::kit::glyph_button(
            tokens,
            crate::kit::GlyphButtonKind::Regular,
            None,
            t!(i18n, label),
            None,
        );
    }
    let items = names
        .into_iter()
        .map(|name| DropdownItem::entry(name.clone(), UserText::new(name)))
        .collect();
    let field = dropdown_menu(
        tokens,
        DropdownMenu {
            items,
            shown: t!(i18n, label).into(),
            is_open: page.menu.as_ref() == Some(&menu),
            on_toggle: lm(LayoutRulesMsg::MenuToggled(menu)),
            on_close: lm(LayoutRulesMsg::MenuClosed),
        },
        move |name| lm(LayoutRulesMsg::RowAdded(target(name))),
    );
    container(field).width(Length::Fixed(POLICY_W)).boxed()
}

/// Whether `name` passes the Find text, ignoring case.
fn found(find: &str, name: &str) -> bool {
    let needle = search_key(find.trim());
    needle.is_empty() || search_key(name).contains(&needle)
}

/// A search key, never shown, so no language case rules apply.
fn search_key(text: &str) -> String {
    // ast-grep-ignore: no-case-in-view
    text.to_lowercase()
}

impl Signex {
    pub(super) fn view_net_policies<'a>(
        &'a self,
        page: &'a LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        let i18n: &I18n = &self.ui_state.i18n;
        let policies = &page.draft.net_policies;
        let heading =
            |id| super::super::super::rule_editor::section_heading::<Message>(i18n, id, tokens);
        let default = policy_dropdown(
            i18n,
            tokens,
            page,
            LayoutMenu::DefaultPolicy,
            policies.default,
            |policy| lm(LayoutRulesMsg::DefaultPolicyPicked(policy)),
            true,
        );
        let known = self.layout_known_names(page.project);
        let classes: Vec<String> = (known.classes.into_iter())
            .filter(|name| !policies.classes.contains_key(name))
            .collect();
        let nets: Vec<String> = (known.nets.into_iter())
            .filter(|name| !policies.nets.contains_key(name))
            .collect();
        let tools = row![
            container(crate::kit::search_field(
                tokens,
                t!(i18n, ids::DIALOG_ERC_LAYOUT_FIND),
                page.find.as_str(),
                |text| lm(LayoutRulesMsg::FindEdited(text)),
                None,
            ))
            .width(Length::Fill),
            add_list(
                i18n,
                tokens,
                page,
                LayoutMenu::AddNetClass,
                ids::DIALOG_ERC_LAYOUT_ADD_CLASS,
                classes,
                PolicyTarget::Class,
            ),
            add_list(
                i18n,
                tokens,
                page,
                LayoutMenu::AddNet,
                ids::DIALOG_ERC_LAYOUT_ADD_NET,
                nets,
                PolicyTarget::Net,
            ),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center);
        let head = |id| -> Element<'a, Message> {
            text(t!(i18n, id))
                .size(TS.caption)
                .color(crate::styles::ti(tokens.text_secondary))
                .boxed()
        };
        let header: Row<Element<'a, Message>> = row![
            container(head(ids::DIALOG_ERC_LAYOUT_COL_APPLIES)).width(Length::Fill),
            container(head(ids::DIALOG_ERC_LAYOUT_COL_KIND)).width(Length::Fixed(KIND_W)),
            container(head(ids::DIALOG_ERC_LAYOUT_COL_POLICY)).width(Length::Fixed(POLICY_W)),
            container(head(ids::DIALOG_ERC_LAYOUT_COL_CHECKED_BY)).width(Length::Fixed(CHECKED_W)),
            container(iced::widget::Space::new()).width(Length::Fixed(TS.body * 2.0)),
        ]
        .spacing(SP.s);
        let mut rows: Column<Element<'a, Message>> = Column::new().spacing(SP.xs);
        let targets = (policies.classes.iter())
            .map(|(name, policy)| (PolicyTarget::Class(name.clone()), name, *policy))
            .chain(
                (policies.nets.iter())
                    .map(|(name, policy)| (PolicyTarget::Net(name.clone()), name, *policy)),
            )
            .filter(|(_, name, _)| found(&page.find, name));
        let mut listed = 0;
        for (target, name, policy) in targets {
            listed += 1;
            rows = rows.push(self.policy_row(page, tokens, target, name, policy));
        }
        if listed == 0 {
            rows = rows.push(caption(i18n, ids::DIALOG_ERC_LAYOUT_NO_ROWS, tokens));
        }
        column![
            heading(ids::DIALOG_ERC_LAYOUT_DEFAULT_POLICY),
            container(default).width(Length::Fixed(POLICY_W * 2.0)),
            caption(i18n, ids::DIALOG_ERC_LAYOUT_DEFAULT_NOTE, tokens),
            tools,
            header,
            crate::kit::divider::horizontal(tokens),
            rows,
            crate::kit::callout(
                tokens,
                DialogIcon::Info,
                t!(i18n, ids::DIALOG_ERC_LAYOUT_PRECEDENCE)
            ),
        ]
        .spacing(SP.m)
        .width(Length::Fill)
        .boxed()
    }

    /// One net class or net row: its name, kind, policy, the rule that
    /// checks it, and ✕.
    fn policy_row<'a>(
        &'a self,
        page: &'a LayoutPage,
        tokens: &ThemeTokens,
        target: PolicyTarget,
        name: &'a str,
        policy: NetPolicy,
    ) -> Element<'a, Message> {
        let i18n: &I18n = &self.ui_state.i18n;
        let kind = match target {
            PolicyTarget::Class(_) => ids::DIALOG_ERC_LAYOUT_KIND_CLASS,
            _ => ids::DIALOG_ERC_LAYOUT_KIND_NET,
        };
        let pick_target = target.clone();
        let dropdown = policy_dropdown(
            i18n,
            tokens,
            page,
            LayoutMenu::RowPolicy(target.clone()),
            policy,
            move |policy| lm(LayoutRulesMsg::RowPolicyPicked(pick_target.clone(), policy)),
            false,
        );
        let rule = checked_by(i18n, policy);
        let name_text = text(UserText::new(name.to_string())).size(TS.body);
        row![
            container(name_text).width(Length::Fill),
            container(text(t!(i18n, kind)).size(TS.body)).width(Length::Fixed(KIND_W)),
            dropdown,
            container(text(rule).size(TS.body)).width(Length::Fixed(CHECKED_W)),
            crate::kit::icon_button(
                tokens,
                crate::icons::icon_close(self.ui_state.effective_theme_id()),
                Some(lm(LayoutRulesMsg::RowRemoved(target))),
            ),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .boxed()
    }
}
