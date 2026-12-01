//! #3141 — the Snippets panel's face in Graphite Light and Dark: the cards
//! with their counts, the hint and the foot; the empty card; no match.

use std::path::PathBuf;
use std::sync::Arc;

use signex_i18n::ids;
use signex_types::reuse::ReuseScope;
use signex_types::reuse::summary::SnippetSummary;
use signex_types::theme::{ThemeId, theme_tokens};

use super::view;
use crate::app::snippets_panel::{SnippetCard, SnippetGroup, SnippetsStatus, SnippetsView};
use crate::layout_probe::lay_out_texts;
use crate::panels::PanelContext;

fn card(name: &str, parts: usize, wires: usize, labels: usize) -> SnippetCard {
    SnippetCard {
        name: name.to_string(),
        file: PathBuf::from(format!("/p/snippets/{name}.snxsch")),
        relative: format!("snippets/{name}.snxsch"),
        summary: Arc::new(Ok(SnippetSummary {
            parts,
            wires,
            net_labels: labels,
            ..Default::default()
        })),
        hovered: false,
        dragged: false,
    }
}

fn texts_of(theme: ThemeId, snippets: SnippetsView) -> (PanelContext, Vec<String>) {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.snippets = Arc::new(snippets);
    let texts = lay_out_texts(view(&ctx), iced::Size::new(300.0, 560.0))
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    (ctx, texts)
}

fn listed() -> SnippetsView {
    SnippetsView {
        status: SnippetsStatus::Ready,
        query: String::new(),
        total: 3,
        groups: vec![
            SnippetGroup {
                scope: ReuseScope::Project,
                count: 2,
                folded: false,
                cards: vec![
                    card("LED + resistor", 2, 3, 0),
                    card("I2C pull-ups", 3, 6, 2),
                ],
            },
            SnippetGroup {
                scope: ReuseScope::Library,
                count: 1,
                folded: false,
                cards: vec![card("Reset RC", 1, 1, 0)],
            },
        ],
    }
}

#[test]
fn the_cards_show_their_counts_in_light_and_dark() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (ctx, texts) = texts_of(theme, listed());
        for want in [
            "LED + resistor",
            "2 parts · 3 wires",
            "I2C pull-ups",
            "3 parts · 6 wires · 2 net labels",
            "Reset RC",
            "1 part · 1 wire",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
        }
        for id in [
            ids::PANELS_SNIPPETS_GROUP_PROJECT,
            ids::PANELS_SNIPPETS_GROUP_LIBRARY,
            ids::PANELS_SNIPPETS_HINT,
        ] {
            let want = ctx.i18n.message_plain(id, &[]);
            assert!(texts.contains(&want), "{want} in {texts:?}");
        }
        assert!(texts.iter().any(|t| t == "3 snippets"), "{texts:?}");
    }
}

#[test]
fn a_folded_group_keeps_its_heading_and_hides_its_cards() {
    let mut view = listed();
    view.groups[0].folded = true;
    let (_, texts) = texts_of(ThemeId::GraphiteLight, view);
    assert!(!texts.iter().any(|t| t == "LED + resistor"));
    assert!(texts.iter().any(|t| t == "Reset RC"));
}

#[test]
fn with_no_snippet_the_panel_shows_the_empty_card_and_no_foot() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let empty = SnippetsView {
            status: SnippetsStatus::Ready,
            ..Default::default()
        };
        let (ctx, texts) = texts_of(theme, empty);
        for id in [
            ids::PANELS_SNIPPETS_EMPTY_TITLE,
            ids::PANELS_SNIPPETS_EMPTY_BODY,
        ] {
            let want = ctx.i18n.message_plain(id, &[]);
            assert!(texts.contains(&want), "{want} in {texts:?}");
        }
        assert!(!texts.iter().any(|t| t.ends_with("snippets")));
        let planned = ctx
            .i18n
            .message_plain(signex_i18n::menu_ids::MENU_PLANNED_TOOLTIP, &[]);
        assert!(!texts.contains(&planned), "no planned pill");
    }
}

#[test]
fn a_search_with_no_match_says_so() {
    let view = SnippetsView {
        status: SnippetsStatus::Ready,
        query: "usb".to_string(),
        total: 3,
        groups: Vec::new(),
    };
    let (_, texts) = texts_of(ThemeId::GraphiteLight, view);
    assert!(
        texts
            .iter()
            .any(|t| t.contains("No snippet named") && t.contains("usb")),
        "{texts:?}"
    );
}
