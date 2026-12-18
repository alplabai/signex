//! The shell's toasts (#3350, mockup row 208): centred at the foot of the
//! main window's canvas (above a board's layer strip), the newest at the
//! bottom, each saying what an edit
//! did with its Undo, or with a link to where it can be changed (#3475).
//! Only the cards take the pointer.

use iced::widget::{Column, container};
use iced::{Element, Length, Padding, Widget as _};
use signex_i18n::{RenderTranslatable as _, ids, t};

use super::orientation::{cluster_rects, tile_size_of};
use super::scroll_guard;
use crate::app::toast::{
    ShellToast, ToastAction, ToastCard, ToastLink, ToastMsg, ToastTone, narrowest_done_toast,
};
use crate::app::{Message, Signex, UiMsg};

const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// The widest a toast grows (mockup row 208); longer text wraps.
const MAX_WIDTH: f32 = 520.0;
/// The space between the newest toast and the canvas's bottom edge, and
/// between a toast and the corner cluster beside it.
const EDGE_GAP: f32 = 14.0;
/// The prefix of every toast card's id.
const TOAST_CARD_ID: &str = "signex.shell.toast";

/// The id of the card of the toast `toast_id`, one per toast, for the layout
/// tests.
pub(in crate::app::view) fn toast_card_id(toast_id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("{TOAST_CARD_ID}.{toast_id}"))
}

impl Signex {
    /// The toast stack, in the main window only.
    pub(in crate::app::view) fn shell_toasts_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        shell_toasts_overlay(self, window_id)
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
        toast_canvas(self, window_id, size)
    }

    /// The widest a toast may be on `canvas`: centred, it keeps the edge gap
    /// to the corner cluster on its row, the tile at the left and Home and
    /// the zoom pill at the right (#3847); never wider than [`MAX_WIDTH`].
    ///
    /// Returns the width and how far above the canvas's foot the stack
    /// sits: on a canvas too narrow beside the cluster for a toast with its
    /// link and some text ([`narrowest_done_toast`]), the toasts rise over it
    /// and take the canvas's width instead.
    pub(in crate::app::view) fn toast_place(
        &self,
        window_id: iced::window::Id,
        canvas: iced::Rectangle,
    ) -> (f32, f32) {
        toast_place(self, window_id, canvas)
    }

    /// One toast, at most `width` wide: the check, what was done, its
    /// "Change…" link when it has one (#3475), and its Undo when it has one,
    /// greyed once its step is no longer the newest. A long text wraps, so
    /// the link and the Undo stay on the card.
    fn shell_toast(&self, toast: &ShellToast, width: f32) -> Element<'_, Message> {
        shell_toast(self, toast, width)
    }
}

fn shell_toasts_overlay(app: &Signex, window_id: iced::window::Id) -> Option<Element<'_, Message>> {
    if app.ui_state.main_window_id != Some(window_id) {
        return None;
    }
    let shown = app.ui_state.toasts.shown();
    if shown.is_empty() {
        return None;
    }
    // Placed against the canvas of the size it is laid out at, as the
    // zoom pill is: `window_size` only moves on a resize event.
    let layer = iced::widget::responsive(move |size: iced::Size| {
        let canvas = app.toast_canvas(window_id, size);
        let (width, lift) = app.toast_place(window_id, canvas);
        let cards = shown.iter().fold(
            Column::<Element<'_, Message>>::new()
                .spacing(SP.s)
                .align_x(iced::alignment::Horizontal::Center),
            |stack, toast| {
                let card = container(app.shell_toast(toast, width)).id(toast_card_id(toast.id));
                stack.push(scroll_guard(card.boxed()))
            },
        );
        container(cards)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: canvas.y.max(0.0),
                right: (size.width - canvas.x - canvas.width).max(0.0),
                bottom: (size.height - canvas.y - canvas.height).max(0.0) + lift + EDGE_GAP,
                left: canvas.x.max(0.0),
            })
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Bottom)
            .boxed()
    });
    Some(layer.boxed())
}

fn toast_canvas(app: &Signex, window_id: iced::window::Id, size: iced::Size) -> iced::Rectangle {
    let canvas = app.canvas_bounds_sized(None, (size.width, size.height));
    match app.view_orientation(window_id) {
        Some(orientation) => app.cluster_canvas(window_id, orientation, canvas),
        None => canvas,
    }
}

fn toast_place(app: &Signex, window_id: iced::window::Id, canvas: iced::Rectangle) -> (f32, f32) {
    let centre = canvas.center_x();
    let across = (2.0 * (canvas.width / 2.0 - EDGE_GAP)).clamp(0.0, MAX_WIDTH);
    let Some(orientation) = app.view_orientation(window_id) else {
        return (across, 0.0);
    };
    let tile = orientation
        .tile_shown()
        .then(|| tile_size_of(orientation, &app.ui_state.i18n));
    let rects = cluster_rects(canvas, tile);
    let left = rects.tile.map_or(canvas.x, |tile| tile.x + tile.width);
    let half = (centre - left).min(rects.home.x - centre) - EDGE_GAP;
    let beside = (2.0 * half).clamp(0.0, MAX_WIDTH);
    let link = t!(app.ui_state.i18n, ids::OVERLAY_TOAST_CHANGE).into_string();
    let undo = t!(app.ui_state.i18n, ids::OVERLAY_TOAST_UNDO).into_string();
    let shows_undo = app.ui_state.toasts.shown().iter().any(|t| t.undo.is_some());
    if beside >= narrowest_done_toast(&link, shows_undo.then_some(undo.as_str())) {
        return (beside, 0.0);
    }
    let top = [Some(rects.pill), Some(rects.home), rects.tile]
        .into_iter()
        .flatten()
        .map(|rect| rect.y)
        .fold(canvas.y + canvas.height, f32::min);
    (across, canvas.y + canvas.height - top)
}

fn shell_toast<'app>(app: &'app Signex, toast: &ShellToast, width: f32) -> Element<'app, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = &app.ui_state.i18n;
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
        let live = app.toast_undo_is_live(Some(undo));
        card = card.action(ToastAction {
            label: t!(i18n, ids::OVERLAY_TOAST_UNDO),
            on_press: live.then(|| toast_msg(ToastMsg::UndoPressed(toast.id))),
        });
    }
    card.wrapped_at(width).view(tokens)
}
