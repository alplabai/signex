//! #3456, mockup row 216: Save current as template… writes a project
//! template a New Project picker lists, and a sheet template; a name taken
//! is refused and nothing is replaced.

use std::path::{Path, PathBuf};

use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::SchematicSheet;

use super::picker::TemplatePickerMsg;
use super::save_template::{PickerOwner, TemplateSave, copy_project};
use super::template_read::{TemplateRoot, read_templates};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

fn sheet_text(paper: &str) -> String {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        paper_size: paper.to_string(),
        ..Default::default()
    };
    signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("encodes")
}

#[test]
fn a_saved_project_becomes_a_listed_project_template() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let project_dir = tmp.path().join("buck");
    std::fs::create_dir_all(&project_dir).expect("folder");
    let file = project_dir.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("power.snxsch".to_string());
    data.sheets = vec![
        serde_json::from_value(serde_json::json!({
            "name": "power", "filename": "power.snxsch"
        }))
        .expect("entry"),
    ];
    data.pcb_file = Some("buck.snxpcb".to_string());
    signex_types::project::write_project(&file, &data).expect("project");
    std::fs::write(project_dir.join("power.snxsch"), sheet_text("A3")).expect("sheet");
    std::fs::write(project_dir.join("buck.snxpcb"), b"board").expect("board");

    let library = tmp.path().join("library");
    let into = ReuseKind::ProjectTemplate.entry_path(&library, "buck");
    copy_project(&file, &into).expect("saved");
    assert!(into.join("buck.snxprj").is_file());
    assert!(into.join("power.snxsch").is_file());
    assert_eq!(
        std::fs::read(into.join("buck.snxpcb")).expect("board"),
        b"board"
    );

    let read = read_templates(
        &[TemplateRoot {
            scope: ReuseScope::Library,
            root: library.clone(),
            library: Some("sensor-node-r3".to_string()),
        }],
        ReuseKind::ProjectTemplate,
    );
    let entry = read.listing.entries.first().expect("listed");
    assert_eq!(entry.name, "buck");
    let facts = &read.facts[&entry.file];
    assert_eq!(facts.sheets, ["power.snxsch"]);
    assert_eq!(facts.board.as_deref(), Some("buck.snxpcb"));
    assert_eq!(facts.library.as_deref(), Some("sensor-node-r3"));
    assert_eq!(facts.paper.as_deref(), Some("A3"));

    let again = copy_project(&file, &into).expect_err("the name is taken");
    assert!(again.contains("exists"), "{again}");
    assert!(into.join("buck.snxprj").is_file(), "nothing was replaced");
}

/// #3519: a copy that fails after a sheet in a subfolder takes the subfolder
/// back too, so the template folder is gone and a retry is not refused.
#[test]
fn a_failed_copy_leaves_no_folder_to_block_a_retry() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let project_dir = tmp.path().join("buck");
    std::fs::create_dir_all(project_dir.join("sub")).expect("folders");
    let file = project_dir.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.sheets = vec![
        serde_json::from_value(serde_json::json!({
            "name": "power", "filename": "sub/power.snxsch"
        }))
        .expect("entry"),
    ];
    // Listed but not on disk: the copy fails after the sheet.
    data.pcb_file = Some("buck.snxpcb".to_string());
    signex_types::project::write_project(&file, &data).expect("project");
    std::fs::write(project_dir.join("sub/power.snxsch"), sheet_text("A3")).expect("sheet");

    let into = tmp.path().join("library").join("buck");
    copy_project(&file, &into).expect_err("the board is missing");
    assert!(!into.exists(), "nothing of the failed copy is left");

    std::fs::write(project_dir.join("buck.snxpcb"), b"board").expect("board");
    copy_project(&file, &into).expect("the retry saves");
    assert!(into.join("sub/power.snxsch").is_file());
}

