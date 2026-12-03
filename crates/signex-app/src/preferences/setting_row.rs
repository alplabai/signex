//! The page grid every Preferences page is drawn on (mockup row 143): the page
//! padding, the heading with its intro, the section header, and the setting
//! row with the label and help on the left and the control in a fixed column
//! on the right. Sizes follow the Graphite mock at the default 12 px base.

use std::sync::LazyLock;

use iced::widget::{Column, Space, column, container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Theme};
use iced::{Widget as _, font};
use signex_i18n::Localized;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, rich_text, span, text};

use super::PrefMsg;
use crate::styles::{self, PillTone, Radii, Spacing, TypeScale, chrome_px, ti, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// A length the mock gives in px at the default 12 px base.
const fn px(at_default_base: f32) -> f32 {
    chrome_px(at_default_base * 11.0 / 12.0)
}

/// Width of the control column of a setting row (232 px).
pub(in crate::preferences) const CONTROL_COLUMN_W: f32 = px(232.0);
/// Width of the control column of a wide setting row (the mock's
/// `.srow.wide`, 300 px), for a control whose value is a phrase.
pub(in crate::preferences) const CONTROL_COLUMN_WIDE_W: f32 = px(300.0);
/// Page padding: 18 px on top, 24 px at the sides and the bottom.
pub(in crate::preferences) const PAGE_PAD_TOP: f32 = px(18.0);
pub(in crate::preferences) const PAGE_PAD: f32 = px(24.0);
/// Gap between the label column and the control column.
const ROW_GAP: f32 = px(24.0);
/// Vertical padding of a setting row.
const ROW_PAD_Y: f32 = px(10.0);
/// Space above a section header and under its label.
const SECTION_TOP: f32 = px(20.0);
const SECTION_PAD_BOTTOM: f32 = px(6.0);
/// Height of a small button (`.btn.sm`).
const SMALL_BUTTON_H: f32 = px(22.0);
/// Side of a status glyph in a row error or a banner.
const GLYPH: f32 = px(14.0);
/// The CSS `ch`, in em: the advance of a digit, which the mock's line caps use.
const CH_EM: f32 = 0.55;
/// Line caps of the intro (72ch) and of a row's help (66ch).
const INTRO_MAX_W: f32 = 72.0 * CH_EM * TS.body;
const HELP_MAX_W: f32 = 66.0 * CH_EM * TS.caption;

/// Weight 700 of the default UI family, the weight of a bold run in help.
fn bold() -> Font {
    Font {
        weight: font::Weight::Bold,
        ..signex_widgets::ui_font::regular()
    }
}

/// Weight 600 of the default UI family.
pub(in crate::preferences) fn semibold() -> Font {
    Font {
        weight: font::Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    }
}

/// Weight 500 of the default UI family.
pub(in crate::preferences) fn medium() -> Font {
    Font {
        weight: font::Weight::Medium,
        ..signex_widgets::ui_font::regular()
    }
}

/// A full-width 1 px `line_soft` rule.
pub(in crate::preferences) fn hairline<'a>(t: &ThemeTokens) -> Element<'a, PrefMsg> {
    let line = tokens::resolve(t).line_soft;
    container(Space::new())
        .width(Length::Fill)
        .height(1)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        })
        .boxed()
}

/// A whole page: `items` stacked inside the page padding.
pub(in crate::preferences) fn page<'a>(items: Vec<Element<'a, PrefMsg>>) -> Element<'a, PrefMsg> {
    container(Column::with_children(items).width(Length::Fill))
        .padding(Padding {
            top: PAGE_PAD_TOP,
            right: PAGE_PAD,
            bottom: PAGE_PAD,
            left: PAGE_PAD,
        })
        .width(Length::Fill)
        .boxed()
}

