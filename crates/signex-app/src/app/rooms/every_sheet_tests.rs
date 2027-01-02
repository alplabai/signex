//! Create Rooms from Sheets needs every sheet that can give a room (#2457):
//! while one cannot be read nothing is made, and the window, a headless run
//! and an agent are told each such sheet and why. Another sheet that cannot
//! be read is named and refuses nothing. Rules: `docs/PCB_ROOMS.md`,
//! "Create Rooms from Sheets".

mod deeper;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable as _;
use signex_types::pcb::Footprint;
use signex_types::schematic::{ChildSheet, SchematicSheet};

use super::CreateRoomsMsg;
use super::operand_tests::{
    SHEET_A, SHEET_B, app_listing, app_with, child, headless, id, live, run_menu, save, undo_len,
    write_hierarchy,
};
use crate::app::agent::Origin;
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, Signex};
use crate::headless::MAX_FILE_BYTES;
use crate::keymap::AppCommandId;

const COMMAND: &str = "create_rooms_from_sheets";
const ROOT: &[&str] = &["main.snxsch"];

/// Who asks for the rooms.
#[derive(Debug, Clone, Copy)]
enum Surface {
    Window,
    Headless,
    Agent,
}

const SURFACES: [Surface; 3] = [Surface::Window, Surface::Headless, Surface::Agent];

/// What the asker got: the refusal or, in the window, the line in Messages;
/// and the command's answer.
#[derive(Debug, Default)]
struct Told {
    line: Option<String>,
    answer: Option<Value>,
}

/// Ask for the rooms from `surface`. In the window a dialog that opens is
/// answered with Create.
fn ask(app: &mut Signex, board: &Path, surface: Surface) -> Told {
    let outcome = match surface {
        Surface::Window => return ask_in_the_window(app, board),
        Surface::Headless => {
            // As a headless boot does.
            app.document_state.confine_to_project();
            headless(app, board, COMMAND, &[])
        }
        Surface::Agent => match ask_as_an_agent(app, board) {
            Ok(outcome) => outcome,
            Err(reason) => {
                return Told {
                    line: Some(reason),
                    answer: None,
                };
            }
        },
    };
    match outcome {
        CommandOutcome::Disabled { reason } => Told {
            line: Some(reason.render_en_us()),
            answer: None,
        },
        CommandOutcome::Answered(answer) => Told {
            line: None,
            answer: Some(answer),
        },
        other => panic!("{surface:?}: {other:?}"),
    }
}

/// The request as the agent channel serves it; `Err` with the reason when it
/// was refused before it waited for its read.
fn ask_as_an_agent(app: &mut Signex, board: &Path) -> Result<CommandOutcome, String> {
    let command = AppCommandId::new(COMMAND).expect("a catalog id");
    let document = format!("document={}", board.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands");
    let request = CommandRequest::new(command, args);
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let (outcome, task) = app.as_asked(Origin::agent(Some(42)), true, |app| {
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request)
    });
    match outcome {
        RequestOutcome::Waiting { ticket } => Ok(app.settle_deferred(ticket, task).0),
        RequestOutcome::Refused { reason, .. } => Err(reason),
        other => panic!("the agent's request did not wait: {other:?}"),
    }
}

fn ask_in_the_window(app: &mut Signex, board: &Path) -> Told {
    run_menu(app, COMMAND);
    if app.ui_state.rooms.create.is_some() {
        let task = app.update(Message::from(CreateRoomsMsg::Confirmed));
        settle(app, task);
    }
    // Messages is shared by every test; the folder is this test's own, and so
    // is a page listed by its full path.
    let mut own = vec![board.parent().expect("a folder").display().to_string()];
    let listed = app.document_state.projects[0].data.sheets.iter();
    own.extend(
        listed
            .map(|page| page.filename.clone())
            .filter(|page| Path::new(page).is_absolute()),
    );
    let line = crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message)
        .rfind(|line| {
            line.starts_with("Create Rooms from Sheets") && own.iter().any(|own| line.contains(own))
        });
    Told { line, answer: None }
}

/// A project that lists `pages` and that `damage` made incomplete.
struct Case<'a> {
    pages: &'a [&'a str],
    damage: &'a dyn Fn(&Path),
    /// Texts the window's refusal holds.
    window: &'a [&'a str],
    /// Texts a headless run's and an agent's refusal holds.
    command: &'a [&'a str],
}

