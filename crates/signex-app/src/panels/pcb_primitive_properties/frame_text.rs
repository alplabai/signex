//! A board text frame's multi-line Text box (#2586). Enter starts a new
//! line; Ctrl+Enter applies the text as one undo step, as Enter applies a
//! one-line field, and goes on placing a paused tool; a press outside the
//! box applies it too, on a selected frame. What is typed is the Text
//! field's draft (`PrimitiveCommon::drafts`), so it is applied, kept and
//! dropped as every other field's draft. The box's content and cursor live
//! in the panel context (`PanelContext::pcb_frame_text`), synced to the
//! frame on show by the app.

use iced::widget::text_editor::{self, Binding, KeyPress};
use iced::{Element, Length, Widget as _};
use signex_i18n::UserText;
use signex_widgets::{Label, TextEditorPlaceholder as _};

use super::rows::{Look, field};
use super::{GraphicFacts, PcbPrimitiveMsg, PrimitiveField, PrimitiveTarget, SP, TS};
use crate::panels::{PanelMsg, form_look};

/// The Text box of the text frames `target` names: what it holds and where
/// its cursor is.
#[derive(Debug, Clone)]
pub struct FrameTextBox {
    pub target: PrimitiveTarget,
    pub content: text_editor::Content,
}

impl FrameTextBox {
    /// Lines the box grows to before it scrolls.
    pub const MAX_VISIBLE_LINES: usize = 6;

    pub fn new(target: PrimitiveTarget, text: &str) -> Self {
        Self {
            target,
            content: text_editor::Content::with_text(text),
        }
    }

    /// The text as the frame holds it: lines joined with `\n`, whatever
    /// line ending was pasted.
    pub fn text(&self) -> String {
        self.content
            .text()
            .replace("\r\n", "\n")
            .replace('\r', "\n")
    }
}

impl PartialEq for FrameTextBox {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target && self.content.text() == other.content.text()
    }
}

/// The tallest the box gets: [`FrameTextBox::MAX_VISIBLE_LINES`] lines and
/// its padding. Only a maximum: a minimum would leave the height unbounded
/// inside the panel's scrollable.
fn box_height_cap() -> f32 {
    let line = TS.body * signex_widgets::theme_ext::LINE_HEIGHT;
    line * FrameTextBox::MAX_VISIBLE_LINES as f32 + 2.0 * SP.s
}

/// The Text box of the frames `f` shows. Before the app has synced a box
/// to them it is the one-line field, `\n` for a line break.
pub(super) fn text_box<'a>(look: Look<'a>, f: &'a GraphicFacts) -> Element<'a, PanelMsg> {
    let common = &f.common;
    let frame = look.ctx.pcb_frame_text.as_ref();
    let Some(frame) = frame.filter(|b| b.target == common.target) else {
        return field(common, PrimitiveField::Text, f.text.clone(), None, look);
    };
    let mixed = f.text.is_none() && common.target.items.len() > 1;
    let placeholder = if mixed {
        Label::from(look.t(signex_i18n::ids::PCB_PRIM_MIXED))
    } else {
        Label::from(UserText::new(String::new()))
    };
    let target = common.target.clone();
    let mut editor = iced::widget::text_editor(&frame.content)
        .placeholder_label(placeholder)
        .size(TS.body)
        .padding(SP.s)
        .height(Length::Fit.max(box_height_cap()))
        .style(form_look::text_editor_style)
        .key_binding(move |key| frame_binding(key, &target));
    if common.target.is_placement() {
        editor = editor.id(super::PLACEMENT_INPUT_ID.clone());
    }
    if common.is_editable() {
        let target = common.target.clone();
        editor = editor.on_action(move |action| {
            PanelMsg::PcbPrimitive(PcbPrimitiveMsg::FrameTextActed {
                target: target.clone(),
                action,
            })
        });
    }
    // A press outside applies what was typed into a selected frame; while
    // placing, the typed text waits for Ctrl+Enter or the tool going on.
    let typed = common.drafts.contains_key(&PrimitiveField::Text);
    let placing = common.target.is_placement();
    let applied = (typed && !placing).then(|| submitted(&common.target));
    signex_widgets::press_outside::PressOutside::new(editor.boxed(), applied).into()
}

fn submitted(target: &PrimitiveTarget) -> PanelMsg {
    PanelMsg::PcbPrimitive(PcbPrimitiveMsg::FieldSubmitted {
        target: target.clone(),
        field: PrimitiveField::Text,
    })
}

/// Ctrl+Enter applies the text, as Enter applies a one-line field; Escape
/// leaves the box; every other key keeps the editor's own binding (Enter
/// breaks the line).
fn frame_binding(key: KeyPress, target: &PrimitiveTarget) -> Option<Binding<PanelMsg>> {
    use iced::keyboard::{Key, key::Named};
    let named = |name: Named| matches!(key.key.as_ref(), Key::Named(n) if n == name);
    if key.is_focused && named(Named::Enter) && key.modifiers.command() {
        return Some(Binding::Custom(submitted(target)));
    }
    if key.is_focused && named(Named::Escape) {
        return Some(Binding::Unfocus);
    }
    Binding::from_key_press(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_joins_lines_with_a_line_feed_whatever_was_pasted() {
        let target = PrimitiveTarget::placement("board.snxpcb".into());
        let crlf = FrameTextBox::new(target.clone(), "REV A\r\nBOARD 2");
        assert_eq!(crlf.text(), "REV A\nBOARD 2");
        let lf = FrameTextBox::new(target, "REV A\nBOARD 2");
        assert_eq!(lf.text(), "REV A\nBOARD 2");
        assert_eq!(lf.content.line_count(), 2);
    }
}
