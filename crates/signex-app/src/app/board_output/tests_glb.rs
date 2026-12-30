//! `export_board_glb`: the board as binary glTF through the headless path.
//! The file's layout is the renderer's (`signex_renderer::board3d::tests::glb`);
//! these tests pin the command, its operands and what reaches the file.

use std::path::Path;

use serde_json::Value;
use signex_commands::capability::{Capability, capability_of};
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use signex_types::project::{VariantPart, VariantSettings};
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::tests::{app_with_board, app_with_pcb, board};
use crate::app::command::{CommandArgs, CommandContext, CommandOutcome, OperandError, is_enabled};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::app::{Message, Signex};
use crate::command::catalog::metadata_for;
use crate::keymap::AppCommandId;

fn command() -> AppCommandId {
    AppCommandId::new("export_board_glb").unwrap()
}

fn headless(app: &mut Signex, operands: &[&str]) -> (CommandOutcome, iced::Task<Message>) {
    let command = command();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args)
}

/// Export `board` to `file` headless with `extra` operands and settle the
/// run; the command's answer.
pub(super) fn export(app: &mut Signex, board: &Path, file: &Path, extra: &[&str]) -> Value {
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let mut operands = vec![document.as_str(), path.as_str()];
    operands.extend_from_slice(extra);
    let (outcome, task) = headless(app, &operands);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    settle(app, task);
    answer
}

/// Export `board` to `file` headless with `extra` operands and settle the
/// run; why the command was refused, in English.
fn refused(app: &mut Signex, board: &Path, file: &Path, extra: &[&str]) -> String {
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let mut operands = vec![document.as_str(), path.as_str()];
    operands.extend_from_slice(extra);
    let (outcome, task) = headless(app, &operands);
    settle(app, task);
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The JSON chunk of the binary glTF file at `path`, its header checked.
pub(super) fn glb_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).expect("the glTF file was written");
    let word = |at: usize| {
        let le: [u8; 4] = bytes[at..at + 4].try_into().expect("four bytes");
        u32::from_le_bytes(le) as usize
    };
    assert_eq!(&bytes[0..4], b"glTF", "the magic");
    assert_eq!(word(4), 2, "glTF 2.0");
    assert_eq!(word(8), bytes.len(), "the header's length is the file's");
    assert_eq!(&bytes[16..20], b"JSON", "the JSON chunk comes first");
    let json_len = word(12);
    serde_json::from_slice(&bytes[20..20 + json_len]).expect("the JSON chunk parses")
}

/// The one node named `name`.
pub(super) fn node<'a>(json: &'a Value, name: &str) -> &'a Value {
    let nodes = json["nodes"].as_array().expect("nodes");
    let named: Vec<&Value> = nodes.iter().filter(|n| n["name"] == name).collect();
    assert_eq!(named.len(), 1, "one node named {name}");
    named[0]
}

/// How many triangles the file's meshes hold.
fn triangles(json: &Value) -> u64 {
    let meshes = json["meshes"].as_array().expect("meshes");
    meshes
        .iter()
        .flat_map(|mesh| mesh["primitives"].as_array().expect("primitives"))
        .map(|primitive| {
            let at = primitive["indices"].as_u64().expect("indexed") as usize;
            json["accessors"][at]["count"].as_u64().expect("a count") / 3
        })
        .sum()
}

#[test]
fn the_cli_writes_the_board_glb() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.glb");
    let answer = export(&mut app, &board, &file, &[]);
    assert!(answer["document"].is_string(), "{answer}");
    assert_eq!(answer["path"], file.display().to_string());
    assert_eq!(
        answer["vias"], false,
        "the via drills are left out by default, as for STEP"
    );
    assert_eq!(answer["parts"], 4, "{answer}");
    assert_eq!(answer["warnings"], serde_json::json!([]), "{answer}");
    let json = glb_json(&file);
    let pcb = app.document_state.pcb_board(&board).expect("the board");
    assert_eq!(pcb.footprints.len(), 4, "the fixture's parts");
    for footprint in &pcb.footprints {
        let part = node(&json, &footprint.reference);
        assert_eq!(
            part["extras"]["footprint"],
            footprint.uuid.to_string(),
            "{}",
            footprint.reference
        );
        assert!(
            part.get("mesh").is_some(),
            "{} has a body",
            footprint.reference
        );
    }
    assert!(app.document_view.error_notice.is_none());
    assert!(
        app.ui_state.board_output.glb_export.is_none(),
        "the run ended"
    );
}

