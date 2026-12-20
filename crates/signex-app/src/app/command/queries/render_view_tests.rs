//! #3075: `render_view` draws an open sheet or board to a PNG off the UI
//! thread, answers with the image as base64 and the world rectangle it
//! shows, writes no file, caps the size and refuses a document it cannot read.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::Point;

use super::render_view::fits_reply;
use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("render_view").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

pub(super) fn answer(app: &mut Signex, operands: &[&str]) -> Value {
    match run(app, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("render_view did not answer: {other:?}"),
    }
}

fn refusal(app: &mut Signex, operands: &[&str]) -> String {
    match run(app, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("render_view was not refused: {other:?}"),
    }
}

/// The image the answer carries, decoded; it names no file.
pub(super) fn image_of(answer: &Value) -> image::RgbaImage {
    assert_eq!(answer["media_type"], "image/png", "{answer}");
    assert!(answer.get("path").is_none(), "no file is named: {answer}");
    let text = answer["png_base64"].as_str().expect("base64 text");
    let bytes = BASE64.decode(text).expect("valid base64");
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .expect("a PNG")
        .to_rgba8()
}

/// Every path under `root`, folders included.
fn tree(root: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(listing) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in listing {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path.clone());
            }
            found.insert(path);
        }
    }
    found
}

pub(super) fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

/// Not every pixel is the ground: something was drawn.
fn has_ink(image: &image::RgbaImage) -> bool {
    let ground = image.get_pixel(0, 0);
    image.pixels().any(|pixel| pixel != ground)
}

#[test]
fn a_sheet_renders_headless_at_the_asked_size_and_theme() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let light = answer(&mut app, &[&document(&top), "width=320", "height=200"]);
    assert_eq!(light["theme"], "light");
    assert_eq!(
        (light["width"].as_u64(), light["height"].as_u64()),
        (Some(320), Some(200))
    );
    assert_eq!(light["document"]["kind"], "schematic", "{light}");
    // The wires run from (0,0) to (15.24,40.64): the image shows all of it.
    let min = light["bounds"]["min"].as_array().unwrap();
    let max = light["bounds"]["max"].as_array().unwrap();
    assert!(
        min[0].as_f64().unwrap() <= 0.0 && min[1].as_f64().unwrap() <= 0.0,
        "{light}"
    );
    assert!(
        max[0].as_f64().unwrap() >= 15.24 && max[1].as_f64().unwrap() >= 40.64,
        "{light}"
    );
    let light_image = image_of(&light);
    assert_eq!(light_image.dimensions(), (320, 200));
    assert!(has_ink(&light_image));

    let dark = answer(
        &mut app,
        &[&document(&top), "width=320", "height=200", "theme=dark"],
    );
    let dark_image = image_of(&dark);
    assert_ne!(
        light_image.get_pixel(0, 0),
        dark_image.get_pixel(0, 0),
        "the paper follows the theme"
    );
    assert!(
        !app.document_state.is_document_dirty(&top),
        "nothing changed"
    );
}

#[test]
fn without_a_document_the_active_one_is_drawn_and_a_region_narrows_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let whole = answer(&mut app, &[]);
    assert_eq!(whole["document"]["name"], "top", "{whole}");
    assert_eq!(
        image_of(&whole).dimensions(),
        (1024, 768),
        "a render that names no size is 1024 x 768"
    );
    let part = answer(&mut app, &["region=0,-5,10,5", "width=100", "height=100"]);
    assert_eq!(part["region"]["min"], serde_json::json!([0.0, -5.0]));
    assert_eq!(part["bounds"]["max"], serde_json::json!([10.0, 5.0]));
    assert!(part.get("frame").is_none(), "a sheet has one frame");
    assert!(has_ink(&image_of(&part)));
}

/// The default is 1024 x 768 (#4090); a `width` or `height` the call names is
/// used as given, and the side it leaves out keeps its own default.
#[test]
fn an_explicit_width_or_height_wins_over_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    for (operands, size) in [
        (&["width=1600", "height=1200"][..], (1600_u32, 1200_u32)),
        (&["width=1600"][..], (1600, 768)),
        (&["height=1200"][..], (1024, 1200)),
    ] {
        let mut call = vec![document(&top)];
        call.extend(operands.iter().map(|op| op.to_string()));
        let call: Vec<&str> = call.iter().map(String::as_str).collect();
        let rendered = answer(&mut app, &call);
        assert_eq!(
            (rendered["width"].as_u64(), rendered["height"].as_u64()),
            (Some(u64::from(size.0)), Some(u64::from(size.1))),
            "{operands:?}"
        );
        assert_eq!(image_of(&rendered).dimensions(), size, "{operands:?}");
    }
}

