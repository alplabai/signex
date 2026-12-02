//! A page's display equations and the references in reading order
//! (#3212, #3218, mockup row 196), Tab's step through them, and where a
//! card over the page goes so it covers no equation.

use crate::{
    Area, CompileOptions, CompiledNotebook, NotebookSources, PACKAGE_IMPORT, PageRect, Reference,
    SourceSpot, card_spot, compile_with_inputs, preview_inputs, step_reference,
};

const FILE: &str = "design.snxnbk";

/// Page 1: three references on a line, R8 directly above a display
/// equation, an equation in the text; page 2: one more reference.
fn notebook_text() -> String {
    format!(
        "{PACKAGE_IMPORT}\n\
         = Power\n\
         \n\
         The divider #component(\"R7\") feeds #net(\"+3V3\") at #pin(\"U3\", \"3\").\n\
         \n\
         The set point of #component(\"R8\") is\n\
         $ V_\"out\" = V_\"ref\" (1 + R_1 / R_2) $\n\
         \n\
         In the text $x = 1$ is not a display equation.\n\
         \n\
         #pagebreak()\n\
         = Sensing\n\
         \n\
         The sense resistor #component(\"R20\") is on the second page.\n"
    )
}

/// The 1-based line of the display equation.
const EQUATION_LINE: u32 = 7;

fn compiled() -> CompiledNotebook {
    let sources = NotebookSources::new(FILE, notebook_text());
    let inputs = preview_inputs(&[]);
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), &inputs);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    compilation.notebook.expect("pages")
}

fn names(order: &[crate::PageReference]) -> Vec<String> {
    order.iter().map(|found| found.reference.name()).collect()
}