/// #3519: the card facts read a template's sheet only inside its folder,
/// as Create does; a root sheet named outside it gives no paper.
#[test]
fn a_template_card_reads_no_sheet_outside_its_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let library = tmp.path().join("library");
    let folder = ReuseKind::ProjectTemplate.entry_path(&library, "escape");
    std::fs::create_dir_all(&folder).expect("folder");
    // `library/templates/projects/escape/../../../../` is the temp folder.
    std::fs::write(tmp.path().join("outside.snxsch"), sheet_text("A3")).expect("sheet");
    let file = folder.join("escape.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("../../../../outside.snxsch".to_string());
    signex_types::project::write_project(&file, &data).expect("project");

    let read = read_templates(
        &[TemplateRoot {
            scope: ReuseScope::Library,
            root: library.clone(),
            library: None,
        }],
        ReuseKind::ProjectTemplate,
    );
    let entry = read.listing.entries.first().expect("listed");
    assert_eq!(read.facts[&entry.file].paper, None, "no sheet was read");
}

#[test]
fn a_sheet_template_is_written_once() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let file = ReuseKind::SheetTemplate.entry_path(tmp.path(), "power");
    let save = || TemplateSave::Sheet {
        sheet: Box::new(SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            version: 1,
            paper_size: "A2".to_string(),
            ..Default::default()
        }),
        file: file.clone(),
        name: "power".to_string(),
    };
    assert_eq!(save().write().as_deref(), Ok("power"));
    let text = std::fs::read_to_string(&file).expect("written");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("parses")
        .sheet;
    assert_eq!(sheet.paper_size, "A2");
    let refused = save().write().expect_err("the name is taken");
    assert!(refused.contains("exists"), "{refused}");
}

/// A project in `dir`, saved there, listing `sheets`, with the first open in
/// view; the sheet template `<name>.SNXSCH` (paper A3) in its folder.
fn project_with_template(dir: &Path, sheets: &[&str], name: &str) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), sheets);
    let project = &app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("project");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        paper_size: "A2".to_string(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &dir.join(sheets[0]), sheet);
    let folder = ReuseKind::SheetTemplate.folder(dir);
    std::fs::create_dir_all(&folder).expect("folder");
    let real = folder.join(format!("{name}.SNXSCH"));
    std::fs::write(&real, sheet_text("A3")).expect("template");
    (app, real)
}

/// [`project_with_template`] with its sheet `<name>.snxsch` in view, so
/// Save current as template… saves template `name`, and New Schematic from
/// template's picker open and listed.
fn picker_on(dir: &Path, name: &str) -> (Signex, PathBuf) {
    let sheet = format!("{name}.snxsch");
    let (mut app, real) = project_with_template(dir, &[sheet.as_str()], name);
    let project = app.document_state.projects[0].id;
    let task = app.open_sheet_template_setup(project);
    settle(&mut app, task);
    (app, real)
}

/// The files of the sheet template folder of `dir`, by name.
fn template_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(ReuseKind::SheetTemplate.folder(dir))
        .expect("listed")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// #3756: a sheet template named by name opens through its real file,
/// whatever the case of its extension, as the listing shows it:
/// `new_schematic_sheet template=power` finds `power.SNXSCH`.
#[test]
fn a_template_with_an_upper_case_extension_opens_by_name() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, _) = project_with_template(tmp.path(), &["main.snxsch"], "power");

    let id = AppCommandId::new("new_schematic_sheet").expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, &["name=Power", "template=power"]).expect("args");
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    settle(&mut app, task);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let text = std::fs::read_to_string(tmp.path().join("Power.snxsch")).expect("the sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(sheet.paper_size, "A3");
}

/// #3756: saving sheet template `power` with `power.SNXSCH` there is
/// refused as a taken name; no second file differing only in case is made.
/// The save is the one New Schematic from template's picker makes.
#[test]
fn a_sheet_template_save_finds_the_file_in_any_extension_case() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (app, real) = picker_on(tmp.path(), "power");
    let before = std::fs::read_to_string(&real).expect("template");

    let refused = app
        .template_save(PickerOwner::DocumentSetup)
        .expect("a save")
        .write()
        .expect_err("the name is taken");
    assert!(refused.contains("exists"), "{refused}");
    assert_eq!(template_files(tmp.path()), ["power.SNXSCH"]);
    assert_eq!(std::fs::read_to_string(&real).expect("kept"), before);
}

