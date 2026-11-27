//! The References panel's groups (mockup row 196, question 17) and the
//! name of an untitled block in a card's "Used in" (question 18).

use crate::{
    AnnotationKind, BlockMention, BlockName, DesignIndex, DesignNet, DesignPart, DesignPin,
    GROUP_ROWS, PinName, Reference, ReferenceGroupKind, ReferenceReport, ReferenceState,
    ResolvedReference, RowDetail, reference_groups, scan,
};

fn part(designator: &str, value: &str, description: &str, pins: Vec<DesignPin>) -> DesignPart {
    DesignPart {
        designator: designator.into(),
        id: uuid::Uuid::now_v7(),
        value: value.into(),
        description: description.into(),
        footprint: String::new(),
        sheet: "power.snxsch".into(),
        fitted_in: Vec::new(),
        variant_count: 0,
        pins,
    }
}

fn pin(number: &str, name: &str) -> DesignPin {
    DesignPin {
        number: number.into(),
        name: name.into(),
        net: Some("SW".into()),
    }
}

fn design() -> DesignIndex {
    let mut parts = vec![
        part(
            "U3",
            "",
            "buck regulator",
            vec![pin("3", "SW"), pin("1", "")],
        ),
        part("L1", "4.7 µH", "", Vec::new()),
        part("R17", "100k", "", Vec::new()),
    ];
    for n in 1..=6 {
        parts.push(part(&format!("C{n}"), "22 µF", "", Vec::new()));
    }
    let pins = (1..=4)
        .map(|n| PinName {
            component: "U3".into(),
            pin: n.to_string(),
        })
        .collect();
    DesignIndex::new(
        parts,
        vec![DesignNet {
            name: "SW".into(),
            pins,
            sheets: vec!["power.snxsch".into()],
        }],
    )
}

fn entry(reference: Reference, state: ReferenceState, uses: usize) -> ResolvedReference {
    ResolvedReference {
        reference,
        state,
        id: None,
        lines: (1..=uses as u32).collect(),
    }
}

fn component(name: &str) -> Reference {
    Reference::Component(name.into())
}

fn pin_ref(component: &str, pin: &str) -> Reference {
    Reference::Pin {
        component: component.into(),
        pin: pin.into(),
    }
}

/// In first-use order, the groups mixed: R7 renamed, a net, parts, pins,
/// a deleted part and a missing pin, then six capacitors.
fn report() -> ReferenceReport {
    let resolved = ReferenceState::Resolved;
    let mut references = vec![
        entry(
            component("R7"),
            ReferenceState::Renamed {
                now: component("R17"),
            },
            4,
        ),
        entry(Reference::Net("SW".into()), resolved.clone(), 2),
        entry(component("U3"), resolved.clone(), 7),
        entry(pin_ref("U3", "3"), resolved.clone(), 1),
        entry(component("U7"), ReferenceState::Deleted, 1),
        entry(
            pin_ref("U3", "14"),
            ReferenceState::MissingPin {
                pins: vec!["1".into(), "3".into()],
            },
            1,
        ),
        entry(pin_ref("U3", "1"), resolved.clone(), 1),
        entry(component("L1"), resolved.clone(), 5),
    ];
    for n in 1..=6 {
        references.push(entry(component(&format!("C{n}")), resolved.clone(), 1));
    }
    ReferenceReport { references }
}

#[test]
fn the_groups_are_stale_parts_pins_nets_in_first_use_order() {
    let groups = reference_groups(&report(), &design());
    let kinds: Vec<ReferenceGroupKind> = groups.iter().map(|g| g.kind).collect();
    use ReferenceGroupKind::*;
    assert_eq!(kinds, [Stale, Parts, Pins, Nets]);
    let counts: Vec<usize> = groups.iter().map(|g| g.count()).collect();
    assert_eq!(
        counts,
        [3, 8, 2, 1],
        "U3, L1 and six capacitors are 8 parts"
    );
    let stale: Vec<&Reference> = groups[0].rows.iter().map(|r| &r.reference).collect();
    assert_eq!(
        stale,
        [&component("R7"), &component("U7"), &pin_ref("U3", "14")]
    );
    let parts: Vec<String> = groups[1].rows.iter().map(|r| r.reference.name()).collect();
    assert_eq!(parts, ["U3", "L1", "C1", "C2", "C3"]);
}

#[test]
fn each_row_says_why_it_is_stale_or_what_the_design_holds() {
    let groups = reference_groups(&report(), &design());
    let details = |group: usize| -> Vec<Option<RowDetail>> {
        groups[group]
            .rows
            .iter()
            .map(|r| r.detail.clone())
            .collect()
    };
    assert_eq!(
        details(0),
        [
            Some(RowDetail::Renamed {
                now: component("R17")
            }),
            Some(RowDetail::Deleted),
            Some(RowDetail::MissingPin {
                part: "U3".into(),
                pin: "14".into()
            }),
        ]
    );
    assert_eq!(
        details(1)[..2],
        [
            Some(RowDetail::Value("buck regulator".into())),
            Some(RowDetail::Value("4.7 µH".into())),
        ],
        "a part with no value shows its description"
    );
    assert_eq!(
        details(2),
        [Some(RowDetail::PinName("SW".into())), None],
        "an unnamed pin says nothing"
    );
    assert_eq!(details(3), [Some(RowDetail::NetPins(4))]);
    assert_eq!(groups[1].rows[0].uses, 7);
}

#[test]
fn a_long_group_lists_its_first_rows_and_names_the_rest() {
    let groups = reference_groups(&report(), &design());
    let parts = &groups[1];
    assert_eq!(parts.rows.len(), GROUP_ROWS);
    let more: Vec<String> = parts.more.iter().map(Reference::name).collect();
    assert_eq!(more, ["C4", "C5", "C6"]);
    assert!(groups[0].more.is_empty(), "every stale reference is listed");
}

#[test]
fn an_empty_report_has_no_group() {
    assert!(reference_groups(&ReferenceReport::default(), &design()).is_empty());
}

#[test]
fn an_untitled_block_is_named_by_its_id_else_by_its_kind() {
    let (found, _) = scan(
        "#measurement(id: \"MEAS-3.2\", target: net(\"SW\"), quantity: \"ripple\")\n\
         #measurement(target: net(\"SW\"), quantity: \"ripple\")\n\
         #note(title: \"Ripple\")[on #net(\"SW\")]\n",
    );
    let names: Vec<BlockMention> = found
        .iter()
        .map(|annotation| BlockMention::of(annotation, "design.snxnbk"))
        .collect();
    assert_eq!(names.len(), 3, "{found:?}");
    let id = names[0].id.clone().expect("the id is kept");
    assert_eq!(id.to_string(), "MEAS-3.2");
    assert_eq!(names[0].name(), BlockName::Id(&id));
    assert_eq!(
        names[1].name(),
        BlockName::Kind(AnnotationKind::Measurement)
    );
    assert_eq!(names[2].name(), BlockName::Title("Ripple"));
}
