//! The code editor (mockup row 195): a header strip (the file, "Recompiles
//! as you type", the error count), the find bar while it is open, the
//! folded header line, the Typst source with line numbers in the file's
//! own numbering, gutter marks (red dot: error, amber: warning), a
//! current-line band and a wash on a line with an error; under it the
//! Problems strip. Drawn at a line of the code, and scrolled with it: the
//! reference picker under the cursor's line while it is open (#3100, Q32),
//! else the peek of the first error under its line (#3101, Q31).

use iced::advanced::text::{self as core_text, highlighter};
use iced::widget::text::LineHeight;
use iced::widget::{Column, Space, Stack, column, container, row, scrollable, text_editor};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_notebook::{Diagnostic, DiagnosticSeverity, Token};
use signex_widgets::{button, text};

use super::{Look, SP, TS, user};
use crate::app::notebook_tab::fold::clipboard_binding;
use crate::app::notebook_tab::highlighter::{NotebookHighlighter, Paint, Paints};
use crate::app::notebook_tab::open::MAIN_FILE;
use crate::app::notebook_tab::{NotebookMsg, NotebookTab, NotebookText};
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii, ti};

/// Line height of the code and its gutter, in em of the text size.
const LINE_EM: f32 = 1.3;
/// The gutter mark's size, in em of the text size.
const MARK_EM: f32 = 0.5;
/// The lines kept in view above a line the editor is scrolled to.
const LINES_ABOVE: usize = 3;

/// How far down the code's scrollable body line `line` (0-based) starts,
/// px, less a few lines so it is not the top one; `header` when the folded
/// header line is drawn above the body.
pub(in crate::app::notebook_tab) fn line_offset(line: usize, header: bool) -> f32 {
    if line <= LINES_ABOVE {
        return 0.0;
    }
    let line_px = TS.body * LINE_EM;
    let above = if header { line_px } else { 0.0 };
    SP.s + above + line_px * (line - LINES_ABOVE) as f32
}
/// How many problems the strip lists before "and N more".
const PROBLEM_ROWS: usize = 6;
/// The advance of one character of the code font, in em of its size: where
/// the picker starts under the cursor.
const MONO_ADVANCE_EM: f32 = 0.6;
/// The furthest column the picker follows the cursor to.
const PICKER_MAX_COLUMN: usize = 40;
/// The editor lines the error peek takes below its line, at most.
const PEEK_LINES: usize = 6;
/// The error peek's widest, in body-text ems.
const PEEK_EMS: f32 = 36.0;

/// The mark a body line carries in the gutter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::notebook_tab) enum Mark {
    Error,
    Warning,
}

/// The gutter mark of every body line with a problem of the notebook file,
/// the worse one where a line has both.
pub(in crate::app::notebook_tab) fn marks(
    doc: &signex_notebook::NotebookDocument,
    tab: &NotebookTab,
) -> Vec<(usize, Mark)> {
    let mut marks: Vec<(usize, Mark)> = Vec::new();
    let typst = main_problems(tab).map(|problem| {
        let mark = match problem.severity {
            DiagnosticSeverity::Error => Mark::Error,
            DiagnosticSeverity::Warning => Mark::Warning,
        };
        (problem.line, mark)
    });
    // #3522: a timing block that does not read is red; one not drawn, an
    // ignored argument or a reader warning is amber (Caner #3).
    let timing = super::timing::main_notes(tab).map(|note| {
        let mark = if note.is_error() {
            Mark::Error
        } else {
            Mark::Warning
        };
        (note.line, mark)
    });
    for (file_line, mark) in typst.chain(timing) {
        let Some(line) = doc.body_line(file_line) else {
            continue;
        };
        match marks.iter_mut().find(|(held, _)| *held == line) {
            Some((_, held)) if *held == Mark::Warning => *held = mark,
            Some(_) => {}
            None => marks.push((line, mark)),
        }
    }
    marks
}

/// The problems of the newest compile that sit in the notebook file.
pub(super) fn main_problems(tab: &NotebookTab) -> impl Iterator<Item = &Diagnostic> {
    tab.compile
        .last
        .iter()
        .flat_map(|outcome| outcome.status.problems.iter())
        .filter(|d| d.file == MAIN_FILE && d.line > 0)
}

pub(super) fn view<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    let Some(text) = &tab.text else {
        return Space::new().boxed();
    };
    let mut body: Column<Element<'a, NotebookMsg>> =
        column![header_strip(look, tab)].spacing(SP.xs);
    if let Some(find) = &tab.find {
        body = body.push(super::find::bar(look, find));
    }
    body = body.push(code(look, tab, text));
    body = body.push(problems(look, tab));
    container(body.height(Length::Fill))
        .padding(SP.s)
        .height(Length::Fill)
        .boxed()
}

