//! The agent approval line (#2274): one line at the bottom of the main window
//! while an agent's request waits for the person's answer, with Allow, Allow
//! for this session and Deny. Never a dialog: only the line takes the
//! pointer, so the person keeps working around it.

use super::*;
use iced::widget::{Row, Space, column, container};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;

use crate::app::agent::{AgentMsg, ApprovalAnswer, agent_peer_label};

/// Default type / spacing scales, as the other overlay cards use them.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

impl Signex {
    /// The line for the oldest waiting request, in the main window only.
    pub(in crate::app::view) fn agent_approval_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        if self.ui_state.main_window_id != Some(window_id) {
            return None;
        }
        let pending = &self.agent.permission.pending;
        let (ticket, oldest) = pending.iter().next()?;
        let i18n = &self.ui_state.i18n;
        let tokens = &self.document_view.panel_ctx.tokens;
        let line = t!(
            i18n,
            ids::OVERLAY_AGENT_APPROVAL,
            "client" => agent_peer_label(&oldest.peer, i18n),
            "command" => oldest.request.command.as_str(),
            "document" => oldest.document.as_str(),
        );
        let strip = approval_strip(*ticket, line, pending.len() - 1, tokens, i18n);
        let above_status_bar = crate::status_bar::status_bar_height(tokens) + SP.m;
        Some(
            column![
                Space::new().height(Length::Fill),
                container(scroll_guard(strip))
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                Space::new().height(above_status_bar),
            ]
            .boxed(),
        )
    }
}

/// The request, how many more wait, and the three answers, on one line.
fn approval_strip<'a>(
    ticket: u64,
    line: Localized,
    more: usize,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, Message> {
    use crate::styles::DialogButtonKind as Kind;
    let r = crate::styles::tokens::resolve(tokens);
    let answer = |answer| {
        Some(Message::Agent(AgentMsg::ApprovalAnswered {
            ticket,
            answer,
        }))
    };
    let mut items: Vec<Element<'a, Message>> = vec![
        signex_widgets::text(line)
            .size(TS.body)
            .color(crate::styles::ti(tokens.text))
            .boxed(),
    ];
    if more > 0 {
        let waiting = t!(i18n, ids::OVERLAY_AGENT_APPROVAL_MORE, "count" => more);
        items.push(
            signex_widgets::text(waiting)
                .size(TS.caption)
                .color(r.ink4)
                .boxed(),
        );
    }
    for (label, kind, chosen) in [
        (
            ids::OVERLAY_AGENT_APPROVAL_ALLOW,
            Kind::Primary,
            ApprovalAnswer::Allow,
        ),
        (
            ids::OVERLAY_AGENT_APPROVAL_ALLOW_SESSION,
            Kind::Secondary,
            ApprovalAnswer::AllowForSession,
        ),
        (
            ids::OVERLAY_AGENT_APPROVAL_DENY,
            Kind::Secondary,
            ApprovalAnswer::Deny,
        ),
    ] {
        items.push(crate::styles::dialog_button(
            t!(i18n, label),
            kind,
            answer(chosen),
            tokens,
        ));
    }
    let (raised, edge) = (r.raised, crate::styles::ti(tokens.border));
    let shadow = crate::styles::floating_shadow(tokens);
    container(
        Row::with_children(items)
            .spacing(SP.m + SP.xs)
            .align_y(iced::Alignment::Center),
    )
    .padding(iced::Padding {
        top: SP.xs + SP.xs,
        right: SP.xs + SP.xs,
        bottom: SP.xs + SP.xs,
        left: SP.l,
    })
    .style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(raised)),
        border: iced::Border {
            width: 1.0,
            color: edge,
            radius: crate::styles::Radii::GRAPHITE.card.into(),
            ..iced::Border::default()
        },
        shadow,
        ..container::Style::default()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line shows only while a request waits, in the main window.
    #[test]
    fn the_line_shows_while_a_request_waits_and_only_in_the_main_window() {
        let mut app = crate::app::agent::tests::app_at_work();
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        assert!(app.agent_approval_overlay(main).is_none());
        crate::app::agent::tests::park_a_request(&mut app);
        assert!(app.agent_approval_overlay(main).is_some());
        assert!(
            app.agent_approval_overlay(iced::window::Id::unique())
                .is_none()
        );
    }

    /// The line's wording, as #2274 asks for it.
    #[test]
    fn the_line_reads_as_the_issue_asks() {
        let i18n = I18n::en_us_ref();
        let line = i18n.message_plain(
            ids::OVERLAY_AGENT_APPROVAL,
            &[
                ("client", "bringup-script".into()),
                ("command", "color_net".into()),
                ("document", "b.snxsch".into()),
            ],
        );
        assert_eq!(line, "Agent bringup-script wants to color_net b.snxsch");
        assert_eq!(
            i18n.message_plain(ids::OVERLAY_AGENT_APPROVAL_ALLOW_SESSION, &[]),
            "Allow for this session"
        );
    }
}