/// On each surface: no room is made, the board and both history stacks are
/// as they were, and the refusal holds the texts of `case`. A headless run
/// and an agent are told the same. The refusals, as [`SURFACES`] lists them.
fn refusals(case: &Case<'_>) -> Vec<String> {
    let mut told = Vec::new();
    for surface in SURFACES {
        let dir = tempfile::tempdir().expect("tempdir");
        write_hierarchy(dir.path());
        (case.damage)(dir.path());
        let (mut app, board) = app_listing(dir.path(), case.pages);
        // A step undone, so there is one to redo.
        let spare = ["start=40,-2", "end=58,-12", "name=spare"];
        headless(&mut app, &board, "place_board_room", &spare);
        run_menu(&mut app, "undo");
        let before = live(&app, &board);
        let steps = undo_len(&app, &board);

        let refusal = ask(&mut app, &board, surface).line;

        let after = live(&app, &board);
        let rooms: Vec<&str> = after.rooms.iter().map(|r| r.name.as_str()).collect();
        assert!(rooms.is_empty(), "{surface:?} made the rooms {rooms:?}");
        assert!(after == before, "{surface:?} changed the board");
        assert_eq!(undo_len(&app, &board), steps, "{surface:?}: undo steps");
        run_menu(&mut app, "redo");
        let redone = live(&app, &board).rooms;
        assert_eq!(redone.len(), 1, "{surface:?}: the step to redo is kept");

        let refusal = refusal.unwrap_or_else(|| panic!("{surface:?} was told nothing"));
        let named = match surface {
            Surface::Window => case.window,
            Surface::Headless | Surface::Agent => case.command,
        };
        for text in named {
            assert!(refusal.contains(text), "{surface:?}: {text} in {refusal}");
        }
        // Messages folds the line breaks of a parser's reason.
        let words: Vec<&str> = refusal.split_whitespace().collect();
        let folder = dir.path().display().to_string();
        told.push(words.join(" ").replace(&folder, "<dir>"));
    }
    assert_eq!(told[1], told[2], "a headless run and an agent");
    told
}

/// [`refusals`] of a project that lists its root only, where all three
/// surfaces are told the same.
fn assert_refused(damage: impl Fn(&Path), named: &[&str]) {
    let told = refusals(&Case {
        pages: ROOT,
        damage: &damage,
        window: named,
        command: named,
    });
    assert_eq!(told[0], told[1], "the window and a headless run");
}

fn remove(path: PathBuf) {
    std::fs::remove_file(path).expect("the sheet is removed");
}

/// Write `file` as a sheet placing `children`.
fn save_parent(dir: &Path, file: &str, sheet: u128, children: Vec<ChildSheet>) {
    let sheet = SchematicSheet {
        uuid: id(sheet),
        child_sheets: children,
        ..Default::default()
    };
    save(dir.join(file), sheet);
}

/// `count` sheet symbols placing `s01.snxsch`, `s02.snxsch`, ...
fn numbered(count: u128) -> Vec<ChildSheet> {
    (1..=count)
        .map(|n| child(0x200 + n, &format!("s{n:02}.snxsch")))
        .collect()
}

#[test]
fn a_missing_sheet_under_the_root_refuses_every_room() {
    assert_refused(
        |dir| remove(dir.join("mcu.snxsch")),
        &["mcu.snxsch", "is not there"],
    );
}

/// The window quotes the reader; a headless run and an agent get the cause.
#[test]
fn an_unreadable_sheet_under_the_root_refuses_every_room() {
    let told = refusals(&Case {
        pages: ROOT,
        damage: &|dir| std::fs::write(dir.join("mcu.snxsch"), "not a sheet").expect("write"),
        window: &["mcu.snxsch", "could not be parsed"],
        command: &["mcu.snxsch could not be read (not_a_sheet)"],
    });
    assert!(!told[1].contains("parsed"), "{}", told[1]);
}

#[test]
fn a_missing_root_refuses_every_room() {
    assert_refused(
        |dir| remove(dir.join("main.snxsch")),
        &["main.snxsch", "is not there"],
    );
}

/// The sheets a listed page places get rooms too, and it was not read.
#[test]
fn a_missing_listed_page_refuses_every_room() {
    let named = ["fan.snxsch", "is not there"];
    refusals(&Case {
        pages: &["main.snxsch", "fan.snxsch"],
        damage: &|_| (),
        window: &named,
        command: &named,
    });
}

