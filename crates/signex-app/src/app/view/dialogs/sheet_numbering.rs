//! The Number Schematic Sheets dialog (#2247, Graphite #78): the project's
//! pages in hierarchy order, each with a number field, an error banner over
//! clashes and high numbers with Auto-number as the fix, a warning line for
//! a gap, and Apply.
//! Draft and rules: `app/sheet_numbering/`.

use iced::widget::{Column, Row, Space, column, container, scrollable, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_net::NumberingIssue;
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, text_input};

use super::sizes;
use crate::app::sheet_numbering::{
    NumberedRow, NumberingProblem, SheetNumberingMsg, SheetNumberingState,
};
use crate::app::{Message, Signex};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{PillTone, Radii, Spacing, TypeScale, ti, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width of the Number column.
const NUMBER_W: f32 = TS.body * 8.0;
/// Width of the number field inside it: about four digits.
const FIELD_W: f32 = TS.body * 13.0 / 3.0;
/// Width of the File column.
const FILE_W: f32 = TS.body * 50.0 / 3.0;
/// Side of a banner or button glyph.
const GLYPH: f32 = TS.body * 7.0 / 6.0;

const ERR_GLYPH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="5.6" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M7 4v3.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="7" cy="10" r="0.8" fill="currentColor"/></svg>"#;
const WAND_GLYPH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M2.5 11.5l6.5-6.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><path d="M9.5 1.8v1.8M8.6 2.7h1.8M11.8 4.6v1.6M11 5.4h1.6" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/></svg>"#;

fn sn(msg: SheetNumberingMsg) -> Message {
    Message::from(msg)
}

fn s(i18n: &I18n, id: signex_i18n::MessageId) -> String {
    t!(i18n, id).into_string()
}

/// A monochrome glyph tinted `ink`.
fn glyph<'a>(bytes: &'static [u8], ink: Color) -> Element<'a, Message> {
    svg(svg::Handle::from_memory(bytes))
        .width(GLYPH)
        .height(GLYPH)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        })
        .boxed()
}

/// The Auto-number button: the footer's, and the banner's fix (`small`).
fn auto_number_button<'a>(
    state: &SheetNumberingState,
    i18n: &I18n,
    tokens: &ThemeTokens,
    small: bool,
) -> Element<'a, Message> {
    let ink = ti(tokens.text);
    let pad = if small { [SP.xs, SP.m] } else { [SP.m, SP.l] };
    let label = Row::<Element<'a, Message>>::new()
        .push(glyph(WAND_GLYPH, ink))
        .push(
            text(t!(i18n, ids::DIALOG_SHEET_NUMBERING_AUTO))
                .size(TS.label)
                .boxed(),
        )
        .spacing(SP.s)
        .align_y(Alignment::Center);
    signex_widgets::button(label)
        .padding(pad)
        .on_press_maybe(
            (!state.rows().is_empty() && !state.checking)
                .then(|| sn(SheetNumberingMsg::AutoNumberRequested)),
        )
        .style(crate::styles::outline_button(tokens))
        .boxed()
}

impl Signex {
    pub(in crate::app::view) fn view_sheet_numbering_dialog(&self) -> Element<'_, Message> {
        self.wrap_centred_dialog(self.view_sheet_numbering_card(), sizes::SHEET_NUMBERING)
    }

    fn view_sheet_numbering_card(&self) -> Element<'_, Message> {
        let Some(state) = self.ui_state.sheet_numbering.as_ref() else {
            return container(Space::new()).boxed();
        };
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let cancel = Some(sn(SheetNumberingMsg::CancelRequested));
        let subtitle = state.read.as_ref().map(|read| {
            t!(
                i18n,
                ids::DIALOG_SHEET_NUMBERING_SUBTITLE,
                "count" => read.rows.len(),
                "project" => state.project_name.as_str()
            )
            .into_string()
        });
        let header = super::header::graphite_header_closing(
            s(i18n, ids::DIALOG_SHEET_NUMBERING_TITLE),
            subtitle,
            None,
            cancel.clone(),
            super::header::DIALOG_HEADER_H,
            tokens,
        );
        let body = container(body(state, i18n, tokens))
            .padding([SP.xl, SP.xl + SP.m])
            .height(Length::Fill);
        // Mockup row 78: Auto-number at the left, then Cancel and Apply.
        let footer = crate::kit::dialog_footer_with(
            tokens,
            vec![
                FooterAction {
                    kind: FooterKind::Cancel,
                    label: t!(i18n, ids::DIALOG_SHEET_NUMBERING_CANCEL).into(),
                    on_press: cancel,
                    icon: None,
                },
                FooterAction {
                    kind: FooterKind::Primary,
                    label: t!(i18n, ids::DIALOG_SHEET_NUMBERING_APPLY).into(),
                    on_press: state
                        .can_apply()
                        .then(|| sn(SheetNumberingMsg::ApplyRequested)),
                    icon: None,
                },
            ],
            Some(auto_number_button(state, i18n, tokens, false)),
            None,
        );
        container(column![header, body, footer].width(Length::Fixed(
            super::widgets::modal_card_width(self.ui_state.window_size, sizes::SHEET_NUMBERING.0),
        )))
        .height(Length::Fixed(sizes::SHEET_NUMBERING.1))
        .style(crate::styles::modal_card(tokens))
        .clip(true)
        .boxed()
    }
}

