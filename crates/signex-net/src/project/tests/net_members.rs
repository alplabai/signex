//! The net index: partners across sheets, steps, hover facts, highlight sets.
use super::*;
use signex_types::net_class::NetClass;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn key(name: &str) -> SheetKey {
    SheetKey::new(name)
}

fn labelled(text: &str, at: Point, ty: LabelType, uuid: u128) -> Label {
    Label {
        uuid: id(uuid),
        ..label(text, at, ty)
    }
}

/// `root` under `root.sch` plus `children`, indexed.
fn indexed(root: &SchematicSheet, children: &[(&str, SchematicSheet)]) -> NetIndex {
    let mut sheets: HashMap<SheetKey, SchematicSheet> =
        children.iter().map(|(k, v)| (key(k), v.clone())).collect();
    sheets.insert(key("root.sch"), root.clone());
    let resolved = sheets
        .iter()
        .map(|(k, s)| {
            let sub = s
                .child_sheets
                .iter()
                .map(|cs| (cs.filename.clone(), key(&cs.filename)))
                .collect();
            (k.clone(), sub)
        })
        .collect();
    let roots = [ProjectRoot {
        key: key("root.sch"),
    }];
    let graph = ProjectGraph {
        sheets: &sheets,
        resolved: &resolved,
        roots: &roots,
    };
    build_project_netlist_indexed(&graph).1
}

fn root_with_child(file: &str, pins: Vec<SheetPin>) -> SchematicSheet {
    let mut root = empty_sheet();
    let mut cs = child_sheet("A", file, pins);
    cs.uuid = id(500);
    root.child_sheets.push(cs);
    root
}

fn entry(name: &str, at: Point, uuid: u128) -> SheetPin {
    SheetPin {
        uuid: id(uuid),
        ..sheet_pin(name, at)
    }
}

fn ids(partners: &[&NetMember]) -> Vec<Uuid> {
    partners.iter().map(|m| m.id).collect()
}

#[test]
fn global_labels_on_two_sheets_are_partners() {
    let mut root = root_with_child("a.sch", vec![]);
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    root.labels
        .push(labelled("VCC", pt(0.0, 0.0), LabelType::Global, 1));
    let mut a = empty_sheet();
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    a.labels
        .push(labelled("VCC", pt(0.0, 0.0), LabelType::Global, 2));
    let idx = indexed(&root, &[("a.sch", a)]);

    let from_root = idx.partners(&key("root.sch"), id(1), None);
    assert_eq!(ids(&from_root), [id(2)]);
    assert_eq!(from_root[0].sheet, key("a.sch"));
    let from_child = idx.partners(&key("a.sch"), id(2), None);
    assert_eq!(ids(&from_child), [id(1)]);
}

#[test]
fn a_hierarchical_label_and_its_sheet_entry_are_partners() {
    let mut root = root_with_child("a.sch", vec![entry("SIG", pt(0.0, 0.0), 10)]);
    root.wires.push(wire(pt(0.0, 0.0), pt(-5.0, 0.0)));
    let mut a = empty_sheet();
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    a.labels
        .push(labelled("SIG", pt(0.0, 0.0), LabelType::Hierarchical, 11));
    let idx = indexed(&root, &[("a.sch", a)]);

    let up = idx.partners(&key("a.sch"), id(11), None);
    assert_eq!(ids(&up), [id(10)]);
    assert_eq!(up[0].sheet, key("root.sch"));
    assert!(matches!(up[0].kind, NetMemberKind::SheetPin { .. }));
    let down = idx.partners(&key("root.sch"), id(10), None);
    assert_eq!(ids(&down), [id(11)]);
}

/// Two children whose entries are wired together on the parent: the two child
/// ports are partners of each other, and repeating the jump cycles the ring.
#[test]
fn ports_of_sibling_sheets_wired_together_are_partners_and_cycle() {
    let mut root = empty_sheet();
    for (n, file, x) in [(500, "a.sch", 0.0), (501, "b.sch", 10.0)] {
        let mut cs = child_sheet(file, file, vec![entry("SIG", pt(x, 0.0), 10 + n)]);
        cs.uuid = id(n);
        root.child_sheets.push(cs);
    }
    root.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    let child = |label_uuid| {
        let mut c = empty_sheet();
        c.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
        c.labels.push(labelled(
            "SIG",
            pt(0.0, 0.0),
            LabelType::Hierarchical,
            label_uuid,
        ));
        c
    };
    let idx = indexed(&root, &[("a.sch", child(21)), ("b.sch", child(22))]);

    let from_a = idx.partners(&key("a.sch"), id(21), None);
    assert_eq!(from_a.first().map(|m| m.id), Some(id(22)));
    assert_eq!(from_a.len(), 3, "the other label and both sheet entries");
    let from_b = idx.partners(&key("b.sch"), id(22), None);
    assert_eq!(
        from_b.first().map(|m| m.id),
        Some(id(510)),
        "the ring continues past the last port to the first"
    );
}

