//! A sheet that was not read and lies below the sheets that get a room
//! (#2457): the rooms are made while it is proved to change neither their
//! number, nor what they hold, nor where they are, and it is listed. Where
//! that is not certain no room is made. Rules: `docs/PCB_ROOMS.md`,
//! "Create Rooms from Sheets".

use signex_types::pcb::{PcbBoard, Room};
use uuid::Uuid;

use super::super::operand_tests::{app_holding, board, part};
use super::*;

/// The sheet symbols that place `dcdc.snxsch` a second time, and
/// `buck.snxsch` twice in it.
const SHEET_A2: u128 = 0x1A;
const BUCK_1: u128 = 0xC;
const BUCK_2: u128 = 0xD;

/// The fixture board with a part on each of three placements of
/// `buck.snxsch`, linked to it only.
fn board_with_deeper_parts() -> PcbBoard {
    let mut board = board();
    for (n, x, chain) in [
        (4, 20.0, [SHEET_A, BUCK_1]),
        (5, 25.0, [SHEET_A, BUCK_2]),
        (6, 30.0, [SHEET_A2, BUCK_1]),
    ] {
        let mut deeper = part(n, x, 60.0, chain[0], 2);
        deeper["schematic_link"]["sheet"] = json!(chain.map(id));
        board
            .footprints
            .push(serde_json::from_value(deeper).expect("a part"));
    }
    board
}

/// What a run made, in an order and form two runs can be compared by.
#[derive(Debug, PartialEq)]
struct Made {
    /// Each room with its rectangle, its sheet placement and its channel.
    rooms: Vec<Room>,
    /// The parts in each of them.
    held: Vec<Vec<Uuid>>,
    /// Every part where it ended up.
    parts: Vec<Footprint>,
}

impl Made {
    fn on(board: PcbBoard) -> Self {
        let members = |room: &Room| room.members(&board.footprints).map(|fp| fp.uuid).collect();
        let held = board.rooms.iter().map(members).collect();
        let rooms = (board.rooms.iter().cloned())
            .map(|room| Room {
                uuid: Uuid::nil(), // a new one each time
                ..room
            })
            .collect();
        Self {
            rooms,
            held,
            parts: board.footprints,
        }
    }

    fn names(&self) -> Vec<&str> {
        self.rooms.iter().map(|room| room.name.as_str()).collect()
    }
}

/// Ask `surface` for the rooms of the project in `dir` that lists `pages`.
fn made_from(dir: &Path, pages: &[&str], surface: Surface) -> (Made, Told) {
    let (mut app, board) = app_holding(dir, pages, board_with_deeper_parts());
    let told = ask(&mut app, &board, surface);
    (Made::on(live(&app, &board)), told)
}

/// Assert that `told`, from `surface`, lists one sheet, `file`, as not read.
fn assert_listed(told: Told, surface: Surface, file: &str) {
    match surface {
        Surface::Window => {
            let line = told.line.expect("Messages names the sheet");
            assert!(line.contains(file), "{file} in {line}");
            assert!(line.contains("changes no room"), "{line}");
        }
        Surface::Headless | Surface::Agent => {
            let answer = told.answer.expect("an answer");
            let listed = answer["unread_sheets"].as_array().expect("a list");
            assert_eq!(listed.len(), 1, "{surface:?}: {answer}");
            let path = listed[0]["path"].as_str().expect("a path");
            assert!(path.ends_with(file), "{surface:?}: {file} in {path}");
        }
    }
}

/// The root places `dcdc.snxsch` twice, which places `buck.snxsch` twice,
/// which places a sheet too.
fn write_repeated_hierarchy(dir: &Path) {
    write_hierarchy(dir);
    let under_root = vec![
        child(SHEET_A, "dcdc.snxsch"),
        child(SHEET_A2, "dcdc.snxsch"),
        child(SHEET_B, "mcu.snxsch"),
    ];
    save_parent(dir, "main.snxsch", 0x100, under_root);
    save_parent(dir, "dcdc.snxsch", 0x101, bucks());
    save_parent(dir, "buck.snxsch", 0x105, vec![child(0xE, "coil.snxsch")]);
    save_parent(dir, "coil.snxsch", 0x106, Vec::new());
}

