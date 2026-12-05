//! Scene verbs: documents opened, shown and undocked the way a person does
//! it. A document is written to the scene's folder and opened through
//! File ▸ Open, so it opens through the same read and load path as a
//! file a person picks.

use std::path::{Path, PathBuf};

use iced::window::Id;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use super::Scene;

impl Scene {
    /// Open the board `board` as file `name`; the main window shows it.
    pub fn open_board(&mut self, name: &str, board: &PcbBoard) -> PathBuf {
        let text = SnxPcb::new(board.clone()).write_string();
        self.open_file(name, &text.expect("encode the board"))
    }

    /// Open the sheet `sheet` as file `name`; the main window shows it.
    pub fn open_sheet(&mut self, name: &str, sheet: &SchematicSheet) -> PathBuf {
        let text = SnxSchematic::new(sheet.clone()).write_string();
        self.open_file(name, &text.expect("encode the sheet"))
    }

    /// Open an empty sheet as file `name`; the main window shows it.
    pub fn open_empty_sheet(&mut self, name: &str) -> PathBuf {
        self.open_sheet(name, &SchematicSheet::default())
    }

    /// Undock the document at `path` into its own window, as its tab's ↗
    /// button does; returns that window.
    pub fn undock(&mut self, path: &Path) -> Id {
        let before = self.other_windows();
        let index = self.tab_index(path);
        self.send_undock(index);
        let opened: Vec<Id> = (self.other_windows().into_iter())
            .filter(|id| !before.contains(id))
            .collect();
        assert_eq!(opened.len(), 1, "the document got its own window");
        assert_ne!(
            self.shown_in_main().as_deref(),
            Some(path),
            "main let it go"
        );
        opened[0]
    }

    /// Show the document at `path` in the main window, as a click on its
    /// tab does.
    pub fn show_in_main(&mut self, path: &Path) {
        let index = self.tab_index(path);
        self.send_tab_select(index);
        assert_eq!(self.shown_in_main().as_deref(), Some(path), "main shows it");
    }

    fn open_file(&mut self, name: &str, text: &str) -> PathBuf {
        let path = self.path_of(name);
        std::fs::write(&path, text).expect("write the document");
        self.send_open(path.clone());
        assert_eq!(
            self.shown_in_main().as_deref(),
            Some(path.as_path()),
            "the document opened in the main window"
        );
        path
    }
}
