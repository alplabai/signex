//! Mockup row 80: the footer is the kit's (the count pill at the left, then
//! Cancel and Apply, the primary last; the primary fill itself is the kit's
//! own test), and "Footprint preview" heads its column as an uppercase
//! section label.

use std::path::PathBuf;

use iced::{Element, Size};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};
use uuid::Uuid;

use super::{footer, preview};
use crate::app::Message;
use crate::app::assign_footprints::{
    AssignFootprintsMsg, AssignFootprintsState, FootprintOffer, FootprintPart, PartAccess,
};
use crate::layout_probe::lay_out_texts;

fn state() -> AssignFootprintsState {
    let offer = |binding: &str| FootprintOffer {
        binding: binding.to_string(),
        label: format!("FP {binding}"),
    };
    let mut state = AssignFootprintsState::reading(1, 0);
    state.show(vec![FootprintPart {
        sheet: PathBuf::from("a.snxsch"),
        sheet_label: "a.snxsch".to_string(),
        symbol_id: Uuid::now_v7(),
        units: Vec::new(),
        designator: "R1".to_string(),
        value: "10k".to_string(),
        row_label: Some("ROW-1".to_string()),
        row_key: Some((Uuid::from_u128(1), Uuid::from_u128(1))),
        current: "FP 0805".to_string(),
        current_binding: Some("0805".to_string()),
        offers: vec![offer("0805"), offer("0603")],
        access: PartAccess::Editable,
    }]);
    state
}

#[test]
fn the_footer_reads_count_then_cancel_then_apply_in_both_themes() {
    let i18n = I18n::en_us();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let theme = theme_tokens(id);
        let texts = lay_out_texts(
            footer(
                &i18n,
                &theme,
                3,
                Some(Message::from(AssignFootprintsMsg::CancelRequested)),
                Some(Message::from(AssignFootprintsMsg::ApplyRequested)),
            ),
            Size::new(700.0, 100.0),
        );
        let x = |label: &str| {
            texts
                .iter()
                .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
                .unwrap_or_else(|| panic!("no {label:?}: {texts:#?}"))
                .bounds
                .x
        };
        assert!(x("3 parts change") < x("Cancel"), "{id:?}");
        assert!(x("Cancel") < x("Apply"), "{id:?}");
    }
}

/// Apply is drawn on the kit's primary fill (the ink, not the accent) inside
/// the footer: the pixel left of its label, within the button's side padding.
#[test]
fn apply_is_drawn_on_the_kit_primary_fill_in_both_themes() {
    use crate::layout_probe::draw_pixels;
    use crate::styles::tokens;
    let i18n = I18n::en_us();
    let window = Size::new(700.0, 100.0);
    let rgb8 = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    let near = |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2);
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let theme = theme_tokens(id);
        let r = tokens::resolve(&theme);
        let build = || {
            footer(
                &i18n,
                &theme,
                3,
                Some(Message::from(AssignFootprintsMsg::CancelRequested)),
                Some(Message::from(AssignFootprintsMsg::ApplyRequested)),
            )
        };
        let apply = lay_out_texts(build(), window)
            .into_iter()
            .find(|t| t.text == "Apply")
            .expect("an Apply label")
            .bounds;
        let pixels = draw_pixels(build(), window);
        let (x, y) = (
            (apply.x - crate::kit::metrics::BUTTON_PAD_X / 2.0) as usize,
            apply.center_y() as usize,
        );
        let i = (y * window.width as usize + x) * 4;
        let got = [pixels[i], pixels[i + 1], pixels[i + 2]];
        assert!(
            near(got, rgb8(r.primary)),
            "{id:?}: Apply fill {got:?}, want the primary {:?}",
            rgb8(r.primary)
        );
        assert!(
            !near(got, rgb8(tokens::accent_fill(&theme))),
            "{id:?}: Apply is on the accent fill"
        );
    }
}

