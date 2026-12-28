//! The package sink counts a place only under the project's own root key,
//! and its stamp reaches no key outside the run's folder.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use signex_commands::capability::Capability;
use signex_i18n::{I18n, Translatable};
use signex_io::{
    ActorId, ArtifactOutcome, ArtifactSink, ArtifactWrite, BindEpoch, Confine, EffectScope,
    OriginClass, PickedFileWrite, PickedFolderOutcome, PickedFolderWrite, PlaceKind, Placement,
    ProbeOutcome, Reply, StoreKey,
};

use super::SinkDisk;
use crate::app::core::ports::admission::{Admitted, EffectTarget};
use crate::app::core::ports::effect::{InstalledPorts, Performer};
use crate::app::root_binding::folder_key;
use crate::configure::native::native_ports;

const PROJECT: &str = "/proj";
const OUT: &str = "/proj/out";

/// A sink that places the run's folder under `out_root` and every other
/// probe under `root`, and records any write.
struct PlacingSink {
    out_root: StoreKey,
    root: StoreKey,
    wrote: Arc<AtomicBool>,
}

impl ArtifactSink for PlacingSink {
    fn write(&self, _scope: &EffectScope, _write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        self.wrote.store(true, Ordering::SeqCst);
        reply.send(Ok(()));
    }

    fn write_picked(
        &self,
        scope: &EffectScope,
        write: PickedFileWrite,
        reply: Reply<ArtifactOutcome>,
    ) {
        self.write(scope, write.file, reply);
    }

    fn write_picked_folder(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.wrote.store(true, Ordering::SeqCst);
        reply.send(Ok(()));
    }

    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.write_picked_folder(scope, write, reply);
    }

    fn make_folder(&self, _scope: &EffectScope, _folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        self.wrote.store(true, Ordering::SeqCst);
        reply.send(Ok(()));
    }

    /// The run's output folder lies under `out_root`; any place below it
    /// under `root`.
    fn probe(&self, _scope: &EffectScope, asked: StoreKey, reply: Reply<ProbeOutcome>) {
        let root = match asked == key(OUT) {
            true => self.out_root.clone(),
            false => self.root.clone(),
        };
        reply.send(Ok(Placement {
            root,
            below: vec![b"out".to_vec()],
            kind: PlaceKind::Folder,
            link: false,
        }));
    }
}

/// `why` as a Messages line reads in English.
fn text(why: &Translatable) -> String {
    why.render(I18n::en_us_ref())
}

fn key(path: &str) -> StoreKey {
    folder_key(Path::new(path)).expect("a key")
}

/// Ports whose sink places the run's folder under the project root and
/// every place below it under `root`, and whether it wrote.
fn ports_placing_under(root: &str) -> (InstalledPorts, Arc<AtomicBool>) {
    ports_placing(PROJECT, root)
}

/// Ports whose sink places the run's folder under `out_root` and every
/// place below it under `root`, and whether it wrote.
fn ports_placing(out_root: &str, root: &str) -> (InstalledPorts, Arc<AtomicBool>) {
    let wrote = Arc::new(AtomicBool::new(false));
    let sink = PlacingSink {
        out_root: key(out_root),
        root: key(root),
        wrote: Arc::clone(&wrote),
    };
    let ports = InstalledPorts::install(native_ports().with_artifact_sink(Box::new(sink)))
        .expect("every required port is given");
    (ports, wrote)
}

/// A person's `export` run stamped `Under` the run's output folder.
fn run_stamp() -> Admitted {
    let root = StoreKey::root("/").expect("a root");
    let confine = Confine::new([root.clone()], [root]).expect("a confine");
    let actor = ActorId::opaque("sink-disk-tests").expect("an actor id");
    let scope = EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::new(1));
    Admitted::for_effect_tests(scope, Capability::Export, EffectTarget::Under(key(OUT)))
}

/// The run's disk over `OUT`, which the sink places under the project root.
fn open<'p, 'a>(performer: &'p Performer<'a>) -> SinkDisk<'p, 'a> {
    let out = Path::new(OUT);
    let opened = SinkDisk::open(performer, Path::new(PROJECT), out, out);
    opened.unwrap_or_else(|why| panic!("the disk opens: {}", text(&why)))
}

#[test]
fn a_place_the_sink_puts_under_the_project_root_counts() {
    let (ports, _) = ports_placing_under(PROJECT);
    Performer::within(&ports, run_stamp(), |performer| {
        let disk = open(performer);
        let inner = Path::new(OUT).join("gerbers");
        assert!(disk.confined(&inner, Path::new(PROJECT)).is_ok());
    });
}

#[test]
fn a_place_the_sink_puts_under_another_bound_root_is_refused() {
    let (ports, wrote) = ports_placing_under("/other");
    Performer::within(&ports, run_stamp(), |performer| {
        let disk = open(performer);
        let inner = Path::new(OUT).join("gerbers");
        assert!(disk.confined(&inner, Path::new(PROJECT)).is_err());
        assert_eq!(disk.real_below(&inner, Path::new(PROJECT)), None);
        assert_eq!(
            disk.first_free(Path::new(OUT), "gerbers"),
            None,
            "never free"
        );
        let named = disk.real_name(&Path::new(OUT).join("a.gbr"));
        let why = text(&named.expect_err("refused"));
        assert!(
            why.contains("a bound folder other than the project's"),
            "{why}"
        );
    });
    assert!(!wrote.load(Ordering::SeqCst), "nothing was written");
}

/// The run's own folder, which is also its bound, placed under another
/// bound root: the disk does not open, says the folder is not inside the
/// project, and nothing is written.
#[test]
fn a_run_folder_the_sink_puts_under_another_bound_root_does_not_open() {
    let (ports, wrote) = ports_placing("/other", "/other");
    Performer::within(&ports, run_stamp(), |performer| {
        let out = Path::new(OUT);
        let opened = SinkDisk::open(performer, Path::new(PROJECT), out, out);
        let why = text(&opened.err().expect("refused"));
        assert!(why.contains("not inside the project folder"), "{why}");
    });
    assert!(!wrote.load(Ordering::SeqCst), "nothing was written");
}

#[test]
fn a_folder_outside_the_runs_output_folder_is_refused_when_issued() {
    let (ports, wrote) = ports_placing_under(PROJECT);
    Performer::within(&ports, run_stamp(), |performer| {
        // Making a folder asks no probe first: only `Effect::issue` stops it.
        let disk = open(performer);
        let made = disk.make_folders(Path::new("/elsewhere"));
        let why = text(&made.expect_err("refused"));
        assert!(
            why.contains("lies outside what the command was admitted for"),
            "{why}"
        );
    });
    assert!(!wrote.load(Ordering::SeqCst), "nothing was written");
}
