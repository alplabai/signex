//! Alt+click on a Notebook badge (#3211, mockup row 197): a small menu at
//! the badge lists each of its blocks (kind, name, verdict); picking a row
//! opens the notebook at that block, landing as a plain badge click does.
//! A badge with one block opens it at once. Arrow keys move through the
//! rows, Enter opens, Esc or a click elsewhere closes. See
//! `docs/NOTEBOOK_ANNOTATIONS.md`, "From the schematic to the notebook".

use iced::keyboard::{self, Key, key::Named};
use iced::widget::{Column, Row};
use iced::{Alignment, Element, Length, Task, Theme, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_notebook::{Badge, BadgeTarget, BlockMention, badge_of};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::NotebookReferenceMsg;
use crate::app::view::canvas_region;
use crate::app::{Message, Signex};
use crate::styles::{Spacing, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The width the menu is laid out at, px.
const MENU_W: f32 = crate::styles::chrome_px(280.0);
/// The height budget of one row, px, for placing the menu.
const ROW_H: f32 = crate::styles::chrome_px(26.0);

/// The open block menu of a badge.
#[derive(Debug, Clone, PartialEq)]
pub struct BadgeMenu {
    pub target: BadgeTarget,
    /// Where it was opened, window px: the Alt+click on the badge.
    pub at: (f32, f32),
    /// The row the arrow keys are on.
    pub row: usize,
}

fn msg(m: NotebookReferenceMsg) -> Message {
    Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::NotebookReferences(m),
    ))
}

impl Signex {
    /// An Alt+click on the canvas: on a badge with several blocks its menu
    /// opens, on a badge with one block the notebook opens at it; `None`
    /// when the click is on no badge, so it acts as a plain click.
    pub(crate) fn alt_click_notebook_badge(&mut self, x: f64, y: f64) -> Option<Task<Message>> {
        let target = self.notebook_badge_at(x, y)?;
        let blocks = badge_of(&self.ui_state.annotations.badges, &target)?
            .blocks
            .len();
        if blocks <= 1 {
            return Some(self.open_badge_in_notebook(&target));
        }
        self.ui_state.annotations.hovered_badge = None;
        self.ui_state.annotations.badge_menu = Some(BadgeMenu {
            target,
            at: self.interaction_state.last_mouse_pos,
            row: 0,
        });
        Some(Task::none())
    }

    /// A row of the open menu was picked: the notebook opens at its block.
    pub(super) fn pick_badge_menu_row(&mut self, row: usize) -> Task<Message> {
        let Some(menu) = self.ui_state.annotations.badge_menu.take() else {
            return Task::none();
        };
        self.open_badge_block_in_notebook(&menu.target, row)
    }

    /// The arrow keys move the menu's row, wrapping at either end.
    pub(super) fn step_badge_menu(&mut self, forward: bool) {
        let badges = std::sync::Arc::clone(&self.ui_state.annotations.badges);
        let Some(menu) = self.ui_state.annotations.badge_menu.as_mut() else {
            return;
        };
        let Some(rows) = badge_of(&badges, &menu.target).map(|b| b.blocks.len()) else {
            return;
        };
        if rows == 0 {
            return;
        }
        menu.row = if forward {
            (menu.row + 1) % rows
        } else {
            (menu.row + rows - 1) % rows
        };
    }

