use std::path::{Path, PathBuf};

use serde_json::json;
use uuid::Uuid;

use super::template::{apply_project_template, apply_sheet_template};
use super::*;
use crate::object_id::SequentialIds;
use crate::project::ProjectData;
use crate::schematic::{DrawingPlacement, Point, SchDrawing, SchematicSheet, TextNote, Wire};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(1000 + n)
}

fn note(n: u128) -> TextNote {
    serde_json::from_value(json!({
        "uuid": id(n),
        "text": "Rev ${REV}",
        "position": { "x": 1.0, "y": 2.0 },
    }))
    .unwrap()
}

fn wire(n: u128) -> Wire {
    serde_json::from_value(json!({
        "uuid": id(n),
        "start": { "x": 0.0, "y": 0.0 },
        "end": { "x": 5.0, "y": 0.0 },
    }))
    .unwrap()
}

fn template_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: id(0),
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet.frame.show_title_block = false;
    sheet.title_block.insert("company".into(), "Alp Lab".into());
    sheet.variables.insert("REV".into(), "B".into());
    sheet.drawings = vec![SchDrawing::Line {
        uuid: id(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        width: 0.0,
        stroke_color: None,
        locked: false,
    }];
    sheet
        .drawing_placements
        .insert(id(1), DrawingPlacement::Above);
    sheet.text_notes = vec![note(2)];
    sheet.wires = vec![wire(3)];
    sheet
}

#[test]
fn a_sheet_takes_the_templates_frame_with_new_ids_and_not_its_circuit() {
    let template = template_sheet();
    let mut sheet = SchematicSheet {
        uuid: id(50),
        paper_size: "A3".into(),
        ..Default::default()
    };
    apply_sheet_template(&template, &mut sheet, &mut SequentialIds::default());
    assert_eq!(sheet.uuid, id(50), "the sheet keeps its own id");
    assert_eq!(sheet.paper_size, "A4");
    assert!(!sheet.frame.show_title_block);
    assert_eq!(sheet.title_block["company"], "Alp Lab");
    assert_eq!(sheet.variables["REV"], "B");
    assert_eq!(sheet.drawings.len(), 1);
    assert_eq!(sheet.text_notes.len(), 1);
    assert_ne!(sheet.drawings[0].uuid(), id(1), "a drawing gets a new id");
    assert_ne!(sheet.text_notes[0].uuid, id(2), "a note gets a new id");
    assert_eq!(
        sheet.drawing_placement(sheet.drawings[0].uuid()),
        DrawingPlacement::Above,
        "the placement follows the new id"
    );
    assert!(sheet.wires.is_empty(), "a circuit fragment is a snippet");
}

/// #3456, mockup row 216: a sheet made from a template takes its circuit
/// too, numbered on from the project's highest designators; units of one
/// part keep one number, and `R?` and power ports keep theirs.
#[test]
fn a_sheet_takes_the_templates_circuit_numbered_on_from_the_project() {
    use crate::schematic::Symbol;
    let part = |n: u128, reference: &str, unit: u32, is_power: bool| Symbol {
        uuid: id(n),
        reference: reference.into(),
        unit,
        is_power,
        ..Default::default()
    };
    let mut template = template_sheet();
    template.symbols = vec![
        part(10, "R1", 1, false),
        part(11, "U1", 1, false),
        part(12, "U1", 2, false),
        part(13, "R?", 1, false),
        part(14, "#PWR1", 1, true),
        part(15, "R2", 1, false),
    ];
    let mut sheet = SchematicSheet {
        uuid: id(50),
        ..Default::default()
    };
    let mut counters = crate::designator::seed_counters(["R7", "C3"]);
    super::template::apply_sheet_template_content(
        &template,
        &mut sheet,
        &mut SequentialIds::default(),
        &mut counters,
    );
    assert_eq!(sheet.uuid, id(50), "the sheet keeps its own id");
    assert_eq!(
        sheet.title_block["company"], "Alp Lab",
        "the frame comes too"
    );
    assert_eq!(sheet.wires.len(), 1);
    let references: Vec<&str> = sheet.symbols.iter().map(|s| s.reference.as_str()).collect();
    assert_eq!(references, ["R8", "U1", "U1", "R?", "#PWR1", "R9"]);
    assert_eq!(counters["R"], 9, "the next sheet numbers on from R9");
}

