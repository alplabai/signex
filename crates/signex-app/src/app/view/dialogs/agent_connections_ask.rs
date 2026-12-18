//! The "Allow agent connections?" confirm an extension asks for (#4039): the
//! setting's Preferences help text, Cancel and Turn on. Esc is Cancel and
//! Enter does nothing, so only a press of Turn on turns agent connections
//! on; Turn on is greyed for a short time after the confirm opens. State and
//! handlers: `app/handlers/preferences/agent_ask.rs`.

use iced::Element;
use signex_i18n::{ids, t};

use crate::app::{Message, PreferencesMsg, Signex};
use crate::kit::confirm::{Choice, Confirm, confirm_greying};
use crate::kit::dialog_footer::FooterKind;
use crate::kit::modal::ModalKeys;

/// The confirm's id, which its keys carry.
const ID: &str = "agent-connections-ask";

fn answered(turn_on: bool) -> Message {
    Message::Preferences(PreferencesMsg::AgentConnectionsAnswered(turn_on))
}

impl Signex {
    /// The confirm's Esc (Cancel) and no Enter; `None` while it is closed.
    pub(crate) fn agent_connections_ask_keys(&self) -> Option<ModalKeys<Message>> {
        agent_connections_ask_keys(self)
    }

    /// The confirm over the main window; `None` while it is closed.
    pub(in crate::app::view) fn agent_connections_ask_overlay(
        &self,
    ) -> Option<Element<'_, Message>> {
        agent_connections_ask_overlay(self)
    }
}

fn agent_connections_ask_keys(app: &Signex) -> Option<ModalKeys<Message>> {
    agent_connections_ask(app)?.keys()
}

fn agent_connections_ask_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let ask = agent_connections_ask(app)?;
    // Turn on is greyed for the answer guard's time after it opens (#3320).
    let guarded = (app.ui_state.preferences_pages.agent_connections_ask_guard)
        .on()
        .is_some();
    let greyed = guarded.then_some(FooterKind::Primary);
    confirm_greying(&app.document_view.panel_ctx.tokens, ask, greyed)
}

/// What the confirm asks, built from state each time it is drawn or its keys
/// are read, so the two never disagree.
fn agent_connections_ask(app: &Signex) -> Option<Confirm<'static, Message>> {
    if !app.ui_state.preferences_pages.agent_connections_ask_open {
        return None;
    }
    let i18n = app.ui_state.i18n.as_ref();
    Some(Confirm {
        id: ID,
        title: t!(i18n, ids::PREFERENCES_AGENT_CONNECTIONS_ASK_TITLE).into(),
        message: t!(i18n, ids::PREFERENCES_AGENT_CONNECTIONS_HELP).into(),
        choices: vec![
            Choice {
                label: t!(i18n, ids::DIALOG_BUTTON_CANCEL).into(),
                kind: FooterKind::Cancel,
                on_press: answered(false),
            },
            Choice {
                label: t!(i18n, ids::PREFERENCES_AGENT_CONNECTIONS_ASK_TURN_ON).into(),
                kind: FooterKind::Primary,
                on_press: answered(true),
            },
        ],
        // Never Enter to accept: the person presses Turn on.
        default: None,
    })
}
