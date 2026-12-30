use super::*;
use crate::pcb_layer::{CopperLayer, TechnicalLayer};

fn mech(n: u8) -> MechanicalLayer {
    MechanicalLayer::new(n).unwrap()
}

#[test]
fn a_pair_is_stored_lower_layer_first_and_names_its_partner() {
    let pair = MechanicalPair::new(mech(15), mech(13)).unwrap();
    assert_eq!((pair.first(), pair.second()), (mech(13), mech(15)));
    assert_eq!(pair.partner(mech(13)), Some(mech(15)));
    assert_eq!(pair.partner(mech(15)), Some(mech(13)));
    assert_eq!(pair.partner(mech(1)), None);
    assert_eq!(MechanicalPair::new(mech(4), mech(4)), None);
}

#[test]
fn a_layer_already_paired_or_a_pair_of_one_layer_is_refused() {
    let pairs = MechanicalPairs::default()
        .with_pair(mech(1), mech(2))
        .unwrap();
    assert_eq!(
        pairs.with_pair(mech(2), mech(3)),
        Err(PairRefusal::AlreadyPaired {
            layer: mech(2),
            partner: mech(1),
        })
    );
    assert_eq!(
        pairs.with_pair(mech(5), mech(5)),
        Err(PairRefusal::SameLayer(mech(5)))
    );
    assert_eq!(pairs.with_pair(mech(2), mech(1)), Ok(pairs.clone()));
    assert_eq!(
        MechanicalPairs::from_numbers([(1, 2), (33, 3)]),
        Err(PairRefusal::NotALayer(33))
    );
}

#[test]
fn pairs_stay_sorted_and_clearing_removes_only_that_pair() {
    let pairs = MechanicalPairs::from_numbers([(13, 15), (2, 1)]).unwrap();
    let numbers: Vec<(u8, u8)> = pairs.clone().into();
    assert_eq!(numbers, [(1, 2), (13, 15)]);
    let cleared = pairs.without(mech(15));
    assert_eq!(cleared.partner(mech(13)), None);
    assert_eq!(cleared.partner(mech(1)), Some(mech(2)));
    assert_eq!(cleared.without(mech(7)), cleared);
}

#[test]
fn flip_moves_a_paired_layer_to_its_partner_and_leaves_the_rest_as_before() {
    let pairs = MechanicalPairs::from_numbers([(13, 15)]).unwrap();
    let m = |n| PcbLayer::Mechanical(mech(n));
    assert_eq!(pairs.flip(m(13)), m(15));
    assert_eq!(pairs.flip(m(15)), m(13));
    assert_eq!(pairs.flip(m(1)), m(1));
    for layer in [
        PcbLayer::Copper(CopperLayer::Top),
        PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        PcbLayer::Technical(TechnicalLayer::EdgeCuts),
    ] {
        assert_eq!(pairs.flip(layer), layer.flipped());
    }
}
