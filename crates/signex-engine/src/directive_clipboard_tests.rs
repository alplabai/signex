//! #4359: copy and paste carry the sheet directives (Net Parameters,
//! Differential Pair, Net Blanket, Compile Mask) with every field, under
//! fresh ids, as one undo step; Cut takes them, Smart Paste repeats them,
//! the clipboard text and snippets keep them. The directives are built from
//! their file form, so a field added later takes its default here.

use crate::test_support::test_sheet;
use crate::{CopiedSelection, Engine, PlacementPayload};
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{Label, LabelType, Point, SchDirective, SelectedItem, SelectedKind};
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x4359_0000 + n)
}

fn directive(value: serde_json::Value) -> SchDirective {
    serde_json::from_value(value).expect("a directive")
}

fn net_parameters() -> SchDirective {
    directive(serde_json::json!({
        "type": "net_parameters",
        "uuid": id(1),
        "position": Point::new(50.8, 25.4),
        "net_class": "POWER",
        "diff_pair_class": "USB",
        "rules": { "width_mm": 0.8, "clearance_mm": 0.3 },
        "show_on_flag": true,
        "display": "tag",
    }))
}

fn diff_pair() -> SchDirective {
    directive(serde_json::json!({
        "type": "diff_pair",
        "uuid": id(2),
        "position": Point::new(30.48, 25.4),
        "class": "USB",
    }))
}

fn blanket(pour_net: &str) -> SchDirective {
    directive(serde_json::json!({
        "type": "blanket",
        "uuid": id(3),
        "start": Point::new(10.16, 10.16),
        "end": Point::new(40.64, 30.48),
        "net_class": "SW_NODE",
        "erc_exclusions": ["builtin::unused_pin"],
        "track_width": 1.0,
        "pour": "keep_short",
        "include_edge_nets": true,
        "board_pour": { "net": pour_net, "layers": ["TopCopper"], "priority": 2 },
    }))
}

fn compile_mask() -> SchDirective {
    directive(serde_json::json!({
        "type": "compile_mask",
        "uuid": id(4),
        "start": Point::new(60.96, 10.16),
        "end": Point::new(76.2, 20.32),
    }))
}

fn all_four() -> Vec<SchDirective> {
    vec![net_parameters(), diff_pair(), blanket("FB"), compile_mask()]
}

fn items(directives: &[SchDirective]) -> Vec<SelectedItem> {
    (directives.iter())
        .map(|d| SelectedItem::new(d.uuid(), SelectedKind::Directive))
        .collect()
}

fn engine_with(directives: Vec<SchDirective>) -> Engine {
    let mut sheet = test_sheet();
    sheet.directives = directives;
    Engine::new(sheet).unwrap()
}

fn copied(engine: &Engine, items: &[SelectedItem]) -> CopiedSelection {
    engine
        .copy_selection(items, 1.27, &mut SequentialIds::default())
        .unwrap()
        .expect("something to carry")
}

/// Paste `payload` into `target` with its origin at `at`, as one batch.
fn paste(target: &mut Engine, payload: &PlacementPayload, at: Point) {
    let commands = payload
        .place_commands(at, &mut SequentialIds::default())
        .unwrap();
    target.execute_batch(commands).unwrap();
}

/// `d` moved by `(dx, dy)` under the id `uuid`: what a paste should make.
/// Every stored point of `d`, in order.
fn points_of(d: &SchDirective) -> Vec<Point> {
    let out = std::cell::RefCell::new(Vec::new());
    d.clone().map_points(|p| {
        out.borrow_mut().push(p);
        p
    });
    out.into_inner()
}

/// `now` is `want`: its points within 1e-9 mm (a paste adds and takes the
/// offset in floating point), every other field exactly.
#[track_caller]
fn assert_same(now: &SchDirective, want: &SchDirective) {
    let (got, expected) = (points_of(now), points_of(want));
    assert_eq!(got.len(), expected.len());
    for (g, e) in got.iter().zip(&expected) {
        let close = (g.x - e.x).abs() < 1e-9 && (g.y - e.y).abs() < 1e-9;
        assert!(close, "{g:?} vs {e:?}");
    }
    let next = std::cell::Cell::new(0);
    let mut aligned = now.clone();
    aligned.map_points(|_| {
        let i = next.get();
        next.set(i + 1);
        expected[i]
    });
    assert_eq!(&aligned, want);
}

/// A directive turned or mirrored, as the turn test checks it.
type Image = fn(Point) -> Point;

fn moved(d: &SchDirective, dx: f64, dy: f64, uuid: Uuid) -> SchDirective {
    let mut out = d.clone();
    out.map_points(|p| Point::new(p.x + dx, p.y + dy));
    out.set_uuid(uuid);
    out
}

