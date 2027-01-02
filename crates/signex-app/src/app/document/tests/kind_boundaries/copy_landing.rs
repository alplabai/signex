//! Whether a recovery copy that was read may replace an open document, and
//! the id it takes from it, for every kind.

use std::path::Path;

use signex_i18n_ids::{Translatable, ids};
use signex_types::block_diagram::{BlockDiagram, encode_block_diagram, parse_block_diagram};
use signex_types::document_id::DocumentId;
use signex_types::output_job::OutputJob;
use uuid::Uuid;

use super::{ALL, Doc, World};
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::state::CopyRead;
use crate::app::state::document_kinds::in_reverse_order;
use crate::autosave::{RecoveryOffer, RestoreLoaded, RestoredDocument};

/// The kinds a copy is kept for.
const COPIED: [Doc; 9] = [
    Doc::Sheet,
    Doc::Board,
    Doc::Symbol,
    Doc::Footprint,
    Doc::Diagram,
    Doc::Project,
    Doc::Row,
    Doc::Notebook,
    Doc::Job,
];

/// A copy of `doc`'s kind with an id of its own.
fn copy_of(world: &World, doc: Doc) -> RestoredDocument {
    use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
    match doc {
        Doc::Sheet => {
            RestoredDocument::Schematic(Box::new(signex_types::schematic::SchematicSheet {
                uuid: Uuid::now_v7(),
                ..Default::default()
            }))
        }
        Doc::Board => {
            let mut board = empty_board();
            board.uuid = Uuid::now_v7();
            RestoredDocument::Pcb(Box::new(board))
        }
        Doc::Symbol => {
            RestoredDocument::Symbol(Box::new(SymbolFile::from_symbol(Symbol::empty("s"))))
        }
        Doc::Footprint => {
            let file = FootprintFile::from_footprint(Footprint::empty("f"));
            RestoredDocument::Footprint(Box::new(file))
        }
        Doc::Project => {
            let mut data = world.app.document_state.projects[0].data.clone();
            data.document_id = Some(DocumentId::new());
            RestoredDocument::Project(Box::new(data))
        }
        Doc::Row => RestoredDocument::Row(Box::new(crate::library::component_preview::test_row())),
        Doc::Diagram => {
            let text = encode_block_diagram(&BlockDiagram::new()).expect("encodes");
            RestoredDocument::BlockDiagram(Box::new(parse_block_diagram(&text).expect("reads")))
        }
        Doc::Job => RestoredDocument::OutputJob(Box::new(OutputJob {
            folder: "copied".into(),
            ..OutputJob::default()
        })),
        Doc::Notebook => RestoredDocument::Notebook("= Copied\n".into()),
        Doc::Report => unreachable!("a report keeps no copy"),
    }
}

/// Give the diagram and the job a file, as a read of one does: a copy may go
/// into one that New made and nobody saved.
fn give_files(world: &mut World) {
    let (diagram, job) = (world.path(Doc::Diagram), world.path(Doc::Job));
    let docs = &mut world.app.document_state;
    let editor = docs.block_diagrams.editors.get_mut(&diagram);
    editor.expect("held").note_saved(BlockDiagram::new());
    let read = crate::persist::ContentHash::of(b"read");
    docs.document_saves.set_baseline_from_read(job, read);
}

/// The id in `copy`, as text. A job and a notebook have none: the folder the
/// one names, the text of the other.
fn id_of(copy: &RestoredDocument) -> String {
    match copy {
        RestoredDocument::Schematic(sheet) => sheet.uuid.to_string(),
        RestoredDocument::Pcb(board) => board.uuid.to_string(),
        RestoredDocument::Symbol(file) => file.file_uuid.to_string(),
        RestoredDocument::Footprint(file) => file.file_uuid.to_string(),
        RestoredDocument::Project(data) => format!("{:?}", data.document_id),
        RestoredDocument::Row(row) => row.row_id.to_string(),
        RestoredDocument::BlockDiagram(read) => format!("{:?}", read.diagram.id),
        RestoredDocument::OutputJob(job) => job.folder.clone(),
        RestoredDocument::Notebook(text) => text.clone(),
    }
}

/// The id the open document of `doc`'s kind holds.
fn live_id(world: &World, doc: Doc) -> String {
    let docs = &world.app.document_state;
    let path = world.path(doc);
    match doc {
        Doc::Sheet => docs.engines[&path].document().uuid.to_string(),
        Doc::Board => docs.pcb_board(&path).expect("held").uuid.to_string(),
        Doc::Symbol => {
            let file = &docs.symbol_editors[&path].draft.file;
            file.file_uuid.to_string()
        }
        Doc::Footprint => {
            let file = &docs.footprint_editors[&path].draft.file;
            file.file_uuid.to_string()
        }
        Doc::Project => format!("{:?}", docs.projects[0].data.document_id),
        Doc::Diagram => format!("{:?}", docs.block_diagrams.editors[&path].diagram.id),
        _ => unreachable!("{doc:?} has no id to keep"),
    }
}

