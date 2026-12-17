//! Costs that must follow the edit, not the edit times the sheet (#3754):
//! lock pruning, deletion, clipboard collection and the local wire fold,
//! counted with `pass_counts`.

use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Label, LabelType, Point, SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

use crate::pass_counts::{Pass, take};
use crate::test_support::test_sheet;
use crate::{Command, Engine, PreWires};

const WIRES: u128 = 40;
const LABELS: u128 = 5;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// `WIRES` short wires on rows of their own, the first `locked` of them
/// locked, and `LABELS` labels off to the side.
fn engine(locked: u128) -> Engine {
    let mut sheet = test_sheet();
    for n in 0..WIRES {
        let y = 5.0 * n as f64;
        sheet.wires.push(Wire {
            uuid: id(1 + n),
            start: Point::new(0.0, y),
            end: Point::new(10.0, y),
            locked: n < locked,
            ..Default::default()
        });
    }
    for n in 0..LABELS {
        sheet.labels.push(Label {
            uuid: id(1_000 + n),
            ..Label::new(
                format!("NET{n}"),
                Point::new(50.0, 5.0 * n as f64),
                LabelType::Net,
            )
        });
    }
    Engine::new(sheet).expect("engine")
}

fn wires() -> Vec<SelectedItem> {
    (0..WIRES)
        .map(|n| SelectedItem::new(id(1 + n), SelectedKind::Wire))
        .collect()
}

fn labels() -> Vec<SelectedItem> {
    (0..LABELS)
        .map(|n| SelectedItem::new(id(1_000 + n), SelectedKind::Label))
        .collect()
}

fn moved(items: Vec<SelectedItem>) -> Command {
    Command::MoveSelection {
        items,
        dx: 5.0,
        dy: 0.0,
        keep_wires: true,
        wiring: DragWiringMode::Auto,
    }
}

#[test]
fn pruning_the_locks_of_a_drag_walks_the_wires_once() {
    let engine = engine(1);
    take(Pass::LockWireLookup);

    let (pruned, skipped) = engine.without_locked(moved(wires()));

    assert_eq!(take(Pass::LockWireLookup), 1);
    let Some(Command::MoveSelection { items, .. }) = pruned else {
        panic!("the free wires remain");
    };
    assert_eq!(items, wires()[1..].to_vec());
    assert_eq!(skipped, vec!["wire (0.00, 0.00)".to_string()]);
}

#[test]
fn a_lock_check_names_only_the_locked_objects_it_touches() {
    let engine = engine(WIRES);
    take(Pass::LockName);

    let refusal = engine.lock_refusal(&Command::SetWireWidth {
        wire_id: id(3),
        width_mm: 0.5,
    });
    assert!(refusal.is_some_and(|text| text.contains("wire (0.00, 10.00)")));
    assert_eq!(take(Pass::LockName), 1, "one locked wire touched");

    let (pruned, skipped) = engine.without_locked(moved(wires()[..2].to_vec()));
    assert!(pruned.is_none());
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    assert_eq!(take(Pass::LockName), 2, "two locked wires touched");
}

#[test]
fn deleting_many_items_retains_each_collection_once() {
    let mut engine = engine(0);
    let items: Vec<SelectedItem> = wires().into_iter().chain(labels()).collect();
    take(Pass::DeleteRetain);

    engine
        .execute(Command::DeleteSelection { items })
        .expect("delete");

    assert_eq!(take(Pass::DeleteRetain), 2, "wires and labels, once each");
    assert!(engine.document().wires.is_empty());
    assert!(engine.document().labels.is_empty());
}

#[test]
fn copying_many_items_looks_each_collection_up_once_in_selection_order() {
    let engine = engine(0);
    let items: Vec<SelectedItem> = wires().into_iter().rev().chain(labels()).collect();
    take(Pass::ClipboardLookup);

    let clipboard = engine.collect_selection_clipboard(&items);

    assert_eq!(
        take(Pass::ClipboardLookup),
        2,
        "wires and labels, once each"
    );
    let copied: Vec<Uuid> = clipboard.wires.iter().map(|w| w.uuid).collect();
    let selected: Vec<Uuid> = wires().iter().rev().map(|item| item.uuid).collect();
    assert_eq!(copied, selected, "the selection's order is kept");
    assert_eq!(clipboard.labels.len(), LABELS as usize);
}

#[test]
fn a_local_fold_finds_the_occupied_points_once() {
    let mut sheet = test_sheet();
    for n in 0..4_u8 {
        let x = 10.0 * f64::from(n);
        sheet.wires.push(Wire {
            uuid: id(1 + u128::from(n)),
            start: Point::new(x, 0.0),
            end: Point::new(x + 10.0, 0.0),
            ..Default::default()
        });
    }
    let mut engine = Engine::new(sheet).expect("engine");
    // Before the edit there were no wires, so every end is new.
    let pre = PreWires::new(&[]);
    take(Pass::OccupiedPoints);

    assert!(engine.merge_collinear_wires_near(&pre));

    assert_eq!(engine.document().wires.len(), 1, "the chain folds into one");
    assert_eq!(take(Pass::OccupiedPoints), 1);
}