/// `design.snxnbk · Typst`, "Recompiles as you type" and the error count.
/// "Recompiles as you type" takes the room left and wraps in it, so a
/// narrow editor never draws one text over another (#3099).
fn header_strip<'a>(look: Look<'a>, tab: &NotebookTab) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let file = t!(look.i18n, ids::NOTEBOOK_TAB_EDITOR_FILE, "file" => MAIN_FILE);
    let errors = main_problems(tab)
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count();
    let mut strip = row![
        text(file)
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .boxed(),
        text(look.t(ids::NOTEBOOK_TAB_RECOMPILES))
            .size(TS.caption)
            .color(r.ink3)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .boxed(),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if errors > 0 {
        strip = strip.push(
            text(t!(look.i18n, ids::NOTEBOOK_TAB_ERRORS, "count" => errors))
                .size(TS.caption)
                .color(ti(look.tokens.error))
                .boxed(),
        );
    }
    strip.boxed()
}

/// A card drawn under a line of the code.
struct Anchored<'a> {
    card: Element<'a, NotebookMsg>,
    /// The 0-based body line it sits under.
    line: usize,
    /// Its left edge from the code's, in pixels.
    left: f32,
    /// The lines it may take below `line`: the code keeps that room.
    room: usize,
}

/// The picker under the cursor while it is open, else the first error's
/// peek under its line.
fn anchored<'a>(look: Look<'a>, tab: &'a NotebookTab, text: &NotebookText) -> Option<Anchored<'a>> {
    if let Some(picker) = &tab.picker {
        let (line, index) = text.cursor();
        let column = text
            .content
            .line(line)
            .and_then(|typed| typed.text.get(..index).map(|before| before.chars().count()))
            .unwrap_or(0);
        let advance = TS.body * MONO_ADVANCE_EM;
        return Some(Anchored {
            card: super::picker::card(look, picker),
            line: text.folds.shown_line(line),
            left: SP.m + column.min(PICKER_MAX_COLUMN) as f32 * advance,
            room: super::picker::CARD_LINES,
        });
    }
    if let Some(open) = &tab.timing.completion {
        let column = text
            .content
            .line(open.line)
            .and_then(|typed| {
                typed
                    .text
                    .get(..open.start)
                    .map(|before| before.chars().count())
            })
            .unwrap_or(0);
        return Some(Anchored {
            card: super::timing::completion_card(look, open),
            line: text.folds.shown_line(open.line),
            left: SP.m + column.min(PICKER_MAX_COLUMN) as f32 * TS.body * MONO_ADVANCE_EM,
            room: super::timing::COMPLETION_LINES,
        });
    }
    let (line, card) = peek(look, tab).or_else(|| timing_peek(look, tab))?;
    Some(Anchored {
        card,
        line: text.folds.shown_line(line),
        left: SP.m,
        room: PEEK_LINES,
    })
}

