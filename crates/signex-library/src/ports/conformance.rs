//! What every implementation of the library slice's ports does, run by each
//! adapter's tests over one that answers inside the call (ADR-0006, "Crates
//! of the IO path": a conformance suite behind a test-support feature). A
//! broken rule panics.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};

use chrono::{DateTime, Utc};
use signex_io::{ActorId, BindEpoch, Confine, EffectScope, OriginClass, StoreKey, answer_inline};
use uuid::Uuid;

use super::{
    ConverterFailure, ConverterLine, ConverterRun, CredentialChange, CredentialName,
    CredentialVault, DistributorAnswer, DistributorOutcome, DistributorRequest, DistributorService,
    ForeignConverter, LibraryAnswer, LibraryChange, LibraryOutcome, LibraryQuestion, LibraryReply,
    LibraryRequest, LibraryStore, LibraryWritten, LockAsk, MountAccess, MountedLibrary, RowAt,
    RowsToRefresh, Secret,
};
use crate::adapter::LibraryError;
use crate::component::{ComponentRow, DatasheetRef, PlmReserved};
use crate::distributor::DistributorSource;
use crate::identity::{ComponentClass, InternalPn};
use crate::lifecycle::LifecycleState;
use crate::manifest::{LibraryMeta, LibraryMode, Manifest, UsersConfig, WorkflowConfig};
use crate::manufacturer::{DistributorListing, ManufacturerPart};
use crate::param::ParamMap;
use crate::picture_asset::{PICTURE_ASSET_DIR, PictureFile};
use crate::primitive::PrimitiveRef;

/// A person's scope that reads and writes `library` alone.
///
/// # Panics
///
/// Never for a key a store root can have.
pub fn scope_of(library: &StoreKey) -> EffectScope {
    scope_over(library, library)
}

/// A person's scope that reads `library` and writes nothing of it.
///
/// # Panics
///
/// Never for a key a store root can have.
pub fn reading_scope_of(library: &StoreKey) -> EffectScope {
    scope_over(library, &library.join(".nowhere").expect("a key"))
}

fn scope_over(read: &StoreKey, write: &StoreKey) -> EffectScope {
    let confine = Confine::new([read.clone()], [write.clone()]).expect("a confine");
    let actor = ActorId::opaque("conformance").expect("an actor");
    EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::NONE)
}

/// A scope that reaches no library of a suite.
fn elsewhere() -> EffectScope {
    scope_of(&StoreKey::root("/conformance-elsewhere").expect("a key"))
}

/// An id no other call in this process gave. Counted, not random: this crate
/// is a domain crate, and `--all-features` builds this module into it.
fn next_id() -> Uuid {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let count = u128::from(LAST.fetch_add(1, Ordering::Relaxed)) + 1;
    Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_0000 | count)
}

/// The time the suites and fakes write.
pub(super) fn test_time() -> DateTime<Utc> {
    DateTime::UNIX_EPOCH + chrono::Duration::days(20_000)
}

/// The header of a library kept in `mode`.
pub fn manifest(mode: LibraryMode) -> Manifest {
    Manifest {
        library: LibraryMeta {
            name: "Conformance".into(),
            library_id: next_id(),
            description: None,
        },
        mode,
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        tables: Vec::new(),
    }
}

/// A row named `pn` that one distributor lists.
pub fn row(pn: &str) -> ComponentRow {
    let now = test_time();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: next_id(),
        internal_pn: InternalPn::new(pn),
        class: ComponentClass::new("resistor"),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(next_id(), next_id()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", pn),
        alternates: Vec::new(),
        supply: vec![DistributorListing::new("Mouser", "M-1")],
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0; 32],
        server_revision: None,
    }
}

/// Run `request` and take its answer.
///
/// # Panics
///
/// The store did not answer inside the call.
pub fn ask(
    store: &dyn LibraryStore,
    scope: &EffectScope,
    request: LibraryRequest,
) -> LibraryOutcome {
    answer_inline(|reply| store.run(scope, request, reply)).expect("answered inline")
}