#[test]
fn a_lone_or_local_label_has_no_partner() {
    let mut root = root_with_child("a.sch", vec![]);
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    root.labels
        .push(labelled("ALONE", pt(0.0, 0.0), LabelType::Global, 1));
    root.wires.push(wire(pt(20.0, 0.0), pt(25.0, 0.0)));
    root.labels
        .push(labelled("LOCAL", pt(20.0, 0.0), LabelType::Net, 3));
    let mut a = empty_sheet();
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    a.labels
        .push(labelled("LOCAL", pt(0.0, 0.0), LabelType::Net, 4));
    let idx = indexed(&root, &[("a.sch", a)]);

    assert!(idx.partners(&key("root.sch"), id(1), None).is_empty());
    assert!(
        idx.partners(&key("root.sch"), id(3), None).is_empty(),
        "local labels never cross"
    );
    assert!(
        idx.partners(&key("a.sch"), id(99), None).is_empty(),
        "unknown element"
    );
}

/// R1 on the root and R2 on the child share `VCC` through two global labels.
fn two_sheet_vcc() -> NetIndex {
    let mut root = root_with_child("a.sch", vec![]);
    add_lib(&mut root, "R");
    place(&mut root, "R1", "R", pt(0.0, 0.0));
    root.symbols[0].uuid = id(100);
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    root.wires[0].uuid = id(300);
    root.labels
        .push(labelled("VCC", pt(5.0, 0.0), LabelType::Global, 1));
    let mut a = empty_sheet();
    add_lib(&mut a, "R");
    place(&mut a, "R2", "R", pt(0.0, 0.0));
    a.symbols[0].uuid = id(101);
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    a.labels
        .push(labelled("VCC", pt(5.0, 0.0), LabelType::Global, 2));
    indexed(&root, &[("a.sch", a)])
}

#[test]
fn steps_visit_pins_and_labels_across_sheets_but_not_wiring() {
    let idx = two_sheet_vcc();
    let net = idx.nets_of(&key("root.sch"), id(100))[0];
    let steps = idx.steps(net);
    let at: Vec<(String, Uuid)> = steps.iter().map(|m| (m.sheet.to_string(), m.id)).collect();
    assert_eq!(
        at,
        [
            ("root.sch".to_string(), id(100)),
            ("root.sch".to_string(), id(1)),
            ("a.sch".to_string(), id(101)),
            ("a.sch".to_string(), id(2)),
        ]
    );
    assert_eq!(
        idx.nets_of(&key("a.sch"), id(101))[0],
        net,
        "one net on both sheets"
    );
}

#[test]
fn highlight_elements_cover_every_sheet_the_net_reaches() {
    let idx = two_sheet_vcc();
    let net = idx.nets_of(&key("root.sch"), id(100))[0];
    let sets = idx.highlight_elements(net);
    let at = |sheet: &str, occ: &InstancePath| sets[&(key(sheet), occ.clone())].clone();
    let via_a = InstancePath::from_chain(vec![id(500)]);
    assert!(
        at("root.sch", &InstancePath::root()).contains(&id(300)),
        "the wire"
    );
    assert!(
        at("root.sch", &InstancePath::root()).contains(&id(100)),
        "the symbol"
    );
    assert!(at("a.sch", &via_a).contains(&id(2)), "the far label");
}

