//! #1178 (mockup row 205): the Fonts section, driven through `Signex::update`
//! (the file the picker answered) and through the catalog commands (a
//! headless run). An add copies the file into `assets/fonts/` and lists it as
//! one undo step that dirties the `.snxprj` and writes nothing else until
//! Save; a restricted, malformed or oversized file is refused and nothing is
//! copied or listed; a save writes the list and reads back the same.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::project::{MAX_PROJECT_FONT_BYTES, parse_project, write_project};

use super::ProjectFontsMsg;
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectSection, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

/// A project tab over a project file written to a folder of its own; the
/// folder lives as long as the returned guard, and is bound as a project
/// open binds it. The logger is installed, so the lines the tests read reach
/// Messages in a process of their own.
pub(super) fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    bound_project(&mut app, dir.path());
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id, dir)
}

/// `font` with its `OS/2.fsType` set to `fs_type`.
fn with_fs_type(font: &[u8], fs_type: u16) -> Vec<u8> {
    let mut bytes = font.to_vec();
    let tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
    let os2 = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&record| &bytes[record..record + 4] == b"OS/2")
        .map(|record| {
            let at = &bytes[record + 8..record + 12];
            u32::from_be_bytes([at[0], at[1], at[2], at[3]]) as usize
        })
        .expect("the font has an OS/2 table");
    bytes[os2 + 8..os2 + 10].copy_from_slice(&fs_type.to_be_bytes());
    bytes
}

/// `bytes` as `name` in a folder outside the project.
pub(super) fn source(outside: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = outside.join(name);
    std::fs::write(&path, bytes).expect("a font file");
    path
}

pub(super) fn project_dir(app: &Signex) -> PathBuf {
    app.document_state.projects[0].dir().to_path_buf()
}

fn copied(app: &Signex) -> Vec<PathBuf> {
    match std::fs::read_dir(project_dir(app).join("assets").join("fonts")) {
        Ok(entries) => entries.map(|entry| entry.expect("entry").path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn families(app: &Signex) -> Vec<String> {
    app.document_state.projects[0]
        .data
        .project_fonts()
        .expect("readable")
        .into_iter()
        .map(|entry| entry.family)
        .collect()
}

fn dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

fn on_disk(app: &Signex) -> Vec<u8> {
    std::fs::read(&app.document_state.projects[0].path).expect("the project file")
}

fn send(app: &mut Signex, id: ProjectId, msg: ProjectFontsMsg) {
    let task = app.update(Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts {
        project_id: id,
        msg,
    })));
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// The file the picker answered with, as Add font file... sends it.
pub(super) fn pick(app: &mut Signex, id: ProjectId, path: &Path) {
    send(
        app,
        id,
        ProjectFontsMsg::FilePicked(Some(path.to_path_buf())),
    );
}

fn problem(app: &Signex, id: ProjectId) -> Option<String> {
    app.document_view.project_tabs[&id]
        .fonts
        .problem
        .as_ref()
        .map(|reason| reason.render_en_us())
}

fn run(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new(command).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    let (outcome, task) = match app.run_query(&command, &args) {
        Some(ran) => ran,
        None => app.run_operands_settled(&command, &args),
    };
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
    outcome
}

fn answer(app: &mut Signex, command: &str, operands: &[&str]) -> Value {
    match run(app, command, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{command} did not answer: {other:?}"),
    }
}

fn refusal(app: &mut Signex, command: &str, operands: &[&str]) -> String {
    match run(app, command, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{command} was not refused: {other:?}"),
    }
}

#[test]
fn a_picked_font_is_copied_listed_as_one_undo_step_and_written_on_save_only() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let before = on_disk(&app);
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    assert_eq!(families(&app), ["Roboto"]);
    let files = copied(&app);
    assert_eq!(files.len(), 1, "one content-addressed copy");
    assert_eq!(std::fs::read(&files[0]).unwrap(), ROBOTO);
    assert!(dirty(&app));
    assert_eq!(on_disk(&app), before, "the .snxprj waits for Save");
    assert!(app.step_project_tab_history(id, true));
    assert!(families(&app).is_empty());
    assert!(!dirty(&app), "undo returned to the file's content");
    assert!(app.step_project_tab_history(id, false));
    assert_eq!(families(&app), ["Roboto"]);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("save");
    let reread = parse_project(&project.path).expect("reads back");
    assert_eq!(
        reread.project_fonts().unwrap(),
        project.data.project_fonts().unwrap()
    );
}

#[test]
fn the_same_font_twice_is_one_file_and_one_listing() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "A.ttf", ROBOTO));
    pick(&mut app, id, &source(outside.path(), "B.TTF", ROBOTO));
    assert_eq!(copied(&app).len(), 1);
    let fonts = app.document_state.projects[0].data.project_fonts().unwrap();
    assert_eq!(fonts.len(), 1);
    assert_eq!(fonts[0].files.len(), 1);
}

