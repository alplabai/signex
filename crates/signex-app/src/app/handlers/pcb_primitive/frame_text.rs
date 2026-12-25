//! A board text frame's multi-line Text box (#2586): kept in step with the
//! frames Properties shows, and its edits made the Text field's draft, so
//! Ctrl+Enter (`FieldSubmitted`), a press outside, or the paused tool going
//! on applies it as any other field's draft. The box itself is
//! `panels::pcb_primitive_properties::FrameTextBox`.

use iced::widget::text_editor;
use signex_types::pcb_graphic::{BoardGraphicKind, text_from_field};

use crate::app::Signex;
use crate::panels::pcb_primitive_properties::{
    FrameTextBox, PcbPrimitiveFacts, PrimitiveField, PrimitiveTarget,
};

impl Signex {
    /// Keep the Text box in step with the text frames Properties shows: a
    /// box for other frames, or one whose text the frames no longer hold
    /// and that holds no draft, is made again from the frames' text; none
    /// shows no box. Run after the board summary is rebuilt.
    pub(crate) fn sync_pcb_frame_text(&mut self) {
        sync_pcb_frame_text(self)
    }

    /// An edit, cursor move or selection in the Text box of the frames
    /// `target` names; an edit makes the box's text the Text draft.
    pub(super) fn act_on_frame_text(
        &mut self,
        target: &PrimitiveTarget,
        action: text_editor::Action,
    ) {
        act_on_frame_text(self, target, action)
    }
}

fn sync_pcb_frame_text(app: &mut Signex) {
    let ctx = &app.document_view.panel_ctx;
    let shown = ctx
        .pcb_board
        .as_ref()
        .and_then(|summary| summary.primitive.as_ref())
        .and_then(|facts| match facts {
            PcbPrimitiveFacts::Graphic(g) if g.kind == Some(BoardGraphicKind::TextFrame) => Some(g),
            _ => None,
        });
    let Some(frames) = shown else {
        app.document_view.panel_ctx.pcb_frame_text = None;
        return;
    };
    let target = frames.common.target.clone();
    let typed = frames.common.drafts.contains_key(&PrimitiveField::Text);
    let shown_text = frames.text.as_deref().map(text_from_field);
    let text = shown_text.unwrap_or_default();
    let current = ctx.pcb_frame_text.as_ref();
    let keep = current.is_some_and(|b| b.target == target && (typed || b.text() == text));
    if !keep {
        app.document_view.panel_ctx.pcb_frame_text = Some(FrameTextBox::new(target, &text));
    }
}

fn act_on_frame_text(app: &mut Signex, target: &PrimitiveTarget, action: text_editor::Action) {
    let frame = app.document_view.panel_ctx.pcb_frame_text.as_mut();
    let Some(frame) = frame.filter(|b| b.target == *target) else {
        return;
    };
    let edit = action.is_edit();
    frame.content.perform(action);
    if !edit {
        return;
    }
    let text = frame.text();
    let panel = &mut app.interaction_state.pcb_primitive;
    if panel.draft_target.as_ref() != Some(target) {
        panel.draft_target = Some(target.clone());
        panel.drafts.clear();
    }
    panel.drafts.insert(PrimitiveField::Text, text);
}