/// The gutter and the editor, scrolled together, with the anchored card
/// over the code.
fn code<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    text: &'a NotebookText,
) -> Element<'a, NotebookMsg> {
    let (tokens, id) = (look.tokens, look.id);
    let r = resolve(tokens);
    let colours = Colours::of(look);
    let line_px = TS.body * LINE_EM;
    // While a section is folded the editor shows fewer lines than the body
    // has (#3213): every body line below is mapped to the line it shows on.
    let folds = &text.folds;
    let marks: Vec<(usize, Mark)> = marks(look.doc, tab)
        .into_iter()
        .map(|(line, mark)| (folds.shown_line(line), mark))
        .collect();
    let cursor_line = folds.shown_line(text.cursor().0);
    let found_line = tab
        .find
        .as_ref()
        .and_then(|find| find.selected())
        .map(|found| folds.shown_line(found.line));
    let (placeholder, value, selection) = (r.ink4, ti(tokens.text), ti(tokens.selection));
    // Shift+Enter runs the cell under the cursor and Ctrl+Shift+Enter all
    // (#2977): no line break then. Outside a cell Shift+Enter types one
    // (Caner, 2026-11-28).
    let in_cell = tab.cursor_in_cell(look.doc);
    // #3522: while the `#wav…` completion is open its keys are its own.
    let completing = tab.timing.completion.is_some();
    let shown = folds.editor(&text.content);
    let folding = folds.is_folding();
    let editor = text_editor(shown)
        .on_action(move |action| NotebookMsg::TextActed {
            project_id: id,
            action,
        })
        .key_binding(move |press| {
            if crate::app::notebook_cells::keys::editor_skips(&press.key, press.modifiers, in_cell)
                || crate::app::notebook_tab::keys::completion_key(
                    &press.key,
                    press.modifiers,
                    completing,
                )
                .is_some()
            {
                return None;
            }
            text_editor::Binding::from_key_press(press)
                .map(|binding| clipboard_binding(binding, folding, id))
        })
        .font(mono())
        .size(TS.body)
        .line_height(LineHeight::Relative(LINE_EM))
        .padding([0.0, SP.m])
        .wrapping(core_text::Wrapping::None)
        .height(Length::Shrink)
        .style(move |_: &Theme, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder,
            value,
            selection,
        })
        .highlight_with::<NotebookHighlighter>(
            Paints::new(text.highlights.clone(), tab.find.as_ref()).shown(folds.shown_lines()),
            move |paint: Paint, _: &Theme| colours.style(paint),
        );
    let lines = shown.line_count().max(1);
    // The block a badge or Open in notebook landed on, for two seconds.
    let ringed = tab.from_schematic.ring.map(|ring| {
        let first = look.doc.body_line(ring.lines.first);
        let last = look.doc.body_line(ring.lines.last);
        first.zip(last)
    });
    let rung = |line: usize| {
        ringed
            .flatten()
            .is_some_and(|(first, last)| (first..=last).contains(&line))
    };
    let mut wash: Column<Element<'a, NotebookMsg>> = Column::new();
    let mut gutter: Column<Element<'a, NotebookMsg>> = Column::new().padding([0.0, SP.s]);
    for line in 0..lines {
        let body_line = folds.text_line(line);
        let mark = super::fold::worst(&marks, line);
        let band = match mark {
            Some(Mark::Error) => Some(r.err_soft),
            Some(Mark::Warning) => Some(r.warn_soft),
            // The current find match's line and the landing ring take the
            // neutral `selected` fill, never the copper wash (#3245,
            // DECISIONS 2026-11-29).
            None if found_line == Some(line) => Some(r.selected),
            None if rung(body_line) => Some(r.selected),
            None if line == cursor_line => Some(r.raised),
            None => None,
        };
        let hidden = folds
            .section(body_line)
            .filter(|_| folds.is_folded(body_line))
            .map(|span| span.hidden().len());
        wash = wash.push(super::fold::band_row(look, band, hidden, line_px));
        gutter = gutter.push(
            row![
                gutter_row(look, look.doc.file_line(body_line), mark, line_px),
                super::fold::control(look, folds, body_line),
            ]
            .spacing(SP.xs)
            .height(line_px)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    let anchored = anchored(look, tab, text);
    // A card near the last line keeps its room: the code grows under it.
    let base_lines = anchored
        .as_ref()
        .map_or(lines, |card| lines.max(card.line + 1 + card.room));
    let base: Element<'a, NotebookMsg> = if base_lines > lines {
        container(editor)
            .width(Length::Fill)
            .height(Length::Fixed(base_lines as f32 * line_px))
            .boxed()
    } else {
        editor.boxed()
    };
    let mut code = Stack::new()
        .push(base)
        .push_under(wash.boxed())
        .width(Length::Fill);
    if let Some(marks) = squiggles(look, tab, text, line_px) {
        code = code.push(marks);
    }
    if let Some(card) = anchored {
        let at = Padding {
            top: (card.line + 1) as f32 * line_px,
            left: card.left,
            right: SP.m,
            bottom: 0.0,
        };
        code = code.push(
            container(card.card)
                .padding(at)
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed(),
        );
    }
    let mut rows: Column<Element<'a, NotebookMsg>> = Column::new().padding([SP.s, 0.0]);
    if look.doc.header_lines > 0 {
        rows = rows.push(header_row(look, tab, line_px));
    }
    rows = rows.push(
        row![gutter.boxed(), code.boxed()]
            .width(Length::Fill)
            .boxed(),
    );
    let (field, line) = (r.field, ti(tokens.border));
    container(
        scrollable(rows)
            .id(crate::app::notebook_tab::landing::EDITOR_SCROLL_ID)
            .direction(crate::styles::thin_vertical())
            .style(crate::styles::scrollbar_style(tokens))
            .height(Length::Fill),
    )
    .height(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(field)),
        border: Border {
            width: HAIRLINE,
            color: line,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// One gutter row: the mark, then the line number in the file.
fn gutter_row<'a>(
    look: Look<'a>,
    number: u32,
    mark: Option<Mark>,
    line_px: f32,
) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let colour = match mark {
        Some(Mark::Error) => Some(ti(look.tokens.error)),
        Some(Mark::Warning) => Some(ti(look.tokens.warning)),
        None => None,
    };
    let dot = TS.body * MARK_EM;
    let mark = container(Space::new())
        .width(dot)
        .height(dot)
        .style(move |_: &Theme| container::Style {
            background: colour.map(Background::Color),
            border: Border {
                radius: (dot / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let ink = colour.unwrap_or(r.ink4);
    row![
        mark.boxed(),
        text(user(number.to_string()))
            .size(TS.body)
            .line_height(LineHeight::Relative(LINE_EM))
            .font(mono())
            .color(ink)
            .boxed(),
    ]
    .spacing(SP.xs)
    .height(line_px)
    .align_y(Alignment::Center)
    .boxed()
}

/// The header, folded to one line: Signex owns it.
fn header_row<'a>(look: Look<'a>, _tab: &NotebookTab, line_px: f32) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let count = look
        .doc
        .file
        .as_ref()
        .map_or(0, |file| file.header.references.len());
    let folded = t!(look.i18n, ids::NOTEBOOK_TAB_HEADER_LINE, "count" => count);
    row![
        text(user("1"))
            .size(TS.body)
            .font(mono())
            .color(r.ink4)
            .boxed(),
        text(folded)
            .size(TS.body)
            .font(mono())
            .color(r.ink3)
            .boxed(),
    ]
    .spacing(SP.m)
    .padding([0.0, SP.s])
    .height(line_px)
    .align_y(Alignment::Center)
    .boxed()
}

/// The first error of the notebook file with its hints, and Go to error,
/// with the 0-based body line it is drawn under.
fn peek<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Option<(usize, Element<'a, NotebookMsg>)> {
    let first = main_problems(tab).find(|d| d.severity == DiagnosticSeverity::Error)?;
    let line = look.doc.body_line(first.line)?;
    let mut lines: Column<Element<'a, NotebookMsg>> = column![
        text(user(first.message.clone()))
            .size(TS.body)
            .color(ti(look.tokens.error))
            .boxed()
    ]
    .spacing(SP.xs);
    for hint in &first.hints {
        lines = lines.push(text(user(hint.clone())).size(TS.caption).boxed());
    }
    let go = button(text(look.t(ids::NOTEBOOK_TAB_GO_TO_ERROR)).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::outline_button(look.tokens))
        .on_press(NotebookMsg::LinePicked {
            project_id: look.id,
            line: first.line,
        });
    let (fill, ink) = crate::styles::pill_colors(look.tokens, crate::styles::PillTone::Err);
    let card = container(row![lines.width(Length::Fill).boxed(), go.boxed()].spacing(SP.s))
        .padding([SP.s, SP.m])
        .width(Length::Fill.max(TS.body * PEEK_EMS))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            text_color: Some(ink),
            border: Border {
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed();
    Some((line, card))
}

/// The peek of the first timing note of the notebook file (#3522), a
/// source that does not read before a block that is not drawn, with the
/// 0-based body line it is drawn under.
fn timing_peek<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
) -> Option<(usize, Element<'a, NotebookMsg>)> {
    let note = super::timing::main_notes(tab)
        .find(|note| note.is_error())
        .or_else(|| super::timing::main_notes(tab).next())?;
    let line = look.doc.body_line(note.line)?;
    Some((line, super::timing::note_peek(look, note)))
}

/// The wavy underline under the column of each timing block that does not
/// read (#3522), over the code; `None` when there is none.
fn squiggles<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    text: &NotebookText,
    line_px: f32,
) -> Option<Element<'a, NotebookMsg>> {
    let advance = TS.body * MONO_ADVANCE_EM;
    let marks: Vec<Element<'a, NotebookMsg>> = super::timing::main_notes(tab)
        .filter(|note| note.is_error())
        .filter_map(|note| {
            let line = text.folds.shown_line(look.doc.body_line(note.line)?);
            let top = (line + 1) as f32 * line_px;
            let left = SP.m + note.column.saturating_sub(1) as f32 * advance;
            Some(super::timing::squiggle_at(look, top, left, advance))
        })
        .collect();
    (!marks.is_empty()).then(|| Stack::with_children(marks).boxed())
}