/// #3456 review: a sheet made from a template shares no id with it, so two
/// sheets from one template never hold the same part, pin or wire.
#[test]
fn a_sheet_from_a_template_shares_no_id_with_it() {
    use std::collections::HashSet;

    use crate::schematic::{Symbol, SymbolInstance};
    let mut template = template_sheet();
    template.symbols = vec![Symbol {
        uuid: id(10),
        reference: "R1".into(),
        pin_uuids: [("1".to_string(), id(20)), ("2".to_string(), id(21))].into(),
        instances: vec![SymbolInstance {
            project: "T".into(),
            path: "/".into(),
            reference: "R4".into(),
            unit: 1,
        }],
        ..Default::default()
    }];
    template
        .net_colors
        .insert(id(3), crate::theme::Color::new(255, 0, 0, 255));
    let mut seen: HashSet<Uuid> = template
        .symbols
        .iter()
        .flat_map(|s| std::iter::once(s.uuid).chain(s.pin_uuids.values().copied()))
        .chain(template.wires.iter().map(|w| w.uuid))
        .collect();
    let mut ids = SequentialIds::default();
    let made: Vec<SchematicSheet> = (0..2)
        .map(|_| {
            let mut sheet = SchematicSheet::default();
            let mut counters = std::collections::HashMap::new();
            super::template::apply_sheet_template_content(
                &template,
                &mut sheet,
                &mut ids,
                &mut counters,
            );
            sheet
        })
        .collect();
    for sheet in &made {
        let symbol = &sheet.symbols[0];
        assert!(symbol.instances.is_empty(), "the template's paths stay");
        let wire = sheet.wires[0].uuid;
        assert!(
            sheet.net_colors.contains_key(&wire),
            "the net colour follows its wire"
        );
        for made_id in std::iter::once(symbol.uuid)
            .chain(symbol.pin_uuids.values().copied())
            .chain(std::iter::once(wire))
        {
            assert!(seen.insert(made_id), "id {made_id} is shared");
        }
    }
}

fn project(json: serde_json::Value) -> ProjectData {
    let mut base = json!({"name": "P", "dir": "", "schematic_root": null, "pcb_file": null});
    if let (Some(base), Some(extra)) = (base.as_object_mut(), json.as_object()) {
        base.extend(extra.clone());
    }
    serde_json::from_value(base).unwrap()
}

#[test]
fn a_project_takes_what_its_template_sets_and_keeps_the_rest() {
    let template = project(json!({
        "parameters": {"company": "Alp Lab", "rev": "A"},
        "project_defaults": {"sheet": {"paper_size": "A4", "show_title_block": true}},
    }));
    let mut data = project(json!({
        "parameters": {"rev": "1", "drawn_by": "me"},
        "project_defaults": {"profile": "standard"},
    }));
    apply_project_template(&template, &mut data);
    assert_eq!(data.parameters["company"], "Alp Lab");
    assert_eq!(data.parameters["rev"], "A", "the template's value wins");
    assert_eq!(data.parameters["drawn_by"], "me");
    let sheet = data
        .project_defaults
        .sheet
        .as_ref()
        .expect("sheet defaults");
    assert_eq!(sheet.paper_size, "A4");
    assert_eq!(
        data.project_defaults.profile.as_deref(),
        Some("standard"),
        "a default the template leaves unset stays"
    );
    assert!(data.net_classes.is_empty());
    assert!(data.sheets.is_empty(), "no sheet is listed by a template");
}

#[test]
fn the_scope_tokens_round_trip() {
    for scope in [ReuseScope::Project, ReuseScope::Library] {
        assert_eq!(ReuseScope::from_token(scope.token()), Some(scope));
    }
    assert_eq!(ReuseScope::from_token("user"), None);
}

#[test]
fn an_entry_name_is_checked_as_a_file_name() {
    assert_eq!(checked_name("  amp 1 "), Ok("amp 1".to_string()));
    assert_eq!(checked_name(""), Err(NameRefusal::Empty));
    assert_eq!(checked_name("../amp"), Err(NameRefusal::Characters));
    assert_eq!(checked_name("amp."), Err(NameRefusal::Characters));
    assert_eq!(checked_name("com1.amp"), Err(NameRefusal::Reserved));
    assert_eq!(
        checked_name(&"x".repeat(MAX_NAME_CHARS + 1)),
        Err(NameRefusal::TooLong)
    );
}