/// Open `library` within its own scope.
///
/// # Panics
///
/// It did not open.
pub fn mount(store: &dyn LibraryStore, library: &StoreKey, access: MountAccess) -> MountedLibrary {
    let request = LibraryRequest::Mount {
        library: library.clone(),
        access,
    };
    match ask(store, &scope_of(library), request) {
        Ok(LibraryAnswer::Mounted(mounted)) => *mounted,
        other => panic!("the library opens: {other:?}"),
    }
}

/// Make `change` in the open `library` within its own scope.
///
/// # Errors
///
/// As the store refuses it.
///
/// # Panics
///
/// The store answered another request.
pub fn change(
    store: &dyn LibraryStore,
    library: &StoreKey,
    change: LibraryChange,
) -> Result<LibraryWritten, LibraryError> {
    let written = ask(store, &scope_of(library), write_of(library, change))?;
    match written {
        LibraryAnswer::Written { written, .. } => Ok(written),
        other => panic!("a write answers what was written: {other:?}"),
    }
}

fn write_of(library: &StoreKey, change: LibraryChange) -> LibraryRequest {
    LibraryRequest::Write {
        library: library.clone(),
        change,
        message: "conformance".into(),
    }
}

/// The answers of the open `library` to `questions`.
///
/// # Panics
///
/// The library is not open.
pub fn read(
    store: &dyn LibraryStore,
    library: &StoreKey,
    questions: Vec<LibraryQuestion>,
) -> Vec<Result<LibraryReply, LibraryError>> {
    let request = LibraryRequest::Read {
        library: library.clone(),
        questions,
    };
    match ask(store, &reading_scope_of(library), request) {
        Ok(LibraryAnswer::Read(answers)) => answers,
        other => panic!("the library reads: {other:?}"),
    }
}

/// Every rule of the port, over a store that can open the empty, writable
/// `library` and has not yet.
///
/// # Panics
///
/// On a broken rule.
pub fn library_store_keeps_its_contract(store: &dyn LibraryStore, library: &StoreKey) {
    a_library_that_is_not_open_answers_nothing(store, library);
    assert!(read_tables_once(store, library).is_empty());
    // Read once, it is still not open.
    a_library_that_is_not_open_answers_nothing(store, library);
    let opened = mount(store, library, MountAccess::ReadWrite);
    assert!(!opened.read_only);
    assert_eq!(
        mount(store, library, MountAccess::ReadWrite),
        opened,
        "opening it again says the same"
    );
    a_scope_that_does_not_reach_it_is_refused(store, library);
    a_row_is_kept_and_a_stale_write_refused(store, library);
    a_file_is_replaced_only_as_it_was_read(store, library);
    a_picture_is_never_stored_over_another(store, library);
    if !opened.on_server {
        a_library_kept_in_files_locks_no_row(store, library);
    }
    nothing_left_out_is_told_of(store, library);
    an_open_library_stays_open_as_it_is(store, library);
    release(store, library);
    a_library_opened_read_only_keeps_what_it_has(store, library);
    a_library_that_is_not_open_answers_nothing(store, library);
}

/// No commit of the contract leaves a file out.
fn nothing_left_out_is_told_of(store: &dyn LibraryStore, library: &StoreKey) {
    let answer = read(store, library, vec![LibraryQuestion::HeldBack]).pop();
    assert!(
        matches!(&answer, Some(Ok(LibraryReply::HeldBack(files))) if files.is_empty()),
        "{answer:?}"
    );
}

fn release(store: &dyn LibraryStore, library: &StoreKey) {
    let request = LibraryRequest::Release {
        library: library.clone(),
    };
    let released = ask(store, &scope_of(library), request);
    assert!(
        matches!(released, Ok(LibraryAnswer::Released { .. })),
        "{released:?}"
    );
}

/// Neither a mount of another kind nor a read of its own changes the
/// library open for writing.
fn an_open_library_stays_open_as_it_is(store: &dyn LibraryStore, library: &StoreKey) {
    for access in [MountAccess::ReadOnly, MountAccess::ReadOnlyWithoutHistory] {
        mount_is_refused(store, library, access);
    }
    assert_eq!(read_tables_once(store, library), ["R"]);

    let table = |name: &str| LibraryChange::CreateTable(name.into());
    change(store, library, table("S")).expect("it is still open for writing");
    assert_eq!(read_tables_once(store, library), ["R", "S"]);
}