/// One editable part whose footprint, the one its row offers, is named
/// `label`; ticked, so the ticked bar shows the same name.
fn labelled(label: &str) -> AssignFootprintsState {
    let mut state = AssignFootprintsState::reading(1, 0);
    state.show(vec![FootprintPart {
        sheet: PathBuf::from("a.snxsch"),
        sheet_label: "a.snxsch".to_string(),
        symbol_id: Uuid::from_u128(7),
        units: Vec::new(),
        designator: "R1".to_string(),
        value: "10k".to_string(),
        row_label: Some("ROW-1".to_string()),
        row_key: Some((Uuid::from_u128(1), Uuid::from_u128(1))),
        current: label.to_string(),
        current_binding: Some("fp".to_string()),
        offers: vec![FootprintOffer {
            binding: "fp".to_string(),
            label: label.to_string(),
        }],
        access: PartAccess::Editable,
    }]);
    state.selected.insert(0);
    state
}

/// A view of the dialog drawn from its state.
type View = for<'s> fn(&'s AssignFootprintsState, &I18n, &ThemeTokens) -> Element<'s, Message>;

/// The table's footprint cell of the one part.
fn table_cell<'s>(
    state: &'s AssignFootprintsState,
    i18n: &I18n,
    theme: &ThemeTokens,
) -> Element<'s, Message> {
    super::table::footprint_cell(state, 0, &state.parts()[0], i18n, theme)
}

/// The ticked bar over the one ticked part.
fn bar<'s>(
    state: &'s AssignFootprintsState,
    i18n: &I18n,
    theme: &ThemeTokens,
) -> Element<'s, Message> {
    let ticked = state.ticked_bar().expect("a ticked part");
    super::ticked_bar(state, ticked, i18n, theme)
}

/// The rightmost column where `view` drawn with the footprint `label`
/// differs from the same view with an empty name: where the name's ink ends.
fn name_ink_end(label: &str, window: Size, view: View, theme: &ThemeTokens) -> usize {
    use crate::layout_probe::draw_pixels;
    let i18n = I18n::en_us();
    let (named, blank) = (labelled(label), labelled(""));
    let with = draw_pixels(view(&named, &i18n, theme), window);
    let without = draw_pixels(view(&blank, &i18n, theme), window);
    let width = window.width as usize;
    (0..width)
        .rev()
        .find(|&x| {
            (0..window.height as usize).any(|y| {
                let i = (y * width + x) * 4;
                (0..3).any(|c| with[i + c].abs_diff(without[i + c]) > 40)
            })
        })
        .unwrap_or_else(|| panic!("no ink of {label:?}"))
}

/// Mockup row 80 (S49): the footprint dropdowns, in the table and in the
/// ticked bar, read in the mono face, so eight narrow letters end where
/// eight wide ones do (in the UI face they end about 50 px apart).
#[test]
fn the_footprint_dropdowns_read_in_mono_in_both_themes() {
    let slack = signex_widgets::dropdown_style::FIELD_TEXT_SIZE / 2.0;
    let surfaces: [(&str, View, Size); 2] = [
        ("table", table_cell, Size::new(320.0, 60.0)),
        ("bar", bar, Size::new(900.0, 60.0)),
    ];
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let theme = theme_tokens(id);
        for (surface, view, window) in surfaces {
            let end = |label: &str| name_ink_end(label, window, view, &theme);
            let (narrow, wide) = (end("iiiiiiii"), end("MMMMMMMM"));
            assert!(
                (narrow.abs_diff(wide) as f32) < slack,
                "{id:?} {surface}: narrow ends at {narrow}, wide at {wide}"
            );
        }
    }
}

#[test]
fn footprint_preview_heads_its_column_as_an_uppercase_label() {
    let i18n = I18n::en_us();
    let theme = theme_tokens(ThemeId::GraphiteLight);
    let state = state();
    let texts: Vec<String> = lay_out_texts(
        preview::column(&state, &i18n, &theme),
        Size::new(800.0, 900.0),
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
    assert!(texts.iter().any(|t| t == "FOOTPRINT PREVIEW"), "{texts:#?}");
    assert!(
        !texts.iter().any(|t| t == "Footprint preview"),
        "{texts:#?}"
    );
}