#[test]
fn a_restricted_malformed_oversized_or_foreign_file_is_refused_and_nothing_is_copied() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let restricted = source(outside.path(), "Locked.ttf", &with_fs_type(ROBOTO, 0x0002));
    pick(&mut app, id, &restricted);
    assert!(
        problem(&app, id).is_some_and(|why| why.contains("does not allow embedding")),
        "{:?}",
        problem(&app, id)
    );
    let malformed = source(
        outside.path(),
        "Broken.otf",
        b"OTTO and then nothing useful",
    );
    pick(&mut app, id, &malformed);
    assert!(
        problem(&app, id).is_some_and(|why| why.contains("is not a font this build can read")),
        "{:?}",
        problem(&app, id)
    );
    let oversized = outside.path().join("Huge.ttf");
    std::fs::File::create(&oversized)
        .and_then(|file| file.set_len(MAX_PROJECT_FONT_BYTES + 1))
        .expect("a sparse file");
    pick(&mut app, id, &oversized);
    assert!(
        problem(&app, id).is_some_and(|why| why.contains("is larger than 32 MiB")),
        "{:?}",
        problem(&app, id)
    );
    pick(&mut app, id, &source(outside.path(), "House.woff2", ROBOTO));
    assert!(
        problem(&app, id).is_some_and(|why| why.contains("is not a .ttf, .otf or .ttc")),
        "{:?}",
        problem(&app, id)
    );
    assert!(copied(&app).is_empty());
    assert_eq!(
        app.document_state.projects[0].data.project_fonts_raw(),
        None
    );
    assert!(!dirty(&app));
}

#[test]
fn a_license_commits_on_enter_and_remove_drops_the_family() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    let family = || "Roboto".to_string();
    send(
        &mut app,
        id,
        ProjectFontsMsg::LicenseEdited {
            family: family(),
            text: "OFL-1.1".into(),
        },
    );
    let stored = |app: &Signex| {
        app.document_state.projects[0]
            .data
            .project_font_family("Roboto")
            .and_then(|entry| entry.license)
    };
    assert_eq!(stored(&app), None, "typing is not a commit");
    send(
        &mut app,
        id,
        ProjectFontsMsg::LicenseSubmitted { family: family() },
    );
    assert_eq!(stored(&app).as_deref(), Some("OFL-1.1"));
    send(&mut app, id, ProjectFontsMsg::Removed { family: family() });
    assert!(families(&app).is_empty());
    assert_eq!(copied(&app).len(), 1, "the file stays for an undo");
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(stored(&app).as_deref(), Some("OFL-1.1"));
}

#[test]
fn the_commands_add_set_and_remove_and_answer_with_the_list() {
    let (mut app, _id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let font = source(outside.path(), "House.ttf", ROBOTO);
    let path = format!("path={}", font.display());
    let added = answer(&mut app, "project_add_font", &[path.as_str()]);
    assert_eq!(added["changed"], true);
    assert_eq!(added["added"]["embedding"], "installable");
    assert_eq!(
        added["added"]["license_hint"],
        "https://openfontlicense.org"
    );
    assert_eq!(added["fonts"][0]["family"], "Roboto");
    let licensed = answer(
        &mut app,
        "project_set_font_license",
        &["family=roboto", "value=OFL-1.1"],
    );
    assert_eq!(licensed["fonts"][0]["license"], "OFL-1.1");
    let settings = answer(&mut app, "project_settings", &[]);
    assert_eq!(settings["fonts"], licensed["fonts"]);
    assert_eq!(settings["fonts_unreadable"], false);
    assert_eq!(
        refusal(&mut app, "project_remove_font", &["family=Other"]),
        "The project has no font Other"
    );
    let removed = answer(&mut app, "project_remove_font", &["family=Roboto"]);
    assert_eq!(removed["fonts"], serde_json::json!([]));
    assert_eq!(removed["changed"], true);
}

#[test]
fn a_headless_add_of_a_restricted_font_is_refused_with_the_reason() {
    let (mut app, _id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let font = source(outside.path(), "Locked.ttf", &with_fs_type(ROBOTO, 0x0002));
    let path = format!("path={}", font.display());
    assert_eq!(
        refusal(&mut app, "project_add_font", &[path.as_str()]),
        "Roboto does not allow embedding, so it is not copied into the project"
    );
    assert!(copied(&app).is_empty());
}

#[test]
fn the_fonts_section_renders_with_and_without_fonts() {
    let (mut app, id, _dir) = app();
    let select = ProjectTabMsg::SectionSelected {
        project_id: id,
        section: ProjectSection::Fonts,
    };
    let task = app.update(Message::Project(ProjectMsg::Tab(select)));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the task settles");
    let _ = app.view_project_tab(id);
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    let _ = app.view_project_tab(id);
}

/// #3249: a cloned project whose `assets/fonts` links to the person's own
/// font folder must not install the font there.
#[cfg(unix)]
#[test]
fn a_font_folder_that_links_out_of_the_project_is_refused_and_nothing_is_written() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let user_fonts = tempfile::tempdir().expect("the person's font folder");
    std::fs::create_dir_all(project_dir(&app).join("assets")).expect("assets");
    std::os::unix::fs::symlink(user_fonts.path(), project_dir(&app).join("assets/fonts"))
        .expect("a linked font folder");

    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));

    assert!(
        problem(&app, id).is_some_and(|why| why.contains("leaves the project folder")),
        "{:?}",
        problem(&app, id)
    );
    let written: Vec<_> = std::fs::read_dir(user_fonts.path())
        .expect("the folder")
        .collect();
    assert!(written.is_empty(), "nothing in the person's font folder");
    assert_eq!(
        app.document_state.projects[0].data.project_fonts_raw(),
        None
    );
}