/// The page heading (heading size, weight 600) and the muted intro under it.
pub(in crate::preferences) fn page_heading<'a>(
    title: Localized,
    intro: Localized,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let ink3 = tokens::resolve(t).ink3;
    column![
        text(title)
            .size(TS.heading)
            .font(semibold())
            .color(ti(t.text)),
        container(text(intro).size(TS.body).color(ink3)).width(Length::Fit.max(INTRO_MAX_W)),
    ]
    .spacing(SP.xs)
    .padding(Padding {
        bottom: SP.s,
        ..Padding::ZERO
    })
    .width(Length::Fill)
    .boxed()
}

/// A section header: the label in capitals (a catalog message written in
/// capitals, the catalog's rule for caps labels), an optional control at the
/// right. The hairline under it is drawn by the first row below it.
pub(in crate::preferences) fn section_header<'a>(
    title: Localized,
    trailing: Option<Element<'a, PrefMsg>>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let mut line = row![
        text(title)
            .size(TS.section)
            .font(medium())
            .style(styles::section_label(t))
            .width(Length::Fill)
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    if let Some(trailing) = trailing {
        line = line.push(trailing);
    }
    // The rule is drawn over the first pixel row below the header, where a
    // row's own top rule lands too: one rule whether a row or other content
    // follows.
    column![
        container(line).padding(Padding {
            top: SECTION_TOP,
            bottom: SECTION_PAD_BOTTOM,
            ..Padding::ZERO
        }),
        overlay_rule(t),
    ]
    .width(Length::Fill)
    .boxed()
}

/// A 1 px rule that takes no height: it is drawn over the first pixel row
/// of what follows (negative bottom padding cancels its height).
fn overlay_rule<'a>(t: &ThemeTokens) -> Element<'a, PrefMsg> {
    container(hairline(t))
        .padding(Padding {
            bottom: -1.0,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .boxed()
}

/// One setting: what [`setting_row`] draws.
pub(in crate::preferences) struct SettingRow<'a> {
    /// The setting's name.
    pub label: Localized,
    /// Pills after the name (Restart, Experimental, ...).
    pub pills: Vec<Element<'a, PrefMsg>>,
    /// What the setting does, under the name.
    pub help: Option<Element<'a, PrefMsg>>,
    /// The control, right-aligned in the control column.
    pub control: Element<'a, PrefMsg>,
    /// Why the drafted value is refused; tints the row and shows under the help.
    pub error: Option<Localized>,
}

/// A setting row: the name (label size, weight 500) with its pills, the help
/// under it, the control in the [`CONTROL_COLUMN_W`] column. A hairline is
/// drawn over the row's first pixel row, so the last row of a section has none
/// under it (the mock's `.srow:last-child`) and it lands on a section header's
/// rule when it follows one.
/// An error tints the row `err_soft`, from the nav divider to the pane's right
/// edge, and adds a warn glyph and the message in the error ink under the help.
pub(in crate::preferences) fn setting_row<'a>(
    row_data: SettingRow<'a>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    row_with_control_column(row_data, CONTROL_COLUMN_W, t)
}

/// A [`setting_row`] whose control column is [`CONTROL_COLUMN_WIDE_W`].
pub(in crate::preferences) fn wide_setting_row<'a>(
    row_data: SettingRow<'a>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    row_with_control_column(row_data, CONTROL_COLUMN_WIDE_W, t)
}

