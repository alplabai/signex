//! The right column of the Rule Profiles page: the selected profile's header,
//! the Severity / Matrix switch and the half it picks (mockup row 148), or
//! one rule opened alone (the maintainer's 2026-11-22 decision, #2765).

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Widget};
use signex_erc::RuleKind;
use signex_erc::project_rules::ResolvedRules;
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, segmented, text};

use super::super::{PrefMsg, SP, TS, danger_button_style, text_muted, text_warning};
use super::{ProfileEditorTab, ProfilePageMsg, ProfilesMsg, page, pane};
use crate::app::rule_profile_ui::ProfileManager;
use crate::app::view::dialogs::{
    RuleEditor, changed_cell_count, changed_rule_count, matrix_pane, one_rule_line, severity_pane,
    shipped_rules,
};
use crate::kit::inset;
use crate::rule_profiles::{ListedProfile, ProfileKind};
use crate::styles::{PillTone, pill, tokens::resolve};

fn open_rule(rule: RuleKind) -> PrefMsg {
    page(ProfilePageMsg::RuleOpened(rule))
}

/// The matrix link of an on/off-only rule: the Pin Connection Matrix tab,
/// from the list or from the rule opened alone (mockup row 148).
fn open_matrix() -> PrefMsg {
    page(ProfilePageMsg::EditorTabPicked(ProfileEditorTab::PinMatrix))
}

pub(super) fn view<'a>(
    manager: &'a ProfileManager,
    listed: &'a ListedProfile,
    is_saved: bool,
    notice: Option<Localized>,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PrefMsg> {
    let editable = listed.kind != ProfileKind::Builtin;
    let name = listed.profile.name.as_str();
    let resolved = signex_erc::project_rules::resolve(&listed.profile.erc);
    let editor = profile_rule_editor(manager, &resolved, editable, tokens, i18n);
    let body: Element<'static, PrefMsg> = match (manager.open_rule, manager.editor_tab) {
        (Some(rule), _) => one_rule(&editor, rule, name, i18n),
        (None, ProfileEditorTab::Severity) => severity_pane(&editor),
        (None, ProfileEditorTab::PinMatrix) => matrix_pane(&editor),
    };
    let mut out = column![head(
        manager, name, editable, is_saved, notice, tokens, i18n
    )]
    .spacing(SP.m)
    .width(Length::Fill);
    if editable && manager.confirm_reset.as_deref() == Some(name) {
        out = out.push(reset_confirm(name, tokens, i18n));
    }
    out.push(tabs(manager.editor_tab, tokens, i18n))
        .push(body)
        .boxed()
}

/// The shared rule editor as Rule Profiles drives it: a rule opens alone,
/// and the matrix link opens the matrix tab (mockup row 148).
fn profile_rule_editor<'a>(
    manager: &'a ProfileManager,
    resolved: &'a ResolvedRules,
    editable: bool,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> RuleEditor<'a, PrefMsg> {
    RuleEditor {
        i18n,
        tokens,
        severity: &resolved.severity,
        pin_matrix: &resolved.pin_matrix,
        shipped: shipped_rules(),
        editable,
        changed_only: manager.rule_list.changed_only,
        filter: &manager.rule_list.query,
        on_severity: |rule, severity| pane(ProfilesMsg::SeverityChanged(rule, severity)),
        on_pin_cell: |row, col| pane(ProfilesMsg::PinCellCycled { row, col }),
        on_changed_only: |on| pane(ProfilesMsg::ChangedOnlyToggled(on)),
        on_filter: |query| pane(ProfilesMsg::RuleFilterChanged(query)),
        on_open_rule: Some(open_rule as fn(RuleKind) -> PrefMsg),
        on_open_matrix: Some(open_matrix()),
    }
}

