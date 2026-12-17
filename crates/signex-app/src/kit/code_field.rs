//! A code field (mockup #m231's `.wj.cf`, #3522 W5): monospace text with
//! its line numbers in a gutter, the error's line number in the error ink
//! and a wavy underline at its column, on the field frame: the error ink
//! around a source that does not read, the accent around a draft. Ctrl+Enter
//! and Esc end the editing session (`on_commit`). Without `on_action` it is
//! read-only. The content lives in the surface's model.

use iced::widget::text::LineHeight;
use iced::widget::{Column, Row, Space, Stack, column, container, row, text_editor};
use iced::{Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::UserText;
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii, Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Line height of the code and its gutter, in ems of the text size.
const LINE_EM: f32 = 1.55;
/// The advance of one character of the mono face, in ems.
const MONO_ADVANCE_EM: f32 = 0.6;
/// The underline's height, px, and how many characters it runs under.
const SQUIGGLE_HEIGHT: f32 = 3.0;
const SQUIGGLE_CHARS: f32 = 2.0;

/// What a [`code_field`] shows and sends.
pub struct CodeField<'a, M> {
    pub content: &'a text_editor::Content,
    /// An action in the field; `None` makes it read-only.
    pub on_action: Option<Box<dyn Fn(text_editor::Action) -> M + 'a>>,
    /// Ctrl+Enter or Esc in the focused field.
    pub on_commit: Option<M>,
    /// The error to mark: 1-based line and column.
    pub error: Option<(usize, usize)>,
    /// The text is a draft: the frame takes the accent.
    pub is_draft: bool,
}

/// The face the code is set in.
fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The field: the gutter beside the code, on the field frame.
pub fn code_field<'a, M: Clone + 'a>(
    field: CodeField<'a, M>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let CodeField {
        content,
        on_action,
        on_commit,
        error,
        is_draft,
    } = field;
    let line_px = TS.caption * LINE_EM;
    let mut code = Stack::new()
        .push(editor(content, on_action, on_commit, tokens))
        .width(Length::Fill);
    if let Some((line, column_at)) = error {
        code = code.push(squiggle_at(tokens, line, column_at, line_px));
    }
    let gutter = gutter(content.line_count(), error.map(|(line, _)| line), tokens);
    let border = if error.is_some() {
        ti(tokens.error)
    } else if is_draft {
        ti(tokens.accent)
    } else {
        ti(tokens.border)
    };
    let fill = resolve(tokens).field;
    container(row![gutter, code.boxed()].spacing(SP.s))
        .padding([SP.s, SP.s])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width: HAIRLINE,
                color: border,
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The line numbers, 1 to `lines`; `error_line` in the error ink.
fn gutter<'a, M: 'a>(
    lines: usize,
    error_line: Option<usize>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let faint = resolve(tokens).ink4;
    let line_px = TS.caption * LINE_EM;
    let mut gutter = Column::<Element<'a, M>>::new();
    for number in 1..=lines.max(1) {
        let ink = if error_line == Some(number) {
            ti(tokens.error)
        } else {
            faint
        };
        gutter = gutter.push(
            text(UserText::new(number.to_string()))
                .size(TS.caption)
                .line_height(LineHeight::Relative(LINE_EM))
                .font(mono())
                .color(ink)
                .height(line_px)
                .boxed(),
        );
    }
    container(gutter).padding([0.0, SP.xs]).boxed()
}

/// The editor: Ctrl+Enter and Esc commit, every other key edits.
fn editor<'a, M: Clone + 'a>(
    content: &'a text_editor::Content,
    on_action: Option<Box<dyn Fn(text_editor::Action) -> M + 'a>>,
    on_commit: Option<M>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (placeholder, value, selection) = (r.ink4, ti(tokens.text), ti(tokens.selection));
    let mut editor = text_editor(content)
        .font(mono())
        .size(TS.caption)
        .line_height(LineHeight::Relative(LINE_EM))
        .padding(0.0)
        .wrapping(iced::advanced::text::Wrapping::None)
        .height(Length::Shrink)
        .style(move |_: &Theme, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder,
            value,
            selection,
        });
    if let Some(on_action) = on_action {
        editor = editor.on_action(on_action);
    }
    editor
        .key_binding(move |press| commit_binding(press, on_commit.clone()))
        .boxed()
}

/// Ctrl+Enter or Esc in the focused field: leave it and commit; any other
/// key keeps its usual binding.
fn commit_binding<M>(
    press: text_editor::KeyPress,
    commit: Option<M>,
) -> Option<text_editor::Binding<M>> {
    use iced::keyboard::{Key, key::Named};
    let ends = match &press.key {
        Key::Named(Named::Enter) => press.modifiers.command(),
        Key::Named(Named::Escape) => true,
        _ => false,
    };
    match commit {
        Some(message) if ends && press.is_focused => Some(text_editor::Binding::Sequence(vec![
            text_editor::Binding::Unfocus,
            text_editor::Binding::Custom(message),
        ])),
        _ => text_editor::Binding::from_key_press(press),
    }
}

/// The wavy underline under `column_at` of `line` (both 1-based).
fn squiggle_at<'a, M: 'a>(
    tokens: &ThemeTokens,
    line: usize,
    column_at: usize,
    line_px: f32,
) -> Element<'a, M> {
    let advance = TS.caption * MONO_ADVANCE_EM;
    let top = line as f32 * line_px - SQUIGGLE_HEIGHT;
    let left = column_at.saturating_sub(1) as f32 * advance;
    let mark = super::squiggle(ti(tokens.error), advance * SQUIGGLE_CHARS, SQUIGGLE_HEIGHT);
    column![
        Space::new().height(Length::Fixed(top.max(0.0))).boxed(),
        Row::<Element<'a, M>>::new()
            .push(Space::new().width(Length::Fixed(left.max(0.0))).boxed())
            .push(mark)
            .boxed(),
    ]
    .boxed()
}
