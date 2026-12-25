//! System › General page (mockup row 147): the settings that cover more than
//! schematic editing, Autosave recovery copies and Allow agent connections,
//! under Files and agents. They moved here from Editing; their drafts, their
//! `prefs.json` keys and their Save path are unchanged. The agent permission
//! mode (#2274) sits beside Allow agent connections.

use super::editing::{Help, toggle_row};
use super::pages_view::HelpTopic;
use super::pages_view::controls::segmented_choice;
use super::setting_row::{SettingRow, help_text, page, page_heading, section_header, setting_row};
use super::{PrefMsg, PrefsView};
use crate::app::agent::{agent_peer_label, mode_label};
use crate::keymap::permission::AgentPermissionMode;
use iced::Element;
use signex_i18n::{I18n, Localized, ids, t};

pub(super) fn content_general<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let mut items = vec![
        page_heading(
            t!(i18n, ids::PREFERENCES_GENERAL_HEADING),
            t!(i18n, ids::PREFERENCES_GENERAL_INTRO),
            t,
        ),
        section_header(t!(i18n, ids::PREFERENCES_EDITING_SECTION_FILES), None, t),
        toggle_row(
            v,
            ids::PREFERENCES_AUTOSAVE,
            Help::More(
                HelpTopic::Autosave,
                [
                    ids::PREFERENCES_AUTOSAVE_HELP_SUMMARY,
                    ids::PREFERENCES_AUTOSAVE_HELP,
                ],
            ),
            (v.draft_autosave_enabled, PrefMsg::DraftAutosaveEnabled),
        ),
        toggle_row(
            v,
            ids::PREFERENCES_AGENT_CONNECTIONS_LABEL,
            Help::More(
                HelpTopic::AgentConnections,
                [
                    ids::PREFERENCES_AGENT_CONNECTIONS_HELP_SUMMARY,
                    ids::PREFERENCES_AGENT_CONNECTIONS_HELP,
                ],
            ),
            (
                v.draft_agent_connections_enabled,
                PrefMsg::DraftAgentConnectionsEnabled,
            ),
        ),
    ];
    items.extend(agent_mode_rows(v));
    items.push(section_header(
        t!(i18n, ids::PREFERENCES_GENERAL_SECTION_PERFORMANCE),
        None,
        t,
    ));
    items.push(super::check_cores::row(v));
    page(items)
}

/// The four modes, each with its catalog label (#2274).
fn mode_choices(i18n: &I18n) -> Vec<(AgentPermissionMode, Localized)> {
    AgentPermissionMode::ALL
        .into_iter()
        .map(|mode| (mode, t!(i18n, mode_label(mode))))
        .collect()
}

/// The agent permission mode of the project in view, and each connected
/// agent with a mode of its own for this session (#2274). No agent can
/// change either: only this page sends these messages.
fn agent_mode_rows<'a>(v: PrefsView<'a>) -> Vec<Element<'a, PrefMsg>> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let mut rows = Vec::new();
    match v.agent_mode {
        Some(draft) => rows.push(setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_AGENT_MODE_LABEL),
                pills: Vec::new(),
                help: Some(help_text(
                    t!(i18n, ids::PREFERENCES_AGENT_MODE_HELP, "project" => draft.name.as_str()),
                    t,
                )),
                control: segmented_choice(
                    mode_choices(i18n),
                    draft.draft,
                    t,
                    PrefMsg::DraftAgentPermissionMode,
                ),
                error: None,
            },
            t,
        )),
        None => rows.push(help_text(
            t!(i18n, ids::PREFERENCES_AGENT_MODE_NO_PROJECT),
            t,
        )),
    }
    rows.push(section_header(
        t!(i18n, ids::PREFERENCES_AGENT_PEERS_HEADING),
        None,
        t,
    ));
    rows.push(help_text(t!(i18n, ids::PREFERENCES_AGENT_PEERS_HELP), t));
    if v.agent_peers.is_empty() {
        rows.push(help_text(t!(i18n, ids::PREFERENCES_AGENT_PEERS_NONE), t));
    }
    for (peer, own) in v.agent_peers {
        let mut choices = vec![(None, t!(i18n, ids::PREFERENCES_AGENT_PEER_PROJECT))];
        choices.extend(
            mode_choices(i18n)
                .into_iter()
                .map(|(mode, label)| (Some(mode), label)),
        );
        let chosen_by = peer.clone();
        let label = agent_peer_label(peer, i18n);
        rows.push(setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_AGENT_PEER, "client" => label),
                pills: Vec::new(),
                help: None,
                control: segmented_choice(choices, *own, t, move |mode| {
                    PrefMsg::AgentConnectionModeChosen(chosen_by.clone(), mode)
                }),
                error: None,
            },
            t,
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use signex_i18n::{I18n, ids};

    /// The page's own heading and intro come from the catalog.
    #[test]
    fn the_general_page_has_its_heading_and_intro() {
        let en = I18n::en_us();
        assert_eq!(
            en.message_plain(ids::PREFERENCES_GENERAL_HEADING, &[]),
            "General"
        );
        assert_eq!(
            en.message_plain(ids::PREFERENCES_GENERAL_INTRO, &[]),
            "Settings that cover every editor: recovery copies of unsaved documents and connections from agents."
        );
    }

    /// #2274: the four modes read as the issue names them.
    #[test]
    fn the_four_modes_have_their_names() {
        let en = I18n::en_us();
        let names: Vec<String> = super::mode_choices(&en)
            .into_iter()
            .map(|(_, label)| label.into_string())
            .collect();
        assert_eq!(names, ["Plan", "Manual", "Auto-edit", "Full auto"]);
    }
}
