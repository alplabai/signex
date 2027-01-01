//! Signex component library subsystem (v0.9-refactor-2 — DBLib model).
//!
//! Per `v0.9-refactor-2-plan.md`, components are **rows in TSV/JSONB
//! tables**, not files. Each row references reusable primitives (`Symbol`,
//! `Footprint`, `SimModel`) by `(library_id, uuid)` tuples ([`PrimitiveRef`])
//! instead of embedding their geometry. Symbols / footprints / sims stay as
//! standalone editable primitive files; the row binds them with metadata.

pub mod adapter;
pub mod adapters;
#[cfg(feature = "ai-stub")]
pub mod ai_stub;
pub mod alternate_supply;
pub mod alternate_symbol;
pub mod alternate_symbol_edit;
pub(crate) mod board_footprint;
pub mod bom_books;
pub mod cascade;
#[cfg(feature = "local-git")]
pub mod check;
pub mod component;
pub mod components_view;
pub mod dangling;
pub mod datasheet_asset;
pub mod diff;
pub mod distributor;
pub mod distributor_http;
#[cfg(feature = "distributors-community")]
pub mod distributors;
pub mod footprint_binding;
pub mod footprint_model;
#[cfg(feature = "local-git")]
mod git_history;
#[cfg(feature = "local-git")]
pub mod git_identity;
pub mod hash;
pub mod identity;
#[cfg(feature = "local-git")]
pub mod import_snapshot;
pub(crate) mod io_ports;
pub mod library_file;
#[cfg(feature = "local-git")]
pub mod library_vcs;
pub mod lifecycle;
pub mod manifest;
pub mod manufacturer;
pub mod param;
pub mod param_edit;
pub mod part_footprint;
pub mod picture_asset;
pub mod pin_name_match;
pub mod placed_value;
pub mod ports;
pub mod pricing;
pub mod pricing_refresh;
pub mod pricing_refresh_rows;
pub mod primitive;
pub mod range_filter;
#[cfg(feature = "local-git")]
pub mod repo_branches;
#[cfg(feature = "local-git")]
pub mod repo_diff;
#[cfg(feature = "local-git")]
pub mod repo_graph;
pub mod search;
#[cfg(feature = "search-tantivy")]
pub mod search_index;
pub mod tables;
pub mod templates;
pub mod toml_literal;
pub mod validate;
#[cfg(feature = "local-git")]
mod vcs_init_files;
#[cfg(feature = "local-git")]
pub mod vcs_target_guard;
pub mod where_used;
#[cfg(feature = "local-git")]
pub mod writer;