#[test]
fn hover_names_the_net_its_class_and_every_pin_with_its_sheet() {
    let idx = two_sheet_vcc();
    let net = idx.nets_of(&key("root.sch"), id(1))[0];
    let class = NetClass {
        nets: vec!["VCC".to_string()],
        ..NetClass::named("Power")
    };
    let hover = idx.hover(net, &[class]).expect("net exists");
    assert_eq!(hover.name, "VCC");
    assert_eq!(hover.class.as_deref(), Some("Power"));
    let pins: Vec<(String, String, String)> = hover
        .pins
        .iter()
        .map(|p| (p.reference.clone(), p.pin.clone(), p.sheet.to_string()))
        .collect();
    assert_eq!(
        pins,
        [
            ("R1".into(), "1".into(), "root.sch".into()),
            ("R2".into(), "1".into(), "a.sch".into()),
        ]
    );
    assert_eq!(idx.hover(net, &[]).expect("net").class, None);
}

#[test]
fn pin_near_finds_the_pin_tip_under_a_point_on_its_own_sheet_only() {
    let idx = two_sheet_vcc();
    let (net, member) = idx
        .pin_near(&key("root.sch"), pt(0.2, 0.1), 0.5, None)
        .expect("R1 pin tip");
    assert_eq!(member.id, id(100));
    assert_eq!(idx.net(net).map(|n| n.name.as_str()), Some("VCC"));
    assert!(
        idx.pin_near(&key("root.sch"), pt(3.0, 3.0), 0.5, None)
            .is_none()
    );
    assert!(
        idx.pin_near(&key("a.sch"), pt(9.0, 9.0), 0.5, None)
            .is_none()
    );
}

#[test]
fn resolve_follows_a_net_by_name_or_anchor_after_a_rebuild() {
    let idx = two_sheet_vcc();
    let anchor = NetAnchor::new(key("root.sch"), id(1), InstancePath::root());
    let found = idx.resolve("VCC", &anchor).expect("by anchor");
    assert_eq!(idx.net(found).map(|n| n.name.as_str()), Some("VCC"));
    let gone = NetAnchor::new(key("root.sch"), id(404), InstancePath::root());
    assert_eq!(idx.resolve("VCC", &gone), Some(found), "by name");
    assert_eq!(idx.resolve("NOPE", &gone), None);
}

#[test]
fn a_member_says_whether_it_is_a_port() {
    let idx = two_sheet_vcc();
    let label = idx
        .member(&key("root.sch"), id(1), None)
        .expect("global label");
    assert!(label.is_port());
    assert_eq!(label.text, "VCC");
    let pin = idx.member(&key("root.sch"), id(100), None).expect("R1");
    assert!(!pin.is_port());
    assert!(idx.member(&key("root.sch"), id(404), None).is_none());
}

#[test]
fn partners_of_a_child_placed_twice_follow_the_placement() {
    // Entries on the parent wire to distinct parent nets; the child's
    // hierarchical label joins whichever entry it is placed through.
    let mut root = empty_sheet();
    for (n, file, y) in [(500u128, "c.sch", 0.0), (501, "c.sch", 20.0)] {
        let mut cs = child_sheet(
            if n == 500 { "A" } else { "B" },
            file,
            vec![entry("SIG", pt(0.0, y), 600 + n)],
        );
        cs.uuid = id(n);
        root.child_sheets.push(cs);
        root.wires.push(wire(pt(0.0, y), pt(5.0, y)));
    }
    let mut c = empty_sheet();
    c.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    c.labels
        .push(labelled("SIG", pt(0.0, 0.0), LabelType::Hierarchical, 21));
    let idx = indexed(&root, &[("c.sch", c)]);

    let via = |n: u128| InstancePath::from_chain(vec![id(n)]);
    let a = idx.partners(&key("c.sch"), id(21), Some(&via(500)));
    let b = idx.partners(&key("c.sch"), id(21), Some(&via(501)));
    assert_eq!(ids(&a), [id(1100)], "instance A reaches A's entry");
    assert_eq!(ids(&b), [id(1101)], "instance B reaches B's entry");
    assert_ne!(
        idx.nets_in(&key("c.sch"), id(21), Some(&via(500))),
        idx.nets_in(&key("c.sch"), id(21), Some(&via(501)))
    );
}

