//! The runtime install (Q61): hash-pinned, signed, unpacked beside the old
//! one, checked file by file, read-only, and swapped in only when whole.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use ring::signature::{Ed25519KeyPair, KeyPair as _};

use super::*;

const WORKER: &str = "bin/signex-cell-worker";

fn manifest_for(files: &[(&str, &[u8])]) -> RuntimeManifest {
    RuntimeManifest {
        format: MANIFEST_FORMAT.into(),
        python: "3.12.7".into(),
        platform: this_platform(),
        worker: WORKER.into(),
        protocol: WORKER_PROTOCOL,
        files: files
            .iter()
            .map(|(path, bytes)| (path.to_string(), sha256_hex(bytes)))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// A runtime zip of `files` plus a manifest of `listed` (defaults to them).
fn zip_of(files: &[(&str, &[u8])], manifest: &RuntimeManifest) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (path, bytes) in files {
        zip.start_file(*path, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.start_file(RUNTIME_MANIFEST, options).unwrap();
    zip.write_all(&serde_json::to_vec(manifest).unwrap())
        .unwrap();
    zip.finish().unwrap().into_inner()
}

struct Signer {
    pair: Ed25519KeyPair,
}

impl Signer {
    fn new() -> Self {
        let rng = ring::rand::SystemRandom::new();
        let doc = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        Signer {
            pair: Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap(),
        }
    }

    fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        self.pair.sign(bytes).as_ref().to_vec()
    }
}

fn pin<'a>(sha256: &'a str, key: &'a [u8]) -> RuntimePin<'a> {
    RuntimePin {
        python: "3.12.7",
        platform: "test",
        url: "https://example.invalid/runtime.zip",
        signature_url: "https://example.invalid/runtime.zip.sig",
        sha256,
        public_key: key,
        bytes: 0,
    }
}

const FILES: &[(&str, &[u8])] = &[(WORKER, b"worker"), ("lib/json/__init__.py", b"pass\n")];

fn read_only(path: &Path) -> bool {
    std::fs::metadata(path).unwrap().permissions().readonly()
}

#[test]
fn a_signed_pinned_runtime_installs_read_only_and_opens() {
    let data = tempfile::tempdir().unwrap();
    let archive = zip_of(FILES, &manifest_for(FILES));
    let signer = Signer::new();
    let sha = sha256_hex(&archive);
    let key = signer.pair.public_key().as_ref().to_vec();
    let runtime = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    )
    .expect("installs");
    assert_eq!(runtime.version(), "Python 3.12.7");
    assert!(runtime.worker().ends_with("bin/signex-cell-worker"));
    assert!(read_only(&runtime.worker()), "the runtime is read-only");
    assert_eq!(open_runtime(data.path()).unwrap(), runtime);
    verify_files(&runtime).expect("every file checks");
    // A second install replaces it whole.
    let again = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    );
    assert!(again.is_ok(), "{again:?}");
    assert!(!data.path().join("python-runtime.old").exists());
}

#[test]
fn a_download_with_another_checksum_or_signature_installs_nothing() {
    let data = tempfile::tempdir().unwrap();
    let archive = zip_of(FILES, &manifest_for(FILES));
    let signer = Signer::new();
    let key = signer.pair.public_key().as_ref().to_vec();
    let sha = sha256_hex(&archive);
    let wrong = sha256_hex(b"something else");
    let hash = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&wrong, &key),
        data.path(),
    );
    assert!(matches!(hash, Err(InstallError::HashMismatch)), "{hash:?}");
    let other = Signer::new();
    let signed_by_other = other.sign(&archive);
    let signature = install_from_archive(&archive, &signed_by_other, &pin(&sha, &key), data.path());
    assert!(
        matches!(signature, Err(InstallError::BadSignature)),
        "{signature:?}"
    );
    assert_eq!(open_runtime(data.path()), Err(RuntimeProblem::NotInstalled));
}