pub use adapter::{
    CommitOutcome, ComponentSummary, FileRewrite, HeldBackFile, HistoryEntry, LibraryAdapter,
    LibraryError, LibraryQuery, PrimitiveSummary, RowEdit, RowEditOutcome, UncommittedChanges,
    Versioned, rewrite_file,
};
pub use adapters::library_set::{LibrarySet, UnresolvedRefs, absence_is_none};
pub use adapters::read_only::ReadOnlyAdapter;
#[cfg(feature = "ai-stub")]
pub use ai_stub::{PinGuess, PinoutGuess, extract_pinout};
pub use alternate_supply::{
    AlternateSupply, AlternateSupplyUpdate, Fetched, FetchedSupply, RowAlternateSupply,
    SupplySource,
};
pub use alternate_symbol::{
    AlternateSymbol, AlternateSymbolIssue, PinCompatibility, SymbolChoice, alternate_symbol_issues,
    check_pin_compatibility,
};
pub use alternate_symbol_edit::{
    AddAlternateError, DEFAULT_SYMBOL_LABEL, NO_LONGER_OFFERED_LABEL, RESERVED_SYMBOL_LABELS,
    add_alternate_symbol, move_alternate_symbol, relabel_alternate_symbol, remove_alternate_symbol,
};
pub use board_footprint::{
    DrawnBoardFootprint, drawn_board_footprint, layer_token_board_layers,
    unlisted_mechanical_layers,
};
pub use cascade::{
    CascadeKind, CascadeReport, PrimitiveSave, cascade_after_footprint_save, cascade_after_saves,
    cascade_after_sim_save, cascade_after_symbol_save, cascade_would_move_rows, patch_bump,
    retry_cannot_fix,
};
pub use component::{
    ComponentRow, DESIGNATOR_PREFIX_PARAM, DatasheetDoc, DatasheetRef, PinPadOverride, PlmReserved,
    ROW_SCHEMA, ROW_SCHEMA_HEADER, ROW_SCHEMA_REFUSED_CODE,
};
pub use dangling::{DanglingRef, RefSlot, dangling_row_refs};
pub use datasheet_asset::{
    DATASHEET_ASSET_DIR, MAX_DATASHEET_BYTES, NotAPdf, PdfAsset, datasheet_asset_path,
    datasheet_asset_rel_path, datasheet_hash, is_pdf, store_datasheet,
};
pub use diff::{
    AlternateSymbolDiff, BumpKind, LifecycleDiff, ListDiff, ParameterDiff, PinMapDiff, RowDiff,
    auto_bump_kind, diff_rows,
};
pub use distributor::{DistributorAdapter, DistributorError, DistributorPart, DistributorSource};
pub use distributor_http::{
    HttpError, HttpMethod, HttpRequest, HttpResponse, HttpTransport, SharedTransport,
};
#[cfg(feature = "distributors-community")]
pub use distributors::{
    DigiKeyAdapter, DistributorCache, JlcpcbAdapter, KeyringStore, LcscAdapter, MouserAdapter,
    PRICING_SOURCES, source_supports_pricing,
};
pub use footprint_binding::{
    FootprintBinding, FootprintCellError, decode_footprint_cell, encode_footprint_cell,
    ensure_footprint_bindings_valid, pick_binding,
};
pub use hash::hash_row_content;
pub use identity::{ComponentClass, InternalPn, Mpn, RowId};
pub use library_file::{
    ClassEntry, FORMAT_TOKEN, LibraryFile, LibraryFileError, LibraryProvenance, LibraryRow,
    LibrarySection, LibraryTable, SnxlibManifest,
};
pub use lifecycle::{BOM_UNKNOWN, LifecycleState};
pub use manifest::{
    LibraryMeta, LibraryMode, Manifest, TableConfig, UserEntry, UsersConfig, WorkflowConfig,
    WorkflowMode,
};
pub use manufacturer::{
    AlternateStatus, DistributorListing, ManufacturerLifecycle, ManufacturerPart,
};
pub use param::{ParamMap, ParamValue};
pub use param_edit::{
    MeasurementParts, blank_slot_value, commit_measurement, commit_slot_measurement,
    slot_field_seed, slot_problem, slot_unit, violation_words,
};
pub use pin_name_match::{
    Ambiguity, AmbiguousName, NameMatch, NearMatch, PinPadSuggestion, match_pins_by_name,
};
pub use placed_value::VALUE_PARAM;
pub use pricing::{
    CachedPricing, DroppedUpdate, PricingError, PricingUpdate, RowPricing, StoreOutcome, age_label,
    best_stock, best_stock_offer, current_pricing, distributor_key, format_price,
};
pub use pricing_refresh::{
    ClientResult, ClientUnavailable, FailureKind, PricingRefreshReport, RowFailure,
    refresh_library_pricing, refresh_pricing_for_rows,
};
pub use pricing_refresh_rows::refresh_selected_pricing;
pub use primitive::{
    BODY_ALTERNATE, BODY_COMMON, BODY_NORMAL, Body3D, BodyShape, CHAIN_ARC_SAMPLES,
    CHAIN_ENDPOINT_EPSILON_MM, ChainError, ChainSegment, ComponentType, ContainerMerge, Drill,
    DuplicatedUuid, EmbeddedModel, EmbeddedModels, FOOTPRINT_FILE_VERSION, Footprint,
    FootprintFile, FootprintFileError, FpGraphic, FpGraphicKind, FpGrid, FpGridDisplay, LayerId,
    LoadRepair, MAX_MODEL_BYTES, ModelError, ModelFault, PRIMITIVE_SCHEMA, PRIMITIVE_SCHEMA_HEADER,
    PRIMITIVE_SCHEMA_REFUSED_CODE, Pad, PadKind, PadShape, PinDirection, PinOrientation,
    PinSymbolKind, Polygon, PrimitiveKind, PrimitiveRef, SYMBOL_FILE_VERSION, SimKind, SimModel,
    StepAttachment, StepFileRefusal, Symbol, SymbolFile, SymbolGraphic, SymbolGraphicKind,
    SymbolLoadRepair, SymbolPin, UnstorablePinText, chain_into_closed_contour, check_step_bytes,
    duplicate_pin_numbers, has_step_extension, normalize_arc_endpoints_deg, refuse_size,
    step_model_hash, symbol_picture_path, textconv_footprint_bytes, textconv_footprint_text,
    unique_copy_name,
};
pub use range_filter::{
    EQUALS_RELATIVE_TOLERANCE, FilterBound, RangeFilter, RangeOn, RangeOp, RangeVerdict,
    approx_equal, column_unit,
};
pub use search::{Facet, FacetOp, SearchIndex, SearchQuery};
#[cfg(feature = "search-tantivy")]
pub use search_index::{TantivyIndexError, TantivySearchIndex};
pub use tables::{ALTERNATE_SYMBOLS_COLUMN, TABLE_HEADER, TableSchema};
pub use templates::{
    CategoryView, ColumnKey, ParamKind, ParamSlot, ParameterTemplate, RangeSlot, SortKey,
    TemplateRegistry, TemplateViolation, slot_violations,
};
pub use validate::validate_row_for_write;
pub use where_used::{UseSite, WhereUsedIndex};
#[cfg(feature = "local-git")]
pub use writer::{LedgerState, LibraryWriter, TableDraft, UpdateSummary};