#[test]
fn class_styles_and_names_follow_the_placement_of_a_child_placed_twice() {
    use signex_types::net_class::NetLineStyle;
    let mut root = empty_sheet();
    for (n, y) in [(500u128, 0.0), (501, 20.0)] {
        let mut cs = child_sheet(
            if n == 500 { "A" } else { "B" },
            "c.sch",
            vec![entry("SIG", pt(0.0, y), 600 + n)],
        );
        cs.uuid = id(n);
        root.child_sheets.push(cs);
        root.wires.push(wire(pt(0.0, y), pt(5.0, y)));
    }
    let mut c = empty_sheet();
    c.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    c.labels
        .push(labelled("SIG", pt(0.0, 0.0), LabelType::Hierarchical, 21));
    let shared = c.wires[0].uuid;
    let idx = indexed(&root, &[("c.sch", c)]);
    let via = |n: u128| InstancePath::from_chain(vec![id(n)]);

    let names = crate::placement_net_names(&idx);
    let (a, b) = (&names[&via(500)][&shared], &names[&via(501)][&shared]);
    assert_ne!(a, b, "each placement names the shared wire's own net");

    let mut class = NetClass::named("Fast");
    class.nets.push(b.clone());
    class.style.line = Some(NetLineStyle::Dashed);
    let styles = crate::placement_class_styles(&idx, &[class]);
    assert!(
        styles[&via(501)].contains_key(&shared),
        "the styled placement draws the style"
    );
    assert!(
        styles
            .get(&via(500))
            .is_none_or(|s| !s.contains_key(&shared)),
        "the other placement does not inherit it"
    );
}

/// #2888: a label reads the chosen name of its net in each placement, an
/// alias label (one that lost the naming) included; with no placement, the
/// net whose class draws a style.
#[test]
fn label_nets_are_the_chosen_net_name_per_placement() {
    use signex_types::net_class::NetLineStyle;
    let mut root = empty_sheet();
    for (n, y) in [(500u128, 0.0), (501, 20.0)] {
        let mut cs = child_sheet(
            if n == 500 { "A" } else { "B" },
            "c.sch",
            vec![entry("SIG", pt(0.0, y), 600 + n)],
        );
        cs.uuid = id(n);
        root.child_sheets.push(cs);
        root.wires.push(wire(pt(0.0, y), pt(5.0, y)));
    }
    let mut c = empty_sheet();
    c.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    c.labels
        .push(labelled("SIG", pt(0.0, 0.0), LabelType::Hierarchical, 21));
    c.labels
        .push(labelled("ALIAS", pt(5.0, 0.0), LabelType::Net, 22));
    let shared = c.wires[0].uuid;
    let idx = indexed(&root, &[("c.sch", c)]);
    let via = |n: u128| InstancePath::from_chain(vec![id(n)]);

    let wires = crate::placement_net_names(&idx);
    let labels = crate::placement_label_nets(&idx);
    for n in [500, 501] {
        let net = &wires[&via(n)][&shared];
        assert_eq!(&labels[&via(n)][&id(21)], net, "placement {n}");
        assert_eq!(&labels[&via(n)][&id(22)], net, "the alias, placement {n}");
    }

    let styled = wires[&via(501)][&shared].clone();
    let mut class = NetClass::named("Fast");
    class.nets.push(styled.clone());
    class.style.line = Some(NetLineStyle::Dashed);
    let flat = crate::label_net_names(&idx, &[class]);
    assert_eq!(flat[&id(21)], styled, "the styled placement's net");
    assert_eq!(flat[&id(22)], styled);
}

#[test]
fn a_power_port_is_a_port_and_its_partner_is_the_same_rail_elsewhere() {
    let mut root = root_with_child("a.sch", vec![]);
    add_lib(&mut root, "P");
    place_power(&mut root, "#PWR1", "P", "VCC", pt(0.0, 0.0));
    root.symbols[0].uuid = id(70);
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    let mut a = empty_sheet();
    add_lib(&mut a, "P");
    place_power(&mut a, "#PWR2", "P", "VCC", pt(0.0, 0.0));
    a.symbols[0].uuid = id(71);
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    let idx = indexed(&root, &[("a.sch", a)]);

    assert!(
        idx.member(&key("root.sch"), id(70), None)
            .expect("power port")
            .is_port()
    );
    assert_eq!(ids(&idx.partners(&key("root.sch"), id(70), None)), [id(71)]);
}

