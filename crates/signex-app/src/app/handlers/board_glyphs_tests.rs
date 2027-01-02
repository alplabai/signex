//! #4383: board strings in a project font get their glyphs at the end of
//! update, from the faces the project's font read kept; a family the
//! project does not carry draws in the stroke font and is said once. The
//! face is one the app already ships; no font is added for the tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::GlyphMiss;
use uuid::Uuid;

use crate::app::agent::tests::app_at_work;
use crate::app::{Message, Signex};
use crate::test_scope::OwnLines;

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");
const TEXT: u128 = 0x40;

/// Roboto's file as Add font file names it.
fn font_file() -> String {
    format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(ROBOTO)
    )
}

fn board(family: &str) -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(json!({"uuid": Uuid::from_u128(1)})).expect("a board");
    let mut text = BoardText {
        uuid: Uuid::from_u128(TEXT),
        text: "AB".into(),
        position: Point::new(0.0, 0.0),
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
    board
}

/// The fixture project with `family` on a board string, open in its tab
/// as the board `stem`.
fn app_with_text(family: &str, stem: &str) -> (Signex, PathBuf) {
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let file = format!("{stem}.snxpcb");
    let path = dir.join(&file);
    app.document_state.projects[0].data.pcb_file = Some(file);
    app.open_pcb_tab(path.clone(), "board".into(), board(family));
    (app, path)
}

/// The project lists Roboto's file under `family` and its font read kept
/// the file's faces.
fn carry_font(app: &mut Signex, family: &str) {
    let list = json!([{
        "family": family,
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(list));
    let dir = project.dir().to_path_buf();
    let faces = vec![(
        font_file(),
        pcb_geom::project_faces(&font_file(), Arc::new(ROBOTO.to_vec())),
    )];
    let read = crate::app::core::board_faces::ListedRead::Verified;
    let listing = [(font_file(), (vec![pcb_geom::listed_family(family)], read))];
    (app.document_state).keep_board_faces(&dir, &faces, listing.into_iter().collect());
}

/// `message` without the isolation marks Messages puts round a placeable
/// such as the family, so a line reads as it is shown.
fn plain(message: &str) -> String {
    message.replace(['\u{2068}', '\u{2069}'], "")
}

fn glyphs_drawn(app: &Signex, path: &Path) -> bool {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.texts[0].glyphs().is_some()
}

fn miss(app: &Signex, path: &Path) -> Option<GlyphMiss> {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.texts[0].glyph_miss().cloned()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("open")
        .revision()
}

fn lines_naming(caught: &OwnLines, family: &str) -> usize {
    (caught.messages().iter())
        .filter(|line| line.contains(family) && line.contains("stroke font"))
        .count()
}

#[test]
fn probe_the_answered_revision_still_holds_for_the_next_request() {
    use crate::app::command::{
        AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface,
    };
    let (mut app, path) = app_with_text("Roboto", "probe-revision");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    let mut send = |field: &str, value: &str, at: Option<u64>| {
        let id = crate::keymap::AppCommandId::new("set_board_string").expect("an id");
        let operands = [
            format!("document={}", path.display()),
            format!("id={}", Uuid::from_u128(TEXT)),
            format!("field={field}"),
            format!("value={value}"),
        ];
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
        let request = CommandRequest::new(id, args).with_if_revision(at);
        let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request).0
    };
    let RequestOutcome::Answered { data, .. } = send("bold", "true", None) else {
        panic!("the first edit answers");
    };
    let at = data["revision"].as_u64().expect("a revision");
    let second = send("italic", "true", Some(at));
    assert!(
        matches!(second, RequestOutcome::Answered { .. }),
        "answered {at}, then: {second:?}"
    );
}

#[test]
fn probe_a_renamed_project_folder_keeps_its_board_glyphs() {
    let (mut app, path) = app_with_text("Roboto", "probe-rename");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path), "control: drawn before");
    let project = &app.document_state.projects[0];
    let old_dir = project.dir().to_path_buf();
    let new_dir = old_dir.with_file_name("probe-renamed");
    let job = crate::app::ProjectRenameJob {
        project_id: project.id,
        old_dir: old_dir.clone(),
        new_dir: new_dir.clone(),
        old_stem: "old".into(),
        new_stem: "new".into(),
        recent_key: old_dir.join("old.snxprj"),
    };
    app.rekey_project_folder(0, &job);
    let _task = app.update(Message::noop());
    let moved = new_dir.join(path.file_name().expect("a name"));
    assert!(glyphs_drawn(&app, &moved), "{:?}", miss(&app, &moved));
}

#[test]
fn a_string_in_a_project_font_is_drawn_at_the_end_of_update_without_dirt() {
    let (mut app, path) = app_with_text("Roboto", "fill");
    carry_font(&mut app, "Roboto");
    let before = revision(&app, &path);

    let _task = app.update(Message::noop());

    assert!(glyphs_drawn(&app, &path));
    assert!(
        revision(&app, &path) > before,
        "the board's copper is worked out again"
    );
    let engine = app.document_state.board_engine(&path).unwrap();
    assert!(engine.is_at_save_point(), "glyphs are never an edit");
    assert_eq!(engine.undo_len(), 0);
}