/// `buck.snxsch` may place the listed `fan.snxsch`, and the sheet that one
/// places would then get no room.
#[test]
fn a_missing_deeper_sheet_refuses_while_a_listed_page_places_a_sheet() {
    let named = ["buck.snxsch", "is not there"];
    refusals(&Case {
        pages: &["main.snxsch", "fan.snxsch"],
        damage: &|dir| {
            save_parent(dir, "dcdc.snxsch", 0x101, vec![child(0xC, "buck.snxsch")]);
            save_parent(dir, "fan.snxsch", 0x103, vec![child(0xD, "motor.snxsch")]);
            save_parent(dir, "motor.snxsch", 0x104, Vec::new());
        },
        window: &named,
        command: &named,
    });
}

/// A page that places a sheet, and a sheet below it that is not there.
fn save_page_over_a_missing_sheet(dir: &Path) {
    save_parent(dir, "page1.snxsch", 0x106, vec![child(0xE, "a.snxsch")]);
    save_parent(dir, "a.snxsch", 0x107, vec![child(0xF, "gone.snxsch")]);
}

/// The same below a listed page: `gone.snxsch` may place the listed
/// `page2.snxsch`.
#[test]
fn a_missing_sheet_below_one_listed_page_refuses_while_another_places_a_sheet() {
    let named = ["gone.snxsch", "is not there"];
    refusals(&Case {
        pages: &["main.snxsch", "page1.snxsch", "page2.snxsch"],
        damage: &|dir| {
            save_page_over_a_missing_sheet(dir);
            save_parent(
                dir,
                "page2.snxsch",
                0x108,
                vec![child(0x10, "motor.snxsch")],
            );
            save_parent(dir, "motor.snxsch", 0x104, Vec::new());
        },
        window: &named,
        command: &named,
    });
}

#[test]
fn a_sheet_placed_from_outside_its_folder_refuses_every_room() {
    assert_refused(
        |dir| {
            let children = vec![
                child(SHEET_A, "dcdc.snxsch"),
                child(SHEET_B, "../mcu.snxsch"),
            ];
            save_parent(dir, "main.snxsch", 0x100, children);
        },
        &[
            "../mcu.snxsch is outside the folder of",
            "main.snxsch, which places it",
        ],
    );
}

#[test]
fn the_refusal_names_every_sheet_that_could_not_be_read() {
    refusals(&Case {
        pages: ROOT,
        damage: &|dir| {
            remove(dir.join("dcdc.snxsch"));
            std::fs::write(dir.join("mcu.snxsch"), "not a sheet").expect("write");
        },
        window: &[
            "2 sheets",
            "dcdc.snxsch is not there",
            "mcu.snxsch could not be parsed",
        ],
        command: &[
            "2 sheets",
            "dcdc.snxsch is not there",
            "mcu.snxsch could not be read (not_a_sheet)",
        ],
    });
}

#[test]
fn a_long_list_names_twenty_sheets_and_counts_the_others() {
    let named = ["25 sheets", "s20.snxsch is not there", "; and 5 more"];
    let told = refusals(&Case {
        pages: ROOT,
        damage: &|dir| save_parent(dir, "main.snxsch", 0x100, numbered(25)),
        window: &named,
        command: &named,
    });
    for line in &told {
        assert!(!line.contains("s21.snxsch"), "{line}");
    }
}

/// A part's room comes from the board's link to its sheet, and a sheet below
/// `dcdc.snxsch` gets no room of its own: the rooms and the parts end up as
/// they do with every sheet read.
#[test]
fn a_missing_sheet_a_level_deeper_changes_no_room_and_is_named() {
    for surface in SURFACES {
        let made = |is_there: bool| {
            let dir = tempfile::tempdir().expect("tempdir");
            write_hierarchy(dir.path());
            let buck = vec![child(0xC, "buck.snxsch")];
            save_parent(dir.path(), "dcdc.snxsch", 0x101, buck);
            if is_there {
                save_parent(dir.path(), "buck.snxsch", 0x105, Vec::new());
            }
            let (mut app, board) = app_with(dir.path());
            let told = ask(&mut app, &board, surface);
            let after = live(&app, &board);
            let rooms: Vec<_> = (after.rooms.into_iter())
                .map(|room| (room.name, room.outline, room.colour))
                .collect();
            let missing = dir.path().join("buck.snxsch").display().to_string();
            (rooms, after.footprints, told, missing)
        };
        let (rooms, parts, told, missing) = made(false);
        let (whole_rooms, whole_parts, whole_told, _) = made(true);

        let names: Vec<&str> = rooms.iter().map(|room| room.0.as_str()).collect();
        assert_eq!(names, ["dcdc", "mcu"], "{surface:?}: {told:?}");
        assert!(rooms == whole_rooms, "{surface:?}: the rooms");
        assert!(parts == whole_parts, "{surface:?}: the parts");
        match surface {
            Surface::Window => {
                let line = told.line.expect("Messages names the sheet");
                assert!(line.contains(&format!("{missing} is not there")), "{line}");
                assert!(line.contains("changes no room"), "{line}");
                assert_eq!(whole_told.line, None, "nothing to name");
            }
            Surface::Headless | Surface::Agent => {
                let listed = json!([{"path": missing, "reason": "missing"}]);
                let answer = told.answer.expect("an answer");
                assert_eq!(answer["unread_sheets"], listed, "{surface:?}");
                let whole = whole_told.answer.expect("an answer");
                assert_eq!(whole["unread_sheets"], json!([]), "{surface:?}");
            }
        }
    }
}

