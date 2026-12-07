//! Project assembly: which sheets a project consists of, and the
//! [`ProjectGraph`](crate::ProjectGraph) inputs keyed from them (#466, #1304).
//!
//! The stitcher compares opaque [`SheetKey`]s and never touches a path. This
//! module is the step before it: it resolves each `ChildSheet.filename`
//! against its parent's directory, keys every sheet by its path relative to
//! the project under the project's [`CaseFold`], and walks the `child_sheets`
//! graph from the root and the declared pages. The app and a headless reader
//! both call it, so they assemble the same project the same way.
//!
//! No IO: the walk takes its sheet reads from the caller ([`assemble_sheets`]'s
//! `load`), and a refused reference is handed to the caller's `on_refusal`
//! instead of being logged here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::lexical_path::{lexically_normalize, normalize_clamped};
use signex_types::path_key::{CaseFold, fold_key};
use signex_types::schematic::SchematicSheet;

use crate::{ProjectRoot, SheetKey, StitchIssue};

mod declared;
mod walk;
pub use declared::{DeclaredPageRefusal, DeclaredPageRefusalKind, resolve_declared_page};
pub use walk::{AssembledSheets, RefusedChild, assemble_from_seeds, assemble_sheets, walk};

#[cfg(test)]
mod declared_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod walk_tests;

/// The result of [`project_graph`] re-keying a `path → SchematicSheet` set
/// into [`ProjectGraph`](crate::ProjectGraph)'s `sheets` / `resolved` inputs,
/// plus what went wrong while re-keying, and the reverse map back to a path
/// for navigation / `unreadable` messages.
pub struct AssembledGraph {
    /// Every sheet, keyed by its [`SheetKey`] (root included).
    pub sheets: HashMap<SheetKey, SchematicSheet>,
    /// Per-parent resolution: `resolved[parent_key][cs.filename]` is the
    /// child's key, the shape [`ProjectGraph::resolved`](crate::ProjectGraph)
    /// and ERC's `resolutions` both take.
    pub resolved: HashMap<SheetKey, HashMap<String, SheetKey>>,
    /// Structural problems found while assembling the graph.
    pub issues: Vec<StitchIssue>,
    /// The path each key in `sheets` was read from: the collision winner.
    pub paths: HashMap<SheetKey, PathBuf>,
}

/// The entry points [`build_project_netlist`](crate::build_project_netlist)
/// must walk: the project root first, then every declared page the root's
/// hierarchy does not reach (`pages_outside_the_hierarchy`, #430).
///
/// A flat project's second, third, … page has no `ChildSheet` reference
/// pointing at it — `Add Existing Sheet` produces exactly that — so it is
/// invisible to the stitcher unless it is named as a root in its own right.
/// Without this the netlist silently covers only the root's subtree: the
/// `.net` export refuses as incomplete, and the PDF still prints every page
/// while resolving `NET_NAME()` against a netlist those pages are absent from.
///
/// Every root walks with an empty name chain — a page is a *peer* of the root,
/// not nested under it, so its labels stay unqualified and a `VCC` on page two
/// is the same net as a `VCC` on page one. That is the whole point of stitching
/// the pages into one netlist, and it is why `ProjectRoot` carries no name
/// seed.
///
/// A page that another page *does* reach is still on this list, because
/// `pages_outside_the_hierarchy` means "not reachable **from the root**".
/// Listing it is *mostly* harmless: the stitcher's visited set walks it once
/// when the page referencing it sorts first, but twice in the reverse order
/// (#540, inherited from #430 and not introduced by the re-key).
///
/// Order is the caller's contract — it decides occurrence numbering and hence
/// `NetId` assignment, so it is part of the exported `.net` — and pages are
/// therefore sorted by their own [`SheetKey`], the identity every other part
/// of the graph is keyed by (#541).
///
/// Sorting `pages_outside_the_hierarchy` directly would be the obvious
/// shortcut and is wrong twice over. That list holds *absolute* paths, and
/// `Path`'s `Ord` is **component-wise** where `SheetKey`'s is byte-wise over
/// the whole string — a different comparison function, not merely a
/// different string. They disagree on an ordinary nested project: for
/// `sub/a.snxsch` against `sub-b.snxsch`, `Path` compares the component `sub`
/// against `sub-b.snxsch` and puts the nested page first, while the byte-wise
/// compare reaches `-` (`0x2d`) before `/` (`0x2f`) and puts the sibling
/// first.
///
/// Keying the order to `SheetKey` also reproduces the pre-#466 order, so an
/// existing project's `.net` is unchanged by the re-key rather than silently
/// renumbered. And a relative, base-anchored key cannot make net numbering
/// depend on where the project directory happens to sit on disk, which an
/// absolute-path sort can for any page declared outside it.
pub fn project_roots(
    root_key: SheetKey,
    pages_outside_the_hierarchy: &[PathBuf],
    graph: &AssembledGraph,
    base_dir: Option<&Path>,
    fold: CaseFold,
) -> Vec<ProjectRoot> {
    let mut page_keys: Vec<SheetKey> = pages_outside_the_hierarchy
        .iter()
        .map(|page| sheet_key_with(page, base_dir, fold))
        // A page that is absent or unreadable stays diagnosed as such rather
        // than stitched from nothing; only keys that actually assembled are
        // walkable.
        .filter(|key| *key != root_key && graph.sheets.contains_key(key))
        .collect();
    page_keys.sort();

    let mut roots = vec![ProjectRoot {
        key: root_key.clone(),
    }];
    roots.extend(page_keys.into_iter().map(|key| ProjectRoot { key }));
    roots
}

