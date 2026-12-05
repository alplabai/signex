//! The shell's toasts (#3350, mockup row 208): centred at the foot of the
//! main window's canvas (above a board's layer strip), the newest at the
//! bottom, each saying what an edit
//! did with its Undo, or with a link to where it can be changed (#3475).
//! Only the cards take the pointer.

use iced::widget::{Column, container};
use iced::{Element, Length, Padding, Widget as _};
use signex_i18n::{RenderTranslatable as _, ids, t};

use super::scroll_guard;
use crate::app::toast::{ShellToast, ToastAction, ToastCard, ToastLink, ToastMsg, ToastTone};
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
            let canvas = self.toast_canvas(window_id, size);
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

    /// The part of the canvas, laid out at `size`, the toasts sit at the
    /// foot of: on a board that shows its layer strip, the canvas above it,
    /// as the orientation cluster is, so a toast never covers a layer tab
    /// (#3474, #3519).
    pub(in crate::app::view) fn toast_canvas(
        &self,
        window_id: iced::window::Id,
        size: iced::Size,
    ) -> iced::Rectangle {
        let canvas = self.canvas_bounds_sized(None, (size.width, size.height));
        match self.view_orientation(window_id) {
            Some(orientation) => self.cluster_canvas(window_id, orientation, canvas),
            None => canvas,
        }
    }

    /// One toast: the check, what was done, its "Change…" link when it has
    /// one (#3475), and its Undo when it has one, greyed once its step is no
    /// longer the newest.
    fn shell_toast(&self, toast: &ShellToast) -> Element<'_, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = &self.ui_state.i18n;
        let toast_msg = |msg| Message::Ui(UiMsg::Toast(msg));
        let mut card = ToastCard::new(ToastTone::Done, toast.text.localized(i18n));
        if toast.opens.is_some() {
            card = card.link(ToastLink {
                label: t!(i18n, ids::OVERLAY_TOAST_CHANGE),
                tip: t!(i18n, ids::OVERLAY_TOAST_CHANGE_TIP),
                on_press: toast_msg(ToastMsg::LinkPressed(toast.id)),
            });
        }
        if let Some(undo) = toast.undo.as_ref() {
            let live = self.toast_undo_is_live(Some(undo));
            card = card.action(ToastAction {
                label: t!(i18n, ids::OVERLAY_TOAST_UNDO),
                on_press: live.then(|| toast_msg(ToastMsg::UndoPressed(toast.id))),
            });
        }
        card.width(Length::Fit.max(MAX_WIDTH)).view(tokens)
    }
}
