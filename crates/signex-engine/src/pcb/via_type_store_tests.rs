use pcb_geom::ItemRef;
use signex_types::pcb::{LayerDef, PcbBoard, Point, Via, ViaType};
use signex_types::pcb_stack::{LayerStack, StackViaType};
use signex_types::pcb_via_protection::{Ipc4761, PlugSide, ViaFill, ViaProtection};
use uuid::Uuid;

use super::*;
use crate::pcb::BoardCommandError;
use crate::pcb::primitive_edit::{ViaEdit, via_edit_command};
use crate::pcb::tests::board;
use crate::pcb::via_types::{apply_type_commands, type_of, via_types};

fn through(n: u128, size: (f64, f64)) -> Via {
    Via {
        uuid: Uuid::from_u128(n),
        position: Point::new(n as f64, 0.0),
        diameter: size.0,
        drill: size.1,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        attributes: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn two_layer(vias: Vec<Via>) -> PcbBoard {
    let mut b = board();
    b.layers = ["TopCopper", "BottomCopper"]
        .iter()
        .enumerate()
        .map(|(i, name)| LayerDef {
            id: i as u8,
            name: (*name).into(),
            layer_type: "signal".into(),
            display_name: String::new(),
        })
        .collect();
    b.vias = vias;
    b
}

fn run(b: &mut PcbBoard, commands: Vec<BoardCommand>) -> Vec<BoardCommand> {
    commands
        .into_iter()
        .map(|c| c.apply(b).expect("applies").inverse)
        .collect()
}

fn undo(b: &mut PcbBoard, inverses: Vec<BoardCommand>) {
    for c in inverses.into_iter().rev() {
        c.apply(b).expect("undoes");
    }
}

#[test]
fn storing_a_derived_type_keeps_it_with_the_stack_and_undo_takes_it_away() {
    let mut b = two_layer(vec![through(1, (0.6, 0.3)), through(2, (0.6, 0.3))]);
    let before = serde_json::to_string(&b).unwrap();
    let key = via_types(&b)[0].key();
    let store = store_type_command(&b, key).expect("a derived type to store");
    let inverses = run(&mut b, vec![store]);
    let stored = &b.stackup.as_ref().expect("a stored stack").via_types;
    assert_eq!(stored.len(), 1);
    assert_eq!((stored[0].diameter_mm, stored[0].drill_mm), (0.6, 0.3));
    let types = via_types(&b);
    assert_eq!(types[0].stored, Some(0), "{types:?}");
    assert_eq!(types.len(), 1, "the vias are of the stored type: {types:?}");
    assert_eq!(type_of(&types, &b.vias[0]), Some(0));
    assert!(store_type_command(&b, key).is_none(), "stored once");
    undo(&mut b, inverses);
    assert_eq!(serde_json::to_string(&b).unwrap(), before, "undo is exact");
}

/// A stored type keeps its own size: overriding most of its vias does not
/// move it (the trap a derived type has).
#[test]
fn a_stored_type_keeps_its_size_when_most_vias_override_it() {
    let mut b = two_layer(vec![through(1, (0.6, 0.3))]);
    let key = via_types(&b)[0].key();
    let store = store_type_command(&b, key).unwrap();
    run(&mut b, vec![store]);
    b.vias.push(through(2, (0.8, 0.4)));
    b.vias.push(through(3, (0.8, 0.4)));
    let types = via_types(&b);
    assert_eq!((types[0].diameter, types[0].drill), (0.6, 0.3));
    assert_eq!(types.len(), 1, "every through via is of the stored type");
}

#[test]
fn removing_a_stored_type_leaves_its_vias_as_they_are() {
    let mut b = two_layer(vec![through(1, (0.6, 0.3))]);
    let key = via_types(&b)[0].key();
    let store = store_type_command(&b, key).unwrap();
    run(&mut b, vec![store]);
    let vias = b.vias.clone();
    let remove = remove_type_command(&b, key).unwrap();
    run(&mut b, vec![remove]);
    assert_eq!(b.vias, vias);
    assert!(b.stackup.is_none(), "the stack is the derived one again");
    let types = via_types(&b);
    assert_eq!(types[0].stored, None);
    assert!(remove_type_command(&b, key).is_none());
}

/// A stored type's protection follows to its unlocked vias in one step; a
/// locked via keeps its own.
#[test]
fn a_stored_types_protection_follows_to_its_unlocked_vias() {
    let mut locked = through(2, (0.6, 0.3));
    locked.locked = true;
    let mut b = two_layer(vec![through(1, (0.6, 0.3)), locked]);
    let key = via_types(&b)[0].key();
    let store = store_type_command(&b, key).unwrap();
    run(&mut b, vec![store]);
    let filled = Ipc4761::VII.preset().unwrap();
    let commands = type_protection_commands(&b, key, filled).unwrap();
    assert_eq!(commands.len(), 2, "the stack's list and the vias");
    run(&mut b, commands);
    let stored = &b.stackup.as_ref().unwrap().via_types[0];
    assert_eq!(stored.protection.class(), Ipc4761::VII);
    assert_eq!(ViaProtection::of_via(&b.vias[0]).class(), Ipc4761::VII);
    // The locked via keeps its own: no settings, covered both sides (#4469).
    assert_eq!(ViaProtection::of_via(&b.vias[1]).class(), Ipc4761::IB);
    let types = via_types(&b);
    assert_eq!(type_of(&types, &b.vias[0]), Some(0));
    assert_ne!(type_of(&types, &b.vias[1]), Some(0), "the locked via");
}

/// A type as a board stored it before #4469: no `protection` table.
fn old_stored_type() -> StackViaType {
    serde_json::from_value(serde_json::json!({
        "kind": "through", "from": "TopCopper", "to": "BottomCopper",
        "diameter_mm": 0.6, "drill_mm": 0.3
    }))
    .expect("an old stored type")
}

fn with_types(mut b: PcbBoard, types: Vec<StackViaType>) -> PcbBoard {
    b.stackup = Some(LayerStack {
        via_types: types,
        ..LayerStack::derived(&b.layers, b.thickness)
    });
    b
}

/// #4469: a type stored with no tenting is covered, as the vias with no
/// settings it was made from: they stay of that type, picking it writes no
/// open side, and an edit of its protection still reaches them.
#[test]
fn vias_with_no_settings_stay_of_an_old_stored_type() {
    let old = old_stored_type();
    assert_eq!(old.protection, ViaProtection::COVERED);
    let b = two_layer(vec![through(1, (0.6, 0.3)), through(2, (0.8, 0.4))]);
    let mut b = with_types(b, vec![old]);
    let types = via_types(&b);
    assert_eq!(types.len(), 1, "no type derived beside it: {types:?}");
    assert_eq!(type_of(&types, &b.vias[0]), Some(0));
    assert_eq!(type_of(&types, &b.vias[1]), Some(0), "an own size only");
    let items = [ItemRef::Via(Uuid::from_u128(2))];
    let commands = apply_type_commands(&b, &items, &types[0]).unwrap();
    run(&mut b, commands);
    let picked = b.vias[1].attributes;
    assert!(picked.top.tented && picked.bottom.tented, "no side opened");
    assert_eq!(b.vias[1].attributes, b.vias[0].attributes);
    let filled = Ipc4761::VIB.preset().unwrap();
    let commands = type_protection_commands(&b, types[0].key(), filled).unwrap();
    assert_eq!(commands.len(), 2, "the stack's list and the vias");
    run(&mut b, commands);
    for via in &b.vias {
        assert_eq!(ViaProtection::of_via(via).class(), Ipc4761::VIB);
    }
    assert_eq!(type_of(&via_types(&b), &b.vias[0]), Some(0));
}

/// A via marked open is not of an old stored type: it reads as a type
/// derived from it, after the stored one.
#[test]
fn an_open_via_is_not_of_an_old_stored_type() {
    let mut open = through(2, (0.6, 0.3));
    open.attributes.top.tented = false;
    open.attributes.bottom.tented = false;
    let b = two_layer(vec![through(1, (0.6, 0.3)), open]);
    let b = with_types(b, vec![old_stored_type()]);
    let types = via_types(&b);
    assert_eq!(types.len(), 2, "{types:?}");
    assert_eq!(type_of(&types, &b.vias[0]), Some(0));
    assert_eq!(type_of(&types, &b.vias[1]), Some(1));
    assert_eq!(types[1].stored, None);
    assert_eq!(types[1].protection.class(), Ipc4761::Open);
}

#[test]
fn a_type_with_an_end_off_the_board_or_bad_sizes_is_refused() {
    let mut b = two_layer(Vec::new());
    let good = StackViaType {
        kind: ViaType::Through,
        from: "TopCopper".into(),
        to: "BottomCopper".into(),
        diameter_mm: 0.6,
        drill_mm: 0.3,
        protection: ViaProtection::default(),
        read: Default::default(),
    };
    let off_board = StackViaType {
        to: "Inner3Copper".into(),
        ..good.clone()
    };
    let wide_drill = StackViaType {
        drill_mm: 0.7,
        ..good.clone()
    };
    for (bad, index) in [(off_board, 1), (wide_drill, 1)] {
        let command = BoardCommand::SetViaTypes {
            types: vec![good.clone(), bad],
        };
        assert_eq!(
            command.apply(&mut b).map(|_| ()),
            Err(BoardCommandError::ViaTypeInvalid { index })
        );
    }
    assert!(b.stackup.is_none(), "nothing written");
}

/// Applying a stored type sets fill, plug side and cap with the rest, and
/// the Fill, Plug From and Cap edits set one each.
#[test]
fn a_type_and_the_protection_edits_set_fill_plug_and_cap() {
    let mut b = two_layer(vec![through(1, (0.6, 0.3)), through(2, (0.6, 0.3))]);
    b.stackup = Some(LayerStack {
        via_types: vec![StackViaType {
            kind: ViaType::Through,
            from: "TopCopper".into(),
            to: "BottomCopper".into(),
            diameter_mm: 0.5,
            drill_mm: 0.25,
            protection: ViaProtection {
                fill: ViaFill::Plugged,
                plug_from: PlugSide::Both,
                ..ViaProtection::default()
            },
            read: Default::default(),
        }],
        ..LayerStack::derived(&b.layers, b.thickness)
    });
    let types = via_types(&b);
    assert_eq!(types[0].stored, Some(0));
    let items = [ItemRef::Via(Uuid::from_u128(1))];
    let apply = apply_type_commands(&b, &items, &types[0]).unwrap();
    run(&mut b, apply);
    assert_eq!(ViaProtection::of_via(&b.vias[0]).class(), Ipc4761::IIIB);
    assert_eq!(type_of(&via_types(&b), &b.vias[0]), Some(0));

    let id = [Uuid::from_u128(2)];
    let fill = via_edit_command(&b, &id, ViaEdit::Fill(ViaFill::Plugged)).unwrap();
    run(&mut b, fill.into_iter().collect());
    let side = via_edit_command(&b, &id, ViaEdit::PlugFrom(PlugSide::Bottom)).unwrap();
    run(&mut b, side.into_iter().collect());
    assert_eq!(b.vias[1].attributes.plug_from, PlugSide::Bottom);
    let resin = via_edit_command(&b, &id, ViaEdit::Fill(ViaFill::Resin)).unwrap();
    run(&mut b, resin.into_iter().collect());
    assert_eq!(
        b.vias[1].attributes.plug_from,
        PlugSide::Top,
        "a fill that is not a plug drops the plug side"
    );
    let cap = via_edit_command(&b, &id, ViaEdit::Capped(true)).unwrap();
    run(&mut b, cap.into_iter().collect());
    assert_eq!(ViaProtection::of_via(&b.vias[1]).class(), Ipc4761::VII);
}
