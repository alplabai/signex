//! The shared section header draws mockup v16's `.sec`: a 1px `line-soft`
//! hairline across the full width, 4px under the section's top edge, then a
//! 26px header row. Each Properties panel reaches it through its own
//! builder; the tests below read the pixels of a panel's headers back.

use iced::{Element, Size, Widget as _};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::PanelMsg;
use super::section_header::{
    SECTION_MARGIN_TOP, SECTION_ROW_HEIGHT, SectionColors, SectionHeader, section_header,
};
use crate::layout_probe::{LaidOutText, draw_pixels, lay_out_texts};
use crate::styles::tokens::resolve;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn channel(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The RGB pixel at (`x`, `y`) of an RGBA buffer `width` pixels wide.
pub(crate) fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let at = (y * width + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

pub(crate) fn is_rule(drawn: [u8; 3], rule: iced::Color) -> bool {
    let want = [channel(rule.r), channel(rule.g), channel(rule.b)];
    drawn.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3)
}

fn plain(laid: Vec<LaidOutText>) -> Vec<LaidOutText> {
    laid.into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect()
}

/// `title` in capitals as the panel shows it.
pub(crate) fn caps(i18n: &I18n, title: &str) -> String {
    i18n.upper_for_display(&title.replace(['\u{2068}', '\u{2069}'], ""))
}

/// Every one of `titles` is a section header of `view` with the hairline of
/// the shared header [`SECTION_MARGIN_TOP`] px above the header row, across
/// the whole width and not beside it: the row above and the row below the
/// hairline carry no rule.
pub(crate) fn assert_sections_ruled<'a>(
    view: impl Fn() -> Element<'a, PanelMsg>,
    size: Size,
    tokens: &ThemeTokens,
    titles: &[String],
) {
    let texts = plain(lay_out_texts(view(), size));
    let pixels = draw_pixels(view(), size);
    let width = size.width as usize;
    let rule = resolve(tokens).line_soft;
    for title in titles {
        let at = texts
            .iter()
            .find(|t| &t.text == title)
            .unwrap_or_else(|| panic!("no header {title:?} in {texts:#?}"));
        // The hairline sits one margin above the row; its centre is half a
        // pixel under the row's top.
        let row_top = at.bounds.center_y() - SECTION_ROW_HEIGHT / 2.0;
        let y = (row_top - 0.5).floor() as usize;
        assert!(
            (row_top - y as f32 - 1.0).abs() < 1.0,
            "{title:?}: the hairline is not on the pixel row above the header row"
        );
        // A hairline at a fractional y covers two pixel rows by their share
        // of its 1 px, blended over the margin above it; at a whole y it
        // covers one row in full.
        let top = row_top - 1.0;
        let first = top.floor();
        let share = (first + 1.0 - top).min(1.0);
        let (first, next) = (first as usize, first as usize + 1);
        let blended = |x: usize, row: usize, share: f32| {
            let bg = pixel(&pixels, width, x, first - 1);
            let want = [rule.r, rule.g, rule.b]
                .iter()
                .zip(bg)
                .map(|(r, b)| (f32::from(b) + (channel(*r) as f32 - f32::from(b)) * share).round())
                .collect::<Vec<_>>();
            pixel(&pixels, width, x, row)
                .iter()
                .zip(want)
                .all(|(a, b)| (f32::from(*a) - b).abs() <= 4.0)
        };
        for x in [1, width - 8] {
            let whole = is_rule(pixel(&pixels, width, x, first), rule)
                || is_rule(pixel(&pixels, width, x, next), rule);
            let split = blended(x, first, share) && (share > 0.98 || blended(x, next, 1.0 - share));
            assert!(whole || split, "{title:?}: no hairline at ({x}, {first})");
            assert!(
                !is_rule(pixel(&pixels, width, x, next + 1), rule),
                "{title:?}: the rule is thicker than one pixel at x={x}"
            );
        }
    }
}

