//! The code editor's fold per section (#3213, mockup row 195): a fold
//! control beside a heading's line number, and on a folded heading's line
//! the count of the lines it hides. Pure: reads the tab's `Folding`.

use iced::widget::{Space, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use super::editor::Mark;
use super::{Look, SP, TS};
use crate::app::notebook_tab::NotebookMsg;
use crate::app::notebook_tab::fold::Folding;
use crate::styles::HAIRLINE;
use crate::styles::tokens::resolve;

/// The worst mark of shown line `line`: a folded heading carries the marks
/// of the lines it hides.
pub(super) fn worst(marks: &[(usize, Mark)], line: usize) -> Option<Mark> {
    let on_line = || marks.iter().filter(move |(held, _)| *held == line);
    if on_line().any(|(_, mark)| *mark == Mark::Error) {
        return Some(Mark::Error);
    }
    on_line().next().map(|(_, mark)| *mark)
}

/// The fold control of body line `line`: a chevron on a heading whose
/// section has a line to hide, else room of the same width.
pub(super) fn control<'a>(
    look: Look<'a>,
    folds: &Folding,
    line: usize,
) -> Element<'a, NotebookMsg> {
    let side = signex_widgets::chevron::side(TS.caption);
    if folds.section(line).is_none() {
        return Space::new().width(side).boxed();
    }
    let folded = folds.is_folded(line);
    let ink = resolve(look.tokens).ink4;
    let tip = if folded {
        ids::NOTEBOOK_TAB_UNFOLD_SECTION
    } else {
        ids::NOTEBOOK_TAB_FOLD_SECTION
    };
    signex_widgets::tooltip(
        button(signex_widgets::chevron::chevron(!folded, TS.caption, ink))
            .padding(0.0)
            .on_press(NotebookMsg::SectionFoldToggled {
                project_id: look.id,
                heading: line,
            })
            .style(crate::styles::ghost_button(look.tokens)),
        text(look.t(tip)).size(TS.caption),
        iced::widget::tooltip::Position::Right,
    )
    .boxed()
}

/// One line of the band under the code: the fill `band`, and on a folded
/// heading the count of the lines it hides at its right end.
pub(super) fn band_row<'a>(
    look: Look<'a>,
    band: Option<Color>,
    hidden: Option<usize>,
    line_px: f32,
) -> Element<'a, NotebookMsg> {
    let mut line = row![Space::new().width(Length::Fill).boxed()]
        .height(line_px)
        .padding([0.0, SP.m])
        .align_y(Alignment::Center);
    if let Some(count) = hidden {
        line = line.push(pill(look, count));
    }
    container(line)
        .width(Length::Fill)
        .height(line_px)
        .style(move |_: &Theme| container::Style {
            background: band.map(Background::Color),
            ..container::Style::default()
        })
        .boxed()
}

/// `12 lines folded`, drawn as the folded header's placeholder is.
fn pill<'a>(look: Look<'a>, count: usize) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let (fill, edge) = (r.sunken, r.line_soft);
    container(
        text(t!(look.i18n, ids::NOTEBOOK_TAB_FOLDED_LINES, "count" => count))
            .size(TS.caption)
            .color(r.ink4),
    )
    .padding([0.0, SP.xs])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: 4.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}