#[test]
fn each_kind_has_its_folder_and_a_project_template_is_kept_in_the_library_only() {
    let root = Path::new("root");
    assert_eq!(
        ReuseKind::Snippet.entry_path(root, "amp"),
        PathBuf::from("root/snippets/amp.snxsch")
    );
    assert_eq!(
        ReuseKind::SheetTemplate.entry_path(root, "A4"),
        PathBuf::from("root/templates/sheets/A4.snxsch")
    );
    assert_eq!(
        ReuseKind::ProjectTemplate.entry_path(root, "power"),
        PathBuf::from("root/templates/projects/power")
    );
    assert!(!ReuseKind::ProjectTemplate.kept_in(ReuseScope::Project));
    assert!(ReuseKind::ProjectTemplate.kept_in(ReuseScope::Library));
    assert!(ReuseKind::Snippet.kept_in(ReuseScope::Project));
}

#[test]
fn a_listing_reads_each_scope_skips_strays_and_sorts() {
    let project = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let snippets = ReuseKind::Snippet.folder(project.path());
    std::fs::create_dir_all(&snippets).unwrap();
    std::fs::write(snippets.join("filter.snxsch"), "").unwrap();
    std::fs::write(snippets.join("amp.snxsch"), "").unwrap();
    std::fs::write(snippets.join("notes.txt"), "").unwrap();
    std::fs::write(snippets.join(".hidden.snxsch"), "").unwrap();
    let shared = ReuseKind::Snippet.folder(library.path());
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(shared.join("ldo.snxsch"), "").unwrap();
    let templates = ReuseKind::ProjectTemplate.folder(library.path());
    std::fs::create_dir_all(templates.join("power")).unwrap();
    // A project folder never holds a project template.
    std::fs::create_dir_all(ReuseKind::ProjectTemplate.folder(project.path()).join("x")).unwrap();

    let roots = [
        (ReuseScope::Project, project.path().to_path_buf()),
        (ReuseScope::Library, library.path().to_path_buf()),
    ];
    let listing = list(&roots, &[ReuseKind::Snippet, ReuseKind::ProjectTemplate]);
    let names: Vec<(ReuseKind, ReuseScope, &str)> = listing
        .entries
        .iter()
        .map(|e| (e.kind, e.scope, e.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            (ReuseKind::Snippet, ReuseScope::Project, "amp"),
            (ReuseKind::Snippet, ReuseScope::Project, "filter"),
            (ReuseKind::Snippet, ReuseScope::Library, "ldo"),
            (ReuseKind::ProjectTemplate, ReuseScope::Library, "power"),
        ]
    );
    assert!(listing.unreadable.is_empty(), "{:?}", listing.unreadable);
    assert_eq!(listing.of_kind(ReuseKind::Snippet).count(), 3);
}

/// #3756: an extension in another case is listed, and the by-name lookup
/// opens that entry through its real file, so listing and lookup agree.
#[test]
fn a_listed_entry_is_found_again_by_name() {
    let root = tempfile::tempdir().unwrap();
    let snippets = ReuseKind::Snippet.folder(root.path());
    std::fs::create_dir_all(&snippets).unwrap();
    std::fs::write(snippets.join("amp.snxsch"), "amp").unwrap();
    std::fs::write(snippets.join("ldo.SNXSCH"), "ldo").unwrap();
    let frames = ReuseKind::FrameTemplate.folder(root.path());
    std::fs::create_dir_all(&frames).unwrap();
    std::fs::write(frames.join("acme.SnxSht"), "acme").unwrap();

    let roots = [(ReuseScope::Project, root.path().to_path_buf())];
    let listing = list(&roots, &[ReuseKind::Snippet, ReuseKind::FrameTemplate]);
    let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["amp", "ldo", "acme"]);
    for entry in &listing.entries {
        let found = listing.file_of(entry.kind, &entry.kind.entry_path(root.path(), &entry.name));
        assert_eq!(found, entry.file, "{entry:?}");
        assert_eq!(std::fs::read_to_string(&found).unwrap(), entry.name);
    }
    assert_eq!(
        listing.file_of(
            ReuseKind::Snippet,
            &ReuseKind::Snippet.entry_path(root.path(), "ldo")
        ),
        snippets.join("ldo.SNXSCH")
    );
}

/// #3756: a name no file carries keeps the path a new entry is written at.
#[test]
fn a_missing_entry_is_looked_for_at_its_entry_path() {
    let root = tempfile::tempdir().unwrap();
    let wanted = ReuseKind::Snippet.entry_path(root.path(), "none");
    let listing = ReuseListing::default();
    assert_eq!(listing.file_of(ReuseKind::Snippet, &wanted), wanted);
}

