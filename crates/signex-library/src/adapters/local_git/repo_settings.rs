//! The line-ending guard and the footprint diff driver of an ordinary
//! library repository (#2343, #3109): the same lines and settings an import
//! repository gets ([`crate::import_snapshot`]). Each is written only when
//! it is missing, so a user's own value stays. Why and when:
//! `docs/architecture/library-writes.md`, "Line endings and footprint diffs".

use std::path::Path;

use signex_types::project_vcs_files::{ManagedFileError, read_for_edit};

use crate::adapter::LibraryError;
use crate::import_snapshot::{
    BYTES_AS_WRITTEN_ATTRIBUTE, FOOTPRINT_DIFF_ATTRIBUTE, FOOTPRINT_TEXTCONV_KEY, find_signex_cli,
    footprint_textconv_command, local_config,
};

/// The setting the line-ending guard turns off in the repository's config.
pub(super) const AUTOCRLF_KEY: &str = "core.autocrlf";

fn backend(what: &str, e: impl std::fmt::Display) -> LibraryError {
    LibraryError::Backend(format!("{what}: {e}"))
}

/// At `git init`: the guard and diff lines go into `.gitattributes`, which
/// the first commit records, and the settings into the repository's own
/// config (never the user's global one).
pub(super) fn prepare_new_repo(repo: &git2::Repository, root: &Path) -> Result<(), LibraryError> {
    prepare_new_repo_with(repo, root, find_signex_cli().as_deref())
}

pub(super) fn prepare_new_repo_with(
    repo: &git2::Repository,
    root: &Path,
    cli: Option<&Path>,
) -> Result<(), LibraryError> {
    add_missing_lines(
        &root.join(".gitattributes"),
        &[BYTES_AS_WRITTEN_ATTRIBUTE, FOOTPRINT_DIFF_ATTRIBUTE],
    )?;
    let mut local = local_config(repo)?;
    turn_off_autocrlf_if_unset(&mut local)?;
    set_textconv_if_missing(&mut local, cli)
}

/// On opening a repository an older build made: nothing tracked changes.
/// The lines `.gitattributes` lacks go into `.git/info/attributes` and the
/// settings into the repository's config. The line-ending guard is left out
/// while a conversion shapes the checkout, as turning it off then would show
/// every converted file as changed.
pub(crate) fn prepare_existing_repo(root: &Path) -> Result<(), LibraryError> {
    prepare_existing_repo_with(root, find_signex_cli().as_deref())
}

pub(super) fn prepare_existing_repo_with(
    root: &Path,
    cli: Option<&Path>,
) -> Result<(), LibraryError> {
    let repo = git2::Repository::open(root).map_err(|e| backend("git open", e))?;
    let tracked = read_or_empty(&root.join(".gitattributes"))?;
    let info_path = repo.commondir().join("info").join("attributes");
    let info = read_or_empty(&info_path)?;
    let mut local = local_config(&repo)?;
    let mut rows = vec![FOOTPRINT_DIFF_ATTRIBUTE];
    if !converts_line_endings(&repo, &tracked, &info)? {
        rows.insert(0, BYTES_AS_WRITTEN_ATTRIBUTE);
        turn_off_autocrlf_if_unset(&mut local)?;
    }
    rows.retain(|row| !tracked.lines().any(|line| line.trim_end() == *row));
    if !rows.is_empty() {
        // The atomic write makes a missing `info` folder.
        add_missing_lines(&info_path, &rows)?;
    }
    set_textconv_if_missing(&mut local, cli)
}

/// Add each of `rows` that the attributes file at `path` lacks, keeping the
/// rest of it. A link, read-only or non-UTF-8 file is left as it is (a link
/// is never read through), with a warning.
fn add_missing_lines(path: &Path, rows: &[&str]) -> Result<(), LibraryError> {
    let existing = match read_for_edit(path) {
        Ok(text) => text.unwrap_or_default(),
        Err(e @ (ManagedFileError::Read { .. } | ManagedFileError::Write { .. })) => {
            return Err(backend("read attributes", e));
        }
        Err(e) => {
            tracing::warn!(
                target: "signex::library",
                "line-ending and diff attributes not added: {e}"
            );
            return Ok(());
        }
    };
    let merged = signex_types::managed_block::append_missing_lines(&existing, &rows.join("\n"));
    if merged == existing {
        return Ok(());
    }
    signex_types::atomic_io::atomic_write(path, merged.as_bytes())
        .map_err(|e| backend(&format!("write {}", path.display()), e))
}

