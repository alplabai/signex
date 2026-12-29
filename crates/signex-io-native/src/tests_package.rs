//! `NativeArtifactSink` writing a package as one operation, and deleting the
//! files of earlier runs under a second one (DECISIONS, 2026-12-28).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use signex_io::{
    ActorId, ArtifactSink, BindEpoch, ClearOutputs, Confine, EffectScope, OriginClass,
    PackageClear, PackageFile, PackageStop, PackageWrite, PackageWritten, PackageZip, StoreKey,
};

use crate::tests::{key_in, root_key, scope_for};
use crate::tests_artifacts::answer;
use crate::{NativeArtifactSink, ScopedFs};

fn sink_over(roots: impl IntoIterator<Item = StoreKey>) -> NativeArtifactSink {
    let fs = ScopedFs::open(roots).expect("the roots open");
    NativeArtifactSink::new(Arc::new(fs))
}

/// `names` into `out` below `dir`, each holding its own name.
fn package(dir: &Path, names: &[&str]) -> PackageWrite {
    let files = names.iter().map(|name| PackageFile {
        name: (*name).to_string(),
        bytes: name.as_bytes().to_vec(),
    });
    PackageWrite {
        project: root_key(dir),
        folder: key_in(dir, &["out"]),
        release: Vec::new(),
        files: files.collect(),
        zip: None,
        clear: None,
        is_check_only: false,
    }
}

/// The real places of `names`, each `/`-separated below `dir`.
fn real_places(dir: &Path, names: &[&str]) -> BTreeSet<StoreKey> {
    let real = std::fs::canonicalize(dir).expect("the real folder");
    let place = |name: &&str| key_in(&real, &name.split('/').collect::<Vec<_>>());
    names.iter().map(place).collect()
}

/// [`package`] that looks for the files `listed` names below `dir`.
fn clearing(dir: &Path, names: &[&str], listed: &[&str]) -> PackageWrite {
    let clear = PackageClear {
        job_folder: root_key(dir),
        listed: real_places(dir, listed),
    };
    PackageWrite {
        clear: Some(clear),
        ..package(dir, names)
    }
}

fn write(sink: &NativeArtifactSink, dir: &Path, write: PackageWrite) -> PackageWritten {
    answer(|reply| sink.write_package(&scope_for(dir), write, reply))
}

fn read(path: impl AsRef<Path>) -> Vec<u8> {
    std::fs::read(path).expect("a file")
}

#[test]
fn a_package_lands_its_files_and_then_its_zip() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over([root_key(dir.path())]);
    let zipped = PackageWrite {
        zip: Some(PackageZip {
            bytes: b"PK".to_vec(),
            beside: Some(key_in(dir.path(), &["out.zip"])),
        }),
        ..package(dir.path(), &["a.gbr", "Reports/b.csv"])
    };

    let done = write(&sink, dir.path(), zipped);

    let expected = PackageWritten {
        landed: 2,
        is_zip_written: true,
        ..PackageWritten::nothing(key_in(dir.path(), &["out"]))
    };
    assert_eq!(done, expected);
    let out = dir.path().join("out");
    assert_eq!(read(out.join("a.gbr")), b"a.gbr");
    assert_eq!(read(out.join("Reports").join("b.csv")), b"Reports/b.csv");
    assert_eq!(read(dir.path().join("out.zip")), b"PK");
}

#[test]
fn a_check_only_package_names_its_release_folder_and_makes_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir_all(dir.path().join("out").join("rel")).expect("a taken release");
    let sink = sink_over([root_key(dir.path())]);
    let checked = PackageWrite {
        release: vec!["rel".into(), "rel-2".into()],
        is_check_only: true,
        ..package(dir.path(), &["a.gbr"])
    };

    let done = write(&sink, dir.path(), checked);

    let folder = key_in(dir.path(), &["out", "rel-2"]);
    assert_eq!(done, PackageWritten::nothing(folder));
    assert!(!dir.path().join("out").join("rel-2").exists());
}

/// A folder that is a bound root of its own is another project's.
#[test]
fn a_folder_under_another_bound_root_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("out")).expect("a folder");
    let out = key_in(dir.path(), &["out"]);
    let sink = sink_over([root_key(dir.path()), out.clone()]);
    let roots = [root_key(dir.path()), out.clone()];
    let confine = Confine::new(roots.clone(), roots).expect("a confine");
    let actor = ActorId::default_local();
    let scope = EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::new(9));

    let done = answer(|reply| sink.write_package(&scope, package(dir.path(), &["a"]), reply));

    assert_eq!(done.stop, Some(PackageStop::OutsideProject(out)));
    assert!(!dir.path().join("out").join("a").exists());
}

/// Only the listed files this package did not write are found, one level
/// down too, and only those are deleted.
#[test]
fn clear_deletes_the_listed_files_and_nothing_else() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over([root_key(dir.path())]);
    let out = dir.path().join("out");
    std::fs::create_dir_all(out.join("sub").join("deep")).expect("folders");
    for name in ["old", "mine", "sub/old", "sub/deep/old"] {
        std::fs::write(out.join(name), name).expect("a file");
    }
    let below = [
        "out/old",
        "out/new",
        "out/sub/old",
        "out/sub/deep/old",
        "out/gone",
    ];
    let listed = [&below[..], &["old", "outer/old"]].concat();

    let done = write(&sink, dir.path(), clearing(dir.path(), &["new"], &listed));

    assert_eq!(done.stop, None);
    assert_eq!(done.listed_below, real_places(dir.path(), &below));
    let found: Vec<StoreKey> = done.old.iter().map(|old| old.key.clone()).collect();
    let expected = [
        key_in(dir.path(), &["out", "old"]),
        key_in(dir.path(), &["out", "sub", "old"]),
    ];
    assert_eq!(found, expected);
    assert!(out.join("old").is_file(), "finding deletes nothing");

    let clear = ClearOutputs { files: done.old };
    let cleared = answer(|reply| sink.clear_outputs(&scope_for(dir.path()), clear, reply));

    assert_eq!((cleared.removed, cleared.stop), (expected.to_vec(), None));
    let kept: BTreeSet<&str> = ["old", "new", "mine", "sub/old", "sub/deep/old"]
        .into_iter()
        .filter(|name| out.join(name).exists())
        .collect();
    assert_eq!(kept, BTreeSet::from(["mine", "new", "sub/deep/old"]));
}

/// A file put at a found name, and a link there, are not the file found.
#[cfg(unix)]
#[test]
fn clear_passes_over_a_file_that_is_no_longer_the_one_found() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let sink = sink_over([root_key(dir.path())]);
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    std::fs::write(out.join("a"), "a").expect("a file");
    std::fs::write(out.join("b"), "b").expect("a file");
    let done = write(
        &sink,
        dir.path(),
        clearing(dir.path(), &[], &["out/a", "out/b"]),
    );
    assert_eq!(done.old.len(), 2);
    std::fs::write(dir.path().join("mine"), "mine").expect("a file");
    std::fs::rename(dir.path().join("mine"), out.join("a")).expect("put in place");
    std::fs::rename(out.join("b"), dir.path().join("b")).expect("moved");
    std::os::unix::fs::symlink(dir.path().join("b"), out.join("b")).expect("a link");

    let clear = ClearOutputs { files: done.old };
    let cleared = answer(|reply| sink.clear_outputs(&scope_for(dir.path()), clear, reply));

    assert_eq!((cleared.removed, cleared.stop), (Vec::new(), None));
    assert_eq!(read(out.join("a")), b"mine");
    assert_eq!(read(dir.path().join("b")), b"b");
}
