//! The agent approval line (#2274): one line at the bottom of the main
//! window and of each undocked tab's window (an agent may act on an
//! undocked board, #2550) while an agent's
//! request waits for the person's answer, with Allow, Allow for this
//! session and Deny; an answer in any window answers it (#3320). Never a
//! dialog: only the line takes the pointer, so the person keeps working
//! around it.

use super::*;
use iced::widget::{Row, Space, column, container};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;

use crate::app::agent::{AgentMsg, ApprovalAnswer, agent_peer_label};

/// Default type / spacing scales, as the other overlay cards use them.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

impl Signex {
    /// The line for the oldest waiting request, the same in every window
    /// (decided by Caner 2026-12-06, #3320). Its answers are greyed while
    /// the last answer's guard is on.
    pub(in crate::app::view) fn agent_approval_overlay(&self) -> Option<Element<'_, Message>> {
        agent_approval_overlay(self)
    }
}

fn agent_approval_overlay(app: &Signex) -> Option<Element<'_, Message>> {
    let inert = app.agent.permission.answer_guard.on().is_some();
    let pending = &app.agent.permission.pending;
    let (ticket, oldest) = pending.iter().next()?;
    let i18n = &app.ui_state.i18n;
    let tokens = &app.document_view.panel_ctx.tokens;
    let line = t!(
        i18n,
        ids::OVERLAY_AGENT_APPROVAL,
        "client" => agent_peer_label(&oldest.peer, i18n),
        "command" => oldest.request.command.as_str(),
        "document" => oldest.document.as_str(),
    );
    let strip = approval_strip(*ticket, line, pending.len() - 1, inert, tokens, i18n);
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

/// The request, how many more wait, and the three answers, on one line;
/// `inert` greys the answers (#3320).
fn approval_strip<'a>(
    ticket: u64,
    line: Localized,
    more: usize,
    inert: bool,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, Message> {
    use crate::styles::DialogButtonKind as Kind;
    let r = crate::styles::tokens::resolve(tokens);
    let answer = |answer| {
        (!inert).then_some(Message::Agent(AgentMsg::ApprovalAnswered {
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
    .style(crate::kit::note_face::raised_box(
        raised,
        edge,
        crate::styles::Radii::GRAPHITE.card,
        shadow,
    ))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::app::state::WindowKind;

    const WINDOW: iced::Size = iced::Size::new(1400.0, 900.0);

    /// The app with a main window and an undocked board window; their ids.
    fn two_windows() -> (Signex, iced::window::Id, iced::window::Id) {
        let mut app = crate::app::agent::tests::app_at_work();
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        let board = iced::window::Id::unique();
        app.ui_state.windows.insert(
            board,
            WindowKind::UndockedTab {
                path: std::path::PathBuf::from("board.snxpcb"),
                title: "board".to_string(),
            },
        );
        (app, main, board)
    }

    /// How many overlay layers `window` paints.
    fn layers(app: &Signex, window: iced::window::Id) -> usize {
        app.collect_overlays(None, window).len()
    }

    /// Whether a click on the line's Allow sends an answer.
    fn allow_answers(app: &Signex) -> bool {
        let allow = t!(app.ui_state.i18n, ids::OVERLAY_AGENT_APPROVAL_ALLOW).into_string();
        let line = || app.agent_approval_overlay().expect("the line");
        let laid = crate::layout_probe::lay_out_texts(line(), WINDOW);
        let at = crate::layout_probe::find(&laid, &allow).bounds.center();
        crate::layout_probe::messages_on_click_at(line(), WINDOW, None, at)
            .iter()
            .any(|m| matches!(m, Message::Agent(AgentMsg::ApprovalAnswered { .. })))
    }

    /// #3320 (Caner, 2026-12-06): while a request waits, the line paints in
    /// every open window, an undocked board's too; once it is answered it
    /// is gone from all of them.
    #[test]
    fn the_line_shows_in_every_window_and_an_answer_clears_it_in_all() {
        let (mut app, main, board) = two_windows();
        let (main_before, board_before) = (layers(&app, main), layers(&app, board));
        crate::app::agent::tests::park_a_request(&mut app);
        assert_eq!(layers(&app, main), main_before + 1, "the main window");
        assert_eq!(layers(&app, board), board_before + 1, "the undocked board");
        let ticket = *app.agent.permission.pending.keys().next().expect("waits");
        let _ = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
            ticket,
            answer: ApprovalAnswer::Deny,
        }));
        assert_eq!(layers(&app, main), main_before, "gone from the main window");
        assert_eq!(layers(&app, board), board_before, "and from the board's");
    }

    /// #3320: while the answer guard is on, the line's answers are greyed
    /// and a click on Allow sends nothing.
    #[test]
    fn the_answers_are_greyed_while_the_guard_is_on() {
        let (mut app, ..) = two_windows();
        crate::app::agent::tests::park_a_request(&mut app);
        assert!(allow_answers(&app), "live with no guard");
        app.agent.permission.answer_guard.arm();
        assert!(!allow_answers(&app), "greyed while the guard is on");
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