#[test]
fn an_entry_outside_the_folder_or_a_file_off_the_manifest_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let signer = Signer::new();
    let key = signer.pair.public_key().as_ref().to_vec();
    let escaping: &[(&str, &[u8])] = &[(WORKER, b"worker"), ("../evil.py", b"x")];
    let archive = zip_of(escaping, &manifest_for(&escaping[..1]));
    let sha = sha256_hex(&archive);
    let got = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    );
    assert!(
        matches!(got, Err(InstallError::UnsafeEntry { .. })),
        "{got:?}"
    );
    assert!(!data.path().parent().unwrap().join("evil.py").exists());

    let extra: &[(&str, &[u8])] = &[(WORKER, b"worker"), ("lib/planted.so", b"x")];
    let archive = zip_of(extra, &manifest_for(&extra[..1]));
    let sha = sha256_hex(&archive);
    let got = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    );
    assert!(
        matches!(
            got,
            Err(InstallError::Problem(RuntimeProblem::Changed { .. }))
        ),
        "{got:?}"
    );
    assert!(
        !data.path().join(RUNTIME_FOLDER).exists(),
        "nothing swapped in"
    );
    assert!(
        !data.path().join("python-runtime.partial").exists(),
        "cleaned up"
    );
}

#[test]
fn a_runtime_changed_after_install_does_not_verify() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join(RUNTIME_FOLDER);
    for (path, bytes) in FILES {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    std::fs::write(
        root.join(RUNTIME_MANIFEST),
        serde_json::to_vec(&manifest_for(FILES)).unwrap(),
    )
    .unwrap();
    let runtime = open_runtime(data.path()).expect("opens");
    verify_files(&runtime).expect("as installed");
    std::fs::write(root.join("lib/json/__init__.py"), b"import os\n").unwrap();
    assert_eq!(
        verify_files(&runtime),
        Err(RuntimeProblem::Changed {
            file: "lib/json/__init__.py".into()
        })
    );
    // Review 2, minor 12: a changed library file stops it opening too,
    // not only the worker binary.
    assert_eq!(
        open_runtime(data.path()),
        Err(RuntimeProblem::Changed {
            file: "lib/json/__init__.py".into()
        })
    );
    std::fs::write(root.join(WORKER), b"another worker").unwrap();
    assert!(matches!(
        open_runtime(data.path()),
        Err(RuntimeProblem::Changed { .. })
    ));
}

#[test]
fn a_manifest_for_another_platform_or_protocol_does_not_open() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join(RUNTIME_FOLDER);
    std::fs::create_dir_all(&root).unwrap();
    let mut manifest = manifest_for(FILES);
    manifest.platform = "sparc-plan9".into();
    std::fs::write(
        root.join(RUNTIME_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        open_runtime(data.path()),
        Err(RuntimeProblem::OtherPlatform { .. })
    ));
    manifest.platform = this_platform();
    manifest.protocol = WORKER_PROTOCOL + 1;
    std::fs::write(
        root.join(RUNTIME_MANIFEST),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        open_runtime(data.path()),
        Err(RuntimeProblem::OtherFormat { .. })
    ));
}

#[test]
fn nothing_is_published_until_a_release_pins_it() {
    // The pin table is filled by the release that publishes the runtime.
    assert!(PUBLISHED.iter().all(|pin| pin.sha256.len() == 64));
    assert!(inside(Path::new("/r"), "../x").is_none());
    assert!(inside(Path::new("/r"), "/etc/x").is_none());
    assert!(inside(Path::new("/r"), "bin/w").is_some());
}

/// Minor 4: a file the manifest does not name (a planted `.pth` or
/// `sitecustomize.py`, which every later worker would run before the hook
/// is in) stops the runtime opening, each time it opens.
#[test]
fn a_runtime_holding_a_file_its_manifest_does_not_name_does_not_open() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join(RUNTIME_FOLDER);
    for (path, bytes) in FILES {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    std::fs::write(
        root.join(RUNTIME_MANIFEST),
        serde_json::to_vec(&manifest_for(FILES)).unwrap(),
    )
    .unwrap();
    assert!(open_runtime(data.path()).is_ok());
    for planted in ["lib/site-packages/evil.pth", "lib/sitecustomize.py"] {
        let file = root.join(planted);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"import os\n").unwrap();
        assert_eq!(
            open_runtime(data.path()),
            Err(RuntimeProblem::Changed {
                file: planted.into()
            })
        );
        std::fs::remove_file(&file).unwrap();
    }
}

