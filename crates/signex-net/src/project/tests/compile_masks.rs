//! #3760 net-5: Compile Masks in the stitched netlist. Only a sheet with a
//! mask is copied, and the stitch reads a masked sheet from its copy and any
//! other sheet as handed.

use std::collections::HashMap;

use signex_types::schematic::{LabelType, SchDirective, SchematicSheet};
use uuid::Uuid;

use super::super::SheetKey;
use super::{add_lib, child_sheet, empty_sheet, label, names, place, pt, stitch, wire};

fn mask(n: u128) -> SchDirective {
    SchDirective::CompileMask {
        uuid: Uuid::from_u128(n),
        start: pt(95.0, -5.0),
        end: pt(115.0, 5.0),
    }
}

/// A one-wire net from (x,0) to (x+10,0) named `name`, with a resistor on
/// its far end.
fn net(sheet: &mut SchematicSheet, name: &str, x: f64, kind: LabelType, reference: &str) {
    sheet.wires.push(wire(pt(x, 0.0), pt(x + 10.0, 0.0)));
    sheet.labels.push(label(name, pt(x, 0.0), kind));
    add_lib(sheet, "R");
    place(sheet, reference, "R", pt(x + 10.0, 0.0));
}

#[test]
fn only_the_sheets_with_a_mask_are_copied() {
    let mut masked = empty_sheet();
    net(&mut masked, "GONE", 100.0, LabelType::Net, "R1");
    masked.directives.push(mask(90));
    let mut plain = empty_sheet();
    net(&mut plain, "KEEP", 0.0, LabelType::Net, "R2");
    let sheets: HashMap<SheetKey, SchematicSheet> = [
        (SheetKey::new("a"), masked),
        (SheetKey::new("b"), plain.clone()),
        (SheetKey::new("c"), plain),
    ]
    .into_iter()
    .collect();

    let copies = crate::directives::masked_sheets(&sheets).expect("sheet a has a mask");

    assert_eq!(
        copies.keys().collect::<Vec<_>>(),
        vec![&SheetKey::new("a")],
        "an unmasked sheet is read from the caller's map, not copied"
    );
    assert!(copies[&SheetKey::new("a")].wires.is_empty());
}

#[test]
fn the_stitch_reads_masked_and_unmasked_sheets_together() {
    let mut root = empty_sheet();
    net(&mut root, "KEEP", 20.0, LabelType::Net, "R1");
    net(&mut root, "GONE_ROOT", 100.0, LabelType::Net, "R2");
    root.directives.push(mask(90));
    for (n, (name, file)) in [("Child", "child.snxsch"), ("Plain", "plain.snxsch")]
        .into_iter()
        .enumerate()
    {
        let mut placement = child_sheet(name, file, Vec::new());
        placement.uuid = Uuid::from_u128(200 + n as u128);
        root.child_sheets.push(placement);
    }

    let mut child = empty_sheet();
    net(&mut child, "CHILD", 0.0, LabelType::Global, "R3");
    net(&mut child, "GONE_CHILD", 100.0, LabelType::Global, "R4");
    child.directives.push(mask(91));
    let mut plain = empty_sheet();
    net(&mut plain, "PLAIN", 0.0, LabelType::Global, "R5");
    let mut children = HashMap::new();
    children.insert("child.snxsch".to_string(), child);
    children.insert("plain.snxsch".to_string(), plain);

    let p = stitch(&root, "root", &children);
    let got = names(&p.netlist);

    assert!(p.issues.is_empty(), "{:?}", p.issues);
    for kept in ["KEEP", "CHILD", "PLAIN"] {
        assert!(got.iter().any(|n| n.ends_with(kept)), "{kept} in {got:?}");
    }
    assert!(!got.iter().any(|n| n.contains("GONE")), "{got:?}");
}
