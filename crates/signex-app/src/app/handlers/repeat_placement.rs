//! Repeated placement of text (#1253): the text of the next label steps by
//! the "Increment step" after every click, and "Repeat last item" arms the
//! last label or note again with that stepped text.

use iced::Task;
use signex_types::schematic::LabelType;
use signex_types::text_increment::increment_trailing_number;

use crate::app::state::LastPlacement;
use crate::app::{Message, Signex, Tool};
use crate::panels::{PrePlacementData, PrePlacementKind, PrePlacementStyle};
use crate::toolbar::ToolMessage;

impl Signex {
    /// A label with `placed` as its text has just been committed: step the
    /// text the next click will use and remember it for Repeat last item.
    pub(crate) fn label_placed(&mut self, placed: &str) {
        label_placed(self, placed)
    }

    /// A text note with `placed` as its text has just been committed.
    pub(crate) fn text_note_placed(&mut self, placed: &str) {
        text_note_placed(self, placed)
    }

    fn stepped_text(&self, text: &str) -> String {
        increment_trailing_number(text, i64::from(self.ui_state.increment_step))
    }

    /// Repeat last item: arm the tool that placed a label or note last, with
    /// its stepped text. Says so in the Messages panel when nothing was
    /// placed yet.
    pub(crate) fn handle_repeat_last_item_requested(&mut self) -> Task<Message> {
        handle_repeat_last_item_requested(self)
    }

    /// Put `text` where the next click reads it: the pre-placement data. A
    /// form that is already open keeps its own look; a new one takes `style`.
    fn set_pending_text(
        &mut self,
        kind: PrePlacementKind,
        text: String,
        style: Option<PrePlacementStyle>,
    ) {
        set_pending_text(self, kind, text, style)
    }
}

fn label_placed(app: &mut Signex, placed: &str) {
    let next = app.stepped_text(placed);
    if let Some(pre) = app.document_view.panel_ctx.pre_placement.as_mut()
        && !pre.label_text.trim().is_empty()
    {
        pre.label_text = next.clone();
    }
    app.interaction_state.last_placement = Some(LastPlacement::Label {
        port: app.interaction_state.pending_port.clone(),
        text: next,
        style: app
            .document_view
            .panel_ctx
            .pre_placement
            .as_ref()
            .map(PrePlacementData::style),
    });
}

fn text_note_placed(app: &mut Signex, placed: &str) {
    let text = app.stepped_text(placed);
    app.interaction_state.last_placement = Some(LastPlacement::Text { text });
}

fn handle_repeat_last_item_requested(app: &mut Signex) -> Task<Message> {
    let Some(last) = app.interaction_state.last_placement.clone() else {
        crate::diagnostics::log_info(
            "Repeat last item: no label or text has been placed yet, so there is nothing to repeat.",
        );
        return app.finish_update();
    };
    let (tool, port, kind, text, style) = match last {
        LastPlacement::Label { port, text, style } => {
            let kind = match port.as_ref().map(|(label_type, _)| label_type) {
                Some(LabelType::Global) => PrePlacementKind::GlobalPort,
                Some(LabelType::Hierarchical) => PrePlacementKind::HierPort,
                _ => PrePlacementKind::NetLabel,
            };
            (Tool::Label, port, kind, text, style)
        }
        LastPlacement::Text { text } => (Tool::Text, None, PrePlacementKind::TextNote, text, None),
    };
    let armed = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
    app.interaction_state.pending_port = port;
    app.set_pending_text(kind, text, style);
    armed
}

fn set_pending_text(
    app: &mut Signex,
    kind: PrePlacementKind,
    text: String,
    style: Option<PrePlacementStyle>,
) {
    let tool_name = format!("{}", app.interaction_state.current_tool);
    let cursor_mm = (app.ui_state.cursor_x, app.ui_state.cursor_y);
    if let Some(pre) = app.document_view.panel_ctx.pre_placement.as_mut() {
        pre.kind = kind;
        pre.tool_name = tool_name;
        pre.label_text = text;
        return;
    }
    let mut pre = app
        .document_state
        .new_pre_placement(tool_name, kind, text, cursor_mm);
    if let Some(style) = style {
        pre.set_style(style);
    }
    app.document_view.panel_ctx.pre_placement = Some(pre);
}
