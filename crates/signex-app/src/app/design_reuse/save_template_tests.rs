//! #3456, mockup row 216: Save current as template… writes a project
//! template a New Project picker lists, and a sheet template; a name taken
//! is refused and nothing is replaced.

use signex_types::reuse::{ReuseKind, ReuseScope};
use signex_types::schematic::SchematicSheet;

use super::save_template::{TemplateSave, copy_project};
use super::template_read::{TemplateRoot, read_templates};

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

/// The sheet templates of the project folder `root`, as a picker or a
/// by-name command lists them.
fn listed_sheet_templates(root: &std::path::Path) -> signex_types::reuse::ReuseListing {
    let roots = [(ReuseScope::Project, root.to_path_buf())];
    signex_types::reuse::list(&roots, &[ReuseKind::SheetTemplate])
}

/// #3756: a sheet template named by name opens through its real file,
/// whatever the case of its extension, as the listing shows it.
#[test]
fn a_template_with_an_upper_case_extension_opens_by_name() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let folder = ReuseKind::SheetTemplate.folder(tmp.path());
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("power.SNXSCH"), sheet_text("A3")).expect("template");

    let listing = listed_sheet_templates(tmp.path());
    let entry = ReuseKind::SheetTemplate.entry_path(tmp.path(), "power");
    let named = listing.file_of(ReuseKind::SheetTemplate, &entry);
    let mut counters = std::collections::HashMap::new();
    let sheet =
        super::sheet_from_template(SchematicSheet::default(), &named, &mut counters).expect("made");
    assert_eq!(sheet.paper_size, "A3");
}

/// #3756: saving sheet template `power` with `power.SNXSCH` there is
/// refused as a taken name; no second file differing only in case is made.
#[test]
fn a_sheet_template_save_finds_the_file_in_any_extension_case() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let folder = ReuseKind::SheetTemplate.folder(tmp.path());
    std::fs::create_dir_all(&folder).expect("folder");
    let real = folder.join("power.SNXSCH");
    let before = sheet_text("A3");
    std::fs::write(&real, &before).expect("template");
    // The file the save writes, as the picker's listing names it.
    let entry = ReuseKind::SheetTemplate.entry_path(tmp.path(), "power");
    let file = listed_sheet_templates(tmp.path()).file_of(ReuseKind::SheetTemplate, &entry);

    let refused = TemplateSave::Sheet {
        sheet: Box::new(SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            version: 1,
            paper_size: "A2".to_string(),
            ..Default::default()
        }),
        file,
        name: "power".to_string(),
    }
    .write()
    .expect_err("the name is taken");
    assert!(refused.contains("exists"), "{refused}");
    let names: Vec<String> = std::fs::read_dir(&folder)
        .expect("listed")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["power.SNXSCH"]);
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