/// The Problems strip: every problem of the newest compile with its
/// `line:column`; a row moves the cursor there.
fn problems<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let all: Vec<&Diagnostic> = tab
        .compile
        .last
        .iter()
        .flat_map(|outcome| outcome.status.problems.iter())
        .collect();
    let mut title = row![
        text(look.t(ids::NOTEBOOK_TAB_PROBLEMS))
            .size(TS.section)
            .color(r.ink3)
            .boxed()
    ]
    .spacing(SP.s);
    if tab.compile.failed()
        && let Some(good) = &tab.compile.last_good
    {
        let at = t!(look.i18n, ids::NOTEBOOK_TAB_LAST_GOOD, "time" => good.finished_at.as_str());
        title = title.push(text(at).size(TS.caption).color(r.ink3).boxed());
    }
    let mut strip: Column<Element<'a, NotebookMsg>> = column![title.boxed()].spacing(SP.xs);
    // #3522: the timing blocks' problems follow the compile's own.
    let rows: Vec<Element<'a, NotebookMsg>> = all
        .iter()
        .map(|problem| problem_row(look, problem))
        .chain(super::timing::all_notes(tab).map(|note| super::timing::note_row(look, note)))
        .collect();
    let count = rows.len();
    if count == 0 {
        strip = strip.push(
            text(look.t(ids::NOTEBOOK_TAB_NO_PROBLEMS))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    for line in rows.into_iter().take(PROBLEM_ROWS) {
        strip = strip.push(line);
    }
    if count > PROBLEM_ROWS {
        let more = t!(look.i18n, ids::NOTEBOOK_TAB_PROBLEMS_MORE, "count" => count - PROBLEM_ROWS);
        strip = strip.push(text(more).size(TS.caption).color(r.ink3).boxed());
    }
    strip.boxed()
}

fn problem_row<'a>(look: Look<'a>, problem: &Diagnostic) -> Element<'a, NotebookMsg> {
    let ink = match problem.severity {
        DiagnosticSeverity::Error => ti(look.tokens.error),
        DiagnosticSeverity::Warning => ti(look.tokens.warning),
    };
    let at = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_PROBLEM_AT,
        "file" => problem.file.as_str(),
        "line" => problem.line,
        "column" => problem.column
    );
    let face = row![
        text(at).size(TS.caption).font(mono()).color(ink).boxed(),
        text(user(problem.message.clone())).size(TS.caption).boxed(),
    ]
    .spacing(SP.s);
    let in_main = problem.file == MAIN_FILE && problem.line > 0;
    button(face)
        .padding([0.0, SP.xs])
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(in_main.then_some(NotebookMsg::LinePicked {
            project_id: look.id,
            line: problem.line,
        }))
        .boxed()
}

