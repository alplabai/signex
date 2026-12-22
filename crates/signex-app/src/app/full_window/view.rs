//! The full-window surface as the main window draws it: a header strip with
//! the surface's title, the Esc hint and Leave, then the extension's view
//! over the whole working area; a surface added with `SurfaceChrome::None`
//! is its view alone (#4039). Pure.

use iced::widget::{Space, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use super::FullWindowMsg;
use crate::app::{Message, Signex, WindowMsg};
use crate::extension::points::SurfaceChrome;
use crate::extension::{DocumentReader, ViewContext};
use crate::styles::{Spacing, TypeScale, ti, tokens};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

impl Signex {
    /// The surface on screen with its header, in place of the document tabs,
    /// the docks and the documents; `None` while no surface is on screen.
    pub(in crate::app) fn view_full_window_surface(&self) -> Option<Element<'_, Message>> {
        let kind = self.full_window_surface()?;
        let ctx = &self.document_view.panel_ctx;
        let tokens = &ctx.tokens;
        let i18n = &ctx.i18n;
        // The surface reads the open documents read-only (#3891).
        let cx = ViewContext::new(tokens, i18n, self.extensions.agent_connections())
            .with_documents(DocumentReader::of(self))
            .with_text_scale(ctx.text_scale);
        let body = container(
            self.extensions
                .view_full_window(kind, cx)
                .map(Message::Extension),
        )
        .width(Length::Fill)
        .height(Length::Fill);
        // A surface without chrome is its body alone; Esc still leaves
        // (#4039).
        if kind.chrome() == SurfaceChrome::None {
            return Some(body.boxed());
        }
        let leave = button(text(t!(i18n, ids::WORKSPACE_LAYOUTS_FULL_WINDOW_LEAVE)).size(TS.label))
            .padding([SP.xs, SP.m])
            .on_press(Message::Window(WindowMsg::FullWindow(
                FullWindowMsg::LeaveRequested,
            )))
            .style(crate::styles::ghost_button(tokens));
        let header = row![
            text(t!(i18n, kind.title())).size(TS.body),
            Space::new().width(Length::Fill),
            text(t!(i18n, ids::WORKSPACE_LAYOUTS_FULL_WINDOW_HINT))
                .size(TS.caption)
                .color(tokens::muted_text(tokens)),
            leave,
        ]
        .spacing(SP.m)
        .align_y(Alignment::Center);
        let strip_bg = ti(tokens.toolbar_bg);
        let header = container(header)
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .style(crate::kit::surface::fill(Some(strip_bg)));
        Some(
            column![header, body]
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed(),
        )
    }
}
