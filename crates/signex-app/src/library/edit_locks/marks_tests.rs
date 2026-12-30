//! Lock marks of the Library Browser (#3437, mockup row 222): which rows get
//! an icon, and when it clears.

use std::path::Path;

use signex_library::RowId;
use signex_library::ports::{HeldRow, RowAt};
use uuid::Uuid;

use super::{EditLocks, RowHolders};

const LIBRARY: &str = "Shared.snxlib";

fn listed(row: Uuid, holder: &str, mine: bool) -> HeldRow {
    HeldRow {
        at: RowAt {
            table: "R".into(),
            row: RowId::from_uuid(row),
        },
        holder: holder.into(),
        mine,
    }
}

/// A list of `locks` asked for and answered.
fn list(locks: &mut EditLocks, answer: Vec<HeldRow>) {
    let generation = locks.begin_list(Path::new(LIBRARY));
    assert!(
        locks
            .listed(Path::new(LIBRARY), generation, Ok(answer))
            .is_ok()
    );
}

#[test]
fn a_row_another_user_holds_is_marked_with_their_name_and_your_own_is_not() {
    let (theirs, mine) = (Uuid::now_v7(), Uuid::now_v7());
    let holders = RowHolders::from_listed(vec![
        listed(theirs, "Ada Lovelace", false),
        listed(mine, "Me", true),
    ]);

    assert_eq!(holders.holder_of("R", theirs), Some("Ada Lovelace"));
    assert_eq!(
        holders.holder_of("R", mine),
        None,
        "no icon on your own row"
    );
    assert_eq!(holders.holder_of("Other", theirs), None, "the table counts");
    assert_eq!(holders.holder_of("R", Uuid::now_v7()), None);
}

#[test]
fn the_next_list_clears_the_icon_of_a_released_lock() {
    let row = Uuid::now_v7();
    let mut locks = EditLocks::default();
    assert!(
        locks.holders(Path::new(LIBRARY)).is_none(),
        "none before a list"
    );

    list(&mut locks, vec![listed(row, "Ada Lovelace", false)]);
    let marked = locks.holders(Path::new(LIBRARY)).expect("listed");
    assert_eq!(marked.holder_of("R", row), Some("Ada Lovelace"));

    list(&mut locks, Vec::new());
    let cleared = locks.holders(Path::new(LIBRARY)).expect("listed");
    assert_eq!(cleared.holder_of("R", row), None);
}

#[test]
fn a_list_overtaken_by_a_newer_one_is_dropped() {
    let row = Uuid::now_v7();
    let mut locks = EditLocks::default();
    let older = locks.begin_list(Path::new(LIBRARY));
    let newer = locks.begin_list(Path::new(LIBRARY));

    locks
        .listed(Path::new(LIBRARY), newer, Ok(Vec::new()))
        .expect("applied");
    locks
        .listed(
            Path::new(LIBRARY),
            older,
            Ok(vec![listed(row, "Ada Lovelace", false)]),
        )
        .expect("dropped without an error");

    let holders = locks.holders(Path::new(LIBRARY)).expect("listed");
    assert_eq!(holders.holder_of("R", row), None, "the older list lost");
}

#[test]
fn a_list_that_failed_shows_no_icons() {
    let row = Uuid::now_v7();
    let mut locks = EditLocks::default();
    list(&mut locks, vec![listed(row, "Ada Lovelace", false)]);

    let generation = locks.begin_list(Path::new(LIBRARY));
    let failed = locks.listed(Path::new(LIBRARY), generation, Err("offline".into()));

    assert_eq!(failed, Err("offline".to_string()));
    assert!(
        locks.holders(Path::new(LIBRARY)).is_none(),
        "an unknown holder is not shown"
    );
}
