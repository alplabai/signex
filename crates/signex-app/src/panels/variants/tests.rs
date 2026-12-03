//! #3153, mockup row 59: the Variants panel lists the variants with the
//! active one marked, shows the active variant's cost line, has its empty
//! states, and a click on a variant row sends the switch.

use iced::{Point, Size};
use signex_types::project::PartRef;

use super::{
    ChangeRow, CostLine, PartChange, VariantCost, VariantEntry, VariantsFacts, VariantsPanelMsg,
    VariantsPanelView, VariantsStatus,
};
use crate::app::ProjectId;
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_on_click_at};
use crate::panels::{PanelContext, PanelMsg};

const WINDOW: Size = Size::new(320.0, 900.0);
const PROJECT: ProjectId = ProjectId::test_id(59);

fn entry(name: Option<&str>, fitted: usize, changes: usize) -> VariantEntry {
    VariantEntry {
        name: name.map(str::to_string),
        is_default: name.is_none(),
        fitted: Some(fitted),
        changes: Some(changes),
    }
}

/// Base, Lite (active) and Pro, Lite costing `cost`.
fn lite_facts(cost: VariantCost) -> VariantsFacts {
    VariantsFacts {
        project_id: PROJECT,
        variants: vec![
            entry(None, 48, 0),
            entry(Some("Lite"), 42, 2),
            entry(Some("Pro"), 48, 4),
        ],
        active: 1,
        total: Some(48),
        read_failed: false,
        cost: Some(CostLine {
            cost,
            vs_base: None,
        }),
        changes: vec![
            ChangeRow {
                part: PartRef::new("U3", None),
                channel: None,
                change: PartChange::NotFitted,
            },
            ChangeRow {
                part: PartRef::new("R5", None),
                channel: None,
                change: PartChange::Value {
                    from: "31.6k".into(),
                    to: "47k".into(),
                },
            },
        ],
    }
}

fn context(status: VariantsStatus) -> PanelContext {
    let (app, _task) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    *ctx.variants = VariantsPanelView {
        status,
        built_from: None,
    };
    ctx
}

/// The panel showing Lite active at `cost`.
fn lite(cost: VariantCost) -> PanelContext {
    context(VariantsStatus::Ready(Box::new(lite_facts(cost))))
}