    /// The menu's key while it is open: arrows, Enter and Esc.
    pub(crate) fn notebook_badge_menu_key(&self, event: &keyboard::Event) -> Option<Message> {
        let menu = self.ui_state.annotations.badge_menu.as_ref()?;
        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
            return None;
        };
        if !modifiers.is_empty() {
            return None;
        }
        let m = match key.as_ref() {
            Key::Named(Named::ArrowDown) => {
                NotebookReferenceMsg::BadgeMenuStepped { forward: true }
            }
            Key::Named(Named::ArrowUp) => NotebookReferenceMsg::BadgeMenuStepped { forward: false },
            Key::Named(Named::Enter) => NotebookReferenceMsg::BadgeMenuRowPicked { row: menu.row },
            Key::Named(Named::Escape) => NotebookReferenceMsg::BadgeMenuDismissed,
            _ => return None,
        };
        Some(msg(m))
    }

    /// The open menu, at the badge it was opened on, while a sheet is the
    /// tab in front.
    pub(in crate::app) fn view_notebook_badge_menu(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        let menu = self.ui_state.annotations.badge_menu.as_ref()?;
        let main = self.ui_state.main_window_id == Some(window_id);
        if !main {
            return None;
        }
        let badge = badge_of(&self.ui_state.annotations.badges, &menu.target)?;
        let tokens = &self.document_view.panel_ctx.tokens;
        let list = badge_menu_list(badge, menu.row, &self.ui_state.i18n, tokens).map(msg);
        let height = ROW_H * badge.blocks.len() as f32 + ROW_H;
        let bounds =
            canvas_region::card_bounds(main, self.canvas_bounds(), self.ui_state.window_size);
        let (x, y) = canvas_region::place_card(menu.at, (MENU_W, height), bounds);
        let sized = iced::widget::container(list).width(Length::Fixed(MENU_W));
        Some(signex_widgets::Translate::new(sized.boxed(), (x, y)).boxed())
    }
}

/// The menu of `badge`: one row per block (kind, name, verdict), `row`
/// highlighted; a click opens the block.
pub fn badge_menu_list<'a>(
    badge: &'a Badge,
    row: usize,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, NotebookReferenceMsg> {
    let r = resolve(tokens);
    let mut column: Column<Element<'a, NotebookReferenceMsg>> =
        Column::new().width(Length::Fill).push(
            text(t!(
                i18n, ids::NOTEBOOK_BADGE_MENU_TITLE,
                "name" => badge.target.name(), "count" => badge.count()
            ))
            .size(TS.caption)
            .color(r.ink3)
            .boxed(),
        );
    for (index, block) in badge.blocks.iter().enumerate() {
        let chosen = index == row;
        let (ink, muted) = if chosen {
            (r.selected_ink, r.selected_ink_muted)
        } else {
            (ti(tokens.text), r.ink3)
        };
        let selection = r.selected;
        column = column.push(
            button(menu_row(block, i18n, ink, muted))
                .padding([SP.xs, SP.s])
                .width(Length::Fill)
                .on_press(NotebookReferenceMsg::BadgeMenuRowPicked { row: index })
                .style(move |_: &Theme, _status| button::Style {
                    background: chosen.then_some(iced::Background::Color(selection)),
                    text_color: ink,
                    ..button::Style::default()
                })
                .boxed(),
        );
    }
    iced::widget::container(column.spacing(SP.xs))
        .padding(SP.s)
        .width(Length::Fill)
        .style(crate::styles::card(tokens))
        .boxed()
}

/// One row: the block's kind, its name and, for a checked block, its
/// verdict.
fn menu_row<'a>(
    block: &'a BlockMention,
    i18n: &I18n,
    ink: iced::Color,
    muted: iced::Color,
) -> Element<'a, NotebookReferenceMsg> {
    let mut line: Row<Element<'a, NotebookReferenceMsg>> = Row::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            text(crate::panels::annotations::kind_label(i18n, block.kind))
                .size(TS.caption)
                .color(muted)
                .boxed(),
        )
        .push(
            text(UserText::new(super::views::block_name(i18n, block)))
                .size(TS.caption)
                .color(ink)
                .width(Length::Fill)
                .boxed(),
        );
    if let Some(verdict) = block.verdict {
        line = line.push(
            text(crate::panels::annotations::verdict_text(i18n, verdict))
                .size(TS.caption)
                .color(muted)
                .boxed(),
        );
    }
    line.boxed()
}