/// Minor 4: the installed runtime's folders are read-only too, so no file
/// can be added to them in place.
#[cfg(unix)]
#[test]
fn an_installed_runtimes_folders_are_read_only() {
    let data = tempfile::tempdir().unwrap();
    let archive = zip_of(FILES, &manifest_for(FILES));
    let signer = Signer::new();
    let sha = sha256_hex(&archive);
    let key = signer.pair.public_key().as_ref().to_vec();
    let runtime = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    )
    .expect("installs");
    for folder in ["", "bin", "lib", "lib/json"] {
        assert!(read_only(&runtime.root.join(folder)), "{folder}");
    }
    // A second install still replaces it whole, and the old one is gone.
    let again = install_from_archive(
        &archive,
        &signer.sign(&archive),
        &pin(&sha, &key),
        data.path(),
    );
    assert!(again.is_ok(), "{again:?}");
    assert!(!data.path().join("python-runtime.old").exists());
    // Leave the folder removable for the temporary folder's clean-up.
    set_read_only(&runtime.root, false).unwrap();
}

/// A signed archive of `FILES` and the pin that accepts it.
fn signed_install(data: &Path, python: &str) -> Result<InstalledRuntime, InstallError> {
    let archive = zip_of(FILES, &manifest_for(FILES));
    let signer = Signer::new();
    let sha = sha256_hex(&archive);
    let key = signer.pair.public_key().as_ref().to_vec();
    let accepted = RuntimePin {
        python,
        ..pin(&sha, &key)
    };
    install_from_archive(&archive, &signer.sign(&archive), &accepted, data)
}

#[test]
fn a_python_version_off_the_pin_is_not_a_checksum_mismatch() {
    let data = tempfile::tempdir().unwrap();
    let result = signed_install(data.path(), "3.11.0");
    match result {
        Err(InstallError::Problem(RuntimeProblem::OtherFormat { found })) => {
            assert!(found.contains("3.12.7"), "{found}");
        }
        other => panic!("not named as another build: {other:?}"),
    }
    assert!(
        !data.path().join(RUNTIME_FOLDER).exists(),
        "nothing installed"
    );
}

/// A leftover `.old` that cannot be removed must not stop the next install.
#[test]
fn a_stuck_old_folder_does_not_block_the_next_install() {
    let data = tempfile::tempdir().unwrap();
    // A file where the folder should be: `remove_tree` cannot list it.
    std::fs::write(data.path().join(format!("{RUNTIME_FOLDER}.old")), b"x").unwrap();
    let result = signed_install(data.path(), "3.12.7");
    assert!(result.is_ok(), "{result:?}");
    open_runtime(data.path()).expect("the new runtime is in place");
    set_read_only(&data.path().join(RUNTIME_FOLDER), false).unwrap();
}

/// The new runtime is swapped in: that the old folder will not go away
/// afterwards is not a failed install.
#[cfg(unix)]
#[test]
fn an_old_folder_that_will_not_go_after_the_swap_is_not_a_failed_install() {
    use std::os::unix::fs::PermissionsExt as _;
    let data = tempfile::tempdir().unwrap();
    let locked = data.path().join(RUNTIME_FOLDER).join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o0)).unwrap();
    let readable = std::fs::read_dir(&locked).is_ok();
    let stuck = data
        .path()
        .join(format!("{RUNTIME_FOLDER}.old"))
        .join("locked");
    let restore = || {
        if stuck.exists() {
            let _ = std::fs::set_permissions(&stuck, std::fs::Permissions::from_mode(0o755));
        }
    };
    if readable {
        // Running as a user the mode does not bind: the case cannot arise.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let result = signed_install(data.path(), "3.12.7");
    restore();
    assert!(result.is_ok(), "{result:?}");
    open_runtime(data.path()).expect("the new runtime is in place");
    set_read_only(&data.path().join(RUNTIME_FOLDER), false).unwrap();
}