/// The [`SheetKey`] for `path` under the project's `fold`: its path relative
/// to `base`, keyed by [`fold_key`], falling back to the bare basename when
/// `path` does not live under `base` (or there is no `base`, a loose document
/// with no project). Keying by resolved path rather than by the reference
/// string is what #466 is after: two parents in different directories may
/// name a child by the identical string and mean two different files.
///
/// Case and separators follow `fold`, the project's probed volume rules
/// (#694): `A.snxsch` and `a.snxsch` share a key exactly when the volume says
/// they are one file.
pub fn sheet_key_with(path: &Path, base: Option<&Path>, fold: CaseFold) -> SheetKey {
    let relative = base
        .and_then(|dir| path.strip_prefix(dir).ok())
        .map(Path::to_path_buf)
        .or_else(|| path.file_name().map(PathBuf::from))
        .unwrap_or_else(|| path.to_path_buf());
    SheetKey::new(fold_key(&relative, fold))
}

/// Re-key `sheets` (`path → SchematicSheet`) into the
/// [`ProjectGraph`](crate::ProjectGraph) shape: every sheet under its own
/// [`SheetKey`], plus a per-parent `ChildSheet.filename -> SheetKey`
/// resolution map, so a cross-directory same-filename child stitches from its
/// own file instead of colliding with another parent's (#466).
///
/// `base_dir` is the fixed base every key is made relative to: the project
/// directory when the set belongs to one, else the root sheet's own directory.
///
/// Two distinct loaded paths can still collapse onto the same `SheetKey` —
/// [`sheet_key_with`] normalizes, and under a case-folding `fold` it also
/// folds case, so `A.snxsch` and `a.snxsch` assemble to one key. Sorted-path
/// first-wins keeps which one survives deterministic; the loser is reported
/// as [`StitchIssue::SheetKeyCollision`] and contributes nothing to the
/// netlist, which is silent without that issue.
///
/// `root` is the path the caller is about to stitch from, and it is exempt
/// from losing such a collision (#536). Sorted-path first-wins had no notion
/// of a root, so `/proj/Top.snxsch` beat `/proj/top.snxsch` on a plain byte
/// compare and evicted the root, at which point both netlist callers found no
/// root key and bailed with no `.net` and no explanation. The copy is dropped
/// instead; it is still reported as a collision, and the project still
/// exports. Pass `None` only when the assembly has no single entry point; the
/// ERC job passes its root so it too is exempt from the collision.
///
/// Every child reference that [`resolve_child_reference`] refuses (other than
/// a blank one) is handed to `on_refusal`, for a caller that logs it.
pub fn project_graph(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    base_dir: Option<&Path>,
    root: Option<&Path>,
    fold: CaseFold,
    mut on_refusal: impl FnMut(&ChildReferenceRefusal),
) -> AssembledGraph {
    let mut keyed_sheets: HashMap<SheetKey, SchematicSheet> = HashMap::new();
    let mut key_to_path: HashMap<SheetKey, PathBuf> = HashMap::new();
    let mut issues: Vec<StitchIssue> = Vec::new();

    // Root first, then sorted-path order for everything else. First-wins
    // below then cannot evict the root, and the tie-break is still a total
    // order, so which non-root path survives a collision stays as
    // deterministic as it was before.
    let mut paths: Vec<&PathBuf> = sheets.keys().collect();
    paths.sort_by(|a, b| {
        let a_is_root = root == Some(a.as_path());
        let b_is_root = root == Some(b.as_path());
        b_is_root.cmp(&a_is_root).then_with(|| a.cmp(b))
    });
    for path in paths {
        let key = sheet_key_with(path, base_dir, fold);
        if let Some(existing) = key_to_path.get(&key) {
            issues.push(StitchIssue::SheetKeyCollision {
                key: key.to_string(),
                kept: existing.display().to_string(),
                dropped: path.display().to_string(),
            });
            continue;
        }
        key_to_path.insert(key.clone(), path.clone());
        keyed_sheets.insert(key, sheets[path].clone());
    }

    // Built from `key_to_path` (the post-collision winners), not the raw
    // `sheets` input — a case-fold-collision loser must not clobber the
    // winner's resolution submap by sorting later here than it did above.
    let mut resolved: HashMap<SheetKey, HashMap<String, SheetKey>> = HashMap::new();
    let mut winners: Vec<(&SheetKey, &PathBuf)> = key_to_path.iter().collect();
    winners.sort_by(|a, b| a.1.cmp(b.1));
    for (parent_key, parent_path) in winners {
        let sheet = &keyed_sheets[parent_key];
        let dir = parent_path.parent().unwrap_or_else(|| Path::new(""));
        let mut submap: HashMap<String, SheetKey> = HashMap::new();
        for cs in &sheet.child_sheets {
            let child_path = match resolve_child_reference(dir, &cs.filename) {
                Ok(path) => path,
                Err(ChildReferenceRefusal::Empty) => continue,
                Err(refusal) => {
                    on_refusal(&refusal);
                    continue;
                }
            };
            let child_key = sheet_key_with(&child_path, base_dir, fold);
            if keyed_sheets.contains_key(&child_key) {
                submap.insert(cs.filename.clone(), child_key);
            }
        }
        resolved.insert(parent_key.clone(), submap);
    }

    AssembledGraph {
        sheets: keyed_sheets,
        resolved,
        issues,
        paths: key_to_path,
    }
}