#[test]
fn every_directive_kind_pastes_with_every_field_under_a_fresh_id_as_one_step() {
    // Pasted back into the sheet that still holds the originals, so every
    // pasted id must pass the batch's id check against them.
    let mut target = engine_with(all_four());
    let copy = copied(&target, &items(&all_four()));
    assert_eq!(copy.payload.item_count(), 4);
    let at = Point::new(copy.origin.x + 25.4, copy.origin.y + 12.7);
    paste(&mut target, &copy.payload, at);

    let all = &target.document().directives;
    assert_eq!(all.len(), 8);
    assert_eq!(all[..4], all_four()[..], "the originals stay");
    for (was, now) in all_four().iter().zip(&all[4..]) {
        assert_ne!(now.uuid(), was.uuid(), "a fresh id");
        assert_same(now, &moved(was, 25.4, 12.7, now.uuid()));
    }
    target.undo().unwrap();
    assert_eq!(target.document().directives, all_four(), "one undo step");
}

#[test]
fn cut_now_takes_a_directive_and_paste_brings_it_back() {
    let item = SelectedItem::new(id(1), SelectedKind::Directive);
    let (cuttable, kept) = crate::partition_cuttable(&[item]);
    assert_eq!(cuttable, [item]);
    assert!(kept.is_empty());

    let mut engine = engine_with(vec![net_parameters()]);
    let copy = copied(&engine, &[item]);
    engine
        .execute(crate::Command::DeleteSelection { items: vec![item] })
        .unwrap();
    assert!(engine.document().directives.is_empty());
    paste(&mut engine, &copy.payload, copy.origin);
    let back = &engine.document().directives;
    assert_eq!(back.len(), 1);
    assert_same(
        &back[0],
        &moved(&net_parameters(), 0.0, 0.0, back[0].uuid()),
    );
}

#[test]
fn a_pasted_blanket_holds_what_lies_under_it_where_it_lands() {
    let source = engine_with(vec![blanket("FB")]);
    let copy = copied(&source, &items(&[blanket("FB")]));
    let mut sheet = test_sheet();
    sheet.wires.push(signex_types::schematic::Wire {
        uuid: id(20),
        start: Point::new(110.0, 120.0),
        end: Point::new(120.0, 120.0),
        ..Default::default()
    });
    let mut target = Engine::new(sheet).unwrap();
    let r = blanket("FB").region().unwrap();
    let shift = (100.0 - r.min_x, 110.0 - r.min_y);
    let at = Point::new(copy.origin.x + shift.0, copy.origin.y + shift.1);
    paste(&mut target, &copy.payload, at);
    let doc = target.document();
    let pasted = &doc.directives[0];
    assert!(pasted.region_contains(doc.wires[0].start));
    assert!(pasted.region_contains(doc.wires[0].end));
}

#[test]
fn a_net_parameters_paste_onto_a_wire_gets_one_stem_dot() {
    let mut sheet = test_sheet();
    sheet.wires.push(signex_types::schematic::Wire {
        uuid: id(21),
        start: Point::new(25.4, 25.4),
        end: Point::new(76.2, 25.4),
        ..Default::default()
    });
    let mut source = Engine::new(sheet).unwrap();
    source
        .execute(crate::Command::PlaceDirective {
            directive: net_parameters(),
        })
        .unwrap();
    let foot = net_parameters().anchor();
    let dots = |engine: &Engine, at: Point| {
        (engine.document().junctions.iter())
            .filter(|j| (j.position.x - at.x).abs() < 1e-6 && (j.position.y - at.y).abs() < 1e-6)
            .count()
    };
    assert_eq!(dots(&source, foot), 1, "the stem's dot");

    // The wire, the directive and its dot, copied together.
    let doc = source.document();
    let mut all: Vec<SelectedItem> = vec![SelectedItem::new(id(21), SelectedKind::Wire)];
    all.push(SelectedItem::new(id(1), SelectedKind::Directive));
    all.extend((doc.junctions.iter()).map(|j| SelectedItem::new(j.uuid, SelectedKind::Junction)));
    let copy = copied(&source, &all);
    let mut target = Engine::new(test_sheet()).unwrap();
    paste(
        &mut target,
        &copy.payload,
        Point::new(copy.origin.x, copy.origin.y + 25.4),
    );
    let landed = Point::new(foot.x, foot.y + 25.4);
    assert_eq!(dots(&target, landed), 1, "one dot, not two");
}

