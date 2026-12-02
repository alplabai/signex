//! The busy overlay every window shows while a branch switch's checkout runs
//! (#3076, `app::branch_checkout`): a dimmed cover over the whole window that
//! takes every press, with "Switching branch…" and the branch. Pure.

use iced::widget::{column, container, opaque};
use iced::{Alignment, Background, Color, Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::text;

use crate::app::{Message, Signex};
use crate::styles::{Spacing, TypeScale, ti, tokens};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

impl Signex {
    /// The overlay over `content` while a checkout runs; `content` alone
    /// otherwise.
    pub(in crate::app) fn with_checkout_overlay<'a>(
        &'a self,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let Some(branch) = self.checkout_branch() else {
            return content;
        };
        let ctx = &self.document_view.panel_ctx;
        let (tokens, i18n) = (&ctx.tokens, &ctx.i18n);
        let card = column![
            text(t!(i18n, ids::PROJECT_VCS_SWITCHING_TITLE)).size(TS.body),
            text(t!(i18n, ids::PROJECT_VCS_SWITCHING_BRANCH, "branch" => branch))
                .size(TS.caption)
                .color(tokens::muted_text(tokens)),
        ]
        .spacing(SP.xs)
        .align_x(Alignment::Center);
        let card_bg = ti(tokens.panel_bg);
        let card = container(card)
            .padding([SP.m, SP.l])
            .style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(card_bg)),
                ..container::Style::default()
            });
        let cover = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center(Length::Fill)
            .style(|_: &iced::Theme| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.45,
                    ..Color::BLACK
                })),
                ..container::Style::default()
            });
        iced::widget::stack![content, opaque(cover).capture_scroll(true).boxed()]
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    }
}