/// #3249: a FIFO picked as a font is refused at once; a plain read of it
/// would hang the worker until a writer appears.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn a_fifo_picked_as_a_font_is_refused_without_hanging() {
    let outside = tempfile::tempdir().expect("a folder");
    let fifo = outside.path().join("Pipe.ttf");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());

    let (sent, landed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let read = super::store::read_font_file(&fifo);
        let _ = sent.send(read.map_err(|why| why.render_en_us()));
    });
    let read = landed
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the read did not hang");

    let why = read.expect_err("refused");
    assert!(why.contains("is not a regular file"), "{why}");
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// Roboto with every "Roboto" in it (the name table's Mac ASCII and Windows
/// UTF-16 strings alike) spelled "Robot<tag>": a family no machine has, since
/// a project font may not take the name of a bundled one. Same lengths, so
/// the table offsets hold. Each test takes its own tag: a family another
/// project registered is refused, and the tests run side by side.
pub(crate) fn spare_font(tag: char) -> Vec<u8> {
    let spare = format!("Robot{tag}");
    fn swap(bytes: &mut [u8], from: &[u8], to: &[u8]) {
        let mut at = 0;
        while at + from.len() <= bytes.len() {
            if &bytes[at..at + from.len()] == from {
                bytes[at..at + from.len()].copy_from_slice(to);
                at += from.len();
            } else {
                at += 1;
            }
        }
    }
    let wide = |word: &str| -> Vec<u8> { word.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let mut bytes = ROBOTO.to_vec();
    swap(&mut bytes, b"Roboto", spare.as_bytes());
    swap(&mut bytes, &wide("Roboto"), &wide(&spare));
    bytes
}

/// The Fonts section selected, and the words its view lays out.
fn fonts_section_texts(app: &mut Signex, id: ProjectId) -> Vec<String> {
    let select = ProjectTabMsg::SectionSelected {
        project_id: id,
        section: ProjectSection::Fonts,
    };
    let task = app.update(Message::Project(ProjectMsg::Tab(select)));
    settle(app, task);
    crate::layout_probe::lay_out_texts(app.view_project_tab(id), iced::Size::new(1200.0, 900.0))
        .into_iter()
        .map(|laid_out| laid_out.text)
        .collect()
}

/// #3358: the files under `assets/fonts` are read off the UI thread when a
/// font is added and again after a removal; the family is registered while
/// its file is on disk and forgotten with it.
#[test]
fn an_added_font_registers_its_family_and_a_removal_forgets_it() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());

    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('a')),
    );
    assert_eq!(crate::fonts::project_fonts::of_project(&dir), ["Robota"]);
    assert!(
        app.document_view.project_tabs[&id]
            .fonts
            .missing_files
            .is_empty()
    );

    let removed = ProjectFontsMsg::Removed {
        family: "Robota".into(),
    };
    send(&mut app, id, removed);
    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());
    crate::fonts::project_fonts::forget(&dir);
}

/// #3358: a project font named like a bundled family is listed (the copy is
/// the person's choice) but never loaded or registered, so it cannot restyle
/// text in other projects; the refusal is kept so a reload is silent.
#[test]
fn a_project_font_named_like_a_bundled_family_is_never_registered() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));

    assert_eq!(families(&app), ["Roboto"], "the project still lists it");
    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());
    let fonts = &app.document_view.project_tabs[&id].fonts;
    assert_eq!(fonts.rejected_files.len(), 1);
    crate::fonts::project_fonts::forget(&dir);
}

/// #3358: a family another open project registered cannot be taken by a
/// second project's font, which would change how the first one draws.
#[test]
fn a_family_another_project_registered_is_refused_for_a_second_project() {
    let other = std::path::Path::new("/fonts-test/another-project");
    crate::fonts::project_fonts::register(other, vec!["Robote".into()]);

    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('e')),
    );

    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());
    let fonts = &app.document_view.project_tabs[&id].fonts;
    assert_eq!(fonts.rejected_files.len(), 1);
    crate::fonts::project_fonts::forget(&dir);
    crate::fonts::project_fonts::forget(other);
}

/// The path the project lists its first font file under.
fn first_font_path(app: &Signex) -> String {
    let fonts = app.document_state.projects[0].data.project_fonts();
    fonts.expect("readable")[0].files[0].path.clone()
}