fn mount_is_refused(store: &dyn LibraryStore, library: &StoreKey, access: MountAccess) {
    let request = LibraryRequest::Mount {
        library: library.clone(),
        access,
    };
    let refused = ask(store, &scope_of(library), request);
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
}

fn read_tables_once(store: &dyn LibraryStore, library: &StoreKey) -> Vec<String> {
    let request = LibraryRequest::ReadOnce {
        library: library.clone(),
        questions: vec![LibraryQuestion::Tables],
    };
    match ask(store, &reading_scope_of(library), request) {
        Ok(LibraryAnswer::Read(answers)) => tables_of(answers),
        other => panic!("the library reads: {other:?}"),
    }
}

fn is_not_open<T>(answer: &Result<T, LibraryError>) -> bool {
    matches!(answer, Err(LibraryError::NotFound(_)))
}

fn a_library_that_is_not_open_answers_nothing(store: &dyn LibraryStore, library: &StoreKey) {
    let read = LibraryRequest::Read {
        library: library.clone(),
        questions: vec![LibraryQuestion::Tables],
    };
    assert!(is_not_open(&ask(store, &scope_of(library), read)));
    let written = change(store, library, LibraryChange::CreateTable("R".into()));
    assert!(is_not_open(&written));
}

fn a_scope_that_does_not_reach_it_is_refused(store: &dyn LibraryStore, library: &StoreKey) {
    let table = || write_of(library, LibraryChange::CreateTable("outside".into()));
    let read = LibraryRequest::Read {
        library: library.clone(),
        questions: vec![LibraryQuestion::Tables],
    };
    let read_once = LibraryRequest::ReadOnce {
        library: library.clone(),
        questions: vec![LibraryQuestion::Tables],
    };
    for (scope, request) in [
        (elsewhere(), read),
        (elsewhere(), read_once),
        (elsewhere(), table()),
        (reading_scope_of(library), table()),
    ] {
        let refused = ask(store, &scope, request);
        assert!(
            matches!(refused, Err(LibraryError::Unauthorized(_))),
            "{refused:?}"
        );
    }
    let tables = read_tables(store, library);
    assert!(tables.is_empty(), "nothing was written: {tables:?}");
}

fn read_tables(store: &dyn LibraryStore, library: &StoreKey) -> Vec<String> {
    tables_of(read(store, library, vec![LibraryQuestion::Tables]))
}

fn tables_of(mut answers: Vec<Result<LibraryReply, LibraryError>>) -> Vec<String> {
    match answers.pop() {
        Some(Ok(LibraryReply::Tables(tables))) => tables,
        other => panic!("the tables read: {other:?}"),
    }
}

fn read_row(store: &dyn LibraryStore, library: &StoreKey, at: &RowAt) -> Option<ComponentRow> {
    match read(store, library, vec![LibraryQuestion::Row(at.clone())]).pop() {
        Some(Ok(LibraryReply::Row(row))) => Some(*row),
        Some(Err(LibraryError::NotFound(_))) => None,
        other => panic!("the row reads: {other:?}"),
    }
}

fn update(row: &ComponentRow) -> LibraryChange {
    LibraryChange::UpdateRow {
        table: "R".into(),
        row: Box::new(row.clone()),
        assets: Vec::new(),
    }
}

