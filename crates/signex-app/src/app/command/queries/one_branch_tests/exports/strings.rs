//! A board string in a project font is drawn from glyphs worked out after the
//! board is read (#4383). An export that waited for the board's reload writes
//! the string as one asked for afterwards does, not in the stroke font.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use signex_types::format::SnxPcb;
use signex_types::pcb::BoardText;

use super::{BOARD, OUT, Scene, export, went_through};
use crate::app::Message;

const ROBOTO: &[u8] = include_bytes!("../../../../../../assets/fonts/Roboto-Regular.ttf");

impl Scene {
    /// [`Scene::exporting`], its project carrying Roboto.
    fn with_project_font() -> Self {
        let mut scene = Self::exporting();
        let hash = signex_types::image_asset::content_hash(ROBOTO);
        let file = format!("assets/fonts/{hash}.ttf");
        let list = json!([{
            "family": "Roboto",
            "files": [{"path": file, "embedding": "installable"}]
        }]);
        let docs = &mut scene.app.document_state;
        docs.projects[0].data.restore_project_fonts_raw(Some(list));
        let dir = docs.projects[0].dir().to_path_buf();
        let faces = pcb_geom::project_faces(&file, Arc::new(ROBOTO.to_vec()));
        let read = crate::app::core::board_faces::ListedRead::Verified;
        let families = vec![pcb_geom::listed_family("Roboto")];
        let listing = [(file.clone(), (families, read))].into_iter().collect();
        docs.keep_board_faces(&dir, &[(file, faces)], listing);
        scene
    }

    /// The branch switched to has a string in Roboto on the board.
    fn write_board_with_a_string(&self) {
        let docs = &self.app.document_state;
        let path = self.folder.join(BOARD);
        let mut board = docs.pcb_board(&path).expect("the board").clone();
        let mut text: BoardText = serde_json::from_value(json!({
            "uuid": uuid::Uuid::from_u128(0x4383), "text": "AB",
            "position": {"x": 20.0, "y": 15.0}, "layer": "TopSilkscreen",
            "font_size": 2.0, "rotation": 0.0
        }))
        .expect("a board string");
        text.face.font = Some("Roboto".into());
        board.texts.push(text);
        let written = SnxPcb::new(board).write_string().expect("encode");
        std::fs::write(path, written).expect("write the board");
    }

    fn string_has_glyphs(&self) -> bool {
        let board = self.app.document_state.pcb_board(&self.folder.join(BOARD));
        let texts = &board.expect("the board").texts;
        texts.first().is_some_and(|text| text.glyphs().is_some())
    }
}

/// The text files in `folder` by name, without the lines that hold a date.
fn written(folder: &Path) -> BTreeMap<String, Vec<String>> {
    let entries = std::fs::read_dir(folder).expect("the export's folder");
    let files = entries.filter_map(|entry| {
        let path = entry.expect("an entry").path();
        let text = std::fs::read_to_string(&path).ok()?;
        let lines = text.lines().filter(|line| {
            let line = line.to_lowercase();
            !line.contains("date")
        });
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some((name, lines.map(str::to_string).collect()))
    });
    files.collect()
}

#[test]
fn a_board_string_in_a_project_font_is_the_same_after_a_wait() {
    let mut scene = Scene::with_project_font();
    scene.begin_switch();
    scene.write_board_with_a_string();
    // Only the board changed, so its reload is what the export waits for.
    let reloads = scene.land_switch(&[BOARD]);
    let fabrication = export("fabrication_outputs", BOARD, "waited");

    let asked = scene.export(&fabrication);
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let outcome = scene.outcome(asked, reloads);
    went_through("fabrication_outputs", &outcome);

    let _settled = scene.app.update(Message::noop());
    assert!(scene.string_has_glyphs(), "fixture: the font draws it");
    let asked = scene.export(&export("fabrication_outputs", BOARD, "after"));
    let outcome = scene.outcome(asked, iced::Task::none());
    went_through("fabrication_outputs", &outcome);

    let out = scene.folder.join(OUT);
    let (waited, after) = (written(&out.join("waited")), written(&out.join("after")));
    assert!(!after.is_empty(), "fixture: text files are written");
    let names = |files: &BTreeMap<String, Vec<String>>| files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&waited), names(&after));
    let differ: Vec<&String> = (after.iter())
        .filter(|(name, lines)| waited.get(*name) != Some(*lines))
        .map(|(name, _)| name)
        .collect();
    assert!(differ.is_empty(), "written otherwise: {differ:?}");
}