#[cfg(feature = "local-git")]
pub use adapters::local_git::{
    DiskStamp, HeldWriteLock, LocalGitAdapter, WRITE_LOCK_WAIT, enclosing_library_file,
    hold_library_write_lock, is_write_lock_file, rewrite_file_under_library_lock, write_lock_path,
};

/// Project-level "Enable Version Control" helper. Runs
/// `git2::Repository::init` at `project_dir`, merges Signex's managed
/// block into `.gitignore` (and, when `use_lfs`, into `.gitattributes`),
/// then stages every tracked file and creates the initial commit
/// [`DEFAULT_FIRST_COMMIT_MESSAGE`] (the app passes the user's subject
/// through [`enable_project_version_control_with_message`]).
///
/// Existing `.gitignore` / `.gitattributes` files are merged, never
/// replaced: only the block between the `# >>> signex (managed) >>>` /
/// `# <<< signex (managed) <<<` markers is Signex's. Both scopes get the
/// `.gitignore` block; `project_scope` adds the `.gitattributes` block,
/// which library scope gets only for LFS. Library scope always adds the
/// line-ending guard and footprint diff lines to `.gitattributes` and their
/// settings to the new repository's config (#2343, #3109). Links and
/// read-only files are refused,
/// and so are hard-linked files on Unix only (stable std has no link count
/// on Windows). Any failure after the files are written restores them and
/// removes the `.git` this call made. `gitignore` is the
/// per-project tracking-scope picker's unticked rows; they are appended
/// outside the block, skipping lines the file already carries. Duplicate
/// or unbalanced markers refuse with [`adapter::LibraryError::Conflict`]
/// and leave the files untouched.
///
/// Used by `signex-app` so the per-project Enable Version Control
/// flow doesn't need to pull `git2` in directly. Errors propagate
/// through the existing [`adapter::LibraryError`] variants so the UI
/// can surface them in one place.
#[cfg(feature = "local-git")]
pub fn enable_project_version_control(
    project_dir: &std::path::Path,
    use_lfs: bool,
    project_scope: bool,
    gitignore: Option<&str>,
) -> Result<(), adapter::LibraryError> {
    enable_project_version_control_with(project_dir, use_lfs, project_scope, gitignore, true)
}