#[test]
fn the_cli_refuses_without_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let (app, board) = app_with_board(dir.path());
    let document = format!("document={}", board.display());
    // `path` is a required operand: the run is refused before the command.
    let parsed = CommandArgs::parse_operands(&command(), &[document.as_str()]);
    assert!(
        matches!(
            &parsed,
            Err(OperandError::Missing { command, operand })
                if command == "export_board_glb" && operand == "path"
        ),
        "{parsed:?}"
    );
    assert!(
        app.ui_state.board_output.glb_export.is_none(),
        "nothing started"
    );
}

#[test]
fn vias_false_leaves_the_via_drills_out() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let with = dir.path().join("with.glb");
    let without = dir.path().join("without.glb");
    let answer = export(&mut app, &board, &without, &["vias=false"]);
    assert_eq!(answer["vias"], false);
    export(&mut app, &board, &with, &["vias=true"]);
    let (with, without) = (glb_json(&with), glb_json(&without));
    assert!(
        triangles(&without) < triangles(&with),
        "the via's drill and wall are left out: {} against {}",
        triangles(&without),
        triangles(&with)
    );
}

/// The project's stored active variant, Lite, leaves R1 out: its node is
/// written with `extras.fitted = false` and no body; the other parts keep
/// theirs.
#[test]
fn a_not_fitted_part_is_written_without_a_body() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    data.variant_settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            fitted: Some(false),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
    let file = dir.path().join("lite.glb");
    export(&mut app, &board, &file, &[]);
    let json = glb_json(&file);
    let r1 = node(&json, "R1");
    assert_eq!(r1["extras"]["fitted"], false, "{r1}");
    assert!(r1.get("mesh").is_none(), "no body: {r1}");
    let r2 = node(&json, "R2");
    assert!(r2.get("mesh").is_some(), "R2 is fitted: {r2}");
}

fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// The project's root sheet `root.snxsch`, on disk and not open, places
/// `child.snxsch`, whose R1 the variant Lite leaves out (`Fitted@Lite`);
/// Lite is the project's stored active variant and no setting names R1.
fn lite_leaves_out_r1_on_a_closed_sheet(app: &mut Signex, dir: &Path) {
    write_sheet(
        &dir.join("root.snxsch"),
        sheet_with_net("X1", "N", &["child.snxsch"]),
    );
    let mut child = sheet_with_net("R1", "N", &[]);
    child.symbols[0]
        .fields
        .insert("Fitted@Lite".to_string(), "no".to_string());
    write_sheet(&dir.join("child.snxsch"), child);
    let data = &mut app.document_state.projects[0].data;
    data.schematic_root = Some("root.snxsch".to_string());
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
}

/// The export reads the closed sheets itself: R1, left out on a child
/// sheet nobody opened, is written with no body, the rest keep theirs.
#[test]
fn a_closed_sheet_part_left_out_is_written_without_a_body() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    lite_leaves_out_r1_on_a_closed_sheet(&mut app, dir.path());
    let file = dir.path().join("closed.glb");
    export(&mut app, &board, &file, &[]);
    let json = glb_json(&file);
    let r1 = node(&json, "R1");
    assert_eq!(r1["extras"]["fitted"], false, "{r1}");
    assert!(r1.get("mesh").is_none(), "no body: {r1}");
    let r2 = node(&json, "R2");
    assert!(r2.get("mesh").is_some(), "R2 is fitted: {r2}");
    assert!(app.document_view.error_notice.is_none());
}

