//! What a replace plans on one sheet.

use signex_engine::{MatchOptions, TextTarget, scan_sheet};
use signex_types::schematic::{Label, LabelType, Point, Symbol};
use uuid::Uuid;

use super::*;

const PART: Uuid = Uuid::from_u128(1);
const FREE: Uuid = Uuid::from_u128(2);
const LOCKED: Uuid = Uuid::from_u128(3);

/// The part R1, and two labels `NET`, one of them locked.
fn engine() -> Engine {
    let label = |id, x| Label::with_id(id, "NET", Point::new(x, 0.0), LabelType::Net);
    let sheet = SchematicSheet {
        symbols: vec![Symbol {
            uuid: PART,
            reference: "R1".into(),
            ..Default::default()
        }],
        labels: vec![
            label(FREE, 10.0),
            Label {
                locked: true,
                ..label(LOCKED, 20.0)
            },
        ],
        ..Default::default()
    };
    Engine::new(sheet).expect("an engine")
}

fn query(needle: &str) -> FindQuery {
    FindQuery::new(needle, MatchOptions::default()).expect("plain text compiles")
}

fn keys(hits: &[FindHit]) -> HashSet<HitKey> {
    hits.iter().map(HitKey::of).collect()
}

#[test]
fn a_designator_goes_to_the_placement_its_match_carries() {
    let engine = engine();
    let find = query("R1");
    let with = Replacement {
        query: &find,
        text: "R9",
    };
    let at = InstancePath::from_chain(vec![Uuid::from_u128(7)]);
    let plan = |single| {
        let scope = DesignatorScope::at(at.clone(), single);
        let hits = scan_sheet(engine.document(), &find, &scope);
        replace_at(engine.document(), &hits, with)
    };

    let one_of_many = plan(false);
    assert!(
        matches!(
            one_of_many.as_slice(),
            [Command::SetSymbolDesignatorIn { symbol, placement, reference }]
                if *symbol == PART && *placement == at && reference == "R9"
        ),
        "{one_of_many:?}"
    );
    let the_only_one = plan(true);
    assert!(
        matches!(
            the_only_one.as_slice(),
            [Command::UpdateText { target, value }]
                if *target == TextTarget::SymbolReference(PART) && value == "R9"
        ),
        "{the_only_one:?}"
    );
}

#[test]
fn a_locked_match_is_named_and_not_counted() {
    let engine = engine();
    let find = query("NET");
    let scope = DesignatorScope::default();
    let wanted = keys(&scan_sheet(engine.document(), &find, &scope));
    assert_eq!(wanted.len(), 2);

    let with = Replacement {
        query: &find,
        text: "BUS",
    };
    let plan = replace_found_again(&engine, &wanted, with, &scope);

    assert_eq!(plan.replaced, 1);
    assert_eq!(plan.locked, ["label NET"]);
    assert_eq!(plan.left_alone, 0, "a locked match is not a stale one");
    assert!(
        matches!(
            plan.commands.as_slice(),
            [Command::UpdateText { target, value }]
                if *target == TextTarget::Label(FREE) && value == "BUS"
        ),
        "{:?}",
        plan.commands
    );
}

#[test]
fn only_the_wanted_matches_are_replaced_and_a_changed_one_is_counted() {
    let mut engine = engine();
    let find = query("NET");
    let scope = DesignatorScope::default();
    let mut hits = scan_sheet(engine.document(), &find, &scope);
    hits.retain(|hit| hit.item.uuid == FREE);
    let wanted = keys(&hits);
    engine
        .execute(Command::UpdateText {
            target: TextTarget::Label(FREE),
            value: "CLK".into(),
        })
        .expect("the label is free");

    let with = Replacement {
        query: &find,
        text: "BUS",
    };
    let plan = replace_found_again(&engine, &wanted, with, &scope);

    assert!(plan.commands.is_empty(), "{:?}", plan.commands);
    assert_eq!((plan.replaced, plan.left_alone), (0, 1));
    assert!(plan.locked.is_empty(), "nobody asked for the locked label");
}
