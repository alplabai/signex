//! Board Reports (#2404; laid out as mockup row 117) and Board Print / PDF (#2402;
//! laid out as mockup row 116). State and rules: `app/board_output/`.

pub(super) mod kit;
mod print;
mod print_art;
mod print_plan;
mod reports;
mod reports_table;

#[cfg(test)]
mod tests_print;
#[cfg(test)]
mod tests_reports;

use iced::widget::{Space, container};
use iced::{Element, Widget as _};

use super::sizes;
use crate::app::{BoardOutputDialog, BoardOutputMsg, Message, Signex};
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn out(msg: BoardOutputMsg) -> Message {
    Message::from(msg)
}

impl Signex {
    pub(in crate::app::view) fn view_board_output_dialog(&self) -> Element<'_, Message> {
        view_board_output_dialog(self)
    }

    fn view_board_output_card(&self, size: (f32, f32)) -> Element<'_, Message> {
        view_board_output_card(self, size)
    }
}

fn view_board_output_dialog(app: &Signex) -> Element<'_, Message> {
    let size = match app.ui_state.board_output.dialog.as_deref() {
        Some(BoardOutputDialog::Print(_)) => sizes::BOARD_PRINT,
        _ => sizes::BOARD_REPORTS,
    };
    app.wrap_centred_dialog(app.view_board_output_card(size), size)
}

fn view_board_output_card(app: &Signex, size: (f32, f32)) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let (spec, body) = match app.ui_state.board_output.dialog.as_deref() {
        Some(BoardOutputDialog::Reports(state)) => {
            let unit = crate::panels::pcb_board_properties::shown_unit(app.ui_state.unit);
            let theme = app.ui_state.effective_theme_id();
            reports::parts(state, unit, theme, i18n, tokens)
        }
        Some(BoardOutputDialog::Print(state)) => {
            let board = app.document_state.pcb_board(&state.board);
            print::parts(state, board, i18n, tokens)
        }
        None => return container(Space::new()).boxed(),
    };
    let width = super::widgets::modal_card_width(app.ui_state.window_size, size.0);
    crate::kit::modal_card(tokens, spec.sized(width, Some(size.1)), body, None)
}