fn bucks() -> Vec<ChildSheet> {
    vec![child(BUCK_1, "buck.snxsch"), child(BUCK_2, "buck.snxsch")]
}

/// Number, content and rectangles are the same with the deeper sheet read
/// and not read, whatever kept it from being read. It is placed four times,
/// and three parts are linked to it only.
#[test]
fn an_unread_deeper_sheet_changes_no_number_no_content_and_no_rectangle() {
    type Damage = (&'static str, fn(&Path));
    let damages: [Damage; 4] = [
        ("buck.snxsch", |dir| remove(dir.join("buck.snxsch"))),
        ("buck.snxsch", |dir| {
            std::fs::write(dir.join("buck.snxsch"), "not a sheet").expect("write");
        }),
        ("buck.snxsch", |dir| save_too_long(dir, "buck.snxsch")),
        ("away.snxsch", |dir| {
            let mut children = bucks();
            children.push(child(0xF, "../away.snxsch"));
            save_parent(dir, "dcdc.snxsch", 0x101, children);
        }),
    ];
    for surface in SURFACES {
        let whole = tempfile::tempdir().expect("tempdir");
        write_repeated_hierarchy(whole.path());
        let (whole, _) = made_from(whole.path(), ROOT, surface);
        assert_eq!(whole.names(), ["dcdc_CH1", "dcdc_CH2", "mcu"]);
        let held = [vec![id(1), id(2), id(4), id(5)], vec![id(6)], vec![id(3)]];
        assert_eq!(whole.held, held, "{surface:?}: the parts of each room");

        for (file, damage) in damages {
            let dir = tempfile::tempdir().expect("tempdir");
            write_repeated_hierarchy(dir.path());
            damage(dir.path());

            let (made, told) = made_from(dir.path(), ROOT, surface);

            assert_eq!(made.names(), whole.names(), "{surface:?}: {told:?}");
            assert_eq!(made.held, whole.held, "{surface:?}: the parts of each room");
            assert_eq!(made.rooms, whole.rooms, "{surface:?}: the rectangles");
            assert_eq!(made.parts, whole.parts, "{surface:?}: where the parts are");
            assert_listed(told, surface, file);
        }
    }
}

/// The same below a listed page, when neither the root nor another page
/// places a sheet: nothing can move that page or the rooms it gives.
#[test]
fn an_unread_sheet_below_the_only_page_that_places_sheets_changes_no_room() {
    for surface in SURFACES {
        let [whole, made] = [true, false].map(|is_there| {
            let dir = tempfile::tempdir().expect("tempdir");
            write_hierarchy(dir.path());
            save_parent(dir.path(), "main.snxsch", 0x100, Vec::new());
            let motor = vec![child(SHEET_A, "motor.snxsch")];
            save_parent(dir.path(), "fan.snxsch", 0x103, motor);
            let gone = vec![child(BUCK_1, "gone.snxsch")];
            save_parent(dir.path(), "motor.snxsch", 0x104, gone);
            if is_there {
                save_parent(dir.path(), "gone.snxsch", 0x105, Vec::new());
            }
            made_from(dir.path(), &["main.snxsch", "fan.snxsch"], surface)
        });
        assert_eq!(made.0.names(), ["motor"], "{surface:?}: {:?}", made.1);
        assert_eq!(made.0, whole.0, "{surface:?}");
        assert_listed(made.1, surface, "gone.snxsch");
    }
}

/// Below a listed page while the root places sheets: what was not read may
/// place the root, whose sheets then get no room.
#[test]
fn a_missing_sheet_below_a_listed_page_refuses_while_the_root_places_a_sheet() {
    let named = ["gone.snxsch", "is not there"];
    let told = refusals(&Case {
        pages: &["main.snxsch", "page1.snxsch"],
        damage: &save_page_over_a_missing_sheet,
        window: &named,
        command: &named,
    });
    assert_eq!(told[0], told[1], "the window and a headless run");
}

/// Why that refuses: the rooms differ with what the sheet places.
#[test]
fn a_sheet_below_a_listed_page_that_places_the_root_takes_its_rooms() {
    let names = |placed: Vec<ChildSheet>| {
        let dir = tempfile::tempdir().expect("tempdir");
        write_hierarchy(dir.path());
        save_page_over_a_missing_sheet(dir.path());
        save_parent(dir.path(), "gone.snxsch", 0x109, placed);
        let pages = ["main.snxsch", "page1.snxsch"];
        let (made, _) = made_from(dir.path(), &pages, Surface::Headless);
        let names = made.rooms.into_iter().map(|room| room.name);
        names.collect::<Vec<_>>()
    };

    assert_eq!(names(Vec::new()), ["dcdc", "mcu", "a"]);
    assert_eq!(names(vec![child(0x11, "main.snxsch")]), ["a"]);
}

/// The root places `dcdc.snxsch`, which places `sub/x.snxsch`, and the page
/// `fan` places `motor.snxsch` beside it.
fn write_a_sheet_in_a_folder(dir: &Path, fan: &str) {
    write_hierarchy(dir);
    std::fs::create_dir(dir.join("sub")).expect("the folder is made");
    let deeper = vec![child(BUCK_1, "sub/x.snxsch")];
    save_parent(dir, "dcdc.snxsch", 0x101, deeper);
    save_parent(dir, "sub/x.snxsch", 0x105, Vec::new());
    save_parent(dir, fan, 0x103, vec![child(0x10, "motor.snxsch")]);
    let motor = Path::new(fan).with_file_name("motor.snxsch");
    save_parent(dir, &motor.to_string_lossy(), 0x104, Vec::new());
}

/// A sheet places only files in or below its own folder, so one in `sub/`
/// cannot place a listed page beside that folder.
#[test]
fn an_unread_sheet_in_a_folder_changes_no_room_of_a_page_outside_it() {
    for surface in SURFACES {
        let [whole, made] = [true, false].map(|is_there| {
            let dir = tempfile::tempdir().expect("tempdir");
            write_a_sheet_in_a_folder(dir.path(), "fan.snxsch");
            if !is_there {
                remove(dir.path().join("sub/x.snxsch"));
            }
            made_from(dir.path(), &["main.snxsch", "fan.snxsch"], surface)
        });
        let names = made.0.names();
        assert_eq!(names, ["dcdc", "mcu", "motor"], "{surface:?}: {:?}", made.1);
        assert_eq!(made.0, whole.0, "{surface:?}");
        assert_listed(made.1, surface, "x.snxsch");
    }
}

/// The same with the listed page in that folder, which the sheet may place.
#[test]
fn a_missing_sheet_in_a_folder_refuses_while_a_page_in_it_places_a_sheet() {
    let named = ["x.snxsch", "is not there"];
    let told = refusals(&Case {
        pages: &["main.snxsch", "sub/fan.snxsch"],
        damage: &|dir| {
            write_a_sheet_in_a_folder(dir, "sub/fan.snxsch");
            remove(dir.join("sub/x.snxsch"));
        },
        window: &named,
        command: &named,
    });
    assert_eq!(told[0], told[1], "the window and a headless run");
}

/// An empty root, and two listed pages: `page1.snxsch` places `a.snxsch`,
/// which places `gone.snxsch`, and `page2.snxsch`, which places `in_page2`.
fn write_a_page_that_places_a_page(dir: &Path, in_page2: Vec<ChildSheet>) {
    write_hierarchy(dir);
    save_parent(dir, "main.snxsch", 0x100, Vec::new());
    save_page_over_a_missing_sheet(dir);
    let in_page1 = vec![child(0xE, "a.snxsch"), child(0x12, "page2.snxsch")];
    save_parent(dir, "page1.snxsch", 0x106, in_page1);
    save_parent(dir, "page2.snxsch", 0x108, in_page2);
    save_parent(dir, "motor.snxsch", 0x104, Vec::new());
}

const TWO_PAGES: &[&str] = &["main.snxsch", "page1.snxsch", "page2.snxsch"];

/// `page2.snxsch` is a sheet of `page1.snxsch`, so its own sheets get no room
/// that a sheet not read could take.
#[test]
fn an_unread_sheet_changes_no_room_of_a_page_that_another_page_places() {
    for surface in SURFACES {
        let [whole, made] = [true, false].map(|is_there| {
            let dir = tempfile::tempdir().expect("tempdir");
            let motor = vec![child(0x10, "motor.snxsch")];
            write_a_page_that_places_a_page(dir.path(), motor);
            if is_there {
                save_parent(dir.path(), "gone.snxsch", 0x109, Vec::new());
            }
            made_from(dir.path(), TWO_PAGES, surface)
        });
        assert_eq!(made.0.names(), ["a", "page2"], "{surface:?}: {:?}", made.1);
        assert_eq!(made.0, whole.0, "{surface:?}");
        assert_listed(made.1, surface, "gone.snxsch");
    }
}

/// Refused while `page2.snxsch` may come first: it reaches the missing sheet
/// too, which may place `page1.snxsch`, or it places `page1.snxsch` itself.
#[test]
fn a_missing_sheet_refuses_while_the_lower_page_may_place_the_upper_one() {
    let named = ["gone.snxsch", "is not there"];
    for placed in ["a.snxsch", "page1.snxsch"] {
        refusals(&Case {
            pages: TWO_PAGES,
            damage: &|dir| write_a_page_that_places_a_page(dir, vec![child(0x10, placed)]),
            window: &named,
            command: &named,
        });
    }
}

/// An empty root, and the listed `page1.snxsch`, which places the listed
/// `page2`, which places `gone.snxsch` beside itself.
fn write_a_page_over_a_page_over_a_missing_sheet(dir: &Path, page2: &str) {
    write_hierarchy(dir);
    std::fs::create_dir(dir.join("sub")).expect("the folder is made");
    save_parent(dir, "main.snxsch", 0x100, Vec::new());
    save_parent(dir, "page1.snxsch", 0x106, vec![child(0xE, page2)]);
    save_parent(dir, page2, 0x108, vec![child(0xF, "gone.snxsch")]);
}

/// A sheet directly under the lower page gets no room, and one in `sub/`
/// cannot place the upper page.
#[test]
fn an_unread_sheet_directly_under_a_lower_page_in_a_folder_changes_no_room() {
    let pages = ["main.snxsch", "page1.snxsch", "sub/page2.snxsch"];
    for surface in SURFACES {
        let [whole, made] = [true, false].map(|is_there| {
            let dir = tempfile::tempdir().expect("tempdir");
            write_a_page_over_a_page_over_a_missing_sheet(dir.path(), pages[2]);
            if is_there {
                save_parent(dir.path(), "sub/gone.snxsch", 0x109, Vec::new());
            }
            made_from(dir.path(), &pages, surface)
        });
        assert_eq!(made.0.names(), ["page2"], "{surface:?}: {:?}", made.1);
        assert_eq!(made.0, whole.0, "{surface:?}");
        assert_listed(made.1, surface, "gone.snxsch");
    }
}

/// The same with the lower page beside the upper one, which the missing
/// sheet may then place.
#[test]
fn a_missing_sheet_directly_under_a_lower_page_refuses_beside_the_upper_one() {
    let named = ["gone.snxsch", "is not there"];
    refusals(&Case {
        pages: TWO_PAGES,
        damage: &|dir| write_a_page_over_a_page_over_a_missing_sheet(dir, "page2.snxsch"),
        window: &named,
        command: &named,
    });
}

/// A deeper sheet placed from outside its folder is not followed, so what it
/// places is not known either.
#[test]
fn a_deeper_sheet_from_outside_its_folder_refuses_while_a_page_places_a_sheet() {
    let named = ["../away.snxsch is outside the folder of"];
    let told = refusals(&Case {
        pages: &["main.snxsch", "fan.snxsch"],
        damage: &|dir| {
            let away = vec![child(BUCK_1, "../away.snxsch")];
            save_parent(dir, "dcdc.snxsch", 0x101, away);
            save_parent(dir, "fan.snxsch", 0x103, vec![child(0x10, "motor.snxsch")]);
            save_parent(dir, "motor.snxsch", 0x104, Vec::new());
        },
        window: &named,
        command: &named,
    });
    assert_eq!(told[0], told[1], "the window and a headless run");
}