/// #3358: what the font system holds outlives the tab and the project. After
/// a close (names forgotten, tab state gone) a reopen finds the content
/// already loaded: it is not read again, which a file swapped for junk
/// would show, and the family is registered again.
#[test]
fn reopening_a_project_does_not_read_loaded_content_again() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('d')),
    );
    let path = first_font_path(&app);
    assert!(crate::fonts::project_fonts::loaded_content(&path).is_some());

    crate::fonts::project_fonts::forget(&dir);
    app.document_view.project_tabs.remove(&id);
    std::fs::write(dir.join(&path), b"junk, never parsed").expect("swap the file");
    let reload = app.load_project_fonts_task(id);
    settle(&mut app, reload);

    assert_eq!(crate::fonts::project_fonts::of_project(&dir), ["Robotd"]);
    assert!(
        app.document_view.project_tabs[&id]
            .fonts
            .rejected_files
            .is_empty(),
        "nothing was read, so nothing was refused"
    );
    crate::fonts::project_fonts::forget(&dir);
}

/// #3358: a listed file that is gone from disk is marked "missing" in the
/// section and its family stops resolving; the section says what is drawn.
#[test]
fn a_listed_font_file_gone_from_disk_is_marked_missing() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('b')),
    );
    let before = fonts_section_texts(&mut app, id);
    assert!(!before.iter().any(|text| text == "missing"), "{before:?}");

    for file in copied(&app) {
        std::fs::remove_file(file).expect("remove the font file");
    }
    let reload = app.load_project_fonts_task(id);
    settle(&mut app, reload);

    let tab = &app.document_view.project_tabs[&id];
    assert_eq!(tab.fonts.missing_files.len(), 1);
    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());
    let after = fonts_section_texts(&mut app, id);
    assert!(after.iter().any(|text| text == "missing"), "{after:?}");
    assert!(
        after.iter().any(|text| text
            .replace(['\u{2068}', '\u{2069}'], "")
            .contains("drawn with Iosevka")),
        "{after:?}"
    );
    crate::fonts::project_fonts::forget(&dir);
}

/// #3358: the family that is the Schematic defaults font carries the badge;
/// the button on another row sets it as one undoable General step. Placed
/// text keeps its own font: only the project default moves.
#[test]
fn a_family_can_be_set_as_the_schematic_default_and_wears_the_badge() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('c')),
    );

    let has = |texts: &[String], words: &str| texts.iter().any(|text| text == words);
    let before = fonts_section_texts(&mut app, id);
    assert!(has(&before, "Use for new text"), "{before:?}");
    assert!(!has(&before, "Schematic default"), "{before:?}");

    let set = ProjectFontsMsg::SetSchematicDefault {
        family: "Robotc".into(),
    };
    send(&mut app, id, set);
    let defaults = &app.document_state.projects[0].data.schematic_defaults;
    assert_eq!(defaults.font_family.as_deref(), Some("Robotc"));
    let after = fonts_section_texts(&mut app, id);
    assert!(has(&after, "Schematic default"), "{after:?}");
    assert!(!has(&after, "Use for new text"), "{after:?}");

    assert!(app.step_project_tab_history(id, true), "one undo step");
    assert_eq!(
        app.document_state.projects[0]
            .data
            .schematic_defaults
            .font_family,
        None
    );
    crate::fonts::project_fonts::forget(&dir);
}

/// #3379: a family can be made the board text font, one undoable step that
/// dirties the project and leaves the Schematic defaults font alone; the row
/// wears Board default and Clear board default drops it again.
#[test]
fn a_family_can_be_set_as_the_board_default_and_cleared() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('f')),
    );
    let board_font = |app: &Signex| app.document_state.projects[0].data.board_text_font();

    let has = |texts: &[String], words: &str| texts.iter().any(|text| text == words);
    let before = fonts_section_texts(&mut app, id);
    assert!(has(&before, "Use for board text"), "{before:?}");
    assert!(!has(&before, "Board default"), "{before:?}");

    let set = ProjectFontsMsg::SetBoardDefault {
        family: Some("Robotf".into()),
    };
    send(&mut app, id, set);
    assert_eq!(board_font(&app).as_deref(), Some("Robotf"));
    assert!(dirty(&app), "the .snxprj is dirty until Save");
    let defaults = &app.document_state.projects[0].data.schematic_defaults;
    assert_eq!(defaults.font_family, None, "the schematic default stays");
    let after = fonts_section_texts(&mut app, id);
    assert!(has(&after, "Board default"), "{after:?}");
    assert!(has(&after, "Clear board default"), "{after:?}");
    assert!(!has(&after, "Use for board text"), "{after:?}");
    assert!(
        after
            .iter()
            .any(|text| text.contains("Robotf") && text.contains("board")),
        "{after:?}"
    );

    assert!(app.step_project_tab_history(id, true), "one undo step");
    assert_eq!(board_font(&app), None);
    assert!(app.step_project_tab_history(id, false));
    let clear = ProjectFontsMsg::SetBoardDefault { family: None };
    send(&mut app, id, clear);
    assert_eq!(board_font(&app), None);
    assert!(has(
        &fonts_section_texts(&mut app, id),
        "Use for board text"
    ));
    crate::fonts::project_fonts::forget(&dir);
}

