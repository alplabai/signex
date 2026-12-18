//! A Notebook flag under the pointer (mockup rows 165 and 197): hovering
//! it shows its card, which lists every block about the part or net;
//! clicking it opens the notebook at the first block of the flag's kind,
//! before the click would select.

use iced::{Element, Task, Widget as _};
use signex_i18n::{ids, t};
use signex_notebook::{AnnotationKind, BadgeTarget, badge_of};

use super::NotebookReferenceMsg;
use crate::app::view::canvas_region;
use crate::app::{Message, Signex};
use crate::schematic_runtime::notebook_badges::{badge_at, placed_badges};

/// The width the badge card is laid out at, px.
const CARD_W: f32 = crate::styles::chrome_px(260.0);
/// The height budget of one block line, px, for placing the card.
const LINE_H: f32 = crate::styles::chrome_px(18.0);

fn msg(m: NotebookReferenceMsg) -> Message {
    Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::NotebookReferences(m),
    ))
}

impl Signex {
    /// The part or net of the flag drawn at the world point `(x, y)` of
    /// the sheet in view, and the flag's kind.
    fn notebook_flag_at(&self, x: f64, y: f64) -> Option<(BadgeTarget, AnnotationKind)> {
        let path = self.document_state.active_path.as_deref()?;
        let marks = self.notebook_badge_view(Some(path)).badges?;
        let snapshot = self.active_render_snapshot()?;
        let canvas = self.interaction_state.active_canvas();
        let scale = canvas.live_camera().2;
        let placed = placed_badges(snapshot, marks, &canvas.designators, scale);
        badge_at(&placed, [x as f32, y as f32], scale)
            .map(|flag| (flag.target.clone(), flag.mark.kind))
    }

    /// The part or net of the flag drawn at the world point `(x, y)`.
    pub(crate) fn notebook_badge_at(&self, x: f64, y: f64) -> Option<BadgeTarget> {
        self.notebook_flag_at(x, y).map(|(target, _)| target)
    }

    /// Keep the badge under the pointer, for its card.
    pub(crate) fn observe_notebook_badge_hover(&mut self, x: f64, y: f64) {
        self.ui_state.annotations.hovered_badge = self.notebook_badge_at(x, y);
    }

    /// A click on a flag opens the notebook at the first block of the
    /// flag's kind about its part or net; `None` when the click is on no
    /// flag, so it selects as before.
    pub(crate) fn click_notebook_badge(&mut self, x: f64, y: f64) -> Option<Task<Message>> {
        let (target, kind) = self.notebook_flag_at(x, y)?;
        let at = badge_of(&self.ui_state.annotations.badges, &target)
            .and_then(|badge| badge.first_block_of(kind))
            .unwrap_or(0);
        Some(self.open_badge_block_in_notebook(&target, at))
    }

    /// Open the notebook at the first block of the badge on `target`, with
    /// the banner that steps through its blocks (mockup row 197). Its card
    /// goes: the tab in front is no sheet any more (#3091).
    pub(crate) fn open_badge_in_notebook(&mut self, target: &BadgeTarget) -> Task<Message> {
        self.open_badge_block_in_notebook(target, 0)
    }

    /// Open the notebook at block `at` of the badge on `target` (a row of
    /// its Alt+click menu, #3211), with the same landing and banner as a
    /// plain click; out of range is the first block.
    pub(crate) fn open_badge_block_in_notebook(
        &mut self,
        target: &BadgeTarget,
        at: usize,
    ) -> Task<Message> {
        self.ui_state.annotations.hovered_badge = None;
        self.ui_state.annotations.badge_menu = None;
        let badges = std::sync::Arc::clone(&self.ui_state.annotations.badges);
        let Some(badge) = badge_of(&badges, target) else {
            return Task::none();
        };
        let Some(project) = self.ui_state.annotations.target.as_ref().map(|t| t.0) else {
            return Task::none();
        };
        let at = if at < badge.blocks.len() { at } else { 0 };
        if let Some(block) = badge.blocks.get(at) {
            let line = t!(
                self.ui_state.i18n, ids::NOTEBOOK_REF_OPEN_AT,
                "file" => block.file.as_str(), "line" => block.line
            );
            crate::diagnostics::log_info(line.into_string());
        }
        let sheet = self.document_state.active_path.clone();
        self.open_notebook_from_badge(
            project,
            target.name().to_string(),
            badge.blocks.clone(),
            at,
            sheet,
        )
    }

    /// The value of the part `target` names (`22 µF`), from the design the
    /// notebook was read against; `None` for a net or a part it lacks.
    pub(crate) fn notebook_part_value(&self, target: &BadgeTarget) -> Option<String> {
        notebook_part_value(self, target)
    }

    /// The card of the badge under the pointer, beside it on the canvas;
    /// in the main window only while a sheet is the tab in front (#3091).
    pub(in crate::app) fn view_notebook_badge_card(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        let docs = &self.document_state;
        let sheet_in_front = docs
            .tabs
            .get(docs.active_tab)
            .is_some_and(|tab| matches!(tab.kind, crate::app::TabKind::Schematic));
        if self.ui_state.main_window_id == Some(window_id) && !sheet_in_front {
            return None;
        }
        let target = self.ui_state.annotations.hovered_badge.as_ref()?;
        let badge = badge_of(&self.ui_state.annotations.badges, target)?;
        let tokens = &self.document_view.panel_ctx.tokens;
        let value = self.notebook_part_value(target);
        let card =
            super::views::badge_card(badge, value.as_deref(), &self.ui_state.i18n, tokens).map(msg);
        let height = LINE_H * (badge.blocks.len() as f32 + 3.0);
        let bounds = canvas_region::card_bounds(
            self.ui_state.main_window_id == Some(window_id),
            self.canvas_bounds(),
            self.ui_state.window_size,
        );
        let (x, y) = canvas_region::place_card(
            self.interaction_state.last_mouse_pos,
            (CARD_W, height),
            bounds,
        );
        let sized = iced::widget::container(card).width(iced::Length::Fixed(CARD_W));
        Some(signex_widgets::Translate::new(sized.boxed(), (x, y)).boxed())
    }
}

fn notebook_part_value(app: &Signex, target: &BadgeTarget) -> Option<String> {
    let BadgeTarget::Part(name) = target else {
        return None;
    };
    let design = app.ui_state.annotations.scan.as_ref()?.design.as_deref()?;
    design.part(name).map(|part| part.value.clone())
}
