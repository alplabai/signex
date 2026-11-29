//! The lines one commit changed in one file, for the History panel's Show
//! differences… (mockup row 39). Read only. A footprint file is compared as
//! its diff text (#3109): each embedded model's data reads as one summary
//! line, as `signex-cli library textconv` prints it.

use std::path::Path;

use crate::adapter::LibraryError;
use crate::primitive::footprint::summarise_footprint_text;

/// Most lines one diff carries; the rest is cut and the diff says so.
pub const MAX_DIFF_LINES: usize = 2000;

/// Unchanged lines kept around each change.
const CONTEXT_LINES: u32 = 3;

/// What a line of a diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// Its number in the parent's file; `None` for an added line.
    pub old_line: Option<u32>,
    /// Its number in the commit's file; `None` for a removed line.
    pub new_line: Option<u32>,
    /// The line without its line ending.
    pub text: String,
}

/// A run of changed lines with their context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<DiffLine>,
}

/// What can be shown of the file's change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDiffBody {
    /// No hunks: the commit changed no line of the file.
    Text {
        hunks: Vec<DiffHunk>,
        /// More than [`MAX_DIFF_LINES`] lines; the rest is not listed.
        truncated: bool,
    },
    /// Not text, so there are no lines to compare.
    Binary,
}

/// The change `sha` made to one file against its first parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// Relative to the repository root, forward slashes.
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub body: FileDiffBody,
    /// The two sides differ only inside an embedded model's data, in a way
    /// its summary line does not show (the same inflated bytes), so `body`
    /// is the plain diff of the file (#3109).
    pub inside_model_data: bool,
}

fn backend(what: &str, e: git2::Error) -> LibraryError {
    LibraryError::Backend(format!("{what}: {e}"))
}

fn line_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_end_matches(['\n', '\r'])
        .to_owned()
}

/// The lines `sha` changed in `rel_path` (forward slashes) against its first
/// parent, against nothing for a root commit.
pub fn commit_file_diff(
    project_dir: &Path,
    sha: &str,
    rel_path: &str,
) -> Result<FileDiff, LibraryError> {
    let repo = git2::Repository::open(project_dir).map_err(|e| backend("git open", e))?;
    let oid = git2::Oid::from_str(sha).map_err(|e| backend("git sha", e))?;
    let commit = repo
        .find_commit(oid)
        .map_err(|e| backend("git find commit", e))?;
    let tree = commit.tree().map_err(|e| backend("git commit tree", e))?;
    let parent = match commit.parent(0) {
        Ok(parent) => Some(parent.tree().map_err(|e| backend("git parent tree", e))?),
        Err(_) => None,
    };
    let mut options = git2::DiffOptions::new();
    options
        .pathspec(rel_path)
        .disable_pathspec_match(true)
        .context_lines(CONTEXT_LINES);
    let diff = repo
        .diff_tree_to_tree(parent.as_ref(), Some(&tree), Some(&mut options))
        .map_err(|e| backend("git diff", e))?;
    let unchanged = FileDiff {
        path: rel_path.to_owned(),
        added: 0,
        removed: 0,
        body: FileDiffBody::Text {
            hunks: Vec::new(),
            truncated: false,
        },
        inside_model_data: false,
    };
    if diff.deltas().len() == 0 {
        return Ok(unchanged);
    }
    let binary = FileDiff {
        body: FileDiffBody::Binary,
        ..unchanged
    };
    let Some(patch) = git2::Patch::from_diff(&diff, 0).map_err(|e| backend("git patch", e))? else {
        return Ok(binary);
    };
    if patch.delta().flags().is_binary() {
        return Ok(binary);
    }
    let sides = if is_footprint_file(rel_path) {
        summarised_sides(&repo, &patch)?
    } else {
        Sides::Plain
    };
    let summary_patch;
    let patch = match &sides {
        Sides::Summarised(old, new) => {
            let mut options = git2::DiffOptions::new();
            options.context_lines(CONTEXT_LINES);
            let path = Path::new(rel_path);
            summary_patch = git2::Patch::from_buffers(
                old.as_bytes(),
                Some(path),
                new.as_bytes(),
                Some(path),
                Some(&mut options),
            )
            .map_err(|e| backend("git patch", e))?;
            &summary_patch
        }
        Sides::Plain | Sides::InsideModelData => &patch,
    };
    let (_, added, removed) = patch.line_stats().map_err(|e| backend("git stats", e))?;
    let (hunks, truncated) = read_hunks(patch)?;
    Ok(FileDiff {
        added,
        removed,
        body: FileDiffBody::Text { hunks, truncated },
        inside_model_data: matches!(sides, Sides::InsideModelData),
        ..binary
    })
}