/// #3756: Save current as template… in the picker reads the folders again
/// and saves on that read: with `<name>.SNXSCH` there it is refused as a
/// taken name, and no `<name>.snxsch` is made beside it. The name is this
/// test's own, so the refusal found in Messages is this save's.
#[test]
fn save_current_as_template_refuses_a_name_taken_in_another_case() {
    let _ = crate::diagnostics::init_logging();
    let name = "power-zq3756-taken";
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, real) = picker_on(tmp.path(), name);
    let before = std::fs::read_to_string(&real).expect("template");

    let task = app.template_picker_message(
        PickerOwner::DocumentSetup,
        TemplatePickerMsg::SaveCurrentRequested,
    );
    settle(&mut app, task);
    assert_eq!(template_files(tmp.path()), [format!("{name}.SNXSCH")]);
    assert_eq!(std::fs::read_to_string(&real).expect("kept"), before);
    // The line names the template, not its file: "a sheet template named
    // `<name>` exists".
    let refused = PathBuf::from(format!("a sheet template named `{name}`"));
    assert!(crate::diagnostics::said_whole(&refused, "exists"));
}

/// #3756: a read of the folders started before Save current as template…
/// and landing first does not start the save; it runs once its own read
/// landed.
#[test]
fn save_current_as_template_waits_for_its_own_read() {
    let _ = crate::diagnostics::init_logging();
    let name = "power-zq3756-order";
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, real) = picker_on(tmp.path(), name);
    let before = std::fs::read_to_string(&real).expect("template");
    let refused = PathBuf::from(format!("a sheet template named `{name}`"));
    let owner = PickerOwner::DocumentSetup;
    // An older read in flight: the one a finished save starts.
    let older = app.template_picker_message(owner, TemplatePickerMsg::Saved(Ok("zq3756".into())));
    let own = app.template_picker_message(owner, TemplatePickerMsg::SaveCurrentRequested);

    settle(&mut app, older);
    assert!(
        !crate::diagnostics::said_whole(&refused, "exists"),
        "no save on the older read"
    );
    settle(&mut app, own);
    assert!(crate::diagnostics::said_whole(&refused, "exists"));
    assert_eq!(template_files(tmp.path()), [format!("{name}.SNXSCH")]);
    assert_eq!(std::fs::read_to_string(&real).expect("kept"), before);
}

/// #3456 review: two sheets made from one template in one project share no
/// part, pin or wire id with each other or with the template, and number on.
#[test]
fn two_sheets_from_one_template_share_no_ids() {
    use std::collections::{HashMap, HashSet};

    use signex_types::schematic::{Point, Symbol, Wire};

    let tmp = tempfile::tempdir().expect("tempdir");
    let file = ReuseKind::SheetTemplate.entry_path(tmp.path(), "power");
    std::fs::create_dir_all(file.parent().expect("folder")).expect("folder");
    let template = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(25.4, 25.4),
            pin_uuids: [("1".to_string(), uuid::Uuid::now_v7())].into(),
            ..Default::default()
        }],
        wires: vec![Wire {
            uuid: uuid::Uuid::now_v7(),
            start: Point::new(25.4, 25.4),
            end: Point::new(38.1, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    };
    let text = signex_types::format::SnxSchematic::new(template.clone())
        .write_string()
        .expect("encodes");
    std::fs::write(&file, text).expect("template");

    let mut seen: HashSet<uuid::Uuid> = template
        .symbols
        .iter()
        .flat_map(|s| std::iter::once(s.uuid).chain(s.pin_uuids.values().copied()))
        .chain(template.wires.iter().map(|w| w.uuid))
        .collect();
    let mut counters: HashMap<String, u32> = HashMap::new();
    let mut references = Vec::new();
    for _ in 0..2 {
        let sheet = super::sheet_from_template(SchematicSheet::default(), &file, &mut counters)
            .expect("made");
        let symbol = &sheet.symbols[0];
        references.push(symbol.reference.clone());
        for id in std::iter::once(symbol.uuid)
            .chain(symbol.pin_uuids.values().copied())
            .chain(sheet.wires.iter().map(|w| w.uuid))
        {
            assert!(seen.insert(id), "id {id} is shared");
        }
    }
    assert_eq!(references, ["R1", "R2"]);
}
