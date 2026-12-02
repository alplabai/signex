//! #2569: copper layers numbered by stack position.

use super::*;
use crate::pcb_layer::InnerCopper;

fn def(name: &str) -> LayerDef {
    LayerDef {
        id: 0,
        name: name.into(),
        layer_type: "signal".into(),
        display_name: String::new(),
    }
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("inner"))
}

fn board_of(count: u8) -> Vec<LayerDef> {
    let mut layers = vec![def("TopCopper")];
    layers.extend((1..count - 1).map(|n| def(&format!("Inner{n}Copper"))));
    layers.push(def("BottomCopper"));
    layers
}

/// 2, 4 and 6 layers: top is 1, the inner layers follow in order, bottom
/// is the count.
#[test]
fn copper_is_numbered_top_first_for_two_four_and_six_layers() {
    for count in [2u8, 4, 6] {
        let order = CopperOrder::of_layers(&board_of(count));
        assert_eq!(order.count(), usize::from(count));
        assert_eq!(order.number(CopperLayer::Top), 1);
        for n in 1..count - 1 {
            assert_eq!(order.number(inner(n)), u32::from(n) + 1, "{count} layers");
        }
        assert_eq!(order.number(CopperLayer::Bottom), u32::from(count));
    }
}

/// Removing a layer from the stack renumbers the bottom at once.
#[test]
fn the_bottom_number_follows_the_layer_count() {
    let six = CopperOrder::of_layers(&board_of(6));
    let four = CopperOrder::of_layers(&board_of(4));
    assert_eq!(six.number(CopperLayer::Bottom), 6);
    assert_eq!(four.number(CopperLayer::Bottom), 4);
}

/// A list with a gap numbers by place, not by the token's index.
#[test]
fn a_gap_in_the_layer_list_numbers_by_place() {
    let layers = [def("TopCopper"), def("Inner3Copper"), def("BottomCopper")];
    let order = CopperOrder::of_layers(&layers);
    assert_eq!(order.number(inner(3)), 2);
    assert_eq!(order.number(CopperLayer::Bottom), 3);
}

/// No copper listed: the two-layer default.
#[test]
fn a_board_without_copper_has_two_layers() {
    let order = CopperOrder::of_layers(&[]);
    assert_eq!(order, CopperOrder::default());
    assert_eq!(order.number(CopperLayer::Bottom), 2);
    let none: Vec<CopperLayer> = Vec::new();
    assert_eq!(CopperOrder::from_layers(none), CopperOrder::default());
}

/// A layer the board does not list takes the place it would have.
#[test]
fn an_unlisted_layer_takes_its_place_among_the_listed() {
    let order = CopperOrder::of_layers(&[def("TopCopper"), def("Inner1Copper")]);
    assert_eq!(order.number(CopperLayer::Bottom), 3);
    let order = CopperOrder::from_layers([CopperLayer::Bottom, CopperLayer::Top, CopperLayer::Top]);
    assert_eq!(order.layers(), &[CopperLayer::Top, CopperLayer::Bottom]);
}

/// #3331: the stack name the output files carry is `L` and the number.
#[test]
fn the_stack_name_is_l_and_the_number_for_two_four_and_six_layers() {
    for count in [2u8, 4, 6] {
        let order = CopperOrder::of_layers(&board_of(count));
        assert_eq!(order.name(CopperLayer::Top), "L1");
        for n in 1..count - 1 {
            assert_eq!(order.name(inner(n)), format!("L{}", n + 1));
        }
        assert_eq!(order.name(CopperLayer::Bottom), format!("L{count}"));
    }
}