/// The intro, then the table (or why there is none), then the error banner
/// and why Apply refused.
fn body<'a>(
    state: &'a SheetNumberingState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let muted = tokens::muted_text(tokens);
    let mut col: Column<Element<'a, Message>> = Column::new().spacing(SP.m + SP.xs);
    col = col.push(
        text(t!(i18n, ids::DIALOG_SHEET_NUMBERING_INTRO))
            .size(TS.body)
            .color(muted)
            .boxed(),
    );
    let status = match (&state.read, &state.error) {
        (None, Some(problem)) => Some(problem_text(problem, i18n)),
        (None, None) => Some(t!(i18n, ids::DIALOG_SHEET_NUMBERING_READING)),
        (Some(read), _) if read.rows.is_empty() => {
            Some(t!(i18n, ids::DIALOG_SHEET_NUMBERING_NO_PAGES))
        }
        (Some(_), _) => None,
    };
    if let Some(line) = status {
        return col
            .push(text(line).size(TS.body).color(ti(tokens.text)).boxed())
            .boxed();
    }
    col = col.push(table(state.numbered_rows(), i18n, tokens));
    let lines = banner_lines(state, i18n);
    let gaps = warning_lines(state, i18n);
    if lines.is_empty() {
        // A gap alone only warns: a warning line that holds nothing back.
        for line in gaps {
            col = col.push(text(line).size(TS.body).color(ti(tokens.warning)).boxed());
        }
    } else {
        // Mockup row 78: under a banner the gap is part of its sentence.
        col = col.push(error_banner(state, with_gaps(lines, gaps), i18n, tokens));
    }
    if let Some(problem) = state.error.as_ref() {
        col = col.push(
            text(problem_text(problem, i18n))
                .size(TS.body)
                .color(tokens::danger(tokens))
                .boxed(),
        );
    }
    col.height(Length::Fill).boxed()
}

/// Why the read failed or Apply refused, in the dialog's language.
fn problem_text(problem: &NumberingProblem, i18n: &I18n) -> Localized {
    let path = |path: &std::path::Path| path.display().to_string();
    match problem {
        NumberingProblem::RootUnreadable(root) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_ROOT_UNREADABLE,
            "path" => path(root)
        ),
        NumberingProblem::ReadFailed(why) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_READ_FAILED,
            "why" => why.as_str()
        ),
        NumberingProblem::Stale => t!(i18n, ids::DIALOG_SHEET_NUMBERING_ERR_STALE),
        NumberingProblem::Busy(sheet) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_BUSY,
            "path" => path(sheet)
        ),
        NumberingProblem::ReadOnly(sheet) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_READ_ONLY,
            "path" => path(sheet)
        ),
        NumberingProblem::NotLoaded(sheet) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_NOT_LOADED,
            "path" => path(sheet)
        ),
        NumberingProblem::NotChanged(sheet) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_NOT_CHANGED,
            "path" => path(sheet)
        ),
        NumberingProblem::DiskChanged(sheet) => t!(
            i18n,
            ids::DIALOG_SHEET_NUMBERING_ERR_DISK_CHANGED,
            "path" => path(sheet)
        ),
    }
}