/// Mockup row 58: a power port is listed once, as its port, and the pin
/// count holds the parts' pins alone. Stepping still visits both.
#[test]
fn a_power_port_is_listed_once_and_left_out_of_the_pin_count() {
    let mut root = empty_sheet();
    add_lib(&mut root, "R");
    add_lib(&mut root, "P");
    place(&mut root, "R1", "R", pt(5.0, 0.0));
    root.symbols[0].uuid = id(100);
    place_power(&mut root, "#PWR1", "P", "VCC", pt(0.0, 0.0));
    root.symbols[1].uuid = id(70);
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    let idx = indexed(&root, &[]);
    let net = idx.nets_of(&key("root.sch"), id(100))[0];

    let listed = idx.listed_members(net);
    let port: Vec<_> = listed.iter().filter(|m| m.id == id(70)).collect();
    assert_eq!(port.len(), 1, "{listed:?}");
    assert_eq!(port[0].kind, NetMemberKind::PowerPort);
    assert_eq!(idx.component_pin_count(net), 1);
    assert_eq!(idx.steps(net).len(), 3, "the pin stays a step");
}

#[test]
fn an_auto_name_is_never_trusted_to_find_a_net_again() {
    assert!(is_auto_name("N$12"));
    assert!(!is_auto_name("N$") && !is_auto_name("N$x") && !is_auto_name("VCC"));
    let idx = two_sheet_vcc();
    let net = idx.nets_of(&key("root.sch"), id(1))[0];
    let anchor = idx.anchor_of(net).expect("an anchor");
    assert_eq!(idx.resolve("VCC", &anchor), Some(net));
    let gone = NetAnchor::new(key("root.sch"), id(404), InstancePath::root());
    assert_eq!(idx.resolve("N$1", &gone), None);
}

/// Flat pages, none referencing another: each is its own root.
fn indexed_flat(pages: &[(&str, SchematicSheet)]) -> NetIndex {
    let sheets: HashMap<SheetKey, SchematicSheet> =
        pages.iter().map(|(k, v)| (key(k), v.clone())).collect();
    let resolved = HashMap::new();
    let roots: Vec<ProjectRoot> = pages
        .iter()
        .map(|(k, _)| ProjectRoot { key: key(k) })
        .collect();
    let graph = ProjectGraph {
        sheets: &sheets,
        resolved: &resolved,
        roots: &roots,
    };
    build_project_netlist_indexed(&graph).1
}

/// A resistor on a wire, with a local label `EN` when `labelled`.
fn en_page(wire_uuid: u128, label_uuid: u128, labelled_net: bool) -> SchematicSheet {
    let mut s = empty_sheet();
    add_lib(&mut s, "R");
    place(&mut s, "R1", "R", pt(0.0, 0.0));
    s.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    s.wires[0].uuid = id(wire_uuid);
    if labelled_net {
        s.labels
            .push(labelled("EN", pt(0.0, 0.0), LabelType::Net, label_uuid));
    }
    s
}

#[test]
fn a_live_anchor_beats_an_unrelated_net_that_now_carries_the_name() {
    let before = indexed_flat(&[
        ("p1", en_page(100, 101, true)),
        ("p2", en_page(200, 201, true)),
    ]);
    let net1 = before.nets_of(&key("p1"), id(100))[0];
    assert_eq!(before.net(net1).map(|n| n.name.as_str()), Some("EN"));
    let anchor = NetAnchor::new(key("p1"), id(100), InstancePath::root());

    // Page 1 loses its label: its net is auto-named and page 2's net is `EN`.
    let after = indexed_flat(&[
        ("p1", en_page(100, 101, false)),
        ("p2", en_page(200, 201, true)),
    ]);
    let own = after.nets_of(&key("p1"), id(100))[0];
    assert_eq!(after.resolve("EN", &anchor), Some(own));
}

#[test]
fn power_ports_on_other_sheets_come_before_those_on_the_same_sheet() {
    let mut root = root_with_child("a.sch", vec![]);
    add_lib(&mut root, "P");
    for (n, at) in [(70u128, 0.0), (72, 20.0)] {
        place_power(&mut root, "#PWR", "P", "GND", pt(at, 0.0));
        root.symbols.last_mut().unwrap().uuid = id(n);
        root.wires.push(wire(pt(at, 0.0), pt(at + 5.0, 0.0)));
    }
    let mut a = empty_sheet();
    add_lib(&mut a, "P");
    place_power(&mut a, "#PWR", "P", "GND", pt(0.0, 0.0));
    a.symbols[0].uuid = id(71);
    a.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    let idx = indexed(&root, &[("a.sch", a)]);

    let from_root = idx.partners(&key("root.sch"), id(70), None);
    assert_eq!(
        ids(&idx.jump_ring(&key("root.sch"), id(70), None)),
        [id(71), id(72)]
    );
    assert_eq!(ids(&from_root), [id(72), id(71)], "the plain ring");
}