/// [`enable_project_version_control`] for a project that does not keep its
/// agent journals in git (`keep_agent_journals_in_git` off, #2253): the managed
/// `.gitignore` block it writes carries the `.signex/agent-*.jsonl` line.
#[cfg(feature = "local-git")]
pub fn enable_project_version_control_with(
    project_dir: &std::path::Path,
    use_lfs: bool,
    project_scope: bool,
    gitignore: Option<&str>,
    keep_agent_journals_in_git: bool,
) -> Result<(), adapter::LibraryError> {
    enable_project_version_control_with_message(
        project_dir,
        use_lfs,
        project_scope,
        gitignore,
        keep_agent_journals_in_git,
        DEFAULT_FIRST_COMMIT_MESSAGE,
    )
}

/// The first commit's subject when the caller names none.
pub const DEFAULT_FIRST_COMMIT_MESSAGE: &str = "chore: enable version control";

/// [`enable_project_version_control_with`] with the first commit's message
/// (the Enable Version Control dialog's "First commit message"). A blank
/// `message` falls back to [`DEFAULT_FIRST_COMMIT_MESSAGE`].
#[cfg(feature = "local-git")]
pub fn enable_project_version_control_with_message(
    project_dir: &std::path::Path,
    use_lfs: bool,
    project_scope: bool,
    gitignore: Option<&str>,
    keep_agent_journals_in_git: bool,
    message: &str,
) -> Result<(), adapter::LibraryError> {
    enable_project_version_control_as(
        project_dir,
        use_lfs,
        project_scope,
        gitignore,
        keep_agent_journals_in_git,
        message,
        None,
    )
}

/// [`enable_project_version_control_with_message`] by `author` (name,
/// email) when git resolves none (mockup row 26). The author signs the first
/// commit and is written to the new repository's own config with
/// [`adapters::local_git::project_repo::write_author`], so later commits use
/// it too. `None` uses git's own identity, as before.
#[cfg(feature = "local-git")]
pub fn enable_project_version_control_as(
    project_dir: &std::path::Path,
    use_lfs: bool,
    project_scope: bool,
    gitignore: Option<&str>,
    keep_agent_journals_in_git: bool,
    message: &str,
    author: Option<(&str, &str)>,
) -> Result<(), adapter::LibraryError> {
    use adapter::LibraryError;
    let message = first_commit_subject(message);

    // Before anything touches disk: never `git init` a home / shared user
    // folder, a filesystem root or a folder holding other projects (#1205).
    if let Some(reason) = vcs_target_guard::system_version_control_refusal(project_dir, None) {
        return Err(LibraryError::VersionControlRefused(reason));
    }

    // Before anything else touches disk: a refusal must leave a
    // user's existing .gitignore / .gitattributes exactly as they were.
    let (sig_name, sig_email) = match author {
        Some((name, email)) => (name.to_owned(), email.to_owned()),
        None => git_identity::identity_for_default_config()?,
    };
    prepare_new_repo_dir(project_dir)?;

    // Merge the managed blocks into the user's files in memory first, so a
    // malformed marker pair or a link refuses before anything touches disk.
    let mut files = vcs_init_files::VcsFilePlan::new(
        project_dir,
        use_lfs,
        project_scope,
        gitignore,
        keep_agent_journals_in_git,
    )?;
    if let Err(e) = files.write() {
        return Err(with_rollback_notes(e, files.roll_back()));
    }

    // From here on any failure restores the user's files, and removes the
    // `.git` this call created (the check above guarantees there was none).
    let signature = (sig_name.as_str(), sig_email.as_str());
    if let Err(e) = init_and_commit(project_dir, use_lfs, signature, author.is_some(), message) {
        let mut notes = files.roll_back();
        notes.extend(vcs_init_files::remove_new_git_dir(project_dir));
        return Err(with_rollback_notes(e, notes));
    }
    // A library repository's own config settings (#2343, #3109). The commit
    // has landed, so a failure is logged and the next open tries again.
    if !project_scope
        && let Err(e) = adapters::local_git::prepare_library_repo_settings(project_dir)
    {
        tracing::warn!(
            target: "signex::library",
            "could not add the line-ending and diff settings to {}: {e}",
            project_dir.display()
        );
    }
    Ok(())
}

