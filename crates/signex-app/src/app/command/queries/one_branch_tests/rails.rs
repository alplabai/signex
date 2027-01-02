//! The rename of a power rail over a project is made from one state of it
//! (#4445): it waits as an export does and checks again before it changes a
//! sheet.

use std::time::Duration;

use iced::Task;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{CLOSED, OPEN, Scene, brought_by, write_sheet};
use crate::app::Message;

/// The port the rename is typed on.
const PORT: Uuid = Uuid::from_u128(0xa444500);
const RAIL: &str = "+3V3";

/// The sheet `id` with `ports` ports of the rail. The first one of the open
/// sheet is [`PORT`].
fn page(id: u128, ports: usize) -> SchematicSheet {
    let port = |row: usize| Symbol {
        uuid: Uuid::from_u128((id << 8) + row as u128),
        lib_id: "power:bar".into(),
        value: RAIL.into(),
        position: Point::new(40.0, 40.0 + 10.0 * row as f64),
        is_power: true,
        ..Symbol::default()
    };
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        symbols: (0..ports).map(port).collect(),
        ..SchematicSheet::default()
    }
}

/// One port on each sheet; the other branch has two on each.
fn rail_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, page(0xa4445, 1));
    write_sheet(dir.path(), CLOSED, page(0xb4445, 1));
    Scene::of(dir, &[OPEN, CLOSED], page(0xa4445, 1))
}

/// The switch landed. The task holds the reload of the open sheet.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, page(0xa4445, 2));
    write_sheet(&scene.folder, CLOSED, page(0xb4445, 2));
    scene.land_switch(&[OPEN, CLOSED])
}

/// Type `new` as the name of the rail on the open sheet.
fn rename(scene: &mut Scene, new: &str) -> Task<Message> {
    let sheet = scene.folder.join(OPEN);
    let rename = scene.app.rail_rename_on(&sheet, PORT, new);
    scene.app.rename_rail(rename.expect("the port of a rail"));
    scene.app.start_rail_rename()
}

/// The names of the ports on the open sheet and on the closed one.
fn names(scene: &Scene) -> [Vec<String>; 2] {
    [OPEN, CLOSED].map(|name| {
        let path = scene.folder.join(name);
        let of = |sheet: &SchematicSheet| {
            let symbols = sheet.symbols.iter();
            symbols.map(|symbol| symbol.value.clone()).collect()
        };
        if let Some(engine) = scene.app.document_state.engines.get(&path) {
            return of(engine.document());
        }
        let text = std::fs::read_to_string(&path).expect("read the sheet");
        of(&SnxSchematic::parse(&text).expect("parse the sheet").sheet)
    })
}

fn assert_untouched(scene: &Scene) {
    let names = names(scene);
    assert!(names.iter().flatten().all(|name| name == RAIL), "{names:?}");
    let closed = scene.folder.join(CLOSED);
    let engines = &scene.app.document_state.engines;
    assert!(!engines.contains_key(&closed), "the closed sheet is loaded");
}

/// The rename to `new` was refused, and Messages says each of `words`.
fn assert_refused(scene: &Scene, new: &str, words: &[&str]) {
    assert_untouched(scene);
    let rails = &scene.app.document_state.rail_rename;
    assert!(rails.running.is_none() && rails.queue.is_empty());
    assert!(!scene.is_waiting(), "it still waits");
    let head = format!("was not renamed to {new} on any sheet: ");
    let line = crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .find(|text| text.contains(&head))
        .expect("the refusal is in Messages");
    for word in words {
        assert!(line.contains(word), "it does not say {word:?}: {line}");
    }
}

fn renamed(new: &str, ports: usize) -> [Vec<String>; 2] {
    [vec![new.to_string(); ports], vec![new.to_string(); ports]]
}

#[test]
fn a_rail_rename_waits_for_the_reload_and_takes_the_new_branch() {
    let mut scene = rail_scene();
    let reloads = switch(&mut scene);

    let run = rename(&mut scene, "+3V3_A");
    assert!(scene.is_waiting(), "it did not wait");
    assert_untouched(&scene);
    scene.settle(reloads);
    scene.settle(run);

    assert_eq!(names(&scene), renamed("+3V3_A", 2));
    assert!(scene.app.agent.readings.is_empty());
}

#[test]
fn a_rail_rename_whose_project_changed_while_it_read_reads_again() {
    let mut scene = rail_scene();
    let run = rename(&mut scene, "+3V3_B");
    let read = brought_by(run);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(scene.is_waiting(), "it went on with what it had read");
    assert_untouched(&scene);
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(names(&scene), renamed("+3V3_B", 2));
}

/// The closed sheet is looked at once more before the write; the switch lands
/// in between.
#[test]
fn a_rail_rename_whose_project_changed_before_its_write_reads_again() {
    let mut scene = rail_scene();
    let run = rename(&mut scene, "+3V3_C");
    let read = brought_by(run);
    let look = scene.report(read);
    let looked = brought_by(look);
    let reloads = switch(&mut scene);

    let left = scene.report(looked);

    assert!(scene.is_waiting(), "it went on with what it had read");
    assert_untouched(&scene);
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(names(&scene), renamed("+3V3_C", 2));
}

#[test]
fn a_rail_rename_beside_a_sheet_left_behind_is_refused_by_its_name() {
    let _ = crate::diagnostics::init_logging();
    let mut scene = rail_scene();
    let reloads = switch(&mut scene);
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);

    let run = rename(&mut scene, "+3V3_BEHIND");
    scene.settle(run);

    assert_refused(&scene, "+3V3_BEHIND", &["before the branch switch", OPEN]);
}

#[test]
fn a_rail_rename_with_no_time_left_is_refused_by_the_name_of_the_document() {
    let _ = crate::diagnostics::init_logging();
    let mut scene = rail_scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let run = rename(&mut scene, "+3V3_LATE");
    scene.settle(run);

    assert_refused(&scene, "+3V3_LATE", &["is still being read again", OPEN]);
}

/// With no time to wait, a rename that waited would be refused.
#[test]
fn with_no_switch_no_rail_rename_waits() {
    let mut scene = rail_scene();
    scene.app.agent.read_wait = Duration::ZERO;

    let run = rename(&mut scene, "+3V3_D");
    scene.settle(run);

    assert_eq!(names(&scene), renamed("+3V3_D", 1));
}

/// A rename waits in its place: one typed after it starts when it ended.
#[test]
fn a_second_rail_rename_waits_behind_the_first() {
    let mut scene = rail_scene();
    let reloads = switch(&mut scene);
    let run = rename(&mut scene, "+3V3_E");
    let second = rename(&mut scene, "+3V3_F");
    assert_eq!(scene.app.document_state.rail_rename.queue.len(), 1);

    scene.settle(reloads);
    scene.settle(run);
    scene.settle(second);

    // The second one was typed on a port that has another name by then.
    assert_eq!(names(&scene), renamed("+3V3_E", 2));
    let rails = &scene.app.document_state.rail_rename;
    assert!(rails.running.is_none() && rails.queue.is_empty());
}