fn a_row_is_kept_and_a_stale_write_refused(store: &dyn LibraryStore, library: &StoreKey) {
    let new = row("R-1");
    let at = RowAt {
        table: "R".into(),
        row: new.row_id.into(),
    };
    change(store, library, LibraryChange::CreateTable("R".into())).expect("the table is made");
    let insert = LibraryChange::InsertRow {
        table: "R".into(),
        row: Box::new(new),
    };
    change(store, library, insert).expect("the row is added");

    let missing = RowAt {
        table: "R".into(),
        row: next_id().into(),
    };
    let questions = vec![
        LibraryQuestion::Tables,
        LibraryQuestion::Row(missing),
        LibraryQuestion::Row(at.clone()),
    ];
    let answers = read(store, library, questions);
    assert!(
        matches!(
            &answers[..],
            [
                Ok(LibraryReply::Tables(_)),
                Err(LibraryError::NotFound(_)),
                Ok(LibraryReply::Row(_))
            ]
        ),
        "each question has its own answer, in order: {answers:?}"
    );

    let first = read_row(store, library, &at).expect("the row is there");
    let mut edited = first.clone();
    edited.description = "edited".into();
    let written = change(store, library, update(&edited)).expect("the row is written");
    assert!(matches!(written, LibraryWritten::Row(_)), "{written:?}");

    let mut stale = first.clone();
    stale.description = "stale".into();
    let refused = change(store, library, update(&stale));
    assert!(
        matches!(refused, Err(LibraryError::RowChanged { .. })),
        "{refused:?}"
    );
    let stored = read_row(store, library, &at).expect("the row is there");
    assert_eq!(stored.description, "edited", "the stale write left it");

    let delete = |base| LibraryChange::DeleteRow {
        at: at.clone(),
        base,
    };
    let refused = change(store, library, delete(first.server_revision));
    assert!(matches!(refused, Err(LibraryError::RowChanged { .. })));
    change(store, library, delete(stored.server_revision)).expect("the row is deleted");
    assert_eq!(read_row(store, library, &at), None);
}

fn replace(path: &str, read: Option<&[u8]>, bytes: &[u8]) -> LibraryChange {
    LibraryChange::ReplaceFile {
        path: PathBuf::from(path),
        read: read.map(<[u8]>::to_vec),
        bytes: bytes.to_vec(),
    }
}

fn a_file_is_replaced_only_as_it_was_read(store: &dyn LibraryStore, library: &StoreKey) {
    let changed = |current: &[u8]| LibraryWritten::FileChanged {
        current: Some(current.to_vec()),
    };
    let write = |read, bytes| change(store, library, replace("notes.txt", read, bytes));

    assert_eq!(write(None, b"one").expect("made"), LibraryWritten::Done);
    let made_twice = write(None, b"two").expect("answered");
    assert_eq!(made_twice, changed(b"one"), "a new file replaces none");
    let replaced = write(Some(b"one"), b"two").expect("replaced");
    assert_eq!(replaced, LibraryWritten::Done);
    let stale = write(Some(b"one"), b"three").expect("answered");
    assert_eq!(stale, changed(b"two"), "what is there comes back");

    for outside in ["../notes.txt", "/notes.txt", "a/../../notes.txt"] {
        let refused = change(store, library, replace(outside, None, b"x"));
        assert!(refused.is_err(), "{outside} is not in the library's folder");
    }
}

fn a_picture_is_never_stored_over_another(store: &dyn LibraryStore, library: &StoreKey) {
    let picture = |name: &str, bytes: &[u8]| -> PictureFile {
        (format!("{PICTURE_ASSET_DIR}/{name}"), Arc::from(bytes))
    };
    let keep = |pictures| change(store, library, LibraryChange::StorePictures(pictures));

    for _ in 0..2 {
        let stored = keep(vec![picture("a.png", b"a")]).expect("stored");
        assert!(matches!(stored, LibraryWritten::Committed(_)), "{stored:?}");
    }
    let refused = keep(vec![picture("b.png", b"b"), picture("a.png", b"other")]);
    assert!(
        matches!(refused, Err(LibraryError::Conflict(_))),
        "{refused:?}"
    );
    let (b, _) = picture("b.png", b"b");
    let made = change(store, library, replace(&b, None, b"new")).expect("answered");
    assert_eq!(made, LibraryWritten::Done, "the refused ones left no file");
}

fn a_library_kept_in_files_locks_no_row(store: &dyn LibraryStore, library: &StoreKey) {
    let at = RowAt {
        table: "R".into(),
        row: next_id().into(),
    };
    for asked in [
        LockAsk::Take(at.clone()),
        LockAsk::Renew(at.clone()),
        LockAsk::ReleaseWithNextWrite(at.clone()),
        LockAsk::Release(at.clone()),
        LockAsk::TakeForWrite(at.clone()),
        LockAsk::ReleaseAfterWrite(at),
        LockAsk::List,
    ] {
        let request = LibraryRequest::Lock {
            library: library.clone(),
            ask: asked,
        };
        let refused = ask(store, &scope_of(library), request);
        assert!(
            matches!(refused, Err(LibraryError::Backend(_))),
            "{refused:?}"
        );
    }
}

