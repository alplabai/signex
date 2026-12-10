//! #3779: a command that puts whole footprints back refuses pads whose uuid
//! the board already uses, as adding a footprint does, so a board never
//! holds two pads sharing a uuid that its save would refuse.

use signex_types::pcb::Footprint;
use uuid::Uuid;

use super::tests::{FP_A, FP_B, board, id, snapshot};
use super::*;

const PAD_A1: &str = "00000000-0000-0000-0000-0000000000a1";

/// FP_A's copy under a new uuid, its pads still FP_A's.
fn copy_of_a() -> Footprint {
    let mut copy = board().footprints[0].clone();
    copy.uuid = Uuid::from_u128(0xbeef);
    copy
}

fn refused(command: BoardCommand, pad: Uuid) {
    let mut b = board();
    let before = snapshot(&b);
    assert_eq!(
        command.clone().apply(&mut b),
        Err(BoardCommandError::PadAlreadyPresent(pad)),
        "{command:?}"
    );
    assert_eq!(snapshot(&b), before, "a refused command changes nothing");
}

#[test]
fn restoring_a_footprint_whose_pad_is_on_another_is_refused() {
    let restore = BoardCommand::RestoreItems {
        items: vec![RemovedItem {
            index: 2,
            item: BoardItem::Footprint(copy_of_a()),
        }],
    };
    refused(restore, id(PAD_A1));
}

#[test]
fn restoring_a_footprint_whose_own_pads_share_a_uuid_is_refused() {
    let mut copy = copy_of_a();
    let shared = Uuid::from_u128(0xd1);
    for pad in &mut copy.pads {
        pad.uuid = shared;
    }
    let restore = BoardCommand::RestoreItems {
        items: vec![RemovedItem {
            index: 2,
            item: BoardItem::Footprint(copy),
        }],
    };
    refused(restore, shared);
}

#[test]
fn putting_back_a_whole_footprint_with_another_ones_pad_is_refused() {
    let mut whole = board().footprints[1].clone();
    whole.pads = board().footprints[0].pads[..1].to_vec();
    assert_eq!(whole.uuid, id(FP_B));
    let restore = BoardCommand::RestoreFootprint {
        footprint: Box::new(whole),
    };
    refused(restore, id(PAD_A1));
}

/// The inverses still undo: a delete and a replace of FP_A put its own pads
/// back.
#[test]
fn undoing_a_delete_or_a_replace_still_puts_the_pads_back() {
    let mut b = board();
    let before = snapshot(&b);
    let deleted = BoardCommand::DeleteItems {
        items: vec![BoardItemId::Footprint(id(FP_A))],
    }
    .apply(&mut b)
    .expect("delete");
    deleted.inverse.apply(&mut b).expect("undo the delete");
    assert_eq!(snapshot(&b), before);

    let mut with = b.footprints[1].clone();
    with.uuid = Uuid::from_u128(0xc0);
    with.layer = "TopCopper".into();
    with.pads = b.footprints[0].pads.clone();
    for (n, pad) in with.pads.iter_mut().enumerate() {
        pad.uuid = Uuid::from_u128(0xe1 + n as u128);
    }
    let replaced = BoardCommand::ReplaceFootprint {
        footprint: id(FP_A),
        with: Box::new(with),
    }
    .apply(&mut b)
    .expect("replace");
    replaced.inverse.apply(&mut b).expect("undo the replace");
    assert_eq!(snapshot(&b), before);
}