/// "Cross out not-fitted parts" is a display preference: the file follows
/// the variant with it off too.
#[test]
fn the_fit_does_not_follow_the_cross_out_preference() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    lite_leaves_out_r1_on_a_closed_sheet(&mut app, dir.path());
    app.document_state.settings.cross_out_not_fitted = false;
    let file = dir.path().join("preference-off.glb");
    export(&mut app, &board, &file, &[]);
    let json = glb_json(&file);
    let r1 = node(&json, "R1");
    assert_eq!(r1["extras"]["fitted"], false, "{r1}");
    assert!(r1.get("mesh").is_none(), "no body: {r1}");
}

/// The root sheet the project names is not on disk: which parts are fitted
/// is unknown, so nothing is written and the read's reason is reported.
#[test]
fn a_failed_sheet_read_refuses_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    app.document_state.projects[0].data.schematic_root = Some("missing.snxsch".to_string());
    let file = dir.path().join("unread.glb");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(reason.contains("missing.snxsch"), "the command: {reason}");
    assert!(!file.exists(), "nothing written");
    assert!(
        app.ui_state.board_output.glb_export.is_none(),
        "the run ended"
    );
    let notice = app.document_view.error_notice.as_ref().expect("refused");
    let text = notice.detail.render_en_us();
    assert!(text.contains("missing.snxsch"), "the read's reason: {text}");
}

#[test]
fn the_command_takes_the_export_capability_and_a_board() {
    let meta = metadata_for(&command()).expect("in the catalog");
    assert_eq!(capability_of(meta), Some(Capability::Export));
    assert!(!meta.flags.gui_only && !meta.flags.mutates_doc);
    let operands: Vec<(&str, bool)> = meta.operands.iter().map(|o| (o.name, o.required)).collect();
    assert_eq!(
        operands,
        [
            ("document", true),
            ("path", true),
            ("overwrite", false),
            ("vias", false)
        ]
    );
    assert!(
        !is_enabled(&command(), &CommandContext::default()),
        "no board"
    );
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_board(dir.path());
    assert!(is_enabled(&command(), &app.command_context(None)));
}

/// `path` naming the board's own file is refused by the export rule, and
/// the board file is left as it was.
#[test]
fn a_design_file_target_is_refused_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    std::fs::write(&board, b"the board").expect("a board file");
    let reason = refused(&mut app, &board, &board, &[]);
    assert!(!reason.is_empty());
    assert_eq!(std::fs::read(&board).unwrap(), b"the board", "kept");
    assert!(
        app.ui_state.board_output.glb_export.is_none(),
        "nothing started"
    );
    let reason = refused(&mut app, &board, &board, &["overwrite=true"]);
    assert!(!reason.is_empty(), "overwrite does not reach a design file");
    assert_eq!(std::fs::read(&board).unwrap(), b"the board", "kept");
}

#[test]
fn a_target_of_another_extension_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.stl");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(!reason.is_empty());
    assert!(!file.exists(), "nothing written");
}

/// A file already at `path` is kept without `overwrite=true`: the command
/// is refused once the write found it there.
#[test]
fn an_existing_file_is_kept_without_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.glb");
    std::fs::write(&file, b"old").expect("an old file");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(!reason.is_empty());
    assert_eq!(std::fs::read(&file).unwrap(), b"old", "kept");
    assert!(
        app.ui_state.board_output.glb_export.is_none(),
        "the run ended"
    );
}

#[test]
fn overwrite_true_replaces_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("board.glb");
    std::fs::write(&file, b"old").expect("an old file");
    let answer = export(&mut app, &board, &file, &["overwrite=true"]);
    assert_eq!(answer["path"], file.display().to_string());
    let json = glb_json(&file);
    node(&json, "R1");
}

/// The root sheet places `child.snxsch`; `child` is what is on disk under
/// that name (`None`: nothing).
fn root_with_child(app: &mut Signex, dir: &Path, child: Option<&[u8]>) {
    write_sheet(
        &dir.join("root.snxsch"),
        sheet_with_net("X1", "N", &["child.snxsch"]),
    );
    if let Some(bytes) = child {
        std::fs::write(dir.join("child.snxsch"), bytes).expect("write the child");
    }
    app.document_state.projects[0].data.schematic_root = Some("root.snxsch".to_string());
}