/// What holds Apply back: a typed number that is not a sheet number, then
/// the clashes and numbers above the page count.
fn banner_lines(state: &SheetNumberingState, i18n: &I18n) -> Vec<Localized> {
    let mut lines = Vec::new();
    if state.has_invalid() {
        lines.push(t!(i18n, ids::DIALOG_SHEET_NUMBERING_INVALID));
    }
    let rows = state.rows();
    for issue in state.blocking_issues() {
        lines.push(match issue {
            NumberingIssue::Clash { number, .. } => {
                t!(i18n, ids::DIALOG_SHEET_NUMBERING_CLASH, "number" => number)
            }
            NumberingIssue::OutOfRange { page, number } => t!(
                i18n,
                ids::DIALOG_SHEET_NUMBERING_OUT_OF_RANGE,
                "page" => rows.get(page).map_or("", |r| r.name.as_str()),
                "number" => number,
                "count" => rows.len()
            ),
            // `blocking_issues` leaves these out: typed numbers are checked
            // by `has_invalid` above, and a gap is a warning.
            NumberingIssue::InvalidOverride { .. } | NumberingIssue::Gap { .. } => continue,
        });
    }
    lines
}

/// The banner's lines with the gap lines after them (mockup row 78: "More
/// than one page is numbered 3. No page is numbered 4.").
fn with_gaps(mut lines: Vec<Localized>, gaps: Vec<Localized>) -> Vec<Localized> {
    lines.extend(gaps);
    lines
}

/// What only warns: the numbers no page prints.
fn warning_lines(state: &SheetNumberingState, i18n: &I18n) -> Vec<Localized> {
    state
        .warnings()
        .into_iter()
        .filter_map(|issue| match issue {
            NumberingIssue::Gap { missing } => {
                let list: Vec<String> = missing.iter().map(usize::to_string).collect();
                Some(t!(
                    i18n,
                    ids::DIALOG_SHEET_NUMBERING_GAP,
                    "numbers" => list.join(", ")
                ))
            }
            _ => None,
        })
        .collect()
}

/// The err-soft banner: the error glyph, the lines, and Auto-number as the
/// fix.
fn error_banner<'a>(
    state: &SheetNumberingState,
    lines: Vec<Localized>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let (fill, danger, ink) = (r.err_soft, tokens::danger(tokens), ti(tokens.text));
    // One paragraph: the clashes and the gap read as one sentence run.
    let words = lines
        .into_iter()
        .map(Localized::into_string)
        .collect::<Vec<_>>()
        .join(" ");
    let grow: Column<Element<'a, Message>> = Column::new()
        .width(Length::Fill)
        .push(text(UserText::new(words)).size(TS.body).color(ink).boxed());
    let bar = Row::<Element<'a, Message>>::new()
        .push(glyph(ERR_GLYPH, danger))
        .push(grow.boxed())
        .push(auto_number_button(state, i18n, tokens, true))
        .spacing(SP.m)
        .align_y(Alignment::Center);
    container(bar)
        .padding([SP.m, SP.m + SP.xs])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The page table: a sunken header, then one ruled row per page. A row whose
/// number clashes takes the err-soft fill.
fn table<'a>(
    rows: Vec<NumberedRow<'a>>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let heading = |id, width: Length, right: bool| -> Element<'a, Message> {
        let cell = container(text(t!(i18n, id)).size(TS.caption).color(r.ink4)).width(width);
        if right {
            cell.align_right(width).boxed()
        } else {
            cell.boxed()
        }
    };
    let head = Row::<Element<'a, Message>>::new()
        .push(heading(
            ids::DIALOG_SHEET_NUMBERING_COL_SHEET,
            Length::Fill,
            false,
        ))
        .push(heading(
            ids::DIALOG_SHEET_NUMBERING_COL_FILE,
            Length::Fixed(FILE_W),
            false,
        ))
        .push(heading(
            ids::DIALOG_SHEET_NUMBERING_COL_NUMBER,
            Length::Fixed(NUMBER_W),
            true,
        ))
        .spacing(SP.m);
    let sunken = r.sunken;
    let rule_color = r.line_soft;
    let rule = move || -> Element<'a, Message> {
        container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(rule_color)),
                ..container::Style::default()
            })
            .boxed()
    };
    let bad_fill = r.err_soft;
    let mut list: Column<Element<'a, Message>> = Column::new().width(Length::Fill);
    for (index, numbered) in rows.into_iter().enumerate() {
        let fill = numbered.clash.then_some(bad_fill);
        list = list.push(rule());
        list = list.push(ruled_row(index, numbered, fill, i18n, tokens));
    }
    let head = container(head)
        .padding([SP.s, SP.m])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(sunken)),
            ..container::Style::default()
        });
    container(column![
        head,
        scrollable(list)
            .height(Length::Fill)
            .style(crate::styles::scrollbar_style(tokens))
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .clip(true)
    .style(crate::styles::card(tokens))
    .boxed()
}

/// A page row at the mockup's 26 px, on `fill` when it clashes.
fn ruled_row<'a>(
    index: usize,
    numbered: NumberedRow<'a>,
    fill: Option<Color>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    container(page_row(index, numbered, i18n, tokens))
        .padding(iced::Padding::ZERO.left(SP.m).right(SP.m))
        .width(Length::Fill)
        .height(Length::Fixed(crate::kit::metrics::FIELD_HEIGHT))
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_: &Theme| container::Style {
            background: fill.map(Background::Color),
            ..container::Style::default()
        })
        .boxed()
}