/// #3076: while an extension holds the project file, an add copies and
/// lists nothing and a board default is not stored: the project stays
/// clean, with no undo step, and its file on disk is as it was.
#[test]
fn a_held_project_file_refuses_every_fonts_edit() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    hold(&book, &project.path);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    let before = on_disk(&app);
    let outside = tempfile::tempdir().expect("a folder");

    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    assert!(copied(&app).is_empty(), "nothing is copied");
    assert!(families(&app).is_empty(), "nothing is listed");
    let why = problem(&app, id).expect("the refusal is kept for the tab");
    assert!(why.contains(HELD_REASON), "{why}");

    let set = ProjectFontsMsg::SetBoardDefault {
        family: Some("Roboto".into()),
    };
    send(&mut app, id, set);
    assert_eq!(app.document_state.projects[0].data.board_text_font(), None);
    assert!(!app.step_project_tab_history(id, true), "no undo step");
    assert!(!dirty(&app), "the project stays clean");
    assert_eq!(on_disk(&app), before, "the project file is unchanged");
}

type Book = std::sync::Arc<std::sync::Mutex<crate::app::document_lease::tests::LeaseBook>>;

/// The Fonts section of a project over a project file written to a folder of
/// its own, with the lease holder installed and holding nothing yet.
fn held_app() -> (Signex, ProjectId, Book, tempfile::TempDir) {
    let (host, book) = crate::app::document_lease::tests::holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host);
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    bound_project(&mut app, dir.path());
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id, book, dir)
}

/// #3076: a hold that begins while the file is copied off the UI thread
/// lists nothing, and the copy, which is ours and named by nothing, is
/// removed; the tab shows why.
#[test]
fn a_hold_begun_during_the_copy_lists_nothing_and_removes_the_copy() {
    use crate::app::document_lease::tests::{HELD_REASON, hold};
    let (mut app, id, book, _dir) = held_app();
    let before = on_disk(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let file = source(outside.path(), "House.ttf", ROBOTO);
    let picked = ProjectFontsMsg::FilePicked(Some(file));
    let task = app.update(Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts {
        project_id: id,
        msg: picked,
    })));
    hold(&book, &app.document_state.projects[0].path.clone());
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the task settles");

    assert!(families(&app).is_empty(), "nothing is listed");
    assert!(copied(&app).is_empty(), "the copy is removed");
    let why = problem(&app, id).expect("the refusal is kept for the tab");
    assert!(why.contains(HELD_REASON), "{why}");
    assert!(!dirty(&app), "the project stays clean");
    assert_eq!(on_disk(&app), before, "the project file is unchanged");
}

/// #3076: a license submitted while the project file is held keeps what was
/// typed and the tab shows why; released, the same submit lands.
#[test]
fn a_held_license_edit_keeps_its_draft_and_shows_why() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, release};
    let (mut app, id, book, _dir) = held_app();
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    assert_eq!(families(&app), ["Roboto"]);
    let typed = ProjectFontsMsg::LicenseEdited {
        family: "Roboto".into(),
        text: "OFL-1.1".into(),
    };
    send(&mut app, id, typed);
    hold(&book, &app.document_state.projects[0].path.clone());

    let submitted = ProjectFontsMsg::LicenseSubmitted {
        family: "Roboto".into(),
    };
    send(&mut app, id, submitted.clone());
    let license = |app: &Signex| {
        let fonts = app.document_state.projects[0].data.project_fonts();
        fonts.expect("readable")[0].license.clone()
    };
    assert_eq!(license(&app), None, "nothing is stored");
    let drafts = &app.document_view.project_tabs[&id].fonts.license_drafts;
    assert_eq!(drafts.get("roboto").map(String::as_str), Some("OFL-1.1"));
    let why = problem(&app, id).expect("the refusal is kept for the tab");
    assert!(why.contains(HELD_REASON), "{why}");

    release(&book);
    send(&mut app, id, submitted);
    assert_eq!(license(&app).as_deref(), Some("OFL-1.1"));
    let drafts = &app.document_view.project_tabs[&id].fonts.license_drafts;
    assert!(drafts.is_empty(), "the landed draft is gone");
    assert_eq!(problem(&app, id), None);
    crate::fonts::project_fonts::forget(&project_dir(&app));
}

/// #3455 review: with Fonts in view, a sheet edit (a new sheet content
/// epoch) starts one Used by read without the section being picked again;
/// a count read at an older epoch never replaces a newer one.
#[test]
fn used_by_reads_again_after_a_sheet_edit_while_fonts_is_shown() {
    use std::sync::Arc;

    use signex_types::schematic::FontUses;

    let (mut app, id, _dir) = app();
    app.document_view
        .project_tabs
        .get_mut(&id)
        .expect("the tab")
        .section = ProjectSection::Fonts;
    app.install_font_uses(id, 0, Arc::new(FontUses::default()));
    app.document_state.sheet_content_epoch = 1;

    let _ = app.read_font_uses_in_view();
    let fonts = &app.document_view.project_tabs[&id].fonts;
    assert_eq!(fonts.uses_reading, Some(1), "a read for the new epoch");

    app.install_font_uses(id, 1, Arc::new(FontUses::default()));
    app.install_font_uses(id, 0, Arc::new(FontUses::default()));
    let fonts = &app.document_view.project_tabs[&id].fonts;
    assert_eq!(fonts.uses_reading, None, "the read landed");
    assert_eq!(fonts.uses.as_ref().map(|(at, _)| *at), Some(1));
}