#[test]
fn a_section_draws_its_hairline_at_the_mockup_inset_in_light_and_dark() {
    let size = Size::new(300.0, 80.0);
    let i18n = I18n::en_us();
    let named = || signex_i18n::t!(i18n, signex_i18n::ids::PROPERTIES_SECTION_GENERAL);
    for id in THEMES {
        let tokens = theme_tokens(id);
        let view = || {
            section_header(
                &tokens,
                &i18n,
                SectionHeader {
                    title: named().into(),
                    open: true,
                    toggle: "k".into(),
                    trailing: Vec::new(),
                },
            )
        };
        assert_sections_ruled(view, size, &tokens, &[caps(&i18n, &named().into_string())]);
        let title = plain(lay_out_texts(view(), size));
        let title = &title[0];
        // The title starts after the chevron, past the 2px inset, and its
        // row sits under the margin and the 1px hairline.
        assert!(title.bounds.x > super::section_header::SECTION_INSET_LEFT);
        let row_top = title.bounds.center_y() - SECTION_ROW_HEIGHT / 2.0;
        assert!(
            (row_top - (SECTION_MARGIN_TOP + crate::styles::HAIRLINE)).abs() < 1.0,
            "{id:?}: the header row starts at {row_top}"
        );
        // The hairline is the theme's line-soft, not a fixed colour.
        let colors = SectionColors::from_tokens(&tokens);
        assert_eq!(colors.rule, resolve(&tokens).line_soft);
    }
}

/// Mockup `.later`: the "not stored yet" and "more" folds are framed in a
/// 1px dashed `line-strong`, button corners, in both themes.
#[test]
fn the_fold_frame_is_a_dashed_line_strong_outline() {
    for id in THEMES {
        let tokens = theme_tokens(id);
        let outline = crate::styles::later_fold_outline(&tokens);
        assert_eq!(outline.color, resolve(&tokens).line_strong, "{id:?}");
        assert_eq!(outline.width, crate::styles::HAIRLINE);
        assert_eq!(outline.radius, crate::styles::Radii::GRAPHITE.button);
        assert!(outline.dash.iter().all(|d| *d > 0.0), "{id:?}: not dashed");
    }
}

#[test]
fn the_two_themes_draw_different_hairlines() {
    let light = SectionColors::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
    let dark = SectionColors::from_tokens(&theme_tokens(ThemeId::GraphiteDark));
    assert_ne!(light.rule, dark.rule);
}

/// The Graphite form sections of the schematic Properties and Document
/// Options.
#[test]
fn a_schematic_form_section_has_the_shared_hairline() {
    use iced::widget::Column;
    use signex_i18n::{ids, t};

    let (app, _boot) = crate::app::Signex::new();
    let ctx = app.document_view.panel_ctx.clone();
    let title = caps(
        &ctx.i18n,
        &t!(ctx.i18n, ids::PROPERTIES_SECTION_GENERAL).into_string(),
    );
    let view = || {
        ctx.collapsible(
            "prop_general",
            ids::PROPERTIES_SECTION_GENERAL,
            &ctx.collapsed_sections,
            Column::new,
        )
        .boxed()
    };
    assert_sections_ruled(view, Size::new(300.0, 120.0), &ctx.tokens, &[title]);
}

/// The footprint editor's board sections.
#[test]
fn a_footprint_editor_section_has_the_shared_hairline() {
    let (app, _boot) = crate::app::Signex::new();
    let ctx = app.document_view.panel_ctx.clone();
    let palette = super::PanelPalette::from_tokens(&ctx.tokens);
    let named = || signex_i18n::t!(ctx.i18n, signex_i18n::ids::BOARD_SKETCH_SECTION);
    let view = || {
        super::collapsible_section_header(
            "fp_board",
            named(),
            &ctx.collapsed_sections,
            palette.section,
            &ctx.i18n,
        )
        .boxed()
    };
    assert_sections_ruled(
        view,
        Size::new(300.0, 120.0),
        &ctx.tokens,
        &[caps(&ctx.i18n, &named().into_string())],
    );
}
