//! The shell's toasts (#3350, mockup row 208): centred at the foot of the
//! main window's canvas, the newest at the bottom, each saying what an edit
//! did with its Undo. Only the cards take the pointer.

use iced::widget::{Column, container};
use iced::{Element, Length, Padding, Widget as _};
use signex_i18n::{RenderTranslatable as _, ids, t};

use super::scroll_guard;
use crate::app::toast::{ShellToast, ToastAction, ToastCard, ToastMsg, ToastTone};
use crate::app::{Message, Signex, UiMsg};

const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// The widest a toast grows (mockup row 208); longer text wraps.
const MAX_WIDTH: f32 = 520.0;
/// The space between the newest toast and the canvas's bottom edge.
const EDGE_GAP: f32 = 14.0;

impl Signex {
    /// The toast stack, in the main window only.
    pub(in crate::app::view) fn shell_toasts_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        if self.ui_state.main_window_id != Some(window_id) {
            return None;
        }
        let shown = self.ui_state.toasts.shown();
        if shown.is_empty() {
            return None;
        }
        // Placed against the canvas of the size it is laid out at, as the
        // zoom pill is: `window_size` only moves on a resize event.
        let layer = iced::widget::responsive(move |size: iced::Size| {
            let canvas = self.canvas_bounds_sized(None, (size.width, size.height));
            let cards = shown.iter().fold(
                Column::<Element<'_, Message>>::new()
                    .spacing(SP.s)
                    .align_x(iced::alignment::Horizontal::Center),
                |stack, toast| stack.push(scroll_guard(self.shell_toast(toast))),
            );
            container(cards)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: canvas.y.max(0.0),
                    right: (size.width - canvas.x - canvas.width).max(0.0),
                    bottom: (size.height - canvas.y - canvas.height).max(0.0) + EDGE_GAP,
                    left: canvas.x.max(0.0),
                })
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom)
                .boxed()
        });
        Some(layer.boxed())
    }

    /// One toast: the check, what was done, and Undo, greyed once its step
    /// is no longer the newest.
    fn shell_toast(&self, toast: &ShellToast) -> Element<'_, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = &self.ui_state.i18n;
        let label = t!(i18n, ids::OVERLAY_TOAST_UNDO);
        let undo = self
            .toast_undo_is_live(&toast.undo)
            .then(|| Message::Ui(UiMsg::Toast(ToastMsg::UndoPressed(toast.id))));
        ToastCard::new(ToastTone::Done, toast.text.localized(i18n))
            .action(ToastAction {
                label,
                on_press: undo,
            })
            .width(Length::Fit.max(MAX_WIDTH))
            .view(tokens)
    }
}