/// Add <family> to project, where `files` are what the system scan found for
/// the family (`fonts::catalog::installed_files`).
fn add_installed(app: &mut Signex, id: ProjectId, family: &str, files: &[PathBuf]) {
    let found = files.to_vec();
    let copy =
        super::installed::copy_family_files(app, id, family.to_string(), move |_: &str| found);
    settle(app, copy);
}

/// Caner (2026-12-02), #3401 Q3: Add <family> to project copies the
/// installed family's own files into `assets/fonts/`, lists them, and the
/// family then resolves as a project font.
#[test]
fn an_installed_familys_files_are_copied_listed_and_resolve_as_a_project_font() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let file = source(outside.path(), "Installed-Regular.ttf", &spare_font('q'));

    add_installed(&mut app, id, "Robotq", &[file]);

    let files = copied(&app);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(std::fs::read(&files[0]).expect("the copy"), spare_font('q'));
    assert_eq!(families(&app), ["Robotq"]);
    assert_eq!(crate::fonts::project_fonts::of_project(&dir), ["Robotq"]);
    assert!(crate::fonts::project_fonts::current().has("robotq"));
    crate::fonts::project_fonts::forget(&dir);
}

/// The content-addressed name `bytes` are stored under, and that file in the
/// project, with `in_the_way` written there first.
fn file_in_the_way(app: &Signex, bytes: &[u8], in_the_way: &[u8]) -> (String, PathBuf) {
    use sha2::{Digest, Sha256};
    let name = signex_types::project::project_font_asset_path(
        &format!("{:x}", Sha256::digest(bytes)),
        "ttf",
    );
    let target = project_dir(app).join(&name);
    std::fs::create_dir_all(target.parent().expect("a folder")).expect("the font folder");
    std::fs::write(&target, in_the_way).expect("the file in the way");
    (name, target)
}

/// Caner (2026-12-02), #3401 Q14 (was Q3/Q8: refused and left as it is): a
/// file at the copy's name that the project's list does not name is a
/// leftover; it is replaced, atomically, and the add goes on.
#[test]
fn an_unlisted_leftover_at_the_copys_name_is_replaced_and_the_add_succeeds() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let bytes = spare_font('r');
    let (_, target) = file_in_the_way(&app, &bytes, b"short leftover");
    let outside = tempfile::tempdir().expect("a folder");
    let file = source(outside.path(), "Installed-Regular.ttf", &bytes);

    add_installed(&mut app, id, "Robotr", &[file]);

    assert_eq!(std::fs::read(&target).expect("the copy"), bytes);
    assert_eq!(families(&app), ["Robotr"]);
    assert_eq!(problem(&app, id), None);
    crate::fonts::project_fonts::forget(&dir);
}

/// Caner (2026-12-02), #3401 Q8 and Q14: a file at the copy's name that the
/// project's list names is never overwritten; the add is refused, says so,
/// and the file stays byte for byte.
#[test]
fn a_listed_file_at_the_copys_name_is_refused_and_left_unchanged() {
    use signex_types::project::{FontEmbedding, FontFace};
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let bytes = spare_font('w');
    let (name, target) = file_in_the_way(&app, &bytes, b"the project's own file");
    let list = signex_engine::ProjectFontCommand::AddFile {
        path: name.clone(),
        faces: vec![FontFace {
            family: "Listed 3401".into(),
            style: "Regular".into(),
        }],
        embedding: FontEmbedding::Installable,
    };
    assert!(matches!(app.apply_project_font(id, &list), Ok(true)));
    let outside = tempfile::tempdir().expect("a folder");
    let file = source(outside.path(), "Installed-Regular.ttf", &bytes);

    // The landed add is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    add_installed(&mut app, id, "Robotw", &[file]);

    assert_eq!(
        std::fs::read(&target).expect("still there"),
        b"the project's own file"
    );
    assert_eq!(families(&app), ["Listed 3401"], "nothing else is listed");
    let why = problem(&app, id).expect("the refusal is kept for the tab");
    assert!(why.contains("was left as it is"), "{why}");
    let said = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.contains(&name) && text.contains("was left as it is")
    });
    assert!(said, "the refusal is said in Messages");
    crate::fonts::project_fonts::forget(&dir);
}

