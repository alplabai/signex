//! Mockup row 125: the Pad stack check card keeps "Keep as is" and "Fix" on
//! one line each, and the card stays inside the panel, in Graphite Light and
//! Graphite Dark.

use iced::Widget as _;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::tests::{app_with_eight_pads, panel_ctx};
use super::view_body;
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::panels::PanelPalette;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
/// The narrowest dock the panel is meant for.
const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);

fn shown(theme: ThemeId, offer: Option<usize>, no_paste: &[&str]) -> Vec<LaidOutText> {
    let app = app_with_eight_pads();
    let mut fp = panel_ctx(&app);
    fp.legacy_pad_stack_offer = offer;
    fp.paste_disabled_smd_pads = no_paste.iter().map(|n| (*n).to_owned()).collect();
    let tokens = theme_tokens(theme);
    let i18n = I18n::en_us();
    let body = view_body(
        &fp,
        PanelPalette::from_tokens(&tokens),
        &tokens,
        &app.document_view.panel_ctx.collapsed_sections,
        signex_types::coord::Unit::Mm,
        &i18n,
    );
    lay_out_texts(body.boxed(), DOCK)
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

fn at<'a>(texts: &'a [LaidOutText], label: &str) -> &'a LaidOutText {
    texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("{label:?} missing: {texts:#?}"))
}

/// "Keep as is" is one line as tall as "Fix", and every label of the card
/// ends inside the dock.
#[test]
fn keep_as_is_stays_on_one_line_inside_the_panel() {
    for theme in THEMES {
        let texts = shown(theme, Some(4), &["1", "2"]);
        let keep = at(&texts, "Keep as is");
        let fix = at(&texts, "Fix");
        assert_eq!(
            keep.bounds.height, fix.bounds.height,
            "{theme:?}: {texts:#?}"
        );
        assert!(keep.bounds.width > 40.0, "{theme:?}: crushed: {keep:?}");
        assert_eq!(keep.bounds.y, fix.bounds.y, "{theme:?}: one row");
        let first = texts
            .iter()
            .position(|t| t.text == "Pad stack check")
            .expect("the card");
        let last = texts
            .iter()
            .position(|t| t.text == "Keep as is")
            .expect("Keep as is");
        for card_text in &texts[first..=last] {
            let right = card_text.bounds.x + card_text.bounds.width;
            assert!(
                right <= DOCK.width,
                "{theme:?}: {:?} ends at {right}, past the {} px dock",
                card_text.text,
                DOCK.width
            );
        }
    }
}

/// The Restore sentence has its own row above Fix and Keep as is.
#[test]
fn restore_has_its_own_row_above_fix_and_keep() {
    for theme in THEMES {
        let texts = shown(theme, Some(4), &[]);
        let restore = at(&texts, "Enable paste and thermal relief on 4 pads");
        assert!(restore.bounds.y < at(&texts, "Fix").bounds.y, "{theme:?}");
        assert!(
            restore.bounds.y < at(&texts, "Keep as is").bounds.y,
            "{theme:?}"
        );
    }
}