fn row_with_control_column<'a>(
    row_data: SettingRow<'a>,
    control_w: f32,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let SettingRow {
        label,
        pills,
        help,
        control,
        error,
    } = row_data;
    let mut name = row![text(label).size(TS.label).font(medium()).color(ti(t.text))]
        .spacing(SP.s + SP.xs)
        .align_y(Alignment::Center);
    for pill in pills {
        name = name.push(pill);
    }
    let mut left = column![name].spacing(SP.xs).width(Length::Fill);
    if let Some(help) = help {
        left = left.push(container(help).width(Length::Fit.max(HELP_MAX_W)).boxed());
    }
    let failed = error.is_some();
    if let Some(error) = error {
        let ink = ti(t.error);
        left = left.push(
            row![
                status_glyph(StatusGlyph::Warn, ink),
                text(error).size(TS.caption).color(ink).width(Length::Fill),
            ]
            .spacing(SP.s + SP.xs)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    let control = container(control)
        .width(Length::Fixed(control_w))
        .align_x(iced::alignment::Horizontal::Right)
        .padding(Padding {
            top: 1.0,
            ..Padding::ZERO
        });
    let content = row![left, control]
        .spacing(ROW_GAP)
        .align_y(Alignment::Start)
        .width(Length::Fill);
    let body = if failed {
        // The tint runs past the page padding to the pane's edges (the pane
        // scroller clips it there): negative side padding widens the box, the
        // inner padding keeps the text in the content column.
        let fill = tokens::resolve(t).err_soft;
        let tinted = container(content)
            .padding([ROW_PAD_Y, PAGE_PAD])
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(fill)),
                ..container::Style::default()
            });
        container(tinted)
            .padding(Padding {
                left: -PAGE_PAD,
                right: -PAGE_PAD,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .boxed()
    } else {
        container(content)
            .padding([ROW_PAD_Y, 0.0])
            .width(Length::Fill)
            .boxed()
    };
    // The rule is drawn over the row's first pixel row (padding, or the tint),
    // so a section's last row has none under it and the row keeps its height.
    iced::widget::stack![body, overlay_rule(t)]
        .width(Length::Fill)
        .boxed()
}

/// A row's help: caption size in `ink3`.
pub(in crate::preferences) fn help_text<'a>(
    text_: Localized,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    text(text_)
        .size(TS.caption)
        .color(tokens::resolve(t).ink3)
        .width(Length::Fill)
        .boxed()
}

/// A row's help with some runs in bold (the option names it explains), as
/// [`Localized::runs_marking`] cuts them: caption size in `ink3`.
pub(in crate::preferences) fn help_text_marked<'a>(
    runs: Vec<(Localized, bool)>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let ink3 = tokens::resolve(t).ink3;
    let spans: Vec<_> = runs
        .into_iter()
        .map(|(run, is_mark)| {
            let run = span::<PrefMsg>(run).color(ink3);
            if is_mark { run.font(bold()) } else { run }
        })
        .collect();
    rich_text::<PrefMsg, PrefMsg, Theme>(spans)
        .size(TS.caption)
        .width(Length::Fill)
        .boxed()
}

/// A small status pill in `tone`, for the name of a setting row.
pub(in crate::preferences) fn tone_pill<'a>(
    label: Localized,
    tone: PillTone,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    container(text(label).size(TS.caption))
        .padding([0.0, SP.s + SP.xs])
        .height(Length::Fixed(px(16.0)))
        .align_y(iced::alignment::Vertical::Center)
        .style(styles::pill(t, tone))
        .boxed()
}

/// Style of a small button (`.btn.sm`): field fill, `border` hairline,
/// small radius; the hover token on hover.
pub(in crate::preferences) fn small_button_style(
    t: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let (fill, hover, line, ink) = (
        tokens::resolve(t).field,
        ti(t.hover),
        ti(t.border),
        ti(t.text),
    );
    move |_: &Theme, status: button::Status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                hover
            } else {
                fill
            },
        )),
        text_color: ink,
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The face of a small button with no action, for a preview of how buttons
/// read: drawn as [`small_button_style`] at rest, not clickable.
pub(in crate::preferences) fn small_button_face<'a>(
    label: Localized,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let (fill, line) = (tokens::resolve(t).field, ti(t.border));
    container(text(label).size(TS.caption).color(ti(t.text)))
        .padding([0.0, SP.m])
        .height(Length::Fixed(SMALL_BUTTON_H))
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The glyph of a status line or banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::preferences) enum StatusGlyph {
    Warn,
    Info,
}

