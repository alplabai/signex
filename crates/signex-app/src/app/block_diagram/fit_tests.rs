//! #3466: a newly generated diagram opens fitted (mockup row 171). File ▸
//! New ▸ Block Diagram fills the new diagram from the sheet hierarchy with
//! the tab's own Re-sync; every block it brings in is inside the canvas
//! beside the tab's side pane, and stays there after a Re-sync that finds
//! the diagram in sync.

use std::path::{Path, PathBuf};

use iced::Size;
use signex_types::schematic::Point;

use super::canvas::Fit;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::{Message, Signex};
use crate::task_driver::TaskDriver;

/// The canvas at the default window (1400 px): the tab between the 240 px
/// and 320 px docks, less the tab's 264 px side pane, under the toolbars.
const CANVAS: Size = Size::new(576.0, 480.0);

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

/// Four sheets, as the audit's project has, and New's filled diagram.
fn new_filled(dir: &Path) -> (Signex, PathBuf) {
    write_hierarchy(
        dir,
        &[
            ("Power In", "power_in.snxsch"),
            ("Regulator", "regulator.snxsch"),
            ("MCU", "mcu.snxsch"),
            ("Load", "load.snxsch"),
        ],
    );
    let mut app = app_on(dir);
    let task = app.update(Message::from(BlockDiagramMsg::NewRequested));
    settle(&mut app, task);
    let file = dir.join("ProjectA.snxblk");
    let blocks = app.document_state.block_diagrams.editors[&file]
        .diagram
        .blocks
        .len();
    assert_eq!(blocks, 4, "New filled the diagram");
    (app, file)
}

/// The blocks of `file` that the canvas does not show whole, by name.
fn blocks_out_of_view(app: &Signex, file: &Path) -> Vec<String> {
    let editor = app.open_diagram(file).expect("open");
    let fit = Fit::of(&editor.doc.diagram, editor.tab.camera, CANVAS);
    let inside = |p: iced::Point| {
        (0.0..=CANVAS.width).contains(&p.x) && (0.0..=CANVAS.height).contains(&p.y)
    };
    (editor.doc.diagram.blocks.iter())
        .filter(|block| {
            let b = block.bounds();
            let near = fit.to_screen(Point::new(b.x, b.y));
            let far = fit.to_screen(Point::new(b.x + b.width, b.y + b.height));
            !(inside(near) && inside(far))
        })
        .map(|block| block.name.clone())
        .collect()
}

#[test]
fn a_new_diagram_opens_fitted_with_every_block_in_view() {
    let dir = tempfile::tempdir().expect("dir");
    let (app, file) = new_filled(dir.path());
    assert_eq!(
        blocks_out_of_view(&app, &file),
        Vec::<String>::new(),
        "every block of the new diagram is in view"
    );
}

#[test]
fn the_new_diagram_stays_fitted_after_its_resync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file) = new_filled(dir.path());
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: file.clone(),
        event: TabEvent::ResyncPressed,
    }));
    settle(&mut app, task);
    assert_eq!(
        blocks_out_of_view(&app, &file),
        Vec::<String>::new(),
        "every block is still in view after the Re-sync"
    );
}