/// A child sheet that cannot be read would leave its parts counted as
/// fitted: the export is refused, naming the sheet, and nothing is written.
#[test]
fn a_broken_child_sheet_refuses_the_export_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    // Not UTF-8, so no sheet reader takes it.
    root_with_child(&mut app, dir.path(), Some(&[0xff, 0xfe, 0x00]));
    let file = dir.path().join("broken.glb");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(reason.contains("child.snxsch"), "{reason}");
    assert!(!file.exists(), "nothing written");
    let notice = app.document_view.error_notice.as_ref().expect("reported");
    assert!(notice.detail.render_en_us().contains("child.snxsch"));
}

#[test]
fn a_missing_child_sheet_refuses_the_export_naming_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    root_with_child(&mut app, dir.path(), None);
    let file = dir.path().join("missing.glb");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(reason.contains("child.snxsch"), "{reason}");
    assert!(reason.contains("is not there"), "{reason}");
    assert!(!file.exists(), "nothing written");
}

/// A sheet held open through a link out of the project is taken as held by
/// a person's export, but not by a confined run: that walk reads it from
/// disk, where the link leads out, and the export is refused naming it.
#[cfg(unix)]
#[test]
fn a_confined_export_refuses_an_open_sheet_linked_out_of_the_project() {
    use crate::app::handlers::menu::export::tests::open_with;

    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    root_with_child(&mut app, dir.path(), None);
    let target = outside.path().join("child.snxsch");
    write_sheet(&target, sheet_with_net("R9", "N", &[]));
    let child = dir.path().join("child.snxsch");
    std::os::unix::fs::symlink(&target, &child).unwrap();
    open_with(
        &mut app.document_state,
        &child,
        sheet_with_net("R9", "N", &[]),
    );

    let file = dir.path().join("person.glb");
    export(&mut app, &board, &file, &[]);
    glb_json(&file);

    app.configure_headless(Default::default());
    let file = dir.path().join("confined.glb");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(reason.contains("child.snxsch"), "{reason}");
    assert!(reason.contains("outside the project folder"), "{reason}");
    assert!(!file.exists(), "nothing written");
}

/// The fixture board with its footprint `reference` changed by `edit`.
fn board_with(reference: &str, edit: impl FnOnce(&mut signex_types::pcb::Footprint)) -> PcbBoard {
    let mut pcb = board();
    let footprint = (pcb.footprints.iter_mut())
        .find(|f| f.reference == reference)
        .expect("the fixture part");
    edit(footprint);
    pcb
}

/// A height that is finite on the board but too large for the file's
/// single precision refuses the export with the part it is on; no
/// infinity reaches a file.
#[test]
fn a_coordinate_too_large_for_the_file_refuses_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let pcb = board_with("R1", |f| f.component.height_mm = 1.0e300);
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let file = dir.path().join("huge.glb");
    let reason = refused(&mut app, &board, &file, &[]);
    assert!(reason.contains("not a finite number"), "{reason}");
    assert!(reason.contains("R1"), "{reason}");
    assert!(!file.exists(), "nothing written");
}

/// The answer carries the export's warnings: a via drill left out, and a
/// part whose library model could not be read (its plain body is written).
#[test]
fn the_answer_warns_of_dropped_holes_and_unread_models() {
    let dir = tempfile::tempdir().unwrap();
    let mut pcb = board_with("R1", |f| {
        f.library_ref = Some(FootprintSourceRef {
            library: Uuid::from_u128(77),
            footprint: Uuid::from_u128(78),
            version: "1".into(),
        });
    });
    let mut stacked = pcb.vias[0].clone();
    stacked.uuid = Uuid::now_v7();
    pcb.vias.push(stacked);
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let file = dir.path().join("warned.glb");
    let answer = export(&mut app, &board, &file, &["vias=true"]);
    let warnings: Vec<&str> = answer["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        warnings.iter().any(|w| w.contains("1 hole(s) left out")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.contains("could not be read")),
        "{warnings:?}"
    );
    let json = glb_json(&file);
    assert!(node(&json, "R1").get("mesh").is_some(), "its plain body");
}