const GLYPH_WARN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18h.01"/></svg>"##;
const GLYPH_INFO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>"##;

/// The two glyphs parsed once: warn, info.
static GLYPHS: LazyLock<[svg::Handle; 2]> = LazyLock::new(|| {
    [
        svg::Handle::from_memory(GLYPH_WARN),
        svg::Handle::from_memory(GLYPH_INFO),
    ]
});

/// `glyph` drawn in `ink`.
pub(in crate::preferences) fn status_glyph<'a>(
    glyph: StatusGlyph,
    ink: Color,
) -> Element<'a, PrefMsg> {
    let handle = match glyph {
        StatusGlyph::Warn => GLYPHS[0].clone(),
        StatusGlyph::Info => GLYPHS[1].clone(),
    };
    svg(handle)
        .width(Length::Fixed(GLYPH))
        .height(Length::Fixed(GLYPH))
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        })
        .boxed()
}

/// A tone banner (`.banner`): the glyph in the tone's ink on its soft fill,
/// `body` beside it, button radius.
pub(in crate::preferences) fn banner<'a>(
    glyph: StatusGlyph,
    tone: PillTone,
    body: Element<'a, PrefMsg>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    let (fill, ink) = styles::pill_colors(t, tone);
    container(
        row![
            container(status_glyph(glyph, ink)).padding(Padding {
                top: 1.0,
                ..Padding::ZERO
            }),
            container(body).width(Length::Fill),
        ]
        .spacing(SP.m)
        .align_y(Alignment::Start),
    )
    .padding([SP.m, px(10.0)])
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{draw_pixels, find, lay_out_texts, root_size};
    use iced::widget::column;
    use signex_i18n::{I18n, ids, t};
    use signex_types::theme::{ThemeId, theme_tokens};

    const WINDOW: iced::Size = iced::Size::new(800.0, 600.0);

    fn row_of<'a>(i18n: &I18n, t: &ThemeTokens, error: Option<Localized>) -> Element<'a, PrefMsg> {
        setting_row(
            SettingRow {
                label: t!(i18n, ids::PREFERENCES_ANNOTATE_UNDO),
                pills: Vec::new(),
                help: None,
                control: Space::new().boxed(),
                error,
            },
            t,
        )
    }

    /// `el` drawn on the theme's paper. The probe clears to black, which hides
    /// a rule drawn as a translucent ink on the light theme.
    fn drawn_on_paper(el: Element<'_, PrefMsg>, t: &ThemeTokens) -> Vec<u8> {
        let ground = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(styles::panel_content(t));
        let stack: Element<'_, PrefMsg> = iced::widget::Stack::<Element<'_, PrefMsg>>::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(ground.boxed())
            .push(el)
            .boxed();
        draw_pixels(stack, WINDOW)
    }

    /// The pixel at (`x`, `y`) of a window-sized RGBA capture.
    fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * WINDOW.width as usize + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    /// The mock's `.srow:last-child` has no rule under it: a row has its rule
    /// on its first pixel row and none on its last, and takes no height for it.
    #[test]
    fn a_setting_row_has_a_rule_above_it_and_none_below() {
        let i18n = I18n::en_us();
        let label = t!(i18n, ids::PREFERENCES_ANNOTATE_UNDO).into_string();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let texts = lay_out_texts(row_of(&i18n, &t, None), WINDOW);
            let text_h = find(&texts, &label).bounds.height;
            let height = root_size(row_of(&i18n, &t, None), WINDOW).height;
            assert!(
                (height - (2.0 * ROW_PAD_Y + text_h)).abs() < 1.5,
                "{id:?}: {height} is more than the padding around the label"
            );
            let pixels = drawn_on_paper(row_of(&i18n, &t, None), &t);
            let x = 700;
            let blank = pixel(&pixels, x, 5);
            assert_ne!(pixel(&pixels, x, 0), blank, "{id:?}: no rule above the row");
            assert_eq!(
                pixel(&pixels, x, height as usize - 1),
                blank,
                "{id:?}: a rule under the last row"
            );
        }
    }

    /// A section header keeps its rule whether a row or other content (help
    /// text) follows, and a row right under it does not add a second one.
    #[test]
    fn a_section_header_keeps_one_rule_before_a_row_or_other_content() {
        let i18n = I18n::en_us();
        let header = |t: &ThemeTokens| {
            section_header(t!(i18n, ids::PREFERENCES_ANNOTATION_SECTION_UNDO), None, t)
        };
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let below = root_size(header(&t), WINDOW).height as usize;
            let x = 700;

            let with_help: Element<'_, PrefMsg> =
                column![header(&t), Space::new().height(20).boxed()].boxed();
            let pixels = drawn_on_paper(with_help, &t);
            assert_ne!(
                pixel(&pixels, x, below),
                pixel(&pixels, x, below + 5),
                "{id:?}: no rule under a header followed by other content"
            );

            let with_row: Element<'_, PrefMsg> =
                column![header(&t), row_of(&i18n, &t, None)].boxed();
            let pixels = drawn_on_paper(with_row, &t);
            let blank = pixel(&pixels, x, below + 5);
            assert_ne!(pixel(&pixels, x, below), blank, "{id:?}: no rule");
            for y in 1..4 {
                assert_eq!(
                    pixel(&pixels, x, below + y),
                    blank,
                    "{id:?}: a second rule {y} px under the header"
                );
            }
        }
    }

    /// The editing-error tint runs past the page padding to the pane's
    /// edges, while the row keeps its width and its text its column.
    #[test]
    fn an_error_tint_bleeds_to_the_pane_edges_and_the_text_stays_in_the_column() {
        let i18n = I18n::en_us();
        let label = t!(i18n, ids::PREFERENCES_ANNOTATE_UNDO).into_string();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let failing = || row_of(&i18n, &t, Some(t!(i18n, ids::PREFERENCES_ANNOTATE_UNDO)));
            let size = root_size(failing(), WINDOW);
            assert!((size.width - WINDOW.width).abs() < 0.5, "{id:?}: {size:?}");
            let texts = lay_out_texts(failing(), WINDOW);
            let x = find(&texts, &label).bounds.x;
            assert!(x.abs() < 0.5, "{id:?}: the label moved to {x}");
        }
    }

    #[test]
    fn the_grid_matches_the_mock_at_the_default_base() {
        for (got, mock) in [
            (CONTROL_COLUMN_W, 232.0),
            (CONTROL_COLUMN_WIDE_W, 300.0),
            (PAGE_PAD_TOP, 18.0),
            (PAGE_PAD, 24.0),
            (ROW_GAP, 24.0),
            (ROW_PAD_Y, 10.0),
            (SECTION_TOP, 20.0),
        ] {
            assert!((got - mock).abs() < 1e-3, "{got} != {mock}");
        }
    }

    /// #3004, mockup row 146: a bold run in help draws in the bold face of
    /// the UI family, not in another family's bold.
    #[test]
    fn a_bold_help_run_resolves_to_the_bundled_inter_bold_face() {
        let run = bold();
        assert_eq!(run.weight, font::Weight::Bold);
        let font::Family::Name(family) = run.family else {
            panic!("a help run names the UI family: {run:?}");
        };
        let mut db = fontdb::Database::new();
        for face in crate::fonts::bundled::BUNDLED_FONTS {
            db.load_font_data(face.to_vec());
        }
        let id = db
            .query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                weight: fontdb::Weight::BOLD,
                stretch: fontdb::Stretch::Normal,
                style: fontdb::Style::Normal,
            })
            .expect("a bundled face for the UI family");
        let face = db.face(id).expect("the queried face");
        assert_eq!(face.post_script_name, "Inter-Bold");
        assert_eq!(face.weight, fontdb::Weight::BOLD);
    }
}