fn a_library_opened_read_only_keeps_what_it_has(store: &dyn LibraryStore, library: &StoreKey) {
    for access in [MountAccess::ReadOnly, MountAccess::ReadOnlyWithoutHistory] {
        assert!(mount(store, library, access).read_only);
        let refused = change(store, library, LibraryChange::CreateTable("no".into()));
        assert!(
            matches!(refused, Err(LibraryError::ReadOnly { .. })),
            "{refused:?}"
        );
        assert_eq!(read_tables(store, library), ["R", "S"]);
        mount_is_refused(store, library, MountAccess::ReadWrite);
        release(store, library);
    }
}

/// Every rule of the port, over a vault that keeps nothing yet. `kept` looks
/// at what it holds.
///
/// # Panics
///
/// On a broken rule.
pub fn credential_vault_keeps_its_contract(
    vault: &dyn CredentialVault,
    kept: &dyn Fn(&CredentialName) -> Option<String>,
) {
    let do_it = |change| {
        answer_inline(|reply| vault.change(&elsewhere(), change, reply)).expect("answered inline")
    };
    let keep = |name: &CredentialName, secret: &str| {
        do_it(CredentialChange::Keep {
            name: name.clone(),
            secret: Secret::new(secret.into()),
        })
    };
    let token = |account: &str| CredentialName::LibraryToken {
        account: account.into(),
    };
    let names = [
        CredentialName::MouserKey,
        CredentialName::DigiKeySignIn,
        token("https://a.example x"),
        token("https://b.example x"),
    ];
    for (at, name) in names.iter().enumerate() {
        assert_eq!(keep(name, "earlier"), Ok(()));
        assert_eq!(keep(name, &format!("secret {at}")), Ok(()));
    }
    for (at, name) in names.iter().enumerate() {
        assert_eq!(kept(name), Some(format!("secret {at}")), "{name:?}");
    }
    let [first, rest @ ..] = &names;
    assert_eq!(do_it(CredentialChange::Forget(first.clone())), Ok(()));
    assert_eq!(kept(first), None);
    assert!(rest.iter().all(|name| kept(name).is_some()));
    let again = do_it(CredentialChange::Forget(first.clone()));
    assert_eq!(again, Ok(()), "nothing kept is no error");
}

/// Every rule of the port, over a service that can price the one row of
/// `library`, takes `good_key` alone and signs its person in. `stored`
/// counts the prices the library holds from it.
///
/// # Panics
///
/// On a broken rule.
pub fn distributor_service_keeps_its_contract(
    service: &dyn DistributorService,
    library: &StoreKey,
    good_key: &str,
    stored: &dyn Fn() -> usize,
) {
    let run = |scope: &EffectScope, request| -> DistributorOutcome {
        answer_inline(|reply| service.run(scope, request, reply)).expect("answered inline")
    };
    let refresh = |rows, cancelled| DistributorRequest::Refresh {
        library: library.clone(),
        rows,
        enabled: vec![DistributorSource::Mouser],
        cancel: Arc::new(AtomicBool::new(cancelled)),
    };
    let report = |answer: DistributorOutcome| match answer {
        Ok(DistributorAnswer::Refreshed { report, .. }) => report,
        other => panic!("a refresh answers its report: {other:?}"),
    };

    for scope in [elsewhere(), reading_scope_of(library)] {
        let refused = run(&scope, refresh(RowsToRefresh::All, false));
        assert!(refused.is_err(), "outside the scope: {refused:?}");
    }
    let own = scope_of(library);
    assert!(report(run(&own, refresh(RowsToRefresh::All, true))).cancelled);
    let nobody = RowsToRefresh::Only(BTreeSet::from([next_id()]));
    let none = report(run(&own, refresh(nobody, false)));
    assert_eq!(none.rows_considered, 0);
    assert_eq!(stored(), 0, "nothing was stored so far");
    let all = report(run(&own, refresh(RowsToRefresh::All, false)));
    assert_eq!((all.rows_considered, all.store.stored), (1, 1));
    assert_eq!(stored(), 1);

    let test = |key: &str| {
        let key = Secret::new(key.into());
        let source = DistributorSource::Mouser;
        run(&elsewhere(), DistributorRequest::TestKey { source, key })
    };
    assert!(matches!(test(good_key), Ok(DistributorAnswer::KeyWorks)));
    let refused = test("hunter2").expect_err("another key does not work");
    assert!(!refused.contains("hunter2"), "{refused}");

    let sign_in = |cancelled| {
        let request = DistributorRequest::SignIn {
            source: DistributorSource::DigiKey,
            cancel: Arc::new(AtomicBool::new(cancelled)),
        };
        run(&elsewhere(), request)
    };
    assert!(matches!(sign_in(true), Ok(DistributorAnswer::Cancelled)));
    let signed_in = sign_in(false);
    assert!(
        matches!(signed_in, Ok(DistributorAnswer::SignedIn { .. })),
        "{signed_in:?}"
    );
}