/// The Typst colours and the find bar's, from the theme.
#[derive(Clone, Copy)]
struct Colours {
    heading: Color,
    function: Color,
    reference: Color,
    string: Color,
    number: Color,
    math: Color,
    label: Color,
    comment: Color,
    keyword: Color,
    found: Color,
    current: Color,
}

impl Colours {
    fn of(look: Look<'_>) -> Self {
        let r = resolve(look.tokens);
        Colours {
            heading: ti(look.tokens.text),
            function: r.accent_text,
            reference: r.accent_text,
            string: ti(look.tokens.success),
            number: r.info,
            math: ti(look.tokens.warning),
            label: r.info,
            comment: r.ink4,
            keyword: r.accent_text,
            found: ti(look.tokens.accent),
            // On the `selected` band of its line (#3245).
            current: r.selected_ink,
        }
    }

    fn style(self, paint: Paint) -> highlighter::Style {
        let token = match paint {
            Paint::Typst(token) => token,
            Paint::Found => return plain(self.found),
            Paint::Current => return plain(self.current),
        };
        let (color, font) = match token {
            Token::Heading => (self.heading, None),
            Token::Function => (self.function, None),
            Token::Reference => (self.reference, None),
            Token::String | Token::Raw => (self.string, None),
            Token::Number => (self.number, None),
            Token::Math => (self.math, None),
            Token::Label => (self.label, None),
            Token::Comment => (self.comment, Some(iced::font::Style::Italic)),
            Token::Keyword => (self.keyword, None),
            Token::Emphasis => (self.heading, Some(iced::font::Style::Italic)),
        };
        highlighter::Style {
            color: Some(color),
            style: font,
        }
    }
}

fn plain(color: Color) -> highlighter::Style {
    highlighter::Style {
        color: Some(color),
        style: None,
    }
}

pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}