fn area(rect: &PageRect) -> Area {
    Area {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

#[test]
fn the_display_equation_has_a_box_and_an_equation_in_the_text_none() {
    let notebook = compiled();
    let equations = notebook.equations_on(0);
    assert_eq!(equations.len(), 1, "{equations:?}");
    let spot = SourceSpot {
        file: FILE.to_string(),
        line: EQUATION_LINE,
        column: 1,
    };
    let printed = notebook.page_of(&spot).expect("the equation prints");
    let eq = equations[0];
    assert!(
        (eq.x..=eq.x + eq.width).contains(&printed.x)
            && (eq.y..=eq.y + eq.height).contains(&printed.y),
        "{eq:?} holds {printed:?}"
    );
    assert!(notebook.equations_on(1).is_empty(), "none on page 2");
    assert!(notebook.equations_on(9).is_empty(), "no such page");
}

#[test]
fn references_are_in_reading_order_page_by_page() {
    let order = compiled().references_in_order();
    assert_eq!(names(&order), ["R7", "+3V3", "U3.3", "R8", "R20"]);
    assert_eq!(
        order
            .iter()
            .map(|found| found.rect.page)
            .collect::<Vec<_>>(),
        [0, 0, 0, 0, 1]
    );
}

#[test]
fn tab_steps_through_the_pages_and_wraps_at_the_ends() {
    let order = compiled().references_in_order();
    // Nothing focused: the first on the shown page, or the last for
    // Shift+Tab.
    assert_eq!(step_reference(&order, None, 0, true), Some(0));
    assert_eq!(step_reference(&order, None, 1, true), Some(4));
    assert_eq!(step_reference(&order, None, 0, false), Some(3));
    // From R8, the last on page 1, Tab goes on to page 2.
    assert_eq!(step_reference(&order, Some(&order[3]), 0, true), Some(4));
    assert_eq!(step_reference(&order, Some(&order[4]), 1, true), Some(0));
    assert_eq!(step_reference(&order, Some(&order[0]), 0, false), Some(4));
    assert_eq!(step_reference(&[], None, 0, true), None);
}

#[test]
fn a_stale_reference_is_stepped_to_as_well() {
    let sources = NotebookSources::new(FILE, notebook_text());
    let inputs = preview_inputs(&["R8".to_string()]);
    let compilation = compile_with_inputs(&sources, &CompileOptions::default(), &inputs);
    let order = compilation.notebook.expect("pages").references_in_order();
    assert!(
        order
            .iter()
            .any(|found| found.reference == Reference::Component("R8".into())),
        "{order:?}"
    );
}

/// The card of R8, just under it, over the equation below it.
#[test]
fn a_card_under_a_reference_above_an_equation_moves_clear_of_it() {
    let notebook = compiled();
    let r8 = notebook
        .references_on(0)
        .into_iter()
        .find(|found| found.reference == Reference::Component("R8".into()))
        .expect("R8 prints");
    let equation = area(&notebook.equations_on(0)[0]);
    let reference = area(&r8.rect);
    // As wide as the lane at the page's left margin: across the centred
    // equation.
    let card = Area {
        x: 60.0,
        y: reference.y + reference.height + 2.0,
        width: 400.0,
        height: 80.0,
    };
    assert!(
        card.overlaps(&equation),
        "the default covers it: {card:?} {equation:?} {reference:?}"
    );
    let visible = Area {
        x: 0.0,
        y: 0.0,
        width: 595.0,
        height: 842.0,
    };
    let placed = card_spot(card, reference, visible, &[equation], 4.0);
    assert!(!placed.overlaps(&equation), "{placed:?} {equation:?}");
    // The nearest free spot is below the equation.
    assert!(placed.y >= equation.y + equation.height, "{placed:?}");
    assert!(placed.x >= visible.x && placed.x + placed.width <= visible.width);
}

#[test]
fn with_no_equation_near_the_card_stays_below_its_reference() {
    let card = Area {
        x: 10.0,
        y: 120.0,
        width: 200.0,
        height: 80.0,
    };
    let reference = Area {
        x: 60.0,
        y: 100.0,
        width: 20.0,
        height: 12.0,
    };
    let visible = Area {
        x: 0.0,
        y: 0.0,
        width: 600.0,
        height: 800.0,
    };
    let far = Area {
        x: 10.0,
        y: 500.0,
        width: 300.0,
        height: 30.0,
    };
    assert_eq!(card_spot(card, reference, visible, &[far], 4.0), card);
    assert_eq!(card_spot(card, reference, visible, &[], 4.0), card);
}

#[test]
fn the_next_spots_are_above_the_reference_then_beside_the_equation() {
    let visible = Area {
        x: 0.0,
        y: 0.0,
        width: 600.0,
        height: 300.0,
    };
    let reference = Area {
        x: 60.0,
        y: 150.0,
        width: 20.0,
        height: 12.0,
    };
    let card = Area {
        x: 10.0,
        y: 164.0,
        width: 200.0,
        height: 80.0,
    };
    // An equation reaching the visible bottom: nothing fits below it.
    let low = Area {
        x: 0.0,
        y: 170.0,
        width: 300.0,
        height: 120.0,
    };
    let above = card_spot(card, reference, visible, &[low], 4.0);
    assert_eq!(above.y, reference.y - 4.0 - card.height, "{above:?}");
    // Another above the reference too: beside the equations, on the right
    // where there is more room.
    let high = Area {
        x: 0.0,
        y: 40.0,
        width: 300.0,
        height: 100.0,
    };
    let beside = card_spot(card, reference, visible, &[low, high], 4.0);
    assert!(beside.x >= 300.0, "{beside:?}");
    assert!(!beside.overlaps(&low) && !beside.overlaps(&high));
}

#[test]
fn with_every_spot_covered_the_card_keeps_its_default() {
    let visible = Area {
        x: 0.0,
        y: 0.0,
        width: 300.0,
        height: 300.0,
    };
    let everything = Area {
        x: 0.0,
        y: 0.0,
        width: 300.0,
        height: 300.0,
    };
    let card = Area {
        x: 10.0,
        y: 50.0,
        width: 200.0,
        height: 80.0,
    };
    let reference = Area {
        x: 20.0,
        y: 30.0,
        width: 20.0,
        height: 12.0,
    };
    assert_eq!(
        card_spot(card, reference, visible, &[everything], 4.0),
        card
    );
    // A card larger than the view keeps its default too.
    let huge = Area {
        height: 900.0,
        ..card
    };
    assert_eq!(
        card_spot(huge, reference, visible, &[everything], 4.0),
        huge
    );
}