/// #3756: the candidates for an entry are its name with the kind's
/// extension in any case in its own folder, the exact spelling first;
/// other names, other extensions, other folders and a project template
/// give none.
#[test]
fn an_entry_candidate_has_its_name_in_any_extension_case_exact_first() {
    let folder = ReuseKind::Snippet.folder(Path::new("/p"));
    let entry = ReuseKind::Snippet.entry_path(Path::new("/p"), "ldo");
    let mut listed = [
        "ldo.SNXSCH",
        "amp.snxsch",
        "ldo.snxsch",
        "ldo.snxsht",
        "ldo",
        "LDO.snxsch",
        "ldo.SnxSch",
    ]
    .map(|name| folder.join(name))
    .to_vec();
    listed.push(ReuseKind::Snippet.entry_path(Path::new("/q"), "ldo"));
    assert_eq!(
        ReuseKind::Snippet.entry_candidates(&entry, listed.clone()),
        ["ldo.snxsch", "ldo.SNXSCH", "ldo.SnxSch"].map(|name| folder.join(name))
    );
    let project = ReuseKind::ProjectTemplate.entry_path(Path::new("/p"), "ldo");
    assert!(
        ReuseKind::ProjectTemplate
            .entry_candidates(&project, listed)
            .is_empty()
    );
}

/// #3756: a listing picks the exact spelling when it lists it, and only an
/// entry of the kind asked for: a sheet template `ldo.SNXSCH` is no
/// snippet's file.
#[test]
fn the_exact_spelling_wins_and_another_kind_is_no_entry() {
    let root = Path::new("/p");
    let entry = ReuseKind::Snippet.entry_path(root, "ldo");
    let folder = ReuseKind::Snippet.folder(root);
    let listed = |kind: ReuseKind, file: PathBuf| ReuseEntry {
        name: "ldo".to_string(),
        kind,
        scope: ReuseScope::Project,
        file,
    };
    let both = ReuseListing {
        entries: vec![
            listed(ReuseKind::Snippet, folder.join("ldo.SNXSCH")),
            listed(ReuseKind::Snippet, entry.clone()),
        ],
        unreadable: Vec::new(),
    };
    assert_eq!(both.file_of(ReuseKind::Snippet, &entry), entry);
    let other_kind = ReuseListing {
        entries: vec![listed(ReuseKind::SheetTemplate, folder.join("ldo.SNXSCH"))],
        unreadable: Vec::new(),
    };
    assert_eq!(other_kind.file_of(ReuseKind::Snippet, &entry), entry);
}

#[test]
fn a_missing_folder_lists_nothing() {
    let root = tempfile::tempdir().unwrap();
    let listing = list(
        &[(ReuseScope::Library, root.path().join("none"))],
        &[ReuseKind::Snippet, ReuseKind::SheetTemplate],
    );
    assert_eq!(listing, ReuseListing::default());
}

#[test]
fn a_project_template_names_its_one_project_file() {
    let dir = tempfile::tempdir().unwrap();
    assert!(project_template_file(dir.path()).is_err_and(|why| why.contains("no .snxprj")));
    std::fs::write(dir.path().join("power.snxprj"), "").unwrap();
    assert_eq!(
        project_template_file(dir.path()),
        Ok(dir.path().join("power.snxprj"))
    );
    std::fs::write(dir.path().join("other.snxprj"), "").unwrap();
    assert!(project_template_file(dir.path()).is_err_and(|why| why.contains("holds 2")));
}

/// #3510: frame templates are the `.snxsht` files of `templates/frames`,
/// apart from the circuit templates of `templates/sheets`.
#[test]
fn a_frame_template_is_a_snxsht_in_the_frames_folder() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(
        ReuseKind::FrameTemplate.entry_path(Path::new("root"), "acme"),
        PathBuf::from("root/templates/frames/acme.snxsht")
    );
    let frames = ReuseKind::FrameTemplate.folder(root.path());
    std::fs::create_dir_all(&frames).unwrap();
    std::fs::write(frames.join("acme.snxsht"), "").unwrap();
    std::fs::write(frames.join("circuit.snxsch"), "").unwrap();
    let sheets = ReuseKind::SheetTemplate.folder(root.path());
    std::fs::create_dir_all(&sheets).unwrap();
    std::fs::write(sheets.join("stray.snxsht"), "").unwrap();

    let roots = [(ReuseScope::Project, root.path().to_path_buf())];
    let listing = list(&roots, &[ReuseKind::FrameTemplate]);
    let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["acme"]);
    assert_eq!(ReuseKind::FrameTemplate.template_token(), None);
    let circuits = list(&roots, &[ReuseKind::SheetTemplate]);
    assert!(circuits.entries.is_empty(), "{:?}", circuits.entries);
}
