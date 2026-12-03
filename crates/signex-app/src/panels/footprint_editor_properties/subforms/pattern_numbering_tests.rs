//! The pattern Numbering rows (mockup rows 221 and 126): a suppressed
//! instance never keeps its plain number in the drawing, Scheme is a segment
//! with a Start / Step row, and the per-instance checkboxes are gone.

use signex_bake::array::{ArrayPreview, numbered_by};
use signex_sketch::array::SuppressedPads;
use signex_sketch::id::SketchEntityId;
use signex_types::theme::{ThemeId, theme_tokens};

use super::pattern::scheme_segments;
use super::pattern_suppressed::instance_text;
use super::tests::line_ctx;
use super::view_role_subform;
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::panels::{
    CollapsedSections, FootprintEditorPanelContext, NumberingSchemeKindUi, PanelMsg, PanelPalette,
};

/// The pattern form of `ctx` at the narrow Properties width, laid out.
fn laid_out(
    ctx: &FootprintEditorPanelContext,
    source: SketchEntityId,
    theme: ThemeId,
) -> Vec<LaidOutText> {
    let tokens = theme_tokens(theme);
    let palette = PanelPalette::from_tokens(&tokens);
    let collapsed = CollapsedSections::default();
    let i18n = signex_i18n::I18n::en_us();
    let form = view_role_subform(ctx, source, palette, &tokens, &collapsed, &i18n)
        .expect("a pattern form");
    lay_out_texts(form, iced::Size::new(260.0, 4000.0))
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

/// What the drawing writes under each instance of the line of 12 whose 6th
/// and 7th are suppressed.
fn drawn(mode: SuppressedPads) -> Vec<String> {
    let (ctx, _) = line_ctx(mode);
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    let numbered = numbered_by(mode, &pattern.preview, pattern.sweep.unwrap_or_default());
    let ArrayPreview::Instances(all) = &numbered else {
        panic!("a literal line resolves");
    };
    all.iter().map(|c| instance_text(c, mode)).collect()
}

/// Row 221: under Close up the suppressed instances read a dash, so no
/// number is drawn twice; under Skip they read "(n)".
#[test]
fn a_suppressed_instance_never_keeps_its_plain_number() {
    let closed = drawn(SuppressedPads::CloseUp);
    assert_eq!(closed.iter().filter(|t| *t == "–").count(), 2, "{closed:?}");
    let mut numbers: Vec<&String> = closed.iter().filter(|t| *t != "–").collect();
    let kept = numbers.len();
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers.len(), kept, "a number twice: {closed:?}");

    let skipped = drawn(SuppressedPads::Skip);
    assert_eq!(skipped[5], "(6)", "{skipped:?}");
    assert_eq!(skipped[6], "(7)", "{skipped:?}");
    assert_eq!(skipped[4], "5", "{skipped:?}");
}

/// Row 221: Scheme is Increment | BGA | List with the pattern's scheme lit;
/// the lit one is not pressable (a switch would reset Start / Step).
#[test]
fn scheme_is_a_segment_of_three_with_the_pattern_lit() {
    let (ctx, _) = line_ctx(SuppressedPads::Skip);
    let pattern = ctx.selected_array.as_ref().expect("a pattern");
    assert_eq!(pattern.numbering, NumberingSchemeKindUi::LinearIncrement);
    let i18n = signex_i18n::I18n::en_us();
    let segments = scheme_segments(pattern, &i18n);
    let labels: Vec<String> = segments
        .iter()
        .map(|s| s.label.clone().into_string())
        .collect();
    assert_eq!(labels, ["Increment", "BGA", "List"]);
    let lit: Vec<bool> = segments.iter().map(|s| s.active).collect();
    assert_eq!(lit, [true, false, false]);
    assert!(segments[0].msg.is_none());
    assert!(matches!(
        segments[1].msg,
        Some(PanelMsg::FpEditorSetArrayNumberingScheme {
            scheme: NumberingSchemeKindUi::BgaRowCol,
            ..
        })
    ));
    assert_eq!(pattern.increment, Some(("1".to_owned(), "1".to_owned())));
}

/// Rows 221 and 126, Graphite Light and Dark: the three scheme labels and
/// Start / Step sit on one line inside the form's margin, and the Instances
/// checkbox row is not drawn.
#[test]
fn the_numbering_rows_fit_and_the_instances_row_is_gone() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (ctx, source) = line_ctx(SuppressedPads::Skip);
        let texts = laid_out(&ctx, source, theme);
        let find = |label: &str| {
            texts
                .iter()
                .find(|t| t.text == label)
                .unwrap_or_else(|| panic!("{label:?} in {texts:#?}"))
                .bounds
        };
        let heights: Vec<f32> = ["Increment", "BGA", "List"]
            .map(|label| {
                let at = find(label);
                assert!(at.x + at.width <= 260.0, "{label}: {at:?}");
                at.height
            })
            .into();
        assert!(heights.windows(2).all(|w| w[0] == w[1]), "{heights:?}");
        let start = find("Start / Step");
        assert!(start.x + start.width <= 260.0, "{start:?}");
        assert!(
            !texts.iter().any(|t| t.text.contains("untick")),
            "{texts:#?}"
        );
        assert!(texts.iter().any(|t| t.text == "Suppressed"), "{texts:#?}");
    }
}
