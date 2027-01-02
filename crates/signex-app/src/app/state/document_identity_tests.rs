//! The first document seen keeps a repeated id, a missing one is given, and
//! the project's waivers follow a sheet's new id.

use std::path::{Path, PathBuf};

use signex_types::object_id::{SequentialIds, UuidV7Ids};
use signex_types::project::{ErcWaiver, ProjectRules};
use uuid::Uuid;

use super::{WaiverFollow, give_read_project_an_id};
use crate::app::core::case_probe::CaseProbeOutcome;
use crate::app::core::document_key::DocumentKey;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{DocumentState, SymbolDocument};

/// The project `/w/foo`, its own id given already.
fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    docs.repair_document_ids(&[], &mut UuidV7Ids);
    docs
}

/// Hold a symbol file at `name` with the id `id`.
fn hold_symbol(docs: &mut DocumentState, name: &str, id: Uuid) -> DocumentKey {
    let path = Path::new("/w/foo").join(name);
    let mut file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    file.file_uuid = id;
    let editor = SymbolDocument::new(path.clone(), file);
    docs.symbol_editors.insert(path.clone(), editor);
    DocumentKey::Symbol(path)
}

fn id_of(docs: &DocumentState, key: &DocumentKey) -> Uuid {
    let DocumentKey::Symbol(path) = key else {
        panic!("a symbol: {key:?}");
    };
    docs.symbol_editors[path].draft.file.file_uuid
}

#[test]
fn the_document_opened_first_keeps_the_id_two_claim() {
    let shared = Uuid::from_u128(7);
    let mut docs = docs();
    let original = hold_symbol(&mut docs, "z.snxsym", shared);
    let copy = hold_symbol(&mut docs, "a.snxsym", shared);

    let repairs = docs.repair_document_ids(&[original.clone(), copy.clone()], &mut UuidV7Ids);

    assert_eq!(repairs.len(), 1);
    let repair = &repairs[0];
    assert_eq!(repair.key, copy, "the order of opening, not of names");
    let said = repair.repeated.as_ref().expect("a repeated id");
    assert_eq!(
        (said.document.as_str(), said.owner.as_str()),
        ("a.snxsym", "z.snxsym")
    );
    assert_eq!(repair.sheet_was, None, "no sheet: no waiver names it");
    assert_eq!(id_of(&docs, &original), shared);
    assert_eq!(id_of(&docs, &copy), repair.id.as_uuid());
    let DocumentKey::Symbol(path) = &copy else {
        unreachable!()
    };
    assert!(!docs.symbol_editors[path].is_dirty(), "not an edit");

    // Each has an id of its own now: nothing is left to repair.
    let left = docs.repair_document_ids(&[copy, original], &mut UuidV7Ids);
    assert!(left.is_empty());
}

/// The ids are the caller's, one per document in the order of opening; two
/// spellings of one file share theirs.
#[test]
fn the_new_ids_are_drawn_from_the_callers_source_in_the_order_of_opening() {
    let mut docs = docs();
    let project = docs.projects[0].id;
    docs.apply_case_probe(project, CaseProbeOutcome::Decided(true));
    let shared = Uuid::from_u128(7);
    let original = hold_symbol(&mut docs, "z.snxsym", shared);
    let copy = hold_symbol(&mut docs, "y.snxsym", shared);
    let [lower, upper, other] =
        ["a.snxsym", "A.snxsym", "b.snxsym"].map(|name| hold_symbol(&mut docs, name, Uuid::nil()));
    let opened = [original, copy, lower, upper, other];

    let repairs = docs.repair_document_ids(&opened, &mut SequentialIds::default());

    let keys: Vec<_> = repairs.iter().map(|repair| repair.key.clone()).collect();
    assert_eq!(keys, opened[1..]);
    let ids: Vec<_> = repairs.iter().map(|repair| repair.id.as_uuid()).collect();
    assert_eq!(ids, [1, 2, 2, 3].map(Uuid::from_u128));
}