/// Every rule of the port that no clock decides. `run` makes a run into
/// `output` that writes one line or more and ends by itself.
///
/// # Panics
///
/// On a broken rule.
pub fn foreign_converter_keeps_its_contract(
    converter: &dyn ForeignConverter,
    output: &StoreKey,
    run: &dyn Fn(Arc<AtomicBool>, Sender<ConverterLine>) -> ConverterRun,
) {
    let convert = |scope: &EffectScope, cancelled: bool| {
        let (lines, heard) = channel();
        let run = run(Arc::new(AtomicBool::new(cancelled)), lines);
        let ended = answer_inline(|reply| converter.convert(scope, run, reply));
        // Read after the answer: each line was sent before it.
        (
            ended.expect("answered inline"),
            heard.try_iter().collect::<Vec<_>>(),
        )
    };

    for scope in [elsewhere(), reading_scope_of(output)] {
        let refused = convert(&scope, false);
        assert_eq!(refused, (Err(ConverterFailure::OutsideScope), Vec::new()));
    }
    let (stopped, _) = convert(&scope_of(output), true);
    assert_eq!(stopped, Err(ConverterFailure::Cancelled));
    let (ended, lines) = convert(&scope_of(output), false);
    assert_eq!(ended.expect("it ends by itself").code, Some(0));
    assert!(!lines.is_empty(), "its lines come before the answer");
}

#[cfg(test)]
mod tests {
    use super::super::ConversionEnd;
    use super::super::fakes::{
        MemoryDistributors, MemoryLibraries, MemoryVault, ScriptedConverter,
    };
    use super::*;
    use std::time::Duration;

    fn library() -> StoreKey {
        StoreKey::root("/parts/L.snxlib").expect("a key")
    }

    #[test]
    fn the_library_fake_keeps_the_contract() {
        let manifest = manifest(LibraryMode::default());
        let store = MemoryLibraries::default().with_library(library(), manifest);

        library_store_keeps_its_contract(&store, &library());
    }

    #[test]
    fn the_vault_fake_keeps_the_contract() {
        let vault = MemoryVault::default();

        credential_vault_keeps_its_contract(&vault, &|name| vault.kept(name));
    }

    #[test]
    fn the_distributor_fake_keeps_the_contract() {
        let service = MemoryDistributors::new([next_id()].into(), "good", "DigiKey");

        distributor_service_keeps_its_contract(&service, &library(), "good", &|| service.stored());
    }

    #[test]
    fn the_converter_fake_keeps_the_contract() {
        let converter = ScriptedConverter {
            lines: vec!["{}".into()],
            end: ConversionEnd {
                code: Some(0),
                status: "exit status: 0".into(),
                stderr_tail: String::new(),
                output_held: false,
            },
        };

        foreign_converter_keeps_its_contract(&converter, &library(), &|cancel, lines| {
            ConverterRun {
                output: library(),
                program: "converter".into(),
                args: Vec::new(),
                folder: "/".into(),
                silence: Duration::from_secs(1),
                stdout_cap: 1 << 10,
                cancel,
                lines,
            }
        });
    }
}