/// The panel's texts, without the isolation marks around arguments.
fn texts(ctx: &PanelContext) -> Vec<LaidOutText> {
    lay_out_texts(super::view(ctx), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn has(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

/// The list row of `name`: the last text that reads it (the Active select
/// above the list may show it too).
fn row_of<'t>(texts: &'t [LaidOutText], name: &str) -> &'t LaidOutText {
    texts
        .iter()
        .rev()
        .find(|t| t.text == name)
        .unwrap_or_else(|| panic!("no row {name:?}: {texts:#?}"))
}

fn same_line(a: &LaidOutText, b: &LaidOutText) -> bool {
    let (a, b) = (a.bounds, b.bounds);
    a.y < b.y + b.height && b.y < a.y + a.height
}

#[test]
fn the_panel_lists_the_variants_with_the_active_one_marked() {
    let texts = texts(&lite(VariantCost::Unpriced { unpriced: 0 }));
    for name in ["Base", "Lite", "Pro"] {
        row_of(&texts, name);
    }
    let marks: Vec<&LaidOutText> = texts.iter().filter(|t| t.text == "active").collect();
    assert_eq!(marks.len(), 1, "{texts:#?}");
    assert!(same_line(marks[0], row_of(&texts, "Lite")), "{texts:#?}");
    assert!(!same_line(marks[0], row_of(&texts, "Pro")), "{texts:#?}");
    // Base is the default; the active variant's changes are listed under a
    // section label, which the panels draw upper-cased.
    assert!(has(&texts, "default"), "{texts:#?}");
    assert!(has(&texts, "LITE: CHANGES VS BASE"), "{texts:#?}");
    assert!(has(&texts, "U3") && has(&texts, "Not fitted"), "{texts:#?}");
    assert!(has(&texts, "31.6k → 47k"), "{texts:#?}");
    assert!(has(&texts, "42 / 48"), "{texts:#?}");
}

/// #3455, mockup row 59: the list header counts the variants, Base
/// included, and the changes header counts the changes, each on its line.
#[test]
fn the_section_headers_carry_their_counts() {
    let texts = texts(&lite(VariantCost::Unpriced { unpriced: 0 }));
    let label = |words: &str| {
        texts
            .iter()
            .find(|t| t.text == words)
            .unwrap_or_else(|| panic!("no {words:?}: {texts:#?}"))
    };
    let on_line_of = |figure: &str, header: &LaidOutText| {
        texts
            .iter()
            .any(|t| t.text == figure && same_line(t, header) && t.bounds.x > header.bounds.x)
    };
    assert!(on_line_of("3", label("VARIANTS")), "{texts:#?}");
    assert!(
        on_line_of("2", label("LITE: CHANGES VS BASE")),
        "{texts:#?}"
    );
}

#[test]
fn the_cost_line_shows_one_currency() {
    let texts = texts(&lite(VariantCost::Priced {
        per_board: 3.71,
        currency: "EUR".into(),
        unpriced: 0,
    }));
    assert!(has(&texts, "3.71 EUR"), "{texts:#?}");
}

#[test]
fn the_cost_line_says_mixed_for_two_currencies() {
    let texts = texts(&lite(VariantCost::Mixed { unpriced: 0 }));
    assert!(has(&texts, "mixed"), "{texts:#?}");
    assert!(!texts.iter().any(|t| t.text.contains("EUR")), "{texts:#?}");
}

#[test]
fn the_cost_line_says_no_price_without_one() {
    let texts = texts(&lite(VariantCost::Unpriced { unpriced: 3 }));
    assert!(has(&texts, "no price"), "{texts:#?}");
}

/// Cheaper than Base: the difference follows the amount.
#[test]
fn the_cost_line_shows_the_difference_from_base() {
    let mut facts = lite_facts(VariantCost::Priced {
        per_board: 3.71,
        currency: "EUR".into(),
        unpriced: 0,
    });
    if let Some(line) = facts.cost.as_mut() {
        line.vs_base = Some(-1.15);
    }
    let texts = texts(&context(VariantsStatus::Ready(Box::new(facts))));
    let amount = texts
        .iter()
        .find(|t| t.text == "3.71 EUR")
        .expect("the cost");
    let delta = texts
        .iter()
        .find(|t| t.text == "−1.15")
        .expect("the difference");
    assert!(same_line(amount, delta), "{texts:#?}");
}

#[test]
fn no_project_shows_the_no_project_card() {
    let texts = texts(&context(VariantsStatus::NoProject));
    assert!(has(&texts, "No project open"), "{texts:#?}");
}

#[test]
fn only_base_shows_the_only_base_card() {
    let facts = VariantsFacts {
        project_id: PROJECT,
        variants: vec![entry(None, 48, 0)],
        active: 0,
        total: None,
        read_failed: false,
        cost: None,
        changes: Vec::new(),
    };
    let texts = texts(&context(VariantsStatus::Ready(Box::new(facts))));
    assert!(has(&texts, "Only the Base variant exists"), "{texts:#?}");
    assert!(has(&texts, "New variant…"), "{texts:#?}");
    assert!(has(&texts, "Open Variant Manager"), "{texts:#?}");
}

/// Clicking a variant row sends the switch to that variant; clicking a
/// change row goes to its part.
#[test]
fn a_click_on_a_row_sends_its_message() {
    let ctx = lite(VariantCost::Unpriced { unpriced: 0 });
    let texts = texts(&ctx);
    let click = |at: Point| -> Vec<VariantsPanelMsg> {
        messages_on_click_at(super::view(&ctx), WINDOW, None, at)
            .into_iter()
            .filter_map(|m| match m {
                PanelMsg::Variants(m) => Some(m),
                _ => None,
            })
            .collect()
    };
    let pro = click(row_of(&texts, "Pro").bounds.center());
    assert_eq!(
        pro,
        [VariantsPanelMsg::VariantPicked {
            project_id: PROJECT,
            name: Some("Pro".into()),
        }]
    );
    let base = click(row_of(&texts, "Base").bounds.center());
    assert_eq!(
        base,
        [VariantsPanelMsg::VariantPicked {
            project_id: PROJECT,
            name: None,
        }]
    );
    let u3 = click(row_of(&texts, "U3").bounds.center());
    assert_eq!(
        u3,
        [VariantsPanelMsg::ChangePressed {
            part: PartRef::new("U3", None),
            channel: None,
        }]
    );
}