/// `message`, or [`DEFAULT_FIRST_COMMIT_MESSAGE`] when it is blank.
#[cfg(feature = "local-git")]
fn first_commit_subject(message: &str) -> &str {
    if message.trim().is_empty() {
        DEFAULT_FIRST_COMMIT_MESSAGE
    } else {
        message
    }
}

/// Refuse a folder that already has an entry named `.git` (even a dangling
/// link is not ours to replace), then make sure the folder exists.
#[cfg(feature = "local-git")]
fn prepare_new_repo_dir(project_dir: &std::path::Path) -> Result<(), adapter::LibraryError> {
    use adapter::LibraryError;
    if std::fs::symlink_metadata(project_dir.join(".git")).is_ok() {
        return Err(LibraryError::Conflict(format!(
            "{} already has a .git directory",
            project_dir.display()
        )));
    }
    std::fs::create_dir_all(project_dir).map_err(|e| {
        LibraryError::Backend(format!("create project dir {}: {e}", project_dir.display()))
    })
}

/// Append rollback failures to `error` so the user hears about them.
#[cfg(feature = "local-git")]
fn with_rollback_notes(error: adapter::LibraryError, notes: Vec<String>) -> adapter::LibraryError {
    use adapter::LibraryError;
    if notes.is_empty() {
        return error;
    }
    let notes = notes.join("; ");
    match error {
        LibraryError::Conflict(m) => LibraryError::Conflict(format!("{m}; {notes}")),
        LibraryError::Backend(m) => LibraryError::Backend(format!("{m}; {notes}")),
        LibraryError::InvalidData(m) => LibraryError::InvalidData(format!("{m}; {notes}")),
        other => LibraryError::Backend(format!("{other}; {notes}")),
    }
}

