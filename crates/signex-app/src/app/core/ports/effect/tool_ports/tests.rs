//! Each library slice effect reaches its port once under admission's own
//! stamp, is `Unsupported` in a host without that port, and is `Lost` when
//! the port drops its reply.

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use signex_commands::admission::{Subject, unrestricted};
use signex_io::{EffectScope, Lost, Reply, StoreKey, answer_inline};
use signex_library::ports::conformance::{manifest, row};
use signex_library::ports::fakes::{
    MemoryDistributors, MemoryLibraries, MemoryVault, ScriptedConverter,
};
use signex_library::ports::{
    ConversionEnd, ConverterFailure, ConverterRun, CredentialChange, CredentialName,
    CredentialOutcome, CredentialVault, DistributorAnswer, DistributorOutcome, DistributorRequest,
    DistributorService, ForeignConverter, LibraryAnswer, LibraryChange, LibraryOutcome,
    LibraryQuestion, LibraryReply, LibraryRequest, LibraryStore, MountAccess, Secret,
};
use signex_library::{DistributorSource, LibraryMode};

use super::super::tests::probe_ports;
use super::super::{Effect, EffectResult, InstalledPorts, PortSet, perform};
use crate::app::core::ports::admission::{Admission, Admitted};

fn library() -> StoreKey {
    StoreKey::root("/parts/L.snxlib").expect("a key")
}

/// The required test ports, with the library slice's ports of `set`.
fn ports_with(set: PortSet) -> InstalledPorts {
    let mut ports = probe_ports(None);
    ports.tools = set.tools;
    ports
}

fn library_stamp() -> Admitted {
    let (membership, user) = unrestricted();
    Admission::desktop(membership)
        .0
        .admit_library_save(&Subject::person(user), library())
        .expect("admitted")
}

fn run(ports: &InstalledPorts, stamp: &Admitted, effect: Effect) -> Result<EffectResult, Lost> {
    let issued = effect.issue(stamp).expect("the stamp issues it");
    answer_inline(|reply| perform(ports, issued, reply))
}

/// One effect of each port, with the stamp admission gives a person for it.
fn one_per_port() -> [(Admitted, Effect); 4] {
    let (membership, user) = unrestricted();
    let admission = Admission::desktop(membership).0;
    let person = Subject::person(user);
    let mount = LibraryRequest::Mount {
        library: library(),
        access: MountAccess::ReadWrite,
    };
    let test_key = DistributorRequest::TestKey {
        source: DistributorSource::Mouser,
        key: Secret::new("good".into()),
    };
    let forget = CredentialChange::Forget(CredentialName::MouserKey);
    let conversion = ConverterRun {
        output: library(),
        program: "converter".into(),
        args: Vec::new(),
        folder: "/".into(),
        silence: Duration::from_secs(1),
        stdout_cap: 1 << 10,
        cancel: Arc::default(),
        lines: channel().0,
    };
    [
        (library_stamp(), Effect::UseLibrary(mount)),
        (
            admission.admit_distributor(&person).expect("admitted"),
            Effect::AskDistributor(test_key),
        ),
        (
            admission.admit_credentials(&person).expect("admitted"),
            Effect::ChangeCredential(forget),
        ),
        (
            admission
                .admit_converter(&person, library())
                .expect("admitted"),
            Effect::RunConverter(conversion),
        ),
    ]
}

fn memory_library() -> MemoryLibraries {
    MemoryLibraries::default().with_library(library(), manifest(LibraryMode::default()))
}