/// One page: its name indented by depth (a top-level page with its pill),
/// its file, and its number field. An automatic number is faint; a typed one
/// is full ink; a clashing, high or unreadable one is red.
fn page_row<'a>(
    index: usize,
    numbered: NumberedRow<'a>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let ink = ti(tokens.text);
    let danger = tokens::danger(tokens);
    let top_level = numbered.row.placement.is_none();
    let mut name = Row::<Element<'a, Message>>::new()
        .push(
            Space::new()
                .width(Length::Fixed(SP.l * numbered.row.depth as f32))
                .boxed(),
        )
        .push(
            text(UserText::new(numbered.row.name.clone()))
                .size(TS.body)
                .color(ink)
                .boxed(),
        )
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    if top_level {
        name = name.push(
            container(
                text(t!(i18n, ids::DIALOG_SHEET_NUMBERING_TOP_LEVEL))
                    .size(TS.caption)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([0.0, SP.s])
            .style(crate::styles::pill(tokens, PillTone::Neutral))
            .boxed(),
        );
    }
    let file = text(UserText::new(numbered.row.sheet.clone()))
        .size(TS.body)
        .color(r.ink3)
        .font(super::graphite::mono())
        .width(FILE_W)
        .boxed();
    let wrong = is_wrong(&numbered);
    let value = number_ink(&numbered, tokens);
    let field: Element<'a, Message> = if top_level {
        let frame = crate::styles::field(tokens, false);
        container(
            text(UserText::new(numbered.row.number.to_string()))
                .size(TS.body)
                .color(value)
                .font(super::graphite::mono()),
        )
        .padding([SP.xs, SP.s])
        .width(FIELD_W)
        // A clashing top-level number is red like any other (mockup row 78).
        .style(move |theme: &Theme| {
            let mut style = frame(theme);
            if wrong {
                style.border.color = danger;
            }
            style
        })
        .boxed()
    } else {
        text_input(
            t!(i18n, ids::DIALOG_SHEET_NUMBERING_COL_NUMBER),
            numbered.draft,
        )
        .style(move |theme: &Theme, status| {
            let mut style = crate::panels::form_look::text_input_style(theme, status);
            style.value = value;
            if wrong {
                style.border.color = danger;
            }
            style
        })
        .on_input(move |text| sn(SheetNumberingMsg::NumberEdited { row: index, text }))
        .font(super::graphite::mono())
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .width(FIELD_W)
        .boxed()
    };
    let number = container(field)
        .width(Length::Fixed(NUMBER_W))
        .align_right(Length::Fixed(NUMBER_W));
    Row::<Element<'a, Message>>::new()
        .push(name.boxed())
        .push(file)
        .push(number.boxed())
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .boxed()
}

/// Whether the row's number clashes, is above the page count or is not a
/// number: its field is red.
fn is_wrong(numbered: &NumberedRow<'_>) -> bool {
    numbered.clash || numbered.invalid || numbered.out_of_range
}