/// `bytes` with every `from` (ASCII and UTF-16) spelled `to`, same length.
fn respelled(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    fn swap(bytes: &mut [u8], from: &[u8], to: &[u8]) {
        let mut at = 0;
        while at + from.len() <= bytes.len() {
            if &bytes[at..at + from.len()] == from {
                bytes[at..at + from.len()].copy_from_slice(to);
                at += from.len();
            } else {
                at += 1;
            }
        }
    }
    let wide = |word: &str| -> Vec<u8> { word.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let mut out = bytes.to_vec();
    swap(&mut out, from.as_bytes(), to.as_bytes());
    swap(&mut out, &wide(from), &wide(to));
    out
}

/// A collection (`.ttc`) of `fonts`, each font's table offsets moved to
/// where it lands in the file.
pub(crate) fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
    let header = 12 + 4 * fonts.len();
    let mut starts = Vec::with_capacity(fonts.len());
    let mut at = header.next_multiple_of(4);
    for font in fonts {
        starts.push(at);
        at = (at + font.len()).next_multiple_of(4);
    }
    let mut out = b"ttcf".to_vec();
    out.extend(0x0001_0000_u32.to_be_bytes());
    out.extend((fonts.len() as u32).to_be_bytes());
    for start in &starts {
        out.extend((*start as u32).to_be_bytes());
    }
    for (font, start) in fonts.iter().zip(&starts) {
        out.resize(*start, 0);
        let mut moved = font.clone();
        let tables = usize::from(u16::from_be_bytes([moved[4], moved[5]]));
        for record in (0..tables).map(|i| 12 + 16 * i) {
            let at = &moved[record + 8..record + 12];
            let offset = u32::from_be_bytes([at[0], at[1], at[2], at[3]]) + *start as u32;
            moved[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
        }
        out.extend(moved);
    }
    out
}

/// Caner (2026-12-02), #3401 Q12: an installed family of three faces is
/// added as one undo step, and one undo removes all three.
#[test]
fn a_three_face_add_is_one_undo_step() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let files: Vec<PathBuf> = ['a', 'b', 'c']
        .into_iter()
        .map(|style| {
            let bytes = respelled(&spare_font('s'), "Regular", &format!("Regula{style}"));
            source(outside.path(), &format!("Robots-{style}.ttf"), &bytes)
        })
        .collect();

    add_installed(&mut app, id, "Robots", &files);

    let listed = |app: &Signex| {
        let fonts = app.document_state.projects[0].data.project_fonts().unwrap();
        fonts.iter().map(|family| family.files.len()).sum::<usize>()
    };
    assert_eq!(families(&app), ["Robots"]);
    assert_eq!(listed(&app), 3, "three faces listed");
    assert!(app.step_project_tab_history(id, true), "one undo");
    assert!(families(&app).is_empty(), "the one undo removes all three");
    assert!(
        !app.step_project_tab_history(id, true),
        "there was one step"
    );
    crate::fonts::project_fonts::forget(&dir);
}

/// Caner (2026-12-02), #3401 Q12: from a collection holding two families,
/// only the picked family's faces are listed; the file is stored once.
#[test]
fn a_collection_of_two_families_lists_only_the_picked_one() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let both = collection(&[spare_font('t'), spare_font('u')]);
    let file = source(outside.path(), "Both.ttc", &both);

    add_installed(&mut app, id, "Robott", &[file]);

    assert_eq!(families(&app), ["Robott"], "not Robotu");
    assert_eq!(copied(&app).len(), 1, "stored once");
    crate::fonts::project_fonts::forget(&dir);
}

/// Caner (2026-12-02), #3401 Q12: a collection listed under one of its two
/// families loads: the picked family resolves as a project font, and the
/// other family does not resolve from it.
#[test]
fn a_collection_listed_under_one_family_loads_for_that_family_only() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let both = collection(&[spare_font('x'), spare_font('y')]);
    let file = source(outside.path(), "Both.ttc", &both);

    add_installed(&mut app, id, "Robotx", &[file]);

    assert_eq!(families(&app), ["Robotx"]);
    assert_eq!(
        crate::fonts::project_fonts::of_project(&dir),
        ["Robotx"],
        "loaded, and registered for the listed family only"
    );
    let resolving = crate::fonts::project_fonts::current();
    assert!(resolving.has("robotx"), "the picked family resolves");
    assert!(!resolving.has("roboty"), "the other family does not");
    let refused = app.document_view.project_tabs[&id]
        .fonts
        .rejected_files
        .clone();
    assert!(refused.is_empty(), "the file was not refused: {refused:?}");
    crate::fonts::project_fonts::forget(&dir);
}

/// Caner (2026-12-02), #3401 Q12: one file of the add that fails lists
/// nothing, the copies already made are removed, and Messages says why.
#[test]
fn a_failing_face_lists_nothing() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let outside = tempfile::tempdir().expect("a folder");
    let good = source(outside.path(), "Robotv-Regular.ttf", &spare_font('v'));
    let bad = source(outside.path(), "Robotv-Bold.ttf", b"not a font");

    // The landed add is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    add_installed(&mut app, id, "Robotv", &[good, bad]);

    assert!(families(&app).is_empty(), "nothing is listed");
    assert!(copied(&app).is_empty(), "the good copy is removed");
    assert!(
        problem(&app, id).is_some(),
        "the refusal is kept for the tab"
    );
    let said = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.contains("Robotv-Bold.ttf")
    });
    assert!(said, "the refusal names the file in Messages");
    crate::fonts::project_fonts::forget(&dir);
}