/// Two global `VCC` labels per sheet, one on each end of a wire.
fn two_label_sheet(base: u128) -> SchematicSheet {
    let mut s = empty_sheet();
    s.wires.push(wire(pt(0.0, 0.0), pt(10.0, 0.0)));
    s.labels
        .push(labelled("VCC", pt(0.0, 0.0), LabelType::Global, base));
    s.labels
        .push(labelled("VCC", pt(10.0, 0.0), LabelType::Global, base + 1));
    s
}

#[test]
fn the_jump_ring_leaves_the_sheet_first_and_still_reaches_every_port() {
    let mut root = two_label_sheet(1);
    root.child_sheets.push(child_sheet("A", "a.sch", vec![]));
    let idx = indexed(&root, &[("a.sch", two_label_sheet(5))]);

    // The plain ring stays on the sheet first; the jump ring leaves it.
    assert_eq!(
        ids(&idx.partners(&key("root.sch"), id(1), None)),
        [id(2), id(5), id(6)]
    );
    assert_eq!(
        ids(&idx.jump_ring(&key("root.sch"), id(1), None)),
        [id(5), id(6), id(2)]
    );
    assert_eq!(
        ids(&idx.jump_ring(&key("a.sch"), id(5), None)),
        [id(1), id(2), id(6)]
    );
}

#[test]
fn a_suffixed_name_is_positional_only_when_its_base_name_exists() {
    let named = |wire: u128, text: &str| {
        let mut s = en_page(wire, wire + 1, false);
        s.labels
            .push(labelled(text, pt(0.0, 0.0), LabelType::Net, wire + 1));
        s
    };
    let gone = NetAnchor::new(key("p1"), id(404), InstancePath::root());
    let lone = indexed_flat(&[("p1", named(100, "DATA_1"))]);
    assert!(
        lone.resolve("DATA_1", &gone).is_some(),
        "no DATA net: DATA_1 is a real name"
    );
    let dup = indexed_flat(&[("p1", named(100, "EN")), ("p2", named(200, "EN"))]);
    assert!(
        dup.resolve("EN_2", &gone).is_none(),
        "EN exists: EN_2 is a dedup suffix"
    );
}

#[test]
fn an_anchor_stays_on_its_own_placements_net_even_when_the_name_changes() {
    let mut root = empty_sheet();
    for (n, name, y) in [(500u128, "A", 20.0), (501, "B", 40.0)] {
        let mut cs = child_sheet(name, "c.sch", vec![entry("SIG", pt(0.0, y), 600 + n)]);
        cs.uuid = id(n);
        root.child_sheets.push(cs);
        root.wires.push(wire(pt(0.0, y), pt(5.0, y)));
    }
    let mut c = empty_sheet();
    c.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    c.labels
        .push(labelled("SIG", pt(0.0, 0.0), LabelType::Hierarchical, 21));
    let idx = indexed(&root, &[("c.sch", c)]);
    let via_b = InstancePath::from_chain(vec![id(501)]);
    let b_net = idx.nets_in(&key("c.sch"), id(21), Some(&via_b))[0];
    let anchor = idx.anchor_in(b_net, &key("c.sch"), id(21)).expect("anchor");
    assert_eq!(anchor.occurrence, via_b);
    // Whatever the net is called now, B's anchor reads B's net, never A's.
    assert_eq!(idx.resolve("renamed", &anchor), Some(b_net));
    let sets = idx.highlight_elements(b_net);
    assert!(sets.contains_key(&(key("c.sch"), via_b.clone())));
    assert!(!sets.contains_key(&(key("c.sch"), InstancePath::from_chain(vec![id(500)]))));
    assert_eq!(
        idx.placements(&key("c.sch")),
        [InstancePath::from_chain(vec![id(500)]), via_b],
        "both placements, in walk order, even before any member names them"
    );
}

