//! #3094, mockup row 196: every card's buttons lay out inside the 22 em
//! margin lane, wrapping instead of running past it (question 14), and a
//! card's "Used in" names an untitled block by its id or its kind
//! (question 18), so the list has no empty entry.

use std::path::Path;
use std::sync::Arc;

use iced::Size;
use signex_i18n::I18n;
use signex_notebook::{
    CardFacts, DesignIndex, DesignNet, DesignPart, DesignPin, PinName, Reference, ReferenceCard,
    reference_card,
};
use signex_types::theme::{ThemeId, theme_tokens};

use super::of_text;
use super::views::{action_label, fix_label, reference_card as card_view};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::panels::annotations::NotebookScan;
use crate::styles::{Spacing, TypeScale};

/// The lane's width less its padding: what a card is laid out in.
fn lane() -> Size {
    let (ts, sp) = (TypeScale::DEFAULT, Spacing::DEFAULT);
    // The lane is 22 body ems (`notebook_tab::view`, `LANE_EMS`).
    Size::new(ts.body * 22.0 - sp.s * 2.0, 2000.0)
}

/// R7 was renamed R17, U7 is gone; an untitled measurement with an id and
/// one with neither title nor id are on SW, and so is a titled note.
const PAGE: &str = "+++\n[[references]]\nkind = \"component\"\ncomponent = \"R7\"\nid = \"00000000-0000-0000-0000-000000000007\"\n+++\n\
#component(\"L1\") on #net(\"SW\") at #pin(\"L1\", \"1\"), set by #component(\"R7\"); #component(\"U7\") was removed.\n\
#measurement(id: \"MEAS-3.2\", target: net(\"SW\"), quantity: \"ripple\")\n\
#measurement(target: net(\"SW\"), quantity: \"ripple\")\n\
#note(title: \"Ripple at 100 mA\")[#net(\"SW\") rings]\n";

fn design() -> DesignIndex {
    let part = |designator: &str, id: u128, pins: Vec<DesignPin>| DesignPart {
        designator: designator.into(),
        id: uuid::Uuid::from_u128(id),
        value: "4.7µH".into(),
        description: String::new(),
        footprint: "IND_4040".into(),
        sheet: "power.snxsch".into(),
        fitted_in: Vec::new(),
        variant_count: 0,
        pins,
    };
    let pin = DesignPin {
        number: "1".into(),
        name: "A".into(),
        net: Some("SW".into()),
    };
    DesignIndex::new(
        vec![part("L1", 1, vec![pin]), part("R17", 7, Vec::new())],
        vec![DesignNet {
            name: "SW".into(),
            pins: vec![PinName {
                component: "L1".into(),
                pin: "1".into(),
            }],
            sheets: vec!["power.snxsch".into()],
        }],
    )
}

fn scan() -> NotebookScan {
    let path = Path::new("/p/notebook/design.snxnbk");
    let (annotations, problems) = signex_notebook::scan(PAGE);
    NotebookScan {
        folder_found: true,
        files: vec![crate::panels::annotations::NotebookFile {
            path: path.to_path_buf(),
            label: "notebook/design.snxnbk".into(),
            annotations,
            problems,
            read_error: None,
        }],
        design: Some(Arc::new(design())),
        references: vec![of_text(path, PAGE, &design())],
        ..NotebookScan::default()
    }
}

fn card(reference: Reference) -> (ReferenceCard, usize) {
    let scan = scan();
    let report = &scan.references[0].report;
    let entry = report.get(&reference).expect("used").clone();
    let badges = crate::panels::annotations::notebook_badges(&scan);
    let stale = report.stale_count();
    (reference_card(&entry, &design(), &badges, stale), stale)
}

/// The labels of `card`'s buttons, fixes first, as the view writes them.
fn button_labels(card: &ReferenceCard, stale: usize, i18n: &I18n) -> Vec<String> {
    let mut labels = Vec::new();
    if let CardFacts::Stale { fixes, .. } = &card.facts {
        labels.extend(fixes.iter().map(|fix| fix_label(i18n, fix).into_string()));
    }
    labels.extend(
        card.actions
            .iter()
            .map(|&action| action_label(i18n, action, stale).into_string()),
    );
    labels
}

fn overlaps(a: &LaidOutText, b: &LaidOutText) -> bool {
    let (a, b) = (a.bounds, b.bounds);
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// Every button of the card of `reference` inside the lane, none over
/// another; true when they took more than one row.
fn buttons_fit(reference: Reference, theme: ThemeId) -> bool {
    let i18n = I18n::en_us();
    let tokens = theme_tokens(theme);
    let (card, stale) = card(reference);
    let labels = button_labels(&card, stale, &i18n);
    assert!(labels.len() >= 3, "{labels:?}");
    let window = lane();
    let texts = lay_out_texts(
        card_view(&card, "design.snxnbk", stale, &i18n, &tokens),
        window,
    );
    let buttons: Vec<&LaidOutText> = labels
        .iter()
        .map(|label| {
            texts
                .iter()
                .find(|t| &t.text == label)
                .unwrap_or_else(|| panic!("no button {label:?}: {texts:#?}"))
        })
        .collect();
    for button in &buttons {
        let right = button.bounds.x + button.bounds.width;
        assert!(
            button.bounds.x >= 0.0 && right <= window.width + 0.5,
            "{:?} runs past the lane ({right} > {}): {texts:#?}",
            button.text,
            window.width
        );
    }
    for (i, a) in buttons.iter().enumerate() {
        for b in &buttons[i + 1..] {
            assert!(!overlaps(a, b), "{:?} lies over {:?}", a.text, b.text);
        }
    }
    let first = buttons[0].bounds.y;
    buttons.iter().any(|b| (b.bounds.y - first).abs() > 1.0)
}

#[test]
fn the_pin_card_buttons_fit_the_lane() {
    let pin = Reference::Pin {
        component: "L1".into(),
        pin: "1".into(),
    };
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        buttons_fit(pin.clone(), theme);
    }
}

#[test]
fn the_deleted_card_buttons_wrap_inside_the_lane() {
    let wrapped = buttons_fit(Reference::Component("U7".into()), ThemeId::GraphiteLight);
    assert!(
        wrapped,
        "Remove reference, Keep as plain text and Show in source take two rows"
    );
}

#[test]
fn the_renamed_card_buttons_fit_the_lane() {
    buttons_fit(Reference::Component("R7".into()), ThemeId::GraphiteDark);
}

#[test]
fn used_in_names_an_untitled_block_by_its_id_or_its_kind() {
    let i18n = I18n::en_us();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let (card, stale) = card(Reference::Net("SW".into()));
    assert_eq!(card.blocks.len(), 3, "{:?}", card.blocks);
    let texts = lay_out_texts(
        card_view(&card, "design.snxnbk", stale, &i18n, &tokens),
        Size::new(600.0, 2000.0),
    );
    let used = texts
        .iter()
        .find(|t| t.text.starts_with("MEAS-3.2"))
        .unwrap_or_else(|| panic!("no Used in line: {texts:#?}"));
    assert!(
        used.text
            .starts_with("MEAS-3.2, Measurement, Ripple at 100 mA ("),
        "{:?}",
        used.text
    );
    assert!(
        !used.text.contains(", ("),
        "no empty entry: {:?}",
        used.text
    );
}