/// `git init`, stage the tree and make the initial commit with `message`,
/// signed by `(name, email)`; `store_author` writes them to the new
/// repository's config first.
#[cfg(feature = "local-git")]
fn init_and_commit(
    project_dir: &std::path::Path,
    use_lfs: bool,
    (sig_name, sig_email): (&str, &str),
    store_author: bool,
    message: &str,
) -> Result<(), adapter::LibraryError> {
    use adapter::LibraryError;

    let sig = git2::Signature::now(sig_name, sig_email)
        .map_err(|e| LibraryError::Backend(format!("git signature: {e}")))?;

    let repo = git2::Repository::init(project_dir)
        .map_err(|e| LibraryError::Backend(format!("git init: {e}")))?;
    if store_author {
        adapters::local_git::project_repo::write_author(project_dir, Some((sig_name, sig_email)))?;
    }

    let mut index = repo
        .index()
        .map_err(|e| LibraryError::Backend(format!("git index: {e}")))?;
    index
        .add_all(
            ["."].iter(),
            git2::IndexAddOption::DEFAULT,
            Some(&mut adapters::local_git::skip_write_lock_files),
        )
        .map_err(|e| LibraryError::Backend(format!("git add .: {e}")))?;
    // libgit2 runs no `git-lfs` filter: store the `filter=lfs` matches as
    // LFS objects and commit their pointers, as `git add` would (#1121).
    let converted = adapters::local_git::lfs::convert_index(&repo, &mut index)
        .map_err(|e| LibraryError::Backend(format!("git lfs: {e}")))?;
    // Asking for LFS installs the push hook even with no model yet, so a
    // model committed later still has its object uploaded.
    if use_lfs || converted > 0 {
        adapters::local_git::lfs::install_pre_push_hook(&repo)
            .map_err(|e| LibraryError::Backend(format!("git lfs hook: {e}")))?;
    }
    index
        .write()
        .map_err(|e| LibraryError::Backend(format!("git index write: {e}")))?;
    // Refuse to land a commit with nothing real in it. The ignore and
    // attributes files Signex just wrote do not count: a `git status` after
    // such a commit would treat every later-added file as untracked. The
    // realistic path is "user clicked Enable Version Control on a
    // freshly-minted project that hasn't been saved yet" - surface that as
    // an actionable error.
    let has_project_files = index.iter().any(|entry| {
        let path = String::from_utf8_lossy(&entry.path);
        path != ".gitignore" && path != ".gitattributes"
    });
    if !has_project_files {
        return Err(LibraryError::Backend(
            "project directory has no files to commit — save the project first, \
             then re-enable version control"
                .into(),
        ));
    }
    let tree_oid = index
        .write_tree()
        .map_err(|e| LibraryError::Backend(format!("git write tree: {e}")))?;
    let tree = repo
        .find_tree(tree_oid)
        .map_err(|e| LibraryError::Backend(format!("git find tree: {e}")))?;
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[])
        .map_err(|e| LibraryError::Backend(format!("git initial commit: {e}")))?;
    Ok(())
}

/// Walk the commit graph at `project_dir` and return up to 50
/// commits that touched `rel_path` (relative to `project_dir`).
///
/// Mirrors [`crate::adapters::local_git::LocalGitAdapter::history`]
/// but works on **any** git repository — not just library-rooted
/// ones. Used by `signex-app`'s right-dock History panel to show
/// the active tab's file history regardless of whether the file
/// lives inside a `.snxlib` or in a plain Signex project.
///
/// Returns `Ok(vec![])` when the path has no commits yet (fresh
/// repo, untracked file, unborn HEAD). Returns
/// `Err(LibraryError::NotFound)` when `project_dir` has no `.git/`.
#[cfg(feature = "local-git")]
pub fn project_file_history(
    project_dir: &std::path::Path,
    rel_path: &std::path::Path,
) -> Result<Vec<adapter::HistoryEntry>, adapter::LibraryError> {
    use adapter::LibraryError;

    const MAX_ENTRIES: usize = 50;

    if !project_dir.join(".git").exists() {
        return Err(LibraryError::NotFound(format!(
            "no .git/ at {}",
            project_dir.display()
        )));
    }

    // Normalise the pathspec: strip a leading `project_dir` prefix
    // when the caller passed an absolute path, otherwise take
    // `rel_path` verbatim. Use forward slashes so libgit2's pathspec
    // matches on Windows the same way it does on POSIX.
    let rel_buf = if rel_path.is_absolute() {
        rel_path
            .strip_prefix(project_dir)
            .map_err(|_| {
                LibraryError::NotFound(format!(
                    "history: {} is not under {}",
                    rel_path.display(),
                    project_dir.display(),
                ))
            })?
            .to_path_buf()
    } else {
        rel_path.to_path_buf()
    };
    let rel_str = rel_buf.to_string_lossy().replace('\\', "/");

    let repo = git2::Repository::open(project_dir)
        .map_err(|e| LibraryError::Backend(format!("git open: {e}")))?;
    git_history::path_history(&repo, &rel_str, MAX_ENTRIES)
}

#[cfg(test)]
mod smoke {
    #[test]
    fn crate_compiles() {
        // Smoke test: ensures the crate builds with all module declarations.
    }
}