#[test]
fn an_update_that_changed_nothing_draws_nothing_again() {
    let (mut app, path) = app_with_text("Roboto", "once");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    let after = revision(&app, &path);

    let _task = app.update(Message::noop());

    assert_eq!(revision(&app, &path), after);
}

/// Review #4383 round 2, R5: a string whose ink the geometry refuses (an
/// inverted margin out of bounds, read from a file) draws nothing, so
/// Messages says why, once.
#[test]
fn a_string_whose_ink_is_refused_is_said_once_in_messages() {
    // Glyphs are worked out at the end of `update`, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("refused.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("refused.snxpcb".into());
    let mut board = board("unused");
    let text = &mut board.texts[0];
    text.face.font = None;
    text.face.inverted = true;
    text.face.inverted_margin = Some(500.0);
    app.open_pcb_tab(path, "board".into(), board);

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    let id = Uuid::from_u128(TEXT).to_string();
    let lines = (caught.messages().iter())
        .filter(|line| {
            line.contains(&id) && line.contains("is not drawn") && line.contains("inverted margin")
        })
        .count();
    assert_eq!(lines, 1);
}

/// Review #4383 round 4, U2: a string placed where its line reaches past
/// the coordinate range is said in Messages, not left to draw nothing.
#[test]
fn a_string_reaching_past_the_range_is_said_in_messages() {
    // Glyphs are worked out at the end of `update`, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("far.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("far.snxpcb".into());
    let mut board = board("unused");
    let text = &mut board.texts[0];
    text.face.font = None;
    text.position.x = 999_999.0;
    app.open_pcb_tab(path, "board".into(), board);

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    let id = Uuid::from_u128(TEXT).to_string();
    let lines = (caught.messages().iter())
        .filter(|line| line.contains(&id) && line.contains("coordinate range"))
        .count();
    assert_eq!(lines, 1);
}

/// A footprint's designator whose line reaches past the coordinate range
/// is said in Messages under the footprint's designator, once.
#[test]
fn a_designator_reaching_past_the_range_is_said_in_messages() {
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("far_part.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("far_part.snxpcb".into());
    let mut board = board("unused");
    board.texts.clear();
    board.footprints.push(far_footprint());
    app.open_pcb_tab(path, "board".into(), board);

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    // A Messages line isolates each argument in bidi marks (U+2068,
    // U+2069); the words are matched without them.
    let lines = (caught.messages().iter())
        .map(|message| message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|message| {
            message.contains("Footprint text U7 designator") && message.contains("coordinate range")
        })
        .count();
    assert_eq!(lines, 1);
}

/// A footprint `U7` placed 999.999 m from the origin, with its designator.
fn far_footprint() -> signex_types::pcb::Footprint {
    signex_types::pcb::Footprint {
        uuid: Uuid::from_u128(0x47),
        reference: "U7".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(999_999.0, 0.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        properties: vec![signex_types::property::PcbProperty {
            key: "Reference".into(),
            value: "U7".into(),
            layer: Some("TopSilkscreen".into()),
            ..Default::default()
        }],
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

#[test]
fn a_family_the_project_does_not_carry_draws_in_the_stroke_font_said_once() {
    // Glyphs are worked out at the end of `update`, on this thread.
    let caught = OwnLines::begin();
    let (mut app, path) = app_with_text("GlyphAbsentSans", "absent");

    let _task = app.update(Message::noop());
    let _task = app.sync_board_glyphs();
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
    assert_eq!(lines_naming(&caught, "GlyphAbsentSans"), 1);
}

/// A character the font lacks: the string is stroke text, and Messages
/// and the fab outputs' note both name the character.
#[test]
fn a_character_the_font_lacks_is_named_in_messages_and_the_fab_note() {
    use signex_i18n::RenderTranslatable;

    // Glyphs are worked out at the end of `update`, on this thread.
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("lacks.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("lacks.snxpcb".into());
    let mut board = board("Roboto");
    board.texts[0].text = "A\u{4E2D}".into();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    carry_font(&mut app, "Roboto");

    let _task = app.update(Message::noop());
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    let lines = (caught.messages().iter())
        .filter(|line| line.contains("U+4E2D") && line.contains("lacks"))
        .count();
    assert_eq!(lines, 1);
    let board = app.document_state.pcb_board(&path).expect("the board");
    let notes = signex_output::fab::stroke_font_text_notes(board);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let note = signex_output::fab::note_message(&notes[0])
        .to_translatable()
        .render_en_us();
    assert!(note.contains("U+4E2D") && note.contains("lacks"), "{note}");
}

#[test]
fn a_project_font_read_not_landed_yet_is_waited_for_quietly() {
    // Glyphs are worked out at the end of `update`, on this thread.
    let caught = OwnLines::begin();
    let (mut app, path) = app_with_text("Roboto", "late");
    let list = json!([{
        "family": "Roboto",
        "files": [{"path": font_file(), "embedding": "installable"}]
    }]);
    (app.document_state.projects[0].data).restore_project_fonts_raw(Some(list));

    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::FontsLoading));
    assert_eq!(
        lines_naming(&caught, "Board texts in Roboto"),
        0,
        "not missing: owed"
    );
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));
}

/// Review #4383 item 3: a file listed under a name it does not register
/// itself is not drawn from, whatever the list says.
#[test]
fn a_file_listed_under_a_name_it_does_not_register_is_not_drawn_from() {
    let (mut app, path) = app_with_text("GlyphRenamedSans", "renamed");
    carry_font(&mut app, "GlyphRenamedSans");

    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
}

/// Review #4383 item 2: a font that leaves the project while the board is
/// open takes its glyphs with it on the next pass.
#[test]
fn a_font_removed_while_the_board_is_open_draws_in_the_stroke_font() {
    let (mut app, path) = app_with_text("Roboto", "removed");
    carry_font(&mut app, "Roboto");
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));

    // The project's font list no longer has the file: the next read lands
    // with nothing on disk for it.
    let dir = app.document_state.projects[0].dir().to_path_buf();
    (app.document_state).keep_board_faces(&dir, &[], Default::default());
    let _task = app.update(Message::noop());

    assert!(!glyphs_drawn(&app, &path));
    assert_eq!(miss(&app, &path), Some(GlyphMiss::NotInProject));
}