/// A footprint whose placement cannot be read has no part: the file is
/// written without its node and the answer says so.
#[test]
fn a_part_whose_placement_cannot_be_read_is_left_out_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let pcb = board_with("R1", |f| {
        f.rotation = f64::NAN;
        f.pads.clear();
    });
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let file = dir.path().join("unplaced.glb");
    let answer = export(&mut app, &board, &file, &[]);
    assert_eq!(answer["parts"], 3, "{answer}");
    let warned = answer["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .any(|w| w.contains("R1 is left out"));
    assert!(warned, "{answer}");
    let json = glb_json(&file);
    let nodes = json["nodes"].as_array().expect("nodes");
    assert!(!nodes.iter().any(|n| n["name"] == "R1"), "no R1 node");
    node(&json, "R2");
}

#[test]
fn warnings_name_holes_pockets_models_and_parts_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_board(dir.path());
    let built = super::BoardGlbBuilt {
        bytes: Vec::new(),
        parts: 0,
        dropped_holes: 2,
        pockets_left_out: 1,
        unread_models: vec![("lib:fp@1".to_owned(), "not found".to_owned())],
        unread_model_parts: vec!["R4, R5".to_owned()],
        left_out: vec!["U7".to_owned()],
        missing_copper: Vec::new(),
        outline_from_copper: false,
        stale_stock_lands: Vec::new(),
        warnings: Vec::new(),
    };
    let warnings = super::glb::glb_warnings(&app.ui_state.i18n, &built);
    assert_eq!(warnings.len(), 4, "{warnings:?}");
    assert!(warnings[0].contains("2 hole(s)"), "{warnings:?}");
    assert!(warnings[2].contains("lib:fp@1") && warnings[2].contains("not found"));
    assert!(warnings[3].contains("U7 is left out"), "{warnings:?}");
    let in_file = super::glb::glb_file_warnings(&app.ui_state.i18n, &built);
    assert_eq!(in_file.len(), 4, "{in_file:?}");
    assert_eq!(
        in_file[2],
        "glTF export: the model of R4, R5 could not be read; its plain body is used"
    );
    for (n, line) in in_file.iter().enumerate().filter(|(n, _)| *n != 2) {
        assert_eq!(*line, warnings[n], "the other lines are the answer's");
    }
}