/// Why [`resolve_child_reference`] gave no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChildReferenceRefusal {
    /// Blank after trimming.
    Empty,
    /// The normalized path leaves the resolution root.
    Escapes {
        reference: String,
        resolved: PathBuf,
        root: PathBuf,
    },
}

/// Resolve a `ChildSheet.filename` reference against the directory of the
/// sheet that carries it: the one definition of child-reference resolution,
/// shared by the graph assembly and the app's Open Child Sheet navigation, so
/// navigation lands on the file the netlist stitched.
///
/// - A blank reference is [`ChildReferenceRefusal::Empty`].
/// - The reference is joined onto `parent_dir` (an absolute one replaces it)
///   and lexically normalized, without touching the filesystem: the child may
///   not exist yet.
/// - A result that escapes `parent_dir` (a `..` traversal, or an absolute
///   path elsewhere) is [`ChildReferenceRefusal::Escapes`] (#463).
/// - An empty `parent_dir` (an unsaved tab) refuses every reference:
///   `Path::starts_with` treats an empty path as a prefix of any path, so a
///   containment check against it would pass anything.
/// - A symlink inside `parent_dir` pointing back out is not detected; that
///   needs an attacker who can already write inside the project.
pub fn resolve_child_reference(
    parent_dir: &Path,
    child_filename: &str,
) -> Result<PathBuf, ChildReferenceRefusal> {
    let trimmed = child_filename.trim();
    if trimmed.is_empty() {
        return Err(ChildReferenceRefusal::Empty);
    }
    let raw = PathBuf::from(trimmed);
    let resolved = lexically_normalize(&parent_dir.join(&raw));
    let root = lexically_normalize(parent_dir);

    // A resolved path that leads with a literal ".." (nothing left to pop,
    // see `lexically_normalize`'s doc) or whose absoluteness disagrees with
    // root's has escaped upward past whatever root it started from — kept as
    // an explicit, independent check rather than trusting `starts_with`
    // alone a second time.
    let escapes_upward = matches!(
        resolved.components().next(),
        Some(std::path::Component::ParentDir)
    );
    let contained = !root.as_os_str().is_empty()
        && resolved.is_absolute() == root.is_absolute()
        && !escapes_upward
        && resolved.starts_with(&root);

    if contained {
        Ok(resolved)
    } else {
        Err(ChildReferenceRefusal::Escapes {
            reference: trimmed.to_string(),
            resolved,
            root,
        })
    }
}

/// The path a child-sheet reference names, for OWNERSHIP questions: which
/// open project reaches this file. Unlike [`resolve_child_reference`], which
/// refuses a file outside its parent's directory, ownership follows EVERY
/// reference, absolute and `../` alike: a sheet one project reaches through
/// an escape is still that project's, and under-claiming it is the data-loss
/// direction (#741). The path is joined to `parent_dir` and normalized with
/// `..` clamped at the filesystem root ([`normalize_clamped`]), so a chain of
/// `..` cannot grow without bound and a loop folds onto a key already seen.
/// `None` only for a blank reference.
pub fn ownership_reference(parent_dir: &Path, reference: &str) -> Option<PathBuf> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(normalize_clamped(&parent_dir.join(PathBuf::from(trimmed))))
}