/// The profile's name and Saved pill, what editing it does (or why edits are
/// not being saved), and the reset.
fn head<'a>(
    manager: &ProfileManager,
    name: &'a str,
    editable: bool,
    is_saved: bool,
    notice: Option<Localized>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PrefMsg> {
    let mut title = row![
        text(UserText::new(name.to_string()))
            .size(TS.label)
            .font(signex_widgets::ui_font::at(iced::font::Weight::Semibold))
            .style(crate::kit::form::palette_text(false))
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if editable && is_saved {
        title = title.push(
            container(text(t!(i18n, ids::PREFERENCES_PROFILES_SAVED)).size(TS.caption))
                .padding(inset::horizontal(SP.s))
                .style(pill(tokens, PillTone::Ok))
                .boxed(),
        );
    }
    let line: Element<'a, PrefMsg> = match notice {
        Some(notice) => text(notice).size(TS.caption).style(text_warning).boxed(),
        None if editable => text(t!(i18n, ids::PREFERENCES_PROFILES_SAVED_LINE))
            .size(TS.caption)
            .style(text_muted)
            .boxed(),
        None => text(t!(i18n, ids::PREFERENCES_PROFILES_READ_ONLY, "name" => name))
            .size(TS.caption)
            .style(text_muted)
            .boxed(),
    };
    let mut top = row![column![title, line].spacing(SP.xs).width(Length::Fill)]
        .spacing(SP.s)
        .align_y(Alignment::Start);
    if editable {
        top = top.push(
            button(text(t!(i18n, ids::PREFERENCES_PROFILES_RESET_TO_DEFAULT)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press_maybe((!manager.busy).then(|| pane(ProfilesMsg::ResetRequested)))
                .style(crate::styles::outline_button(tokens))
                .boxed(),
        );
    }
    top.boxed()
}

/// The question before the rules go back to the shipped ones.
fn reset_confirm<'a>(name: &'a str, tokens: &'a ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    row![
        text(t!(
            i18n,
            ids::PREFERENCES_PROFILES_RESET_CONFIRM,
            "name" => name
        ))
        .size(TS.body)
        .style(text_warning)
        .width(Length::Fill),
        button(text(t!(i18n, ids::PREFERENCES_PROFILES_RESET)).size(TS.body))
            .padding([SP.xs, SP.m])
            .on_press(pane(ProfilesMsg::ResetConfirmed))
            .style(danger_button_style),
        button(text(t!(i18n, ids::PREFERENCES_PROFILES_KEEP)).size(TS.body))
            .padding([SP.xs, SP.m])
            .on_press(pane(ProfilesMsg::ResetCancelled))
            .style(crate::styles::outline_button(tokens)),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .boxed()
}

/// Severity per rule / Pin Connection Matrix.
fn tabs<'a>(tab: ProfileEditorTab, tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    segmented(
        [
            (
                ProfileEditorTab::Severity,
                t!(i18n, ids::DIALOG_RULES_SEVERITY_HEADING).into(),
            ),
            (
                ProfileEditorTab::PinMatrix,
                t!(i18n, ids::DIALOG_RULES_MATRIX_HEADING).into(),
            ),
        ],
        tab,
        resolve(tokens).segmented(TS.body),
        |tab| page(ProfilePageMsg::EditorTabPicked(tab)),
    )
}

/// The editor opened for one rule: its profile, what differs, its control.
fn one_rule(
    editor: &RuleEditor<'_, PrefMsg>,
    rule: RuleKind,
    name: &str,
    i18n: &I18n,
) -> Element<'static, PrefMsg> {
    let title = t!(i18n, ids::PREFERENCES_PROFILES_RULE_TITLE, "name" => name);
    let summary = t!(
        i18n,
        ids::PREFERENCES_PROFILES_RULE_SUMMARY,
        "rules" => RuleKind::ALL.len(),
        "changed" => changed_rule_count(editor.severity, editor.shipped),
        "cells" => changed_cell_count(editor.pin_matrix, editor.shipped)
    );
    column![
        row![
            text(title)
                .size(TS.label)
                .style(crate::kit::form::palette_text(false))
                .width(Length::Fill),
            button(text(t!(i18n, ids::DIALOG_BUTTON_CLOSE)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press(page(ProfilePageMsg::RuleClosed))
                .style(crate::styles::outline_button(editor.tokens)),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center),
        text(summary).size(TS.caption).style(text_muted),
        one_rule_line(editor, rule),
    ]
    .spacing(SP.s)
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Message, PreferencesMsg, Signex};

    /// Mockup row 148: the matrix link opens the Pin Connection Matrix tab,
    /// also from the rule opened alone.
    #[test]
    fn the_matrix_link_opens_the_matrix_tab_and_closes_the_open_rule() {
        let (mut app, _) = Signex::new();
        let _ = app.update(Message::Preferences(PreferencesMsg::Inner(open_rule(
            RuleKind::PinTypeConflict,
        ))));
        let manager = &app.ui_state.profile_manager;
        assert_eq!(manager.open_rule, Some(RuleKind::PinTypeConflict));

        let _ = app.update(Message::Preferences(PreferencesMsg::Inner(open_matrix())));

        let manager = &app.ui_state.profile_manager;
        assert_eq!(manager.editor_tab, ProfileEditorTab::PinMatrix);
        assert_eq!(manager.open_rule, None, "the matrix half shows");
    }

    /// Mockup row 148: Rule Profiles hands the shared editor a matrix link,
    /// and the message it sends is the one that opens the matrix tab.
    #[test]
    fn rule_profiles_give_the_shared_editor_its_matrix_link() {
        let (mut app, _) = Signex::new();
        let tab = app.ui_state.profile_manager.editor_tab;
        assert_eq!(tab, ProfileEditorTab::Severity);
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let link = profile_rule_editor(
            &app.ui_state.profile_manager,
            shipped_rules(),
            true,
            &tokens,
            I18n::en_us_ref(),
        )
        .on_open_matrix
        .expect("Rule Profiles has a matrix tab to open");

        let _ = app.update(Message::Preferences(PreferencesMsg::Inner(link)));

        let manager = &app.ui_state.profile_manager;
        assert_eq!(manager.editor_tab, ProfileEditorTab::PinMatrix);
    }
}
