//! A sheet shown as a channel view (#1279, #2737) is refused only while it
//! still has that channel; the fixture that makes a sheet a real repeated
//! one, for the tests that set a channel view.

use std::path::{Path, PathBuf};

use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet};
use uuid::Uuid;

use crate::app::Signex;

/// The file name of the parent [`place_as_repeat`] opens.
pub(crate) const REPEAT_PARENT: &str = "repeat-parent.snxsch";

/// Open a parent sheet beside the sheet at `child` that places it as
/// `Repeat(CH, 1, 2)`, so the child has channels 1 and 2; the parent's path.
pub(crate) fn place_as_repeat(app: &mut Signex, child: &Path) -> PathBuf {
    let parent = child.with_file_name(REPEAT_PARENT);
    let filename = child
        .file_name()
        .expect("a sheet file")
        .to_string_lossy()
        .into_owned();
    let placement = ChildSheet {
        uuid: Uuid::from_u128(0x2737),
        name: "Repeat(CH, 1, 2)".to_string(),
        filename,
        position: Point::ZERO,
        size: (20.0, 15.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let sheet = SchematicSheet {
        child_sheets: vec![placement],
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(parent.clone(), engine);
    parent
}

/// The parent at `parent` places its child plainly: the Repeat is gone.
pub(crate) fn remove_repeat(app: &mut Signex, parent: &Path) {
    let engine = app
        .document_state
        .engines
        .get_mut(parent)
        .expect("the parent is open");
    let mut sheet = engine.document().clone();
    sheet.child_sheets[0].name = "child".to_string();
    engine.set_document(sheet);
}

/// #4564: an open that is refused leaves the sheet on the channel it had.
#[test]
fn a_sheet_being_saved_keeps_its_channel_when_another_is_asked_for() {
    use crate::app::handlers::canvas::SheetOpen;
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let child = dir.path().join("child.snxsch");
    crate::app::runtime::sheet_tree_tests::write_sheet(dir.path(), "child.snxsch", &[]);
    let _parent = place_as_repeat(&mut app, &child);
    app.set_shown_channel(child.clone(), Some(1));
    let _writing = (app.document_state.document_saves).begin(child.clone(), Vec::new());

    for asked in [Some(2), None] {
        let task = super::open_on_channel(&mut app, child.clone(), asked, SheetOpen::plain());
        assert_eq!(task.units(), 0);
        assert_eq!(app.shown_channel(&child), Some(1), "{asked:?}");
    }

    app.document_state.document_saves.finish(&child);
    let task = super::open_on_channel(&mut app, child.clone(), Some(2), SheetOpen::plain());
    assert!(task.units() > 0, "its read starts");
    assert_eq!(app.shown_channel(&child), Some(2));
}

/// A view counts only while the sheet has that channel.
#[test]
fn a_view_counts_only_while_the_sheet_has_that_channel() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let child = dir.path().join("child.snxsch");
    let parent = place_as_repeat(&mut app, &child);
    app.set_shown_channel(child.clone(), Some(2));
    assert_eq!(app.shown_channel(&child), Some(2));
    app.set_shown_channel(child.clone(), Some(3));
    assert_eq!(
        app.shown_channel(&child),
        None,
        "the sheet has no channel 3"
    );
    app.set_shown_channel(child.clone(), Some(1));
    remove_repeat(&mut app, &parent);
    assert_eq!(app.shown_channel(&child), None, "its Repeat is gone");
    assert!(app.refuse_if_channel_view_at(&child).is_none());
    assert!(
        app.document_state.compiled_design.channel_views.is_empty(),
        "the gate dropped the view left behind"
    );
}