#[test]
fn a_document_without_an_id_is_given_one() {
    let mut docs = docs();
    let key = hold_symbol(&mut docs, "a.snxsym", Uuid::nil());

    let repairs = docs.repair_document_ids(&[], &mut UuidV7Ids);

    assert_eq!(repairs.len(), 1);
    assert!(repairs[0].repeated.is_none(), "nothing to say");
    assert!(!id_of(&docs, &key).is_nil());
    assert!(docs.repair_document_ids(&[], &mut UuidV7Ids).is_empty());
}

#[test]
fn a_project_read_without_an_id_is_given_one_and_keeps_it() {
    let mut data = docs().projects[0].data.clone();
    data.document_id = None;
    give_read_project_an_id(&mut data, &mut UuidV7Ids);
    let given = data.document_id;
    assert!(given.is_some());
    give_read_project_an_id(&mut data, &mut UuidV7Ids);
    assert_eq!(data.document_id, given);
}

/// The project with one net waiver filed under the sheet id `sheet`.
fn with_waiver(sheet: Uuid) -> (DocumentState, PathBuf) {
    let mut docs = docs();
    let waiver = ErcWaiver {
        rule_id: "builtin::unused_pin".into(),
        objects: vec![format!("net:GND@{sheet}")],
        reason: "accepted".into(),
        ..Default::default()
    };
    docs.projects[0].data.rules = Some(ProjectRules {
        erc_waivers: vec![waiver],
        ..Default::default()
    });
    let path = docs.projects[0].path.clone();
    (docs, path)
}

fn waived(docs: &DocumentState) -> Vec<String> {
    let rules = docs.projects[0].data.rules.as_ref().expect("rules");
    (rules.erc_waivers.iter())
        .flat_map(|waiver| waiver.objects.clone())
        .collect()
}

#[test]
fn waivers_move_with_a_save_as_and_are_copied_for_a_duplicate() {
    let (old, new) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let (at_old, at_new) = (format!("net:GND@{old}"), format!("net:GND@{new}"));
    for (how, expected) in [
        (WaiverFollow::Move, vec![at_new.clone()]),
        (WaiverFollow::Copy, vec![at_old.clone(), at_new]),
    ] {
        let (mut docs, file) = with_waiver(old);
        let project = docs.projects[0].id;
        let rekeyed = docs.rekey_waivers(project, old, new, how).expect("one");
        assert_eq!(rekeyed.changed, 1);
        assert_eq!(
            waived(&docs),
            std::slice::from_ref(&at_old),
            "nothing stored yet"
        );
        assert!(!docs.is_document_dirty(&file));

        docs.store_rekeyed_waivers(rekeyed);

        let mut held = waived(&docs);
        held.sort();
        assert_eq!(held, expected);
        assert!(docs.is_document_dirty(&file));
    }
}

/// The open sheet takes the id in the copy's bytes, and says which id the
/// waivers named before, when it had one.
#[test]
fn a_sheet_saved_as_a_copy_takes_the_id_of_its_bytes() {
    use signex_engine::Engine;
    use signex_types::schematic::SchematicSheet;

    let path = Path::new("/w/foo/b.snxsch");
    let (old, new) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let bytes = {
        let engine = Engine::new(SchematicSheet::default()).expect("it opens");
        let text = engine.serialize_as_copy_with_extents(new, |_| None);
        text.expect("it encodes").into_bytes()
    };
    for (was, told) in [(old, Some((old, new))), (Uuid::nil(), None), (new, None)] {
        let mut docs = docs();
        let sheet = SchematicSheet {
            uuid: was,
            ..Default::default()
        };
        let engine = Engine::new(sheet).expect("it opens");
        docs.engines.insert(path.to_path_buf(), engine);
        assert_eq!(docs.take_saved_copy_id(path, &bytes), told);
        assert_eq!(docs.engines[path].document().uuid, new);
    }
    let mut docs = docs();
    assert_eq!(docs.take_saved_copy_id(path, &bytes), None, "not open");
}

#[test]
fn waivers_of_another_sheet_stay_as_they_are() {
    let (docs, _) = with_waiver(Uuid::from_u128(3));
    let project = docs.projects[0].id;
    let (old, new) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let rekeyed = docs.rekey_waivers(project, old, new, WaiverFollow::Move);
    assert!(rekeyed.is_none());
}