/// #4272: the board 3D scene holds the copper the top copper Gerber holds
/// for an uneven self-crossing solid zone with a track across it. The
/// bowtie's edges cross at (35.75, 19.75): a small left lobe and a large
/// right one, which wind opposite ways. (33, 19), on the track in the small
/// lobe, is the probe the scene lacked before the fix.
#[test]
fn the_scene_and_the_copper_gerber_agree_on_a_self_crossing_solid_zone() {
    use std::collections::HashMap;

    use signex_gerber::{ObjectKind, Polarity, read_gerber};
    use signex_output::fab::{FabExtras, FabFrame, FabOptions, generate};
    use signex_renderer::board3d::{Board3dInput, build_board_scene};
    use signex_renderer::pcb::PcbLayerView;
    use signex_types::pcb::Point;

    let mut pcb = board();
    let bowtie = [(32.0, 16.0), (42.0, 26.0), (42.0, 16.0), (32.0, 22.0)];
    pcb.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(0x4272).to_string(),
            "net": 1,
            "net_name": "VCC",
            "layer": "TopCopper",
            "fill_type": "solid",
            "outline": bowtie.map(|(x, y)| serde_json::json!({"x": x, "y": y})),
        }))
        .expect("a zone"),
    ];
    pcb.segments.push(
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(0x4273).to_string(),
            "start": {"x": 32.5, "y": 19.0}, "end": {"x": 41.0, "y": 19.0},
            "width": 0.5, "layer": "TopCopper", "net": 1
        }))
        .expect("a track"),
    );
    // The fab side: the top copper image as the board house reads it.
    let set = generate(&pcb, &FabExtras::of_board(&pcb), &FabOptions::all("fab"))
        .expect("the fab outputs");
    let text = (set.files.iter())
        .find(|f| f.name == "fab-copper-l1-top.gbr")
        .map(|f| f.contents.as_str())
        .expect("the top copper image");
    let image = read_gerber("fab-copper-l1-top.gbr", text);
    let frame = FabFrame::of(&pcb);
    let in_gerber = |x: f64, y: f64| {
        let at = frame.of_mm(Point::new(x, y), "probe").expect("a point");
        // The last object over a point decides: dark is copper, clear not.
        (image.objects.iter()).fold(false, |copper, object| {
            let covers = match &object.kind {
                ObjectKind::Region { outline } => {
                    pcb_geom::Polygon::new(outline.clone(), Vec::new()).contains_point(at)
                }
                _ => object.shapes.iter().any(|shape| shape.contains(at, 0)),
            };
            match covers {
                true => object.polarity == Polarity::Dark,
                false => copper,
            }
        })
    };
    // The 3D side: a ray down on the top copper and its finish.
    let view = PcbLayerView::default();
    let scene = build_board_scene(&Board3dInput {
        board: &pcb,
        view: &view,
        models: &HashMap::new(),
        colors: crate::pcb_canvas::layer_style::board_3d_colors(),
        include_vias: false,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
    });
    let in_scene = |x: f64, y: f64| {
        let origin = [x as f32, -y as f32, scene.thickness_mm + 1.0];
        (scene.layer_ranges.iter())
            .filter(|(name, _)| ["Top/Copper", "Top/Finish"].contains(&name.as_str()))
            .any(|(_, range)| {
                (scene.scene)
                    .ray_hit(range.clone(), origin, [0.0, 0.0, -1.0])
                    .is_some()
            })
    };
    for (x, y) in [(33.0, 19.0), (40.0, 19.0), (33.2, 18.0), (40.0, 22.0)] {
        assert!(in_gerber(x, y), "the Gerber has copper at ({x}, {y})");
        assert!(in_scene(x, y), "the scene has copper at ({x}, {y})");
    }
    // Outside the bowtie neither has copper.
    assert!(!in_gerber(37.0, 25.0) && !in_scene(37.0, 25.0));
}

/// #4272: a part still on an old mirrored stock land (#4244) is warned of
/// in the glTF export as the fabrication outputs note it, in the same
/// words, in the answer and in the file.
#[test]
fn a_part_on_an_old_mirrored_stock_land_is_warned_of_as_fab_notes_it() {
    use signex_types::pcb::Point;
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_board(dir.path());
    let mut q1 = board().footprints[0].clone();
    q1.reference = "Q1".into();
    q1.footprint_id = "SOT-23".into();
    let pad = q1.pads[0].clone();
    q1.pads = [(1, -0.95, -1.0), (2, 0.95, -1.0), (3, 0.0, 1.0)]
        .map(|(n, x, y): (u128, f64, f64)| signex_types::pcb::Pad {
            number: n.to_string(),
            position: Point::new(x, y),
            uuid: Uuid::from_u128(0x4272_0000 + n),
            ..pad.clone()
        })
        .to_vec();
    let mut stale = board();
    stale.footprints = vec![q1];
    let notes = signex_output::fab::stale_stock_land_notes(&stale);
    assert_eq!(notes.len(), 1, "Q1 is the old SOT-23 land");
    let fab_words = signex_output::fab::note_message(&notes[0])
        .to_translatable()
        .render(&*app.ui_state.i18n);
    let built = super::BoardGlbBuilt {
        bytes: Vec::new(),
        parts: 0,
        dropped_holes: 0,
        pockets_left_out: 0,
        unread_models: Vec::new(),
        unread_model_parts: Vec::new(),
        left_out: Vec::new(),
        missing_copper: Vec::new(),
        outline_from_copper: false,
        stale_stock_lands: notes,
        warnings: Vec::new(),
    };
    let warnings = super::glb::glb_warnings(&app.ui_state.i18n, &built);
    assert_eq!(warnings, std::slice::from_ref(&fab_words));
    assert!(fab_words.contains("Q1") && fab_words.contains("SOT-23"));
    let in_file = super::glb::glb_file_warnings(&app.ui_state.i18n, &built);
    assert_eq!(in_file, [fab_words]);
}