/// The answer keeps the whole list a sentence cuts.
#[test]
fn the_answer_lists_every_sheet_that_was_not_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path());
    save_parent(dir.path(), "dcdc.snxsch", 0x101, numbered(25));
    let (mut app, board) = app_with(dir.path());
    let answer = ask(&mut app, &board, Surface::Agent).answer;
    let answer = answer.expect("an answer");
    let listed = answer["unread_sheets"].as_array().expect("a list");
    assert_eq!(listed.len(), 25, "{answer}");
}

/// Make `file` in `dir` one byte longer than a sheet may be.
fn save_too_long(dir: &Path, file: &str) {
    let file = std::fs::File::create(dir.join(file)).expect("a file");
    file.set_len(MAX_FILE_BYTES + 1).expect("its length");
}

/// The window is refused too, as a headless run and an agent are, and every
/// refusal has the size and the limit.
#[test]
fn a_sheet_over_the_size_limit_refuses_every_room() {
    let size = format!("{} bytes", MAX_FILE_BYTES + 1);
    let limit = format!("the limit is {MAX_FILE_BYTES} bytes");
    let told = refusals(&Case {
        pages: ROOT,
        damage: &|dir| save_too_long(dir, "mcu.snxsch"),
        window: &["mcu.snxsch", &size, &limit],
        command: &["mcu.snxsch could not be read (refused: ", &size, &limit],
    });
    assert!(!told[0].contains("refused"), "{}", told[0]);
}

/// One the rooms do not need: the answer has its size and the limit.
#[test]
fn a_deeper_sheet_over_the_size_limit_is_listed_with_its_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path());
    let buck = vec![child(0xC, "buck.snxsch")];
    save_parent(dir.path(), "dcdc.snxsch", 0x101, buck);
    save_too_long(dir.path(), "buck.snxsch");
    let (mut app, board) = app_with(dir.path());

    let answer = ask(&mut app, &board, Surface::Agent).answer;

    let listed = json!([{
        "path": dir.path().join("buck.snxsch").display().to_string(),
        "reason": "refused",
        "size": MAX_FILE_BYTES + 1,
        "limit": MAX_FILE_BYTES,
    }]);
    assert_eq!(answer.expect("an answer")["unread_sheets"], listed);
}

/// Put a link at `mcu.snxsch` in `dir` to a sheet in the folder `elsewhere`.
#[cfg(unix)]
fn link_out(dir: &Path, elsewhere: &Path) -> PathBuf {
    let linked = dir.join("mcu.snxsch");
    remove(linked.clone());
    save_parent(elsewhere, "mcu.snxsch", 0x102, Vec::new());
    std::os::unix::fs::symlink(elsewhere.join("mcu.snxsch"), &linked).expect("a link");
    linked
}

const OUTSIDE: &str = "is outside the project folder, or is a link out of it";

/// The window is refused too, as a headless run and an agent are, and all
/// three are told the same.
#[cfg(unix)]
#[test]
fn a_sheet_linked_out_of_the_project_folder_refuses_every_room() {
    let elsewhere = tempfile::tempdir().expect("tempdir");
    assert_refused(
        |dir| {
            link_out(dir, elsewhere.path());
        },
        &[&format!("mcu.snxsch {OUTSIDE}")],
    );
}

/// A page the project lists by its full path, with the sheets it places.
#[test]
fn a_listed_page_outside_the_project_folder_refuses_every_room() {
    let elsewhere = tempfile::tempdir().expect("tempdir");
    write_hierarchy(elsewhere.path());
    let page = elsewhere.path().join("main.snxsch").display().to_string();
    let named = [format!("{page} {OUTSIDE}")];
    let named = [named[0].as_str()];
    let told = refusals(&Case {
        pages: &["main.snxsch", &page],
        damage: &|_| (),
        window: &named,
        command: &named,
    });
    assert_eq!(told[0], told[1], "the window and a headless run");
}