/// Whether git converts line endings in this checkout today: an effective
/// `core.autocrlf` of `true` or `input` that no `* -text` line overrides, or
/// a `text`, `eol` or `crlf` attribute that is set.
fn converts_line_endings(
    repo: &git2::Repository,
    tracked: &str,
    info: &str,
) -> Result<bool, LibraryError> {
    let config = repo.config().map_err(|e| backend("git config", e))?;
    let autocrlf = match config.get_bool(AUTOCRLF_KEY) {
        Ok(on) => on,
        Err(e) if e.code() == git2::ErrorCode::NotFound => false,
        Err(_) => config
            .get_string(AUTOCRLF_KEY)
            .is_ok_and(|value| value.trim().eq_ignore_ascii_case("input")),
    };
    let guarded = [tracked, info].iter().any(|text| {
        text.lines()
            .any(|line| line.trim_end() == BYTES_AS_WRITTEN_ATTRIBUTE)
    });
    Ok((autocrlf && !guarded) || sets_conversion(tracked) || sets_conversion(info))
}

/// Whether any line of an attributes file sets `text`, `eol` or `crlf`
/// (`-text`, `!text` and the like unset them and do not count).
pub(super) fn sets_conversion(attributes: &str) -> bool {
    attributes
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .flat_map(|line| line.split_whitespace().skip(1))
        .any(|attribute| {
            let name = attribute.split('=').next().unwrap_or_default();
            matches!(name, "text" | "eol" | "crlf")
        })
}

/// The text of the attributes file at `path`, empty when it is missing. A
/// link, read-only, hard-linked or non-UTF-8 file reads as empty too: it is
/// never read through, as `add_missing_lines` never writes it (a read-only
/// one that sets a conversion then counts only through `core.autocrlf`).
fn read_or_empty(path: &Path) -> Result<String, LibraryError> {
    match read_for_edit(path) {
        Ok(text) => Ok(text.unwrap_or_default()),
        Err(e @ (ManagedFileError::Read { .. } | ManagedFileError::Write { .. })) => {
            Err(backend(&format!("read {}", path.display()), e))
        }
        Err(_) => Ok(String::new()),
    }
}

fn is_set(config: &git2::Config, key: &str) -> Result<bool, LibraryError> {
    match config.get_entry(key) {
        Ok(_) => Ok(true),
        Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(false),
        Err(e) => Err(backend(&format!("git config {key}"), e)),
    }
}

/// `core.autocrlf = false` in the repository's own config, which wins over
/// a user's global setting, unless the repository already names a value.
fn turn_off_autocrlf_if_unset(local: &mut git2::Config) -> Result<(), LibraryError> {
    if is_set(local, AUTOCRLF_KEY)? {
        return Ok(());
    }
    local
        .set_bool(AUTOCRLF_KEY, false)
        .map_err(|e| backend("git config core.autocrlf", e))
}

/// Name the textconv driver when its program is installed and the
/// repository has no driver of its own. Without one git shows plain text.
fn set_textconv_if_missing(
    local: &mut git2::Config,
    cli: Option<&Path>,
) -> Result<(), LibraryError> {
    let Some(exe) = cli else {
        tracing::debug!(
            target: "signex::library",
            "signex-textconv not found: footprint diffs in this library stay plain text"
        );
        return Ok(());
    };
    if is_set(local, FOOTPRINT_TEXTCONV_KEY)? {
        return Ok(());
    }
    local
        .set_str(FOOTPRINT_TEXTCONV_KEY, &footprint_textconv_command(exe))
        .map_err(|e| backend("git config diff.snxfpt.textconv", e))
}