/// How a footprint file's change is compared.
enum Sides {
    /// Line for line: no model data on either side, a side that is not
    /// UTF-8, or one that is not a footprint file's TOML.
    Plain,
    /// The two summarised texts.
    Summarised(String, String),
    /// The sides differ but summarise alike: plain, with the note.
    InsideModelData,
}

/// A `.snxfpt`, in any case.
fn is_footprint_file(rel_path: &str) -> bool {
    Path::new(rel_path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("snxfpt"))
}

/// How to compare the two sides of a footprint file's `patch`. A side the
/// commit added or deleted is empty.
fn summarised_sides(
    repo: &git2::Repository,
    patch: &git2::Patch<'_>,
) -> Result<Sides, LibraryError> {
    let side = |id: git2::Oid| -> Result<Option<String>, LibraryError> {
        if id.is_zero() {
            return Ok(Some(String::new()));
        }
        let blob = repo.find_blob(id).map_err(|e| backend("git blob", e))?;
        Ok(std::str::from_utf8(blob.content()).ok().map(str::to_owned))
    };
    let delta = patch.delta();
    let (Some(old), Some(new)) = (side(delta.old_file().id())?, side(delta.new_file().id())?)
    else {
        return Ok(Sides::Plain);
    };
    // A side that does not parse is shown as it is, and so is its partner.
    let (Some(old_text), Some(new_text)) = (
        summarise_footprint_text(&old),
        summarise_footprint_text(&new),
    ) else {
        return Ok(Sides::Plain);
    };
    if old_text == old && new_text == new {
        return Ok(Sides::Plain);
    }
    if old_text == new_text && old != new {
        return Ok(Sides::InsideModelData);
    }
    Ok(Sides::Summarised(old_text, new_text))
}