/// The refusal of `copy` for the document at `path`; `None` when it fits.
fn refusal(world: &mut World, path: &Path, copy: RestoredDocument) -> Option<Translatable> {
    let offer = RecoveryOffer {
        path: path.to_path_buf(),
        age_secs: 1,
        older_than_file: false,
        saved_age_secs: None,
        checked_at: std::time::SystemTime::UNIX_EPOCH,
    };
    let loaded = RestoreLoaded {
        path: path.to_path_buf(),
        offer,
        looked_under: Default::default(),
        result: Ok(copy),
    };
    let owed_sketch = world.app.board_sketch_owed();
    let docs = &mut world.app.document_state;
    match docs.recovery_copy_read(loaded, owed_sketch.as_deref()) {
        CopyRead::Fits { .. } => None,
        CopyRead::Refused(why) => Some(why),
        CopyRead::LookAgain { path } => panic!("the copy of {} was read", path.display()),
    }
}

fn is(why: &Option<Translatable>, id: signex_i18n_ids::MessageId, path: &Path) -> bool {
    let name = crate::app::state::sheet_refs::file_label(path);
    why.as_ref() == Some(&Translatable::new(id).arg("name", name))
}

/// Leave the document of `doc`'s kind with no unsaved edits.
fn clean(world: &mut World, doc: Doc) {
    let path = world.path(doc);
    let docs = &mut world.app.document_state;
    docs.mark_document_clean(&path);
    if doc == Doc::Row {
        for draft in docs.row_drafts.values_mut() {
            draft.dirty = false;
        }
    }
}

/// A copy goes into an open document of the kind it was read as. Every other
/// document at the path counts as closed.
#[test]
fn a_copy_finds_the_open_document_of_its_own_kind_alone() {
    for copied in COPIED {
        for held in ALL {
            let mut world = World::new();
            give_files(&mut world);
            let path = world.path(held);
            let copy = copy_of(&world, copied);
            let why = refusal(&mut world, &path, copy);
            let id = if copied == held {
                ids::NOTICE_RECOVERY_EDITED_DURING_PROMPT
            } else {
                ids::NOTICE_RECOVERY_TARGET_CLOSED
            };
            assert!(is(&why, id, &path), "{copied:?} on {held:?}: {why:?}");
        }
    }
}

/// A document New made is unsaved with nothing in it. A copy goes into it,
/// and not into one that was edited since.
#[test]
fn a_copy_goes_into_a_new_document_that_was_never_saved() {
    for doc in [Doc::Diagram, Doc::Job] {
        let mut world = World::new();
        let path = world.path(doc);
        assert!(world.app.document_state.is_document_dirty(&path));
        let copy = copy_of(&world, doc);
        assert!(refusal(&mut world, &path, copy).is_none(), "{doc:?}");
    }
    for doc in [Doc::Diagram, Doc::Job] {
        let mut world = World::new();
        world.edit_new_documents();
        let path = world.path(doc);
        let copy = copy_of(&world, doc);
        let why = refusal(&mut world, &path, copy);
        let id = ids::NOTICE_RECOVERY_EDITED_DURING_PROMPT;
        assert!(is(&why, id, &path), "{doc:?}: {why:?}");
    }
}

/// A save in flight of a board or a library draft counts as edits: if it
/// fails, they are unsaved again.
#[test]
fn a_running_save_keeps_a_copy_out_of_three_kinds() {
    for doc in COPIED {
        let mut world = World::new();
        let path = world.path(doc);
        clean(&mut world, doc);
        let copy = copy_of(&world, doc);
        assert!(refusal(&mut world, &path, copy).is_none(), "{doc:?}");

        let _save = (world.app.document_state.document_saves).claim(&path, None);
        let copy = copy_of(&world, doc);
        let why = refusal(&mut world, &path, copy);
        if matches!(doc, Doc::Board | Doc::Symbol | Doc::Footprint) {
            let id = ids::NOTICE_RECOVERY_EDITED_DURING_PROMPT;
            assert!(is(&why, id, &path), "{doc:?}: {why:?}");
        } else {
            assert!(why.is_none(), "{doc:?}: {why:?}");
        }
    }
}

/// #2172: the copy takes the id the open document holds. A row's id is its
/// place in the library, so nothing replaces it, and a job and a notebook
/// have no id.
#[test]
fn a_copy_takes_the_open_documents_id_for_six_kinds() {
    for doc in COPIED {
        let world = World::new();
        let path = world.path(doc);
        let mut copy = copy_of(&world, doc);
        let own = id_of(&copy);
        let docs = &world.app.document_state;
        docs.keep_live_document_id(&path, &mut copy);
        if matches!(doc, Doc::Row | Doc::Job | Doc::Notebook) {
            assert_eq!(id_of(&copy), own, "{doc:?}");
            continue;
        }
        assert_ne!(id_of(&copy), own, "{doc:?}");
        assert_eq!(id_of(&copy), live_id(&world, doc), "{doc:?}");
    }
}

/// With no open document at the path the copy keeps its own id.
#[test]
fn a_copy_of_a_closed_document_keeps_its_own_id() {
    for doc in COPIED {
        let world = World::new();
        let mut copy = copy_of(&world, doc);
        let own = id_of(&copy);
        let elsewhere = world.path(doc).with_file_name("closed");
        let docs = &world.app.document_state;
        docs.keep_live_document_id(&elsewhere, &mut copy);
        assert_eq!(id_of(&copy), own, "{doc:?}");
    }
}

#[test]
fn a_copy_lands_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 5] = [
        a_copy_finds_the_open_document_of_its_own_kind_alone,
        a_copy_goes_into_a_new_document_that_was_never_saved,
        a_running_save_keeps_a_copy_out_of_three_kinds,
        a_copy_takes_the_open_documents_id_for_six_kinds,
        a_copy_of_a_closed_document_keeps_its_own_id,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