/// The rooms `surface` gets of the project in `dir`, by name, the parts as
/// they end up, and what it was told.
fn made_in(dir: &Path, surface: Surface) -> (Vec<String>, Vec<Footprint>, Told) {
    let (mut app, board) = app_with(dir);
    let told = ask(&mut app, &board, surface);
    let after = live(&app, &board);
    let rooms = after.rooms.into_iter().map(|room| room.name).collect();
    (rooms, after.footprints, told)
}

/// The way out `docs/PCB_ROOMS.md` gives for a sheet outside the folder: a
/// copy in the project folder, and the same sheet symbol set to its name.
/// The rooms and the parts are then those of a project that always had it.
#[test]
fn a_copy_in_the_project_folder_makes_the_rooms_possible() {
    for surface in SURFACES {
        let dir = tempfile::tempdir().expect("tempdir");
        let (project, shared) = (dir.path().join("project"), dir.path().join("shared"));
        for folder in [&project, &shared] {
            std::fs::create_dir(folder).expect("a folder");
            write_hierarchy(folder);
        }
        let (whole_rooms, whole_parts, _) = made_in(&shared, surface);
        let places = |file: &str| {
            let children = vec![child(SHEET_A, "dcdc.snxsch"), child(SHEET_B, file)];
            save_parent(&project, "main.snxsch", 0x100, children);
        };
        remove(project.join("mcu.snxsch"));
        places("../shared/mcu.snxsch");
        let (rooms, _, told) = made_in(&project, surface);
        assert!(rooms.is_empty(), "{surface:?} made the rooms {rooms:?}");
        let line = told.line.expect("a refusal");
        let named = "../shared/mcu.snxsch is outside the folder of";
        assert!(line.contains(named), "{surface:?}: {line}");

        std::fs::copy(shared.join("mcu.snxsch"), project.join("mcu.snxsch")).expect("a copy");
        places("mcu.snxsch");

        let (rooms, parts, told) = made_in(&project, surface);
        assert_eq!(rooms, ["dcdc", "mcu"], "{surface:?}: {told:?}");
        assert_eq!(rooms, whole_rooms, "{surface:?}: the rooms");
        assert!(parts == whole_parts, "{surface:?}: the parts");
    }
}

/// The same for a link: the file itself in its place, the symbol as it is.
#[cfg(unix)]
#[test]
fn the_file_in_place_of_its_link_makes_the_rooms_possible() {
    for surface in SURFACES {
        let dir = tempfile::tempdir().expect("tempdir");
        let elsewhere = tempfile::tempdir().expect("tempdir");
        write_hierarchy(dir.path());
        let linked = link_out(dir.path(), elsewhere.path());
        assert!(made_in(dir.path(), surface).0.is_empty(), "{surface:?}");

        remove(linked.clone());
        std::fs::copy(elsewhere.path().join("mcu.snxsch"), &linked).expect("a copy");

        let (rooms, _, told) = made_in(dir.path(), surface);
        assert_eq!(rooms, ["dcdc", "mcu"], "{surface:?}: {told:?}");
    }
}

/// An open sheet is taken as it is held only when it is a sheet of the
/// project folder, for a person as for the others.
#[cfg(unix)]
#[test]
fn only_an_open_sheet_of_the_project_folder_is_taken_as_held() {
    use super::read_sheets::{Told as Words, answered, read};
    use crate::app::project_sheets::{OpenSheets, ProjectSheetPlan};
    use crate::app::state::scope::CaseFold;

    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path());
    let linked = link_out(dir.path(), elsewhere.path());
    let open = OpenSheets::from([(linked.clone(), SchematicSheet::default())]);
    let root = dir.path().join("main.snxsch");
    let plan = ProjectSheetPlan::for_test(open, root, CaseFold::host_default());

    for words in [Words::Cause, Words::InFull] {
        let read = read(&plan, dir.path(), words).expect("a read");
        assert!(read.placed.is_empty(), "{words:?}: {read:?}");
        let listed: Vec<Value> = read.unread.iter().map(answered).collect();
        let expected = json!({"path": linked.display().to_string(), "reason": "refused"});
        assert_eq!(listed, [expected], "{words:?}");
    }
}