#[test]
fn a_board_renders_headless() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(50.0, 0.0),
        Point::new(50.0, 30.0),
        Point::new(0.0, 30.0),
    ];
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    let rendered = answer(&mut app, &[&document(&path), "width=200", "height=120"]);
    assert_eq!(rendered["document"]["kind"], "pcb", "{rendered}");
    let max = rendered["bounds"]["max"].as_array().unwrap();
    assert!(max[0].as_f64().unwrap() >= 50.0, "{rendered}");
    let image = image_of(&rendered);
    assert_eq!(image.dimensions(), (200, 120));
    assert!(has_ink(&image), "the outline is drawn");
}

#[test]
fn a_size_past_the_cap_or_not_a_number_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let reason = refusal(&mut app, &["width=5000"]);
    assert!(
        reason.contains("is outside 1 to 4,096 on a side"),
        "{reason}"
    );
    let reason = refusal(&mut app, &["height=0"]);
    assert!(
        reason.contains("is outside 1 to 4,096 on a side"),
        "{reason}"
    );
    let reason = refusal(&mut app, &["width=wide"]);
    assert!(
        reason.contains("is not a whole number of pixels"),
        "{reason}"
    );
    let reason = refusal(&mut app, &["theme=sepia"]);
    assert!(reason.contains("not a theme"), "{reason}");
    let reason = refusal(&mut app, &["region=0,0,0,10"]);
    assert!(reason.contains("no area"), "{reason}");
}

#[test]
fn a_document_that_cannot_be_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    // A board the project lists but nobody opened: only referenced.
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board = dir.path().join("board.snxpcb");
    let reason = refusal(&mut app, &[&document(&board)]);
    assert!(
        reason.contains("is not open, so it cannot be read"),
        "{reason}"
    );
    let project = app.document_state.projects[0].path.clone();
    let reason = refusal(&mut app, &[&document(&project)]);
    assert!(reason.contains("cannot be drawn"), "{reason}");
    let reason = refusal(&mut app, &[&document(&dir.path().join("gone.snxsch"))]);
    assert!(
        reason.contains("not an open or referenced document"),
        "{reason}"
    );
}

#[test]
fn with_no_active_document_and_none_named_it_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.tabs.clear();
    let reason = refusal(&mut app, &[]);
    assert!(reason.contains("No document is active"), "{reason}");
}

/// The answer carries the PNG itself: base64 text that decodes to an image of
/// the width and height the answer states.
#[test]
fn the_answer_carries_a_decodable_png_of_the_stated_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let rendered = answer(&mut app, &[&document(&top), "width=64", "height=48"]);
    let text = rendered["png_base64"].as_str().expect("base64 text");
    let bytes = BASE64.decode(text).expect("valid base64");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG signature");
    let image = image_of(&rendered);
    let stated = (
        rendered["width"].as_u64().expect("a width"),
        rendered["height"].as_u64().expect("a height"),
    );
    assert_eq!(stated, (64, 48), "{rendered}");
    assert_eq!(
        (u64::from(image.width()), u64::from(image.height())),
        stated
    );
    assert!(has_ink(&image));
}

/// A render writes no file: neither the project folder nor the runtime
/// directory gains anything, and no `render-view` folder is made.
#[test]
fn a_render_writes_nothing_anywhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let runtime = app
        .agent
        .runtime_dir_for_tests()
        .expect("a runtime folder")
        .clone();
    let (project_before, runtime_before) = (tree(dir.path()), tree(&runtime));
    let rendered = answer(&mut app, &[&document(&top), "width=64", "height=48"]);
    image_of(&rendered);
    assert_eq!(tree(dir.path()), project_before, "the project is untouched");
    assert_eq!(tree(&runtime), runtime_before, "the runtime folder too");
    assert!(!runtime.join("render-view").exists(), "no render folder");
}

/// An image whose base64 text would not fit one reply line of the agent
/// socket, with room for the rest of the answer, is refused, and the reason
/// names the limit.
#[test]
fn an_answer_too_large_for_a_reply_line_is_refused_naming_the_limit() {
    let limit = 1024 * 1024;
    assert!(fits_reply(1000, limit).is_ok());
    assert!(fits_reply(limit - 64 * 1024, limit).is_ok(), "exactly fits");
    let why = fits_reply(limit - 64 * 1024 + 1, limit).expect_err("no room left");
    assert!(why.contains("1048576-byte reply line"), "{why}");
    assert!(fits_reply(u64::MAX, limit).is_err(), "no overflow");
}
