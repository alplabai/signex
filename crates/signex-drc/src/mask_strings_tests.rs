//! #4408: a board string on a solder mask layer is not read by the mask
//! checks, so the run names it as not checked and is not complete.

use super::findings::{run_is_complete, run_notes};
use super::tests::{board, en_us};
use super::*;

fn checked(layer: &str, text: &str) -> DrcReport {
    let mut b = board(vec![], vec![], vec![]);
    let mut string = super::drawn_copper_tests::string(layer, 0.0);
    string.text = text.into();
    b.texts.push(string);
    run(&b, &DrcRules::new(200_000))
}

#[test]
fn a_string_on_a_solder_mask_layer_is_named_as_not_checked() {
    for layer in ["TopSolderMask", "BottomSolderMask"] {
        let report = checked(layer, "A1");
        assert_eq!(report.mask_strings.len(), 1, "{layer}");
        assert_eq!(report.items_not_checked(), 1, "{layer}");
        assert!(!run_is_complete(&report) && !report.is_clean(), "{layer}");
        let notes = en_us(&run_notes(&report));
        let id = report.mask_strings[0].text.to_string();
        assert!(
            (notes.iter()).any(|note| note.contains(&id)
                && note.contains(layer)
                && note.contains("not checked")),
            "{notes:?}"
        );
    }
}

#[test]
fn a_string_elsewhere_or_a_blank_one_on_the_mask_is_not_named() {
    for (layer, text) in [
        ("TopCopper", "A1"),
        ("TopSilkscreen", "A1"),
        ("TopSolderMask", "  "),
    ] {
        let report = checked(layer, text);
        assert!(report.mask_strings.is_empty(), "{layer} {text:?}");
        assert_eq!(report.items_not_checked(), 0, "{layer} {text:?}");
    }
}
