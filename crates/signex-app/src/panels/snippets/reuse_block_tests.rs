//! #3512 — the Reuse Block picker's face in Graphite Light and Dark (mockup
//! row 229): its title, the search, one captioned group per scope with the
//! Snippets panel's cards, the foot's note with Cancel and Place, and the
//! empty state with Close.

use std::path::PathBuf;
use std::sync::Arc;

use signex_i18n::{I18n, ids};
use signex_types::reuse::ReuseScope;
use signex_types::reuse::summary::SnippetSummary;
use signex_types::theme::{ThemeId, theme_tokens};

use super::reuse_block::view;
use crate::app::snippets_panel::{
    ReuseBlockPicker, SnippetCard, SnippetGroup, SnippetsStatus, SnippetsView,
};
use crate::layout_probe::{LaidOutText, lay_out_texts};

/// The popover's room: the mockup's 300 px card with some window around it.
fn window() -> iced::Size {
    iced::Size::new(400.0, 600.0)
}

fn card(name: &str, parts: usize, wires: usize) -> SnippetCard {
    SnippetCard {
        name: name.to_string(),
        file: PathBuf::from(format!("/p/snippets/{name}.snxsch")),
        relative: format!("snippets/{name}.snxsch"),
        summary: Arc::new(Ok(SnippetSummary {
            parts,
            wires,
            ..Default::default()
        })),
        art: None,
        hovered: false,
        dragged: false,
    }
}

fn listed() -> SnippetsView {
    SnippetsView {
        status: SnippetsStatus::Ready,
        query: String::new(),
        total: 3,
        has_project: true,
        has_library: true,
        groups: vec![
            SnippetGroup {
                scope: ReuseScope::Project,
                count: 2,
                folded: false,
                cards: vec![card("I2C pull-ups", 3, 6), card("Decoupling pair", 2, 4)],
            },
            SnippetGroup {
                scope: ReuseScope::Library,
                count: 1,
                folded: false,
                cards: vec![card("Reset RC", 3, 4)],
            },
        ],
    }
}

fn picker(view: SnippetsView, selected: Option<&str>) -> ReuseBlockPicker {
    ReuseBlockPicker {
        selected: selected.map(|name| PathBuf::from(format!("/p/snippets/{name}.snxsch"))),
        view: Arc::new(view),
        ..ReuseBlockPicker::default()
    }
}

fn laid(theme: ThemeId, picker: &ReuseBlockPicker, i18n: &I18n) -> Vec<LaidOutText> {
    let tokens = theme_tokens(theme);
    lay_out_texts(view(picker, &tokens, i18n), window())
        .into_iter()
        .map(|mut laid| {
            laid.text = laid.text.replace(['\u{2068}', '\u{2069}'], "");
            laid
        })
        .collect()
}

fn has(texts: &[LaidOutText], want: &str) -> bool {
    texts.iter().any(|laid| laid.text == want)
}

#[test]
fn the_picker_lists_the_snippet_cards_by_scope_in_light_and_dark() {
    let i18n = I18n::en_us();
    let open = picker(listed(), Some("I2C pull-ups"));
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = laid(theme, &open, &i18n);
        for want in [
            "Reuse Block",
            "Project · 2",
            "I2C pull-ups",
            "3 parts · 6 wires",
            "Decoupling pair",
            "Library · 1",
            "Reset RC",
            "Same list as the Snippets panel",
            "Cancel",
            "Place",
        ] {
            assert!(has(&texts, want), "{theme:?}: {want} in {texts:?}");
        }
        // The card is the mockup's 300 px wide: nothing runs past it.
        let right = texts
            .iter()
            .map(|laid| laid.bounds.x + laid.bounds.width)
            .fold(0.0_f32, f32::max);
        assert!(right <= 300.0 + 1.0, "{theme:?}: {right}");
        // The groups read top to bottom, project first.
        let at = |want: &str| crate::layout_probe::find(&texts, want).bounds.y;
        assert!(at("Project · 2") < at("I2C pull-ups"));
        assert!(at("Decoupling pair") < at("Library · 1"));
        assert!(at("Library · 1") < at("Reset RC"));
    }
}

#[test]
fn with_no_snippet_the_picker_shows_the_empty_card_and_close() {
    let i18n = I18n::en_us();
    let empty = picker(
        SnippetsView {
            status: SnippetsStatus::Ready,
            ..SnippetsView::default()
        },
        None,
    );
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = laid(theme, &empty, &i18n);
        for id in [
            ids::PANELS_REUSE_BLOCK_EMPTY_TITLE,
            ids::PANELS_REUSE_BLOCK_EMPTY_BODY,
            ids::PANELS_REUSE_BLOCK_CLOSE,
            ids::PANELS_REUSE_BLOCK_PLACE,
        ] {
            let want = i18n.message_plain(id, &[]);
            assert!(has(&texts, &want), "{theme:?}: {want} in {texts:?}");
        }
        let foot = i18n.message_plain(ids::PANELS_REUSE_BLOCK_FOOT, &[]);
        assert!(!has(&texts, &foot), "no list, no note");
    }
}

#[test]
fn a_search_with_no_match_and_a_listing_still_read_say_so() {
    let i18n = I18n::en_us();
    let mut none = SnippetsView {
        query: "usb".to_string(),
        ..listed()
    };
    none.groups.clear();
    let texts = laid(ThemeId::GraphiteLight, &picker(none, None), &i18n);
    assert!(
        texts
            .iter()
            .any(|laid| laid.text.contains("No snippet named") && laid.text.contains("usb")),
        "{texts:?}"
    );
    let reading = picker(SnippetsView::default(), None);
    let texts = laid(ThemeId::GraphiteDark, &reading, &i18n);
    let want = i18n.message_plain(ids::PANELS_SNIPPETS_READING, &[]);
    assert!(has(&texts, &want), "{texts:?}");
}
