//! What an extension's `update` may send (#3034): the returned `Task` carries
//! any root `Message`, and the application runs it as it runs one from a
//! menu. `docs/EXTENSION_API.md` ("Messages") says so; this pins it.

use std::path::Path;

use iced::Task;
use signex_commands::catalog::{CommandFlags, CommandMetadata};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

use super::{Extension, ExtensionHost, ExtensionMsg, ExtensionPoints};
use crate::app::command::CommandArgs;
use crate::app::{EditMsg, Message, Signex, add_sheet_with, app_workspace};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

const WIPE: CommandMetadata = CommandMetadata {
    id: "ext.wiper.wipe",
    category: "sample",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

/// The payload the command sends to its extension.
#[derive(Debug)]
struct Wiped;

/// A command that does not mutate a document (the only kind `add` takes),
/// whose `update` sends `Message::Edit(EditMsg::DeleteSelected)`.
struct Wiper;

impl Extension for Wiper {
    fn name(&self) -> &str {
        "wiper"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .commands
            .add(&WIPE, |_| Ok(Wiped))
            .expect("the command is accepted");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        match message.payload::<Wiped>() {
            Some(Wiped) => Task::done(Message::Edit(EditMsg::DeleteSelected)),
            None => Task::none(),
        }
    }
}

fn wire_id() -> Uuid {
    Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0031)
}

fn wires_left(app: &Signex, path: &Path) -> usize {
    app.document_state.engines[path].document().wires.len()
}

#[test]
fn an_extension_update_that_sends_a_root_message_runs_it_like_a_menu_does() {
    let dir = tempfile::tempdir().expect("a directory");
    let host = ExtensionHost::install(vec![Box::new(Wiper)]).expect("install");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]).with_extensions(host);
    let path = dir.path().join("a.snxsch");
    let sheet = SchematicSheet {
        uuid: Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0030),
        paper_size: "A4".to_owned(),
        wires: vec![Wire {
            uuid: wire_id(),
            start: Point::new(0.0, 20.0),
            end: Point::new(10.0, 20.0),
            stroke_width: 0.25,
            ..Default::default()
        }],
        ..Default::default()
    };
    add_sheet_with(&mut app, &path, sheet);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(wire_id(), SelectedKind::Wire)];
    assert_eq!(wires_left(&app, &path), 1);

    let command = AppCommandId::new("ext.wiper.wipe").expect("an id");
    let task = app.dispatch_command(&command, CommandArgs::none(), None);
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the task chain settles");

    // The command is registered with `mutates_doc = false`, yet the
    // selection is gone: `update` may send any root message.
    assert_eq!(wires_left(&app, &path), 0);
}