/// The ink of the row's number: red when wrong, faint when it follows the
/// hierarchy (the automatic value), full ink when typed (mockup row 78).
fn number_ink(numbered: &NumberedRow<'_>, tokens: &ThemeTokens) -> Color {
    if is_wrong(numbered) {
        tokens::danger(tokens)
    } else if numbered.automatic {
        tokens::resolve(tokens).ink4
    } else {
        ti(tokens.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mockup row 78: the page rows are 26 px, as the field row, in both
    /// themes, and a clashing row keeps that height.
    #[test]
    fn a_page_row_is_26_px_tall() {
        use crate::layout_probe::root_size;
        for id in [
            signex_types::theme::ThemeId::GraphiteLight,
            signex_types::theme::ThemeId::GraphiteDark,
        ] {
            let en = I18n::en_us();
            let tokens = signex_types::theme::theme_tokens(id);
            let mut state = crate::app::sheet_numbering::tests::shown();
            state.edit(1, "1".into());
            for (index, numbered) in state.numbered_rows().into_iter().enumerate() {
                let fill = numbered.clash.then_some(tokens::resolve(&tokens).err_soft);
                let size = root_size(
                    ruled_row(index, numbered, fill, &en, &tokens),
                    iced::Size::new(TS.body * 60.0, 200.0),
                );
                assert!((size.height - 26.0).abs() < 0.5, "{id:?} row {index}: {size:?}");
            }
        }
    }

    /// Mockup row 78: under the error banner the gap joins its sentence.
    #[test]
    fn a_gap_joins_the_banner_sentence_when_a_banner_shows() {
        let en = I18n::en_us();
        let mut state = crate::app::sheet_numbering::tests::shown();
        state.edit(1, "1".into());
        state.edit(2, "2".into());
        let lines = with_gaps(banner_lines(&state, &en), warning_lines(&state, &en));
        let plain: Vec<String> = lines
            .iter()
            .map(|l| l.to_string().replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
        assert_eq!(
            plain,
            [
                "More than one page is numbered 1.".to_owned(),
                "No page is numbered 3.".to_owned()
            ]
        );
    }

    /// Without a clash a gap stays its own line: the model still keeps it
    /// out of the blocking lines.
    #[test]
    fn a_gap_is_not_a_blocking_line() {
        let en = I18n::en_us();
        let mut state = crate::app::sheet_numbering::tests::shown();
        state.edit(1, "1".into());
        state.edit(2, "2".into());
        let shown = |lines: Vec<Localized>| -> Vec<String> {
            lines.iter().map(ToString::to_string).collect()
        };
        let clash = t!(en, ids::DIALOG_SHEET_NUMBERING_CLASH, "number" => 1usize);
        assert_eq!(shown(banner_lines(&state, &en)), [clash.to_string()]);
        let warnings = shown(warning_lines(&state, &en));
        let plain: Vec<String> = warnings
            .iter()
            .map(|line| line.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
        assert_eq!(plain, ["No page is numbered 3."]);
    }

    fn graphite_light() -> ThemeTokens {
        signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight)
    }

    /// Mockup row 78: a number that follows the hierarchy is faint, a typed
    /// one is full ink. With 3 and 2 typed on the placed pages nothing
    /// clashes; the top level keeps its automatic 1.
    #[test]
    fn an_automatic_number_is_faint_and_a_typed_one_full_ink() {
        let tokens = graphite_light();
        let mut state = crate::app::sheet_numbering::tests::shown();
        state.edit(1, "3".into());
        state.edit(2, "2".into());
        let rows = state.numbered_rows();
        let (faint, full) = (tokens::resolve(&tokens).ink4, ti(tokens.text));
        assert_ne!(faint, full);
        assert!(rows[0].automatic && !is_wrong(&rows[0]));
        assert_eq!(number_ink(&rows[0], &tokens), faint);
        assert!(!rows[1].automatic && !is_wrong(&rows[1]));
        assert_eq!(number_ink(&rows[1], &tokens), full);
        assert_eq!(number_ink(&rows[2], &tokens), full);
    }

    /// Mockup row 78: when the top-level page's number clashes, its read-only
    /// field is framed in red, like the clashing typed one.
    #[test]
    fn a_clashing_top_level_number_has_a_red_field() {
        use crate::layout_probe::{draw_pixels, find, lay_out_texts};
        let en = I18n::en_us();
        let tokens = graphite_light();
        let mut state = crate::app::sheet_numbering::tests::shown();
        state.edit(1, "1".into());
        let root = || {
            state
                .numbered_rows()
                .into_iter()
                .next()
                .expect("the top level")
        };
        assert!(root().clash);
        let window = iced::Size::new(TS.body * 60.0, TS.body * 4.0);
        let texts = lay_out_texts(page_row(0, root(), &en, &tokens), window);
        let pixels = draw_pixels(page_row(0, root(), &en, &tokens), window);
        let number = find(&texts, "1").bounds;
        let danger = tokens::danger(&tokens).into_rgba8();
        let edge = number.x - SP.s;
        let y = number.center_y() as usize;
        let red = (edge as usize - 2..=edge as usize + 2).any(|x| {
            let i = (y * window.width as usize + x) * 4;
            (0..3).all(|c| pixels[i + c].abs_diff(danger[c]) <= 48)
        });
        assert!(red, "no red frame left of the top-level number");
    }
}