/// The hunks of `patch`, cut after [`MAX_DIFF_LINES`] lines.
fn read_hunks(patch: &git2::Patch<'_>) -> Result<(Vec<DiffHunk>, bool), LibraryError> {
    let mut hunks = Vec::new();
    let mut listed = 0;
    for h in 0..patch.num_hunks() {
        let (hunk, count) = patch.hunk(h).map_err(|e| backend("git hunk", e))?;
        let mut lines = Vec::new();
        for l in 0..count {
            if listed == MAX_DIFF_LINES {
                if !lines.is_empty() {
                    hunks.push(DiffHunk {
                        old_start: hunk.old_start(),
                        new_start: hunk.new_start(),
                        lines,
                    });
                }
                return Ok((hunks, true));
            }
            let line = patch
                .line_in_hunk(h, l)
                .map_err(|e| backend("git line", e))?;
            // The end-of-file newline markers are not lines of the file.
            let kind = match line.origin() {
                '+' => DiffLineKind::Added,
                '-' => DiffLineKind::Removed,
                ' ' => DiffLineKind::Context,
                _ => continue,
            };
            lines.push(DiffLine {
                kind,
                old_line: line.old_lineno(),
                new_line: line.new_lineno(),
                text: line_text(line.content()),
            });
            listed += 1;
        }
        hunks.push(DiffHunk {
            old_start: hunk.old_start(),
            new_start: hunk.new_start(),
            lines,
        });
    }
    Ok((hunks, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_tree(repo: &git2::Repository, msg: &str) -> git2::Oid {
        let mut index = repo.index().unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("Test", "test@example.com").unwrap();
        let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &parents)
            .unwrap()
    }

    fn commit_file(repo: &git2::Repository, path: &str, body: &[u8], msg: &str) -> String {
        std::fs::write(repo.workdir().unwrap().join(path), body).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new(path)).unwrap();
        index.write().unwrap();
        commit_tree(repo, msg).to_string()
    }

    fn kinds(diff: &FileDiff) -> Vec<(DiffLineKind, String)> {
        let FileDiffBody::Text { hunks, .. } = &diff.body else {
            panic!("a text diff: {diff:?}");
        };
        hunks
            .iter()
            .flat_map(|h| h.lines.iter().map(|l| (l.kind, l.text.clone())))
            .collect()
    }

    #[test]
    fn an_edit_lists_the_removed_and_added_lines_with_their_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.snxsch", b"one\ntwo\nthree\n", "base");
        let edit = commit_file(&repo, "a.snxsch", b"one\nTWO\nthree\nfour\n", "edit");

        let diff = commit_file_diff(dir.path(), &edit, "a.snxsch").unwrap();

        assert_eq!((diff.added, diff.removed), (2, 1));
        use DiffLineKind::{Added, Context, Removed};
        assert_eq!(
            kinds(&diff),
            [
                (Context, "one".to_owned()),
                (Removed, "two".to_owned()),
                (Added, "TWO".to_owned()),
                (Context, "three".to_owned()),
                (Added, "four".to_owned()),
            ]
        );
        let FileDiffBody::Text { hunks, truncated } = &diff.body else {
            unreachable!();
        };
        assert!(!truncated);
        let removed = &hunks[0].lines[1];
        assert_eq!((removed.old_line, removed.new_line), (Some(2), None));
        let added = &hunks[0].lines[4];
        assert_eq!((added.old_line, added.new_line), (None, Some(4)));
    }

    #[test]
    fn a_root_commit_adds_every_line() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let root = commit_file(&repo, "a.snxsch", b"one\ntwo\n", "base");
        let diff = commit_file_diff(dir.path(), &root, "a.snxsch").unwrap();
        assert_eq!((diff.added, diff.removed), (2, 0));
        assert!(kinds(&diff).iter().all(|(k, _)| *k == DiffLineKind::Added));
    }

    #[test]
    fn a_deletion_removes_every_line() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.snxsch", b"one\ntwo\n", "base");
        std::fs::remove_file(dir.path().join("a.snxsch")).unwrap();
        let mut index = repo.index().unwrap();
        index.remove_path(Path::new("a.snxsch")).unwrap();
        index.write().unwrap();
        let gone = commit_tree(&repo, "remove").to_string();

        let diff = commit_file_diff(dir.path(), &gone, "a.snxsch").unwrap();

        assert_eq!((diff.added, diff.removed), (0, 2));
        assert!(
            kinds(&diff)
                .iter()
                .all(|(k, _)| *k == DiffLineKind::Removed)
        );
    }

    #[test]
    fn a_binary_file_has_no_lines_to_compare() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "Q2.step", b"\0\x01\x02", "base");
        let edit = commit_file(&repo, "Q2.step", b"\0\x03\x04", "edit");
        let diff = commit_file_diff(dir.path(), &edit, "Q2.step").unwrap();
        assert_eq!(diff.body, FileDiffBody::Binary);
    }

    /// Another file of the commit, or a name the file only starts with,
    /// is not the file asked for.
    #[test]
    fn a_file_the_commit_left_alone_has_no_lines() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.snxsch", b"one\n", "base");
        let other = commit_file(&repo, "a.snxsch.bak", b"two\n", "other");
        let diff = commit_file_diff(dir.path(), &other, "a.snxsch").unwrap();
        assert_eq!((diff.added, diff.removed), (0, 0));
        assert!(kinds(&diff).is_empty());
    }

    #[test]
    fn a_long_diff_is_cut_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let body: String = (0..MAX_DIFF_LINES + 10).map(|n| format!("{n}\n")).collect();
        let root = commit_file(&repo, "a.snxsch", body.as_bytes(), "base");

        let diff = commit_file_diff(dir.path(), &root, "a.snxsch").unwrap();

        assert_eq!(
            diff.added,
            MAX_DIFF_LINES + 10,
            "the counts are the whole change"
        );
        let FileDiffBody::Text { truncated, .. } = &diff.body else {
            unreachable!();
        };
        assert!(truncated);
        assert_eq!(kinds(&diff).len(), MAX_DIFF_LINES);
    }

    /// A footprint file with one model entry declaring `hash` and `size`,
    /// whose data is `step` deflated, in base64 wrapped at `width`.
    fn footprint_with_model(hash: &str, size: usize, step: &[u8], width: usize) -> String {
        use base64::Engine as _;
        use std::io::Write as _;
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
        encoder.write_all(step).unwrap();
        let encoded = base64::engine::general_purpose::STANDARD.encode(encoder.finish().unwrap());
        let data: String = encoded
            .as_bytes()
            .chunks(width)
            .map(|line| format!("{}\n", std::str::from_utf8(line).unwrap()))
            .collect();
        format!(
            "[file]\nname = \"R0603\"\n\n[[models]]\nhash = \"{hash}\"\n\
             filename = \"R0603.step\"\nencoding = \"deflate+base64\"\n\
             size = {size}\ndata = '''\n{data}'''\n"
        )
    }

    fn step_bytes(seed: u32, count: u32) -> Vec<u8> {
        (0..count).flat_map(|i| (i * seed).to_le_bytes()).collect()
    }

    /// An honest footprint file holding `step`.
    fn honest(step: &[u8]) -> String {
        footprint_with_model(&crate::step_model_hash(step), step.len(), step, 76)
    }

    fn short(hash: &str) -> String {
        format!("{}…", &hash[..12])
    }

    /// Commit `old` then `new` as `R0603.snxfpt`; the second commit's diff.
    fn diff_of(old: &str, new: &str) -> FileDiff {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "R0603.snxfpt", old.as_bytes(), "base");
        let edit = commit_file(&repo, "R0603.snxfpt", new.as_bytes(), "edit");
        commit_file_diff(dir.path(), &edit, "R0603.snxfpt").unwrap()
    }

    fn is_base64_line(text: &str) -> bool {
        text.len() > 20
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    }

    /// #3109: a changed model reads as its hash, size and summary lines, not
    /// as the thousands of base64 lines of its data.
    #[test]
    fn a_footprint_model_change_shows_its_summary_not_its_data() {
        let (step_a, step_b) = (step_bytes(3, 4000), step_bytes(7, 5000));
        let (a, b) = (
            crate::step_model_hash(&step_a),
            crate::step_model_hash(&step_b),
        );
        let diff = diff_of(&honest(&step_a), &honest(&step_b));

        use DiffLineKind::{Added, Removed};
        let changed: Vec<(DiffLineKind, String)> = kinds(&diff)
            .into_iter()
            .filter(|(k, _)| *k != DiffLineKind::Context)
            .collect();
        assert_eq!(
            changed,
            [
                (Removed, format!("hash = \"{a}\"")),
                (Added, format!("hash = \"{b}\"")),
                (Removed, "size = 16000".to_owned()),
                (
                    Removed,
                    format!("data = <deflate+base64, 16000 bytes, sha256 {}>", short(&a))
                ),
                (Added, "size = 20000".to_owned()),
                (
                    Added,
                    format!("data = <deflate+base64, 20000 bytes, sha256 {}>", short(&b))
                ),
            ]
        );
        assert_eq!((diff.added, diff.removed), (3, 3));
        assert!(!diff.inside_model_data);
        assert!(!kinds(&diff).iter().any(|(_, t)| is_base64_line(t)));
    }

    /// Data swapped under an entry that keeps its declared hash and size is
    /// shown: the summary is the data's own and names what does not match.
    #[test]
    fn data_changed_under_the_same_declared_hash_is_shown() {
        let (step_a, step_b) = (step_bytes(3, 4000), step_bytes(7, 5000));
        let a = crate::step_model_hash(&step_a);
        let forged = footprint_with_model(&a, step_a.len(), &step_b, 76);
        let diff = diff_of(&honest(&step_a), &forged);

        let changed: Vec<(DiffLineKind, String)> = kinds(&diff)
            .into_iter()
            .filter(|(k, _)| *k != DiffLineKind::Context)
            .collect();
        let b = crate::step_model_hash(&step_b);
        assert_eq!(
            changed,
            [
                (
                    DiffLineKind::Removed,
                    format!("data = <deflate+base64, 16000 bytes, sha256 {}>", short(&a))
                ),
                (
                    DiffLineKind::Added,
                    format!(
                        "data = <deflate+base64, 20000 bytes, sha256 {}, declared size 16000 \
                         does not match the data, declared hash {} does not match the data>",
                        short(&b),
                        short(&a)
                    )
                ),
            ]
        );
    }

    /// A string that only looks like a model block is compared as it is.
    #[test]
    fn a_model_block_inside_a_string_diffs_verbatim() {
        let text = |data: &str| {
            format!(
                "[file]\nnotes = \"\"\"\n[[models]]\nhash = \"ab\"\nsize = 3\n\
                 data = '''\n{data}\n'''\n\"\"\"\n"
            )
        };
        let diff = diff_of(&text("QUFBQQ=="), &text("QkJCQg=="));
        use DiffLineKind::{Added, Removed};
        let changed: Vec<(DiffLineKind, String)> = kinds(&diff)
            .into_iter()
            .filter(|(k, _)| *k != DiffLineKind::Context)
            .collect();
        assert_eq!(
            changed,
            [
                (Removed, "QUFBQQ==".to_owned()),
                (Added, "QkJCQg==".to_owned())
            ]
        );
    }

    /// A side that does not parse as TOML shows both sides as they are.
    #[test]
    fn a_footprint_file_that_does_not_parse_diffs_raw() {
        let broken = |step: &[u8]| format!("this is not toml\n{}", honest(step));
        let diff = diff_of(&broken(&step_bytes(3, 4000)), &broken(&step_bytes(7, 5000)));
        let lines = kinds(&diff);
        assert!(lines.iter().any(|(_, t)| is_base64_line(t)), "{lines:?}");
        assert!(!lines.iter().any(|(_, t)| t.starts_with("data = <")));
        assert!(!diff.inside_model_data);
    }

    /// Different data that inflates to the same model summarises alike, so
    /// the raw diff is shown with the note instead of nothing.
    #[test]
    fn equal_summaries_over_different_files_show_the_raw_diff_and_the_note() {
        let step = step_bytes(3, 4000);
        let hash = crate::step_model_hash(&step);
        let rewrapped = footprint_with_model(&hash, step.len(), &step, 60);
        let diff = diff_of(&honest(&step), &rewrapped);
        assert!(diff.inside_model_data);
        let lines = kinds(&diff);
        assert!(
            lines
                .iter()
                .any(|(k, t)| *k == DiffLineKind::Added && is_base64_line(t))
        );
        assert!(diff.added > 0 && diff.removed > 0);
    }

    /// A footprint file added with a model lists the summary line too.
    #[test]
    fn a_new_footprint_file_with_a_model_lists_its_summary() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let step = step_bytes(5, 3);
        let root = commit_file(&repo, "R0603.SNXFPT", honest(&step).as_bytes(), "base");
        let diff = commit_file_diff(dir.path(), &root, "R0603.SNXFPT").unwrap();
        let lines = kinds(&diff);
        assert!(lines.iter().all(|(k, _)| *k == DiffLineKind::Added));
        let summary = format!(
            "data = <deflate+base64, 12 bytes, sha256 {}>",
            short(&crate::step_model_hash(&step))
        );
        assert_eq!(lines.last().map(|(_, t)| t.clone()), Some(summary));
    }

    /// Without models a footprint file diffs line for line, as any file.
    #[test]
    fn a_footprint_file_without_models_diffs_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "R.snxfpt", b"[file]\nname = \"R\"\n", "base");
        let edit = commit_file(&repo, "R.snxfpt", b"[file]\nname = \"R2\"\n", "edit");
        let diff = commit_file_diff(dir.path(), &edit, "R.snxfpt").unwrap();
        use DiffLineKind::{Added, Context, Removed};
        assert_eq!(
            kinds(&diff),
            [
                (Context, "[file]".to_owned()),
                (Removed, "name = \"R\"".to_owned()),
                (Added, "name = \"R2\"".to_owned()),
            ]
        );
        let FileDiffBody::Text { hunks, .. } = &diff.body else {
            unreachable!();
        };
        assert_eq!(hunks[0].lines[2].new_line, Some(2));
        assert!(!diff.inside_model_data);
    }

    #[test]
    fn an_unknown_commit_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.snxsch", b"one\n", "base");
        let missing = "0".repeat(40);
        assert!(commit_file_diff(dir.path(), &missing, "a.snxsch").is_err());
    }
}