/// How tall the part `name` is in the file: its mesh's extent along the
/// file's up axis (Y), in metres.
fn part_height(json: &Value, name: &str) -> f64 {
    let mesh = node(json, name)["mesh"].as_u64().expect("a mesh") as usize;
    let primitives = json["meshes"][mesh]["primitives"]
        .as_array()
        .expect("primitives");
    let (lo, hi) =
        primitives
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), primitive| {
                let at = primitive["attributes"]["POSITION"]
                    .as_u64()
                    .expect("positions") as usize;
                let accessor = &json["accessors"][at];
                let min = accessor["min"][1].as_f64().expect("a min");
                let max = accessor["max"][1].as_f64().expect("a max");
                (lo.min(min), hi.max(max))
            });
    hi - lo
}

/// The answer's warnings.
pub(super) fn warnings_of(answer: &Value) -> Vec<String> {
    answer["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(|w| w.as_str().map(str::to_string))
        .collect()
}

/// A library model that was read is what the file holds for its part: R1's
/// model, one flat triangle, is written in place of its plain body.
#[test]
fn a_library_model_that_was_read_is_written_to_the_file() {
    use signex_library::{Footprint, FootprintFile};

    use crate::app::command::queries::check_drc_libraries_tests::open_library;
    use crate::app::handlers::board_3d_model_tests::{TRIANGLE_STEP, library_with};

    let dir = tempfile::tempdir().unwrap();
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(&libs).unwrap();
    let mut footprint = FootprintFile::from_footprint(Footprint::empty("TRI"));
    let uuid = footprint.footprints[0].uuid;
    footprint.attach_step_model(uuid, "tri.step", TRIANGLE_STEP.as_bytes());
    let (library, source) = library_with(&libs, &footprint);
    let pcb = board_with("R1", |f| f.library_ref = Some(source.clone()));
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    open_library(&mut app, library, &source);
    let file = dir.path().join("model.glb");
    let answer = export(&mut app, &board, &file, &[]);
    assert_eq!(warnings_of(&answer), Vec::<String>::new(), "{answer}");
    let json = glb_json(&file);
    assert_eq!(part_height(&json, "R1"), 0.0, "R1 is the flat model");
    assert!(part_height(&json, "R2") > 0.0, "R2 keeps its plain body");
    assert_eq!(node(&json, "R1")["extras"]["shape"], "model");
    assert_eq!(node(&json, "R2")["extras"]["shape"], "placeholder");
}

/// A confined run reads an open library's files only inside its own folder:
/// a model file that links out of it is not read, its content does not
/// reach the file (the part keeps its plain body) and the answer names it.
/// A person's export reads the same model.
#[cfg(unix)]
#[test]
fn a_confined_export_does_not_write_a_model_a_library_links_out_of_its_folder() {
    use crate::app::command::queries::check_drc_libraries_tests::{
        library_with_a_linked_out_model, open_library,
    };

    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(&libs).unwrap();
    let (library, source) = library_with_a_linked_out_model(&libs, outside.path());
    let pcb = board_with("R1", |f| f.library_ref = Some(source.clone()));
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    open_library(&mut app, library, &source);

    let file = dir.path().join("person.glb");
    let answer = export(&mut app, &board, &file, &[]);
    assert_eq!(warnings_of(&answer), Vec::<String>::new(), "{answer}");
    assert_eq!(part_height(&glb_json(&file), "R1"), 0.0, "the linked model");

    app.configure_headless(Default::default());
    let file = dir.path().join("confined.glb");
    let answer = export(&mut app, &board, &file, &[]);
    let named = warnings_of(&answer)
        .iter()
        .any(|w| w.contains(".step") && w.contains("it is not read"));
    assert!(named, "{answer}");
    assert!(
        part_height(&glb_json(&file), "R1") > 0.0,
        "R1 is its plain body, not the linked model"
    );
}

/// Each key an artifact sink wrote, with its bytes, shared with the test.
type SinkWrites = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

/// The writes an artifact sink was asked for, each key with its bytes;
/// every call goes on to the native sink.
struct RecordingSink {
    inner: signex_io_native::NativeArtifactSink,
    written: SinkWrites,
}

impl signex_io::ArtifactSink for RecordingSink {
    fn write(
        &self,
        scope: &signex_io::EffectScope,
        write: signex_io::ArtifactWrite,
        reply: signex_io::Reply<signex_io::ArtifactOutcome>,
    ) {
        let seen = (write.key.to_string(), write.bytes.clone());
        self.written.lock().expect("the record").push(seen);
        self.inner.write(scope, write, reply);
    }

    fn write_picked(
        &self,
        scope: &signex_io::EffectScope,
        write: signex_io::PickedFileWrite,
        reply: signex_io::Reply<signex_io::ArtifactOutcome>,
    ) {
        self.inner.write_picked(scope, write, reply);
    }

    fn write_picked_folder(
        &self,
        scope: &signex_io::EffectScope,
        write: signex_io::PickedFolderWrite,
        reply: signex_io::Reply<signex_io::PickedFolderOutcome>,
    ) {
        self.inner.write_picked_folder(scope, write, reply);
    }

    fn write_folder_by_path(
        &self,
        scope: &signex_io::EffectScope,
        write: signex_io::PickedFolderWrite,
        reply: signex_io::Reply<signex_io::PickedFolderOutcome>,
    ) {
        self.inner.write_folder_by_path(scope, write, reply);
    }

    fn make_folder(
        &self,
        scope: &signex_io::EffectScope,
        folder: signex_io::StoreKey,
        reply: signex_io::Reply<signex_io::ArtifactOutcome>,
    ) {
        self.inner.make_folder(scope, folder, reply);
    }

    fn probe(
        &self,
        scope: &signex_io::EffectScope,
        key: signex_io::StoreKey,
        reply: signex_io::Reply<signex_io::ProbeOutcome>,
    ) {
        self.inner.probe(scope, key, reply);
    }
}

/// #4265: `export_board_glb` into its open project writes through the
/// installed `ArtifactSink`: one write of the file's key, holding exactly the
/// file's bytes, and the answer the native write gives.
#[test]
fn the_glb_file_is_written_through_the_installed_sink() {
    use std::sync::{Arc, Mutex};

    use signex_io_native::{
        NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink,
        NativeRoots, ScopedFs,
    };

    let dir = tempfile::tempdir().unwrap();
    let held = Arc::new(ScopedFs::default());
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = RecordingSink {
        inner: NativeArtifactSink::new(Arc::clone(&held)),
        written: Arc::clone(&written),
    };
    let ports = crate::configure::PortSet::default()
        .with_document_store(Box::new(NativeDocumentStore::new(Arc::clone(&held))))
        .with_artifact_sink(Box::new(sink))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(NativeJournalReader::new(Arc::clone(&held))))
        .with_personal_store(Box::new(signex_io_memory::MemoryPersonalStore::new()))
        .with_recovery_store(crate::configure::native::persons_recovery_store())
        .with_store_roots(Box::new(NativeRoots::new(held)));
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    app.ui_state.first_run_tour_open = false;
    app.configure_ports(ports)
        .expect("the set has every required port");
    let (project, folder) = {
        let project = &app.document_state.projects[0];
        (project.id, project.dir().to_path_buf())
    };
    let bind = app.bind_project_root(project, &folder);
    settle(&mut app, bind);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());

    let file = dir.path().join("board.glb");
    let answer = export(&mut app, &path, &file, &[]);
    assert_eq!(answer["parts"], 4, "{answer}");
    assert_eq!(answer["warnings"], serde_json::json!([]), "{answer}");

    let written = written.lock().expect("the record");
    assert_eq!(written.len(), 1, "one write through the sink: {written:?}");
    let (key, bytes) = &written[0];
    assert!(key.ends_with("board.glb"), "the file's key: {key}");
    let on_disk = std::fs::read(&file).expect("the file was written");
    assert_eq!(bytes, &on_disk, "the sink took exactly the file's bytes");
    glb_json(&file);
}
