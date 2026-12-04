//! Mockup row 80: the footer is the kit's (the count pill at the left, then
//! Cancel and Apply, the primary last; the primary fill itself is the kit's
//! own test), and "Footprint preview" heads its column as an uppercase
//! section label.

use std::path::PathBuf;

use iced::Size;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};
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