/// Caner (2026-12-02), #3401 Q3: a family whose files the scan cannot find
/// adds nothing and says so.
#[test]
fn an_installed_family_with_no_files_adds_nothing_and_says_so() {
    let (mut app, id, _dir) = app();
    // The landed add is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    add_installed(&mut app, id, "Nowhere Mono 3401", &[]);
    assert!(copied(&app).is_empty());
    assert!(families(&app).is_empty());
    assert!(!app.document_view.project_tabs[&id].fonts.adding);
    let said = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.starts_with("No font files of Nowhere Mono 3401 were found")
    });
    assert!(said, "the empty find is said in Messages");
}

/// Caner (2026-12-02), #3401 Q3, end to end: the Font list's Add <family> to
/// project, pressed while a sheet of a project is active, goes through
/// `update` to that project's Fonts section, scans the system font folders
/// off the UI thread and lands. A family no machine has finds no files, so
/// nothing is copied and Messages says so; with no sheet in a project it
/// reaches no project.
#[test]
fn the_font_lists_add_family_entry_runs_through_update_for_the_active_sheets_project() {
    use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
    const FAMILY: &str = "Nowhere Mono 3401 entry";
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, _top, _child) = placed_twice_on_disk(&dir);
    let (_, id) = bound_project(&mut app, dir.path());
    let pressed = || {
        Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::ProjectFontAddInstalledRequested {
                family: FAMILY.to_string(),
            },
        ))
    };

    // The landed add is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    crate::task_driver::TaskDriver::new()
        .send(&mut app, pressed())
        .expect("the add settles");

    let tab = &app.document_view.project_tabs[&id].fonts;
    assert!(!tab.adding, "the add ran and finished");
    assert!(copied(&app).is_empty());
    assert!(families(&app).is_empty());
    let said = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.starts_with(&format!("No font files of {FAMILY} were found"))
    });
    assert!(said, "the landed add is said in Messages");

    let (mut bare, _boot) = Signex::new();
    crate::task_driver::TaskDriver::new()
        .send(&mut bare, pressed())
        .expect("nothing to settle");
    assert!(
        bare.document_view.project_tabs.is_empty(),
        "no project reached"
    );
}

/// The project's board `b.snxpcb`, open, with one string in `family`.
fn open_board_string(app: &mut Signex, family: &str) -> PathBuf {
    let mut board: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(1)}))
            .expect("a board");
    let mut text = signex_types::pcb::BoardText {
        uuid: uuid::Uuid::from_u128(2),
        text: "AB".into(),
        position: signex_types::pcb::Point::new(0.0, 0.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    };
    text.face.font = Some(family.into());
    board.texts.push(text);
    let path = project_dir(app).join("b.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("b.snxpcb".into());
    app.open_pcb_tab(path.clone(), "board".into(), board);
    path
}

fn string_is_outlined(app: &Signex, board: &Path) -> bool {
    let board = app.document_state.pcb_board(board).expect("the board");
    board.texts[0].glyphs().is_some()
}

/// #4383: an undo of a font removal reads the fonts again, so the board
/// string is drawn in the family again.
#[test]
fn an_undone_removal_draws_the_board_string_in_its_font_again() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let board = open_board_string(&mut app, "Robotz");
    let outside = tempfile::tempdir().expect("a folder");
    pick(
        &mut app,
        id,
        &source(outside.path(), "House.ttf", &spare_font('z')),
    );
    assert!(string_is_outlined(&app, &board), "control: drawn");
    let removed = ProjectFontsMsg::Removed {
        family: "Robotz".into(),
    };
    send(&mut app, id, removed);
    assert!(!string_is_outlined(&app, &board), "removed: stroke font");

    assert!(app.step_project_tab_history(id, true));
    let task = app.update(Message::noop());
    settle(&mut app, task);

    assert!(string_is_outlined(&app, &board), "drawn after the undo");
    crate::fonts::project_fonts::forget(&dir);
}

/// #4383: removing the last font clears the board outlines even when the
/// Fonts tab refused the file for schematic text, so nothing is registered.
#[test]
fn removing_a_refused_last_font_clears_the_board_outlines() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let board = open_board_string(&mut app, "Roboto");
    let outside = tempfile::tempdir().expect("a folder");
    pick(&mut app, id, &source(outside.path(), "House.ttf", ROBOTO));
    assert!(crate::fonts::project_fonts::of_project(&dir).is_empty());
    assert!(string_is_outlined(&app, &board), "control: drawn");

    let removed = ProjectFontsMsg::Removed {
        family: "Roboto".into(),
    };
    send(&mut app, id, removed);

    assert!(!string_is_outlined(&app, &board), "the outlines are gone");
    crate::fonts::project_fonts::forget(&dir);
}