/// U1 with pin 1 and pin 2, each wired to its own resistor, plus optionally an
/// unrelated net far to the left that sorts first.
fn u1_sheet(extra_net_first: bool) -> SchematicSheet {
    let mut s = empty_sheet();
    add_lib(&mut s, "R");
    add_lib(&mut s, "U");
    s.lib_symbols
        .get_mut("U")
        .unwrap()
        .pins
        .push(lib_pin("2", pt(0.0, -10.0)));
    place(&mut s, "U1", "U", pt(0.0, 0.0));
    s.symbols[0].uuid = id(900);
    for (y, name) in [(0.0, "R1"), (10.0, "R2")] {
        place(&mut s, name, "R", pt(5.0, y));
        s.wires.push(wire(pt(0.0, y), pt(5.0, y)));
        s.wires.last_mut().unwrap().uuid = id(910 + y as u128);
    }
    if extra_net_first {
        place(&mut s, "R9", "R", pt(-45.0, 0.0));
        s.wires.push(wire(pt(-50.0, 0.0), pt(-45.0, 0.0)));
        s.wires.last_mut().unwrap().uuid = id(999);
    }
    s
}

#[test]
fn a_symbol_anchor_stays_on_its_own_pins_net_when_auto_names_renumber() {
    let before = indexed_flat(&[("p", u1_sheet(false))]);
    let pin2_net = before
        .pin_near(&key("p"), pt(0.0, 10.0), 0.5, None)
        .expect("pin 2")
        .0;
    let name = before.net(pin2_net).unwrap().name.clone();
    assert!(is_auto_name(&name));
    let anchor = before
        .anchor_in(pin2_net, &key("p"), id(900))
        .expect("anchor");

    // An unrelated net sorts first: every auto name shifts by one.
    let after = indexed_flat(&[("p", u1_sheet(true))]);
    let now = after
        .pin_near(&key("p"), pt(0.0, 10.0), 0.5, None)
        .expect("pin 2")
        .0;
    assert_ne!(after.net(now).unwrap().name, name, "the name moved");
    assert_eq!(after.resolve(&name, &anchor), Some(now));
}

/// Every pin of a part is listed, wired or not, with its name; a wired pin
/// carries its net and an unconnected one is listed on no net.
#[test]
fn components_list_every_pin_with_its_name_and_the_net_of_each_wired_one() {
    let mut root = empty_sheet();
    add_lib(&mut root, "IC");
    if let Some(lib) = root.lib_symbols.get_mut("IC") {
        lib.pins = vec![lib_pin("14", pt(0.0, 0.0)), lib_pin("9", pt(0.0, 10.0))];
        lib.pins[0].pin.name = "VOS".into();
        lib.pins[1].pin.name = "SS/TR".into();
    }
    place(&mut root, "U1", "IC", pt(0.0, 0.0));
    root.symbols[0].uuid = id(7);
    root.symbols[0].value = "TPS62130".into();
    root.symbols[0].footprint = "QFN-16".into();
    root.wires.push(wire(pt(0.0, 0.0), pt(5.0, 0.0)));
    root.labels
        .push(labelled("VOUT_3V3", pt(5.0, 0.0), LabelType::Net, 8));
    let index = indexed(&root, &[]);

    let parts = index.components();
    assert_eq!(parts.len(), 1, "{parts:?}");
    let u1 = &parts[0];
    assert_eq!(
        (
            u1.designator.as_str(),
            u1.value.as_str(),
            u1.footprint.as_str()
        ),
        ("U1", "TPS62130", "QFN-16")
    );
    assert_eq!(u1.pin_count(), 2);
    let wired: Vec<(&str, &str, &str)> = u1
        .pins
        .iter()
        .map(|p| (p.pin.as_str(), p.name.as_str(), p.net_name.as_str()))
        .collect();
    assert_eq!(wired, [("14", "VOS", "VOUT_3V3")]);
    assert_eq!(index.net(u1.pins[0].net).unwrap().name, "VOUT_3V3");
    let open: Vec<(&str, &str)> = u1
        .unconnected
        .iter()
        .map(|p| (p.pin.as_str(), p.name.as_str()))
        .collect();
    assert_eq!(open, [("9", "SS/TR")]);
    assert_eq!(u1.unconnected[0].anchor.id, id(7));
    assert_eq!(u1.unconnected[0].anchor.pin.as_deref(), Some("9"));
}
