//! The Typst packages a notebook and a rich note can import besides
//! `@signex/notebook` (#3030): a small set from Typst's `@preview`
//! namespace, each licence-checked and compiled into the program, so a
//! document imports them offline and draws the same on every machine. Any
//! other package is refused with a message that lists this set; nothing is
//! ever downloaded. The list and the licences: `docs/NOTEBOOK_PACKAGES.md`.

use std::collections::HashMap;
use std::sync::LazyLock;

use typst::foundations::Bytes;
use typst::syntax::package::{PackageSpec, PackageVersion};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};

/// The namespace every bundled third-party package comes from.
pub const PREVIEW_NAMESPACE: &str = "preview";

/// One package compiled into the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundledPackage {
    /// The package name, as a document's import names it.
    pub name: &'static str,
    /// The one version served, `(major, minor, patch)`.
    pub version: (u32, u32, u32),
    /// What it is for, as the documentation lists it.
    pub purpose: &'static str,
    /// The SPDX licence of the package.
    pub licence: &'static str,
    /// Its files, by path inside the package, exactly as published.
    files: &'static [(&'static str, &'static [u8])],
}

/// One file of a vendored package, by its path inside the package folder.
macro_rules! package_file {
    ($dir:literal, $path:literal) => {
        (
            $path,
            include_bytes!(concat!("../typst/preview/", $dir, "/", $path)).as_slice(),
        )
    };
}

/// The bundled `@preview` packages, by name.
pub const PREVIEW_PACKAGES: [BundledPackage; 3] = [
    BundledPackage {
        name: "physica",
        version: (0, 9, 8),
        purpose: "math helpers: derivatives, vectors, matrices, operators",
        licence: "MIT",
        files: &[
            package_file!("physica-0.9.8", "typst.toml"),
            package_file!("physica-0.9.8", "LICENSE.txt"),
            package_file!("physica-0.9.8", "physica.typ"),
        ],
    },
    BundledPackage {
        name: "tablem",
        version: (0, 3, 0),
        purpose: "tables written like Markdown tables",
        licence: "MIT",
        files: &[
            package_file!("tablem-0.3.0", "typst.toml"),
            package_file!("tablem-0.3.0", "LICENSE"),
            package_file!("tablem-0.3.0", "tablem.typ"),
        ],
    },
    BundledPackage {
        name: "unify",
        version: (0, 8, 1),
        purpose: "numbers with units, and ranges",
        licence: "MIT",
        files: &[
            package_file!("unify-0.8.1", "typst.toml"),
            package_file!("unify-0.8.1", "LICENSE"),
            package_file!("unify-0.8.1", "lib.typ"),
            package_file!("unify-0.8.1", "format.typ"),
            package_file!("unify-0.8.1", "init.typ"),
            package_file!("unify-0.8.1", "money.csv"),
            package_file!("unify-0.8.1", "postfixes.csv"),
            package_file!("unify-0.8.1", "prefixes-en.csv"),
            package_file!("unify-0.8.1", "prefixes-ru.csv"),
            package_file!("unify-0.8.1", "units-en.csv"),
            package_file!("unify-0.8.1", "units-ru.csv"),
        ],
    },
];

impl BundledPackage {
    /// The import spec a document writes: `@preview/unify:0.8.1`.
    #[must_use]
    pub fn import_spec(&self) -> String {
        let (major, minor, patch) = self.version;
        format!("@{PREVIEW_NAMESPACE}/{}:{major}.{minor}.{patch}", self.name)
    }

    fn spec(&self) -> PackageSpec {
        let (major, minor, patch) = self.version;
        PackageSpec {
            namespace: PREVIEW_NAMESPACE.into(),
            name: self.name.into(),
            version: PackageVersion {
                major,
                minor,
                patch,
            },
        }
    }
}

/// One served file: its parsed source when it is Typst, and its bytes.
struct ServedFile {
    source: Option<Source>,
    bytes: Bytes,
}

/// Every file of the bundled packages, parsed once. Immutable, so sharing
/// them between compiles is safe.
static FILES: LazyLock<HashMap<FileId, ServedFile>> = LazyLock::new(|| {
    let mut files = HashMap::new();
    for package in &PREVIEW_PACKAGES {
        let root = VirtualRoot::Package(package.spec());
        for (path, bytes) in package.files {
            let Ok(vpath) = VirtualPath::new(format!("/{path}")) else {
                continue;
            };
            let id = RootedPath::new(root.clone(), vpath).intern();
            let source = path
                .ends_with(".typ")
                .then(|| std::str::from_utf8(bytes).ok())
                .flatten()
                .map(|text| Source::new(id, text.to_string()));
            let bytes = Bytes::new(*bytes);
            files.insert(id, ServedFile { source, bytes });
        }
    }
    files
});

/// The Typst source of a bundled package file; `None` when `id` is not one
/// or is not Typst.
pub(crate) fn source(id: FileId) -> Option<Source> {
    FILES.get(&id)?.source.clone()
}

/// The bytes of a bundled package file.
pub(crate) fn file(id: FileId) -> Option<Bytes> {
    FILES.get(&id).map(|served| served.bytes.clone())
}

/// Whether `spec` is a bundled `@preview` package at its bundled version.
pub(crate) fn is_bundled(spec: &PackageSpec) -> bool {
    PREVIEW_PACKAGES
        .iter()
        .any(|package| package.spec() == *spec)
}

/// Why `spec` cannot be imported: another version of a bundled package
/// names the bundled one; any other package names the bundled set.
pub(crate) fn refusal(spec: &PackageSpec) -> typst::diag::PackageError {
    use typst::diag::PackageError;
    let same_name = PREVIEW_PACKAGES
        .iter()
        .find(|package| spec.namespace == PREVIEW_NAMESPACE && spec.name == package.name);
    if let Some(package) = same_name {
        return PackageError::VersionNotFound(spec.clone(), package.spec().version);
    }
    let bundled: Vec<String> = PREVIEW_PACKAGES
        .iter()
        .map(BundledPackage::import_spec)
        .collect();
    PackageError::Other(Some(
        format!(
            "{spec} is not bundled with Signex and packages are never downloaded; \
             a document can import @signex/notebook and {}",
            bundled.join(", ")
        )
        .into(),
    ))
}

/// A value that changes whenever the bundled set does, for cache keys.
pub(crate) fn set_identity() -> impl std::hash::Hash {
    PREVIEW_PACKAGES
        .iter()
        .map(|package| (package.name, package.version))
        .collect::<Vec<_>>()
}
