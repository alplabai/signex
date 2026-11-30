//! #2898, mockup row 58: the Net Inspector's empty states as drawn: the
//! no-project card, and the no-match card of each tab with its Clear filter.
//! (By Component's pin rows: `by_component_tests.rs`; the hover Highlight:
//! `by_net_tests.rs`; the "+ N more" row: `member_cap_tests.rs`.)

use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

const WINDOW: iced::Size = iced::Size::new(600.0, 800.0);

fn context(view: NetInspectorView) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.net_inspector = view;
    ctx
}

fn texts(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view(ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// A ready list that `filter` empties, on `tab`.
fn filtered_out(tab: NetInspectorTab) -> PanelContext {
    context(NetInspectorView {
        tab,
        filter: "zz".to_string(),
        status: NetListStatus::Ready,
        total: 4,
        component_total: 3,
        ..NetInspectorView::default()
    })
}

/// Caner 2026-11-30: an empty project with no filter typed says "No nets
/// yet" on either tab, with no Clear filter and no no-match title.
#[test]
fn an_empty_project_with_no_filter_says_no_nets_yet() {
    for tab in [NetInspectorTab::ByNet, NetInspectorTab::ByComponent] {
        let shown = texts(&context(NetInspectorView {
            tab,
            status: NetListStatus::Ready,
            ..NetInspectorView::default()
        }));
        for want in ["No nets yet", "The project has nothing to list here yet."] {
            assert!(
                shown.iter().any(|t| t == want),
                "{tab:?}: {want} in {shown:?}"
            );
        }
        for gone in [
            "No net matches the filter.",
            "No part matches the filter.",
            "Clear filter",
        ] {
            assert!(
                !shown.iter().any(|t| t == gone),
                "{tab:?}: {gone} in {shown:?}"
            );
        }
    }
}

#[test]
fn with_no_project_the_panel_draws_the_no_project_card() {
    let shown = texts(&context(NetInspectorView::default()));
    for want in [
        "No nets to show",
        "Open a schematic to see its project's nets here.",
    ] {
        assert!(shown.iter().any(|t| t == want), "{want} in {shown:?}");
    }
    assert!(!shown.iter().any(|t| t == "Clear filter"), "{shown:?}");
}

#[test]
fn a_filter_that_keeps_no_net_draws_the_no_match_card() {
    let ctx = filtered_out(NetInspectorTab::ByNet);
    let shown = texts(&ctx);
    for want in [
        "No net matches the filter.",
        "Nothing named zz in 4 nets.",
        "Clear filter",
    ] {
        assert!(shown.iter().any(|t| t == want), "{want} in {shown:?}");
    }
    assert!(!shown.iter().any(|t| t == "No nets yet"), "{shown:?}");
    let pressed = messages_on_click(view(&ctx), WINDOW, "Clear filter");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::NetInspector(NetInspectorMsg::FilterCleared)]
        ),
        "{pressed:?}"
    );
}

#[test]
fn a_filter_that_keeps_no_part_draws_the_no_match_card() {
    let ctx = filtered_out(NetInspectorTab::ByComponent);
    let shown = texts(&ctx);
    for want in [
        "No part matches the filter.",
        "Nothing named zz in 3 parts.",
        "Clear filter",
    ] {
        assert!(shown.iter().any(|t| t == want), "{want} in {shown:?}");
    }
    assert!(!shown.iter().any(|t| t == "No nets yet"), "{shown:?}");
    let pressed = messages_on_click(view(&ctx), WINDOW, "Clear filter");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::NetInspector(NetInspectorMsg::FilterCleared)]
        ),
        "{pressed:?}"
    );
}