#[test]
fn a_copied_group_turns_its_directives() {
    let source = engine_with(vec![blanket("FB"), net_parameters()]);
    let copy = copied(&source, &items(&[blanket("FB"), net_parameters()]));
    let before = copy.payload.fragment().directives.clone();
    // The payload turns about its origin, the cursor point: clockwise on
    // screen takes (x, y) to (-y, x), and the horizontal mirror to (-x, y).
    let cases: [(PlacementPayload, Image); 2] = [
        (copy.payload.rotate(true).unwrap(), |p| {
            Point::new(-p.y, p.x)
        }),
        (
            copy.payload.mirror(crate::MirrorAxis::Horizontal).unwrap(),
            |p| Point::new(-p.x, p.y),
        ),
    ];
    for (turned, image) in cases {
        let after = &turned.fragment().directives;
        assert_eq!(after.len(), 2);
        for (was, now) in before.iter().zip(after) {
            let mut want = was.clone();
            want.map_points(image);
            assert_same(now, &want);
        }
    }
}

#[test]
fn smart_paste_copies_each_directive_under_ids_of_its_own() {
    let mut source = engine_with(all_four());
    let copy = copied(&source, &items(&all_four()));
    let three = copy
        .payload
        .repeated(3, 25.4, 0.0, &mut SequentialIds::default(), |_, _| None);
    let directives = &three.fragment().directives;
    assert_eq!(directives.len(), 12, "four directives, three times");
    let ids: std::collections::HashSet<Uuid> = directives.iter().map(|d| d.uuid()).collect();
    assert_eq!(ids.len(), 12, "no two share an id");
    let base = copy.payload.fragment().directives[0].anchor();
    for k in 0..3 {
        let at = directives[k * 4].anchor();
        let want = base.x + 25.4 * (k as f64 + 1.0);
        assert!((at.x - want).abs() < 1e-9, "copy {k} at {at:?}");
    }
    // Pasted back into the sheet that holds the originals: the batch's id
    // check passes, so no copy reuses an original's id or another copy's.
    paste(&mut source, &three, copy.origin);
    let all = &source.document().directives;
    assert_eq!(all.len(), 16, "the originals and twelve copies");
    let ids: std::collections::HashSet<Uuid> = all.iter().map(|d| d.uuid()).collect();
    assert_eq!(ids.len(), 16);
}

#[test]
fn a_renamed_smart_paste_moves_a_blankets_pour_to_the_new_net() {
    let mut sheet = test_sheet();
    sheet.directives = vec![blanket("FB")];
    let fb = Label {
        uuid: id(30),
        ..Label::new("FB", Point::new(20.32, 20.32), LabelType::Net)
    };
    sheet.labels.push(fb);
    let source = Engine::new(sheet).unwrap();
    let mut picked = items(&[blanket("FB")]);
    picked.push(SelectedItem::new(id(30), SelectedKind::Label));
    let copy = copied(&source, &picked);
    let rename = |k: u32, label: &Label| Some(format!("{}_{}", label.text, k + 1));
    let two = copy
        .payload
        .repeated(2, 50.8, 0.0, &mut SequentialIds::default(), rename);
    let pours: Vec<String> = (two.fragment().directives.iter())
        .map(|d| match d {
            SchDirective::Blanket {
                board_pour: Some(pour),
                ..
            } => pour.net.clone(),
            _ => panic!("a blanket with a pour"),
        })
        .collect();
    assert_eq!(pours, ["FB_2", "FB_3"]);

    // A pour on a net no label of the copy renames keeps its name.
    let source = engine_with(vec![blanket("VIN")]);
    let copy = copied(&source, &items(&[blanket("VIN")]));
    let two = copy
        .payload
        .repeated(2, 50.8, 0.0, &mut SequentialIds::default(), rename);
    for d in &two.fragment().directives {
        let SchDirective::Blanket {
            board_pour: Some(pour),
            ..
        } = d
        else {
            panic!("a blanket with a pour");
        };
        assert_eq!(pour.net, "VIN");
    }
}

#[test]
fn the_clipboard_text_and_a_snippet_keep_the_directives() {
    let source = engine_with(all_four());
    let copy = copied(&source, &items(&all_four()));
    let text = copy.to_clipboard_text().unwrap();
    let back = CopiedSelection::from_clipboard_text(&text, 1.27)
        .unwrap()
        .unwrap();
    assert_eq!(
        back.payload.fragment().directives,
        copy.payload.fragment().directives
    );

    let snippet = source
        .snippet_sheet(&items(&all_four()), &mut SequentialIds::default())
        .unwrap()
        .expect("a snippet");
    assert_eq!(snippet.directives.len(), 4);
}