/// Review #4383 item 7: the glyph pass changes no content, so a save
/// taken before it lands clean and the board is not left dirty.
#[test]
fn a_save_taken_before_the_glyph_pass_lands_clean() {
    let (mut app, path) = app_with_text("Roboto", "saved");
    carry_font(&mut app, "Roboto");
    let taken = (app.document_state.pcb_revisions.get(&path).copied()).unwrap_or(0);

    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path));

    assert!(app.document_state.board_save_landed(&path, taken));
}

/// #4408: a bold italic string in a family with only a regular face is
/// drawn in that face, and Messages says so once per style for the board;
/// the fab notes stay as they are (no note for a drawn string).
#[test]
fn a_bold_italic_string_drawn_in_the_nearest_face_is_said_once_per_style() {
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("nearest.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("nearest.snxpcb".into());
    let mut board = board("Roboto");
    board.texts[0].face.bold = true;
    board.texts[0].face.italic = true;
    app.open_pcb_tab(path.clone(), "board".into(), board);
    carry_font(&mut app, "Roboto");

    let _task = app.update(Message::noop());
    let _task = app.update(Message::noop());

    assert!(glyphs_drawn(&app, &path), "drawn in the regular face");
    let said = |style: &str| {
        (caught.lines().iter())
            .filter(|entry| {
                let line = plain(&entry.message);
                line.contains(&format!("{style} board texts in Roboto")) && line.contains("no ")
            })
            .count()
    };
    assert_eq!(said("Bold"), 1);
    assert_eq!(said("Italic"), 1);
    let board = app.document_state.pcb_board(&path).expect("the board");
    assert!(signex_output::fab::stroke_font_text_notes(board).is_empty());
}

/// #4408 review: a wait for the project's fonts (a list change, an undo)
/// does not forget the nearest-face note, so the face coming back says
/// nothing again.
#[test]
fn a_wait_for_the_fonts_does_not_say_the_nearest_face_again() {
    use crate::app::core::board_faces::ListedFonts;
    let caught = OwnLines::begin();
    let mut app = app_at_work();
    let dir = app.document_state.projects[0].dir().to_path_buf();
    let path = dir.join("nearest-wait.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("nearest-wait.snxpcb".into());
    // The family Roboto's file registers, in a spelling no other test
    // says, so their lines are not counted.
    let mut board = board("ROBOTO");
    board.texts[0].face.bold = true;
    app.open_pcb_tab(path.clone(), "board".into(), board);
    carry_font(&mut app, "ROBOTO");
    let listed: ListedFonts = [(pcb_geom::listed_family("ROBOTO"), font_file())].into();
    let id = app.document_state.projects[0].id;
    app.document_state
        .board_faces
        .note_read_for(&dir, id, listed.clone());
    let _task = app.update(Message::noop());
    let _task = app.update(Message::noop());
    let said = || {
        (caught.lines().iter())
            .filter(|entry| plain(&entry.message).contains("Bold board texts in ROBOTO"))
            .count()
    };
    assert!(
        glyphs_drawn(&app, &path),
        "control: drawn in the regular face"
    );
    assert_eq!(said(), 1, "control");

    let faces = &mut app.document_state.board_faces;
    faces.note_listed(&dir, id, [("other".to_string(), "x".to_string())].into());
    let _task = app.update(Message::noop());
    assert!(!glyphs_drawn(&app, &path), "control: the string waits");
    app.document_state.board_faces.note_listed(&dir, id, listed);
    let _task = app.update(Message::noop());
    assert!(glyphs_drawn(&app, &path), "control: drawn again");
    assert_eq!(said(), 1);
}