#[test]
fn each_effect_completes_with_its_ports_answer() {
    let ended = ConversionEnd {
        code: Some(0),
        status: "exit status: 0".into(),
        stderr_tail: String::new(),
        output_held: false,
    };
    let converter = ScriptedConverter {
        lines: Vec::new(),
        end: ended.clone(),
    };
    let distributors = MemoryDistributors::new([].into(), "good", "DigiKey");
    let ports = ports_with(
        PortSet::default()
            .with_library_store(Box::new(memory_library()))
            .with_distributors(Box::new(distributors))
            .with_credential_vault(Box::new(MemoryVault::default()))
            .with_foreign_converter(Box::new(converter)),
    );

    let [opened, tested, forgotten, converted] =
        one_per_port().map(|(stamp, effect)| run(&ports, &stamp, effect));

    assert!(matches!(
        opened,
        Ok(EffectResult::LibraryAnswered(Ok(LibraryAnswer::Mounted(_))))
    ));
    assert!(matches!(
        tested,
        Ok(EffectResult::DistributorAnswered(Ok(
            DistributorAnswer::KeyWorks
        )))
    ));
    assert!(matches!(
        forgotten,
        Ok(EffectResult::CredentialChanged(Ok(())))
    ));
    assert!(matches!(
        converted,
        Ok(EffectResult::ConverterEnded(Ok(end))) if end == ended
    ));
}

#[test]
fn a_host_without_the_ports_answers_unsupported() {
    let ports = ports_with(PortSet::default());

    for (stamp, effect) in one_per_port() {
        let answer = run(&ports, &stamp, effect);
        assert!(
            matches!(answer, Ok(EffectResult::Unsupported(_))),
            "{:?}",
            stamp.purpose()
        );
    }
}

/// Drops every reply unsent, as an adapter that lost its work would.
struct Dropping;

impl LibraryStore for Dropping {
    fn run(&self, _: &EffectScope, _: LibraryRequest, _: Reply<LibraryOutcome>) {}
}

impl DistributorService for Dropping {
    fn run(&self, _: &EffectScope, _: DistributorRequest, _: Reply<DistributorOutcome>) {}
}

impl CredentialVault for Dropping {
    fn change(&self, _: &EffectScope, _: CredentialChange, _: Reply<CredentialOutcome>) {}
}

impl ForeignConverter for Dropping {
    fn convert(
        &self,
        _: &EffectScope,
        _: ConverterRun,
        _: Reply<Result<ConversionEnd, ConverterFailure>>,
    ) {
    }
}

#[test]
fn a_port_that_drops_its_reply_completes_lost() {
    let ports = ports_with(
        PortSet::default()
            .with_library_store(Box::new(Dropping))
            .with_distributors(Box::new(Dropping))
            .with_credential_vault(Box::new(Dropping))
            .with_foreign_converter(Box::new(Dropping)),
    );

    for (stamp, effect) in one_per_port() {
        let lost = run(&ports, &stamp, effect).err();
        assert_eq!(lost, Some(Lost), "{:?}", stamp.purpose());
    }
}

/// What a change wrote is what the next effect on that library reads.
#[test]
fn effects_on_one_library_see_what_the_earlier_ones_wrote() {
    let ports = ports_with(PortSet::default().with_library_store(Box::new(memory_library())));
    let stamp = library_stamp();
    let write = |change| LibraryRequest::Write {
        library: library(),
        change,
        message: "test".into(),
    };
    let insert = LibraryChange::InsertRow {
        table: "R".into(),
        row: Box::new(row("R-1")),
    };
    let mount = LibraryRequest::Mount {
        library: library(),
        access: MountAccess::ReadWrite,
    };
    for request in [
        mount,
        write(LibraryChange::CreateTable("R".into())),
        write(insert),
    ] {
        let done = run(&ports, &stamp, Effect::UseLibrary(request));
        assert!(matches!(done, Ok(EffectResult::LibraryAnswered(Ok(_)))));
    }

    let ask = LibraryRequest::Read {
        library: library(),
        questions: vec![LibraryQuestion::Table("R".into())],
    };
    let Ok(EffectResult::LibraryAnswered(Ok(LibraryAnswer::Read(answers)))) =
        run(&ports, &stamp, Effect::UseLibrary(ask))
    else {
        panic!("the library reads");
    };

    assert!(matches!(
        &answers[..],
        [Ok(LibraryReply::Table(rows))] if rows[0].internal_pn.as_str() == "R-1"
    ));
}
