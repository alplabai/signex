# The confine freeze: two copies until the last caller moves

`signex-io-platform-fs` is the first `io-block` crate (crate-roles.md): the
handle-based confined file access the native adapters share. Its mechanisms
are a copy of the app's `confined_fs` (`crates/signex-app/src/app/document_ids/confined_fs/`)
and `handle_fs` (`crates/signex-app/src/app/handle_fs.rs`), extended with
the three behaviours write-ledger.md B7 requires, and with the mechanisms
the native adapters need next (below). The app copies stay until their
callers move behind ports, one step at a time.

## The decision

Decided 2026-12-17 (Hakan), in English (the original is Turkish):

- A temporary copy plus a ratchet is approved.
- `signex-io-platform-fs` is created in Stage C (C1c). This is also the
  maintainer approval an `io-block` crate needs. Its file-system mechanisms
  land first, as minimal infrastructure carved out of PR 3; the rest of PR 3
  (the native document store) follows separately.
- The old `confined_fs` and `handle_fs` implementations are frozen.
- A guard records today's call sites as a baseline. New call sites are
  forbidden, and the baseline may only shrink.
- Shared behaviour is verified by the same test scenarios wherever possible.
- The old implementations and the temporary ratchet are removed in the PR
  where the last caller moves behind a port.
- No exception is added to the C1b dependency rules (crate-roles.md rule 8).

Amended by Hakan on 2026-12-18, when the mechanisms were carved out of PR 3:
the frozen copy is never widened in place. It is retired by moving its callers to ports, and
deleted when its last caller moves. This replaces the earlier rule that a
critical fix lands in both implementations, fixed on trunk in the frozen copy
first. The ADR-0006 IO census and the C1b dependency rules stay as they are.

## The ratchet

`scripts/check_confine_freeze.sh` (controls:
`scripts/test_check_confine_freeze.sh`; CI: "Confine freeze guard" in the
`lint` job) counts, per Rust file and outside the frozen files, each
identifier read as syntax by ast-grep that names:

- a frozen copy's own entry point, `read_file_in`, `write_file_in`,
  `confined_fs` or `handle_fs`, in any crate;
- an app wrapper built on them that other files can call (`read_notebook_file`,
  `read_confined`, `write_cache`, `write_bytes`, and the journals'
  `SignexDir` over `handle_fs`), and a wrapper of those (`read_library_sheet`,
  `assemble_project_sheets_confined_from`, `read_cells_on_disk`,
  `read_notebook_files`), in any file of signex-app (they are crate-visible,
  so no other crate can call them);
- a wrapper private to its file (`cache_bytes`, `write_report`,
  `write_or_hand`, `read_board_notes`, `write_export_task`,
  `read_notebook_texts`), in that file only, where alone it can be called.

The wrapper lists were taken with ast-grep from the functions that hold a
frozen call (review of PR 3, finding 5: a new caller of
`notebook_project::refusal::read_notebook_file` was not counted). Every count
is a line of `scripts/confine-freeze-baseline.txt` under its `what:`,
`evidence:` and `principle:` block. It fails when:

- a file's count is above its line, or a file has no line (a new call site);
- a file's count is below its line, or a listed file names them no more:
  the line is lowered or deleted in the same change, so no slack is left to
  spend later;
- a line lacks its justification block;
- with `--no-growth <base>`, a line is new against the base's baseline or
  higher than there.

At the start the baseline holds 139 sites in 36 files. One of them is the
shared scenario runner below, which uses the frozen copy on purpose; two are
another function spelled like a wrapper (`SavedProject::write_bytes`), and
their lines say so.

Blind spots, caught in review:

- a `use .. as` alias counts once, at the `use`; its later uses do not;
- wrappers count as far as they are listed, two levels deep (the second
  level added in the delta review of PR 3): a function that calls a
  second-level wrapper (`scan_notebooks`, the notebook and measurement jobs)
  is not a wrapper itself, so a new caller of that function is not counted;
- an existing wrapper's body may come to call another frozen item without
  a new site, since a call moved between functions keeps the file's count;
- a name is read, not a path, so another function spelled like a
  crate-visible wrapper counts too (the `SavedProject::write_bytes` lines).

A new wrapper always shows: it needs a new frozen-item site, which fails.
There is no edit guard on the frozen files themselves: each carries a header
pointing here, CODEOWNERS covers them, and the rule below is checked in
review.

## Retiring the frozen copy

The frozen copy is never widened in place: no new caller, no new mechanism,
no fix that grows what it does. A problem found in it is answered by moving
the callers it affects behind a port onto `signex-io-platform-fs`; each move
lowers the baseline, and the move of the last caller deletes the copy
(amended by Hakan, replacing "a critical fix lands in both
implementations"). The shared scenarios run on both until then.

## The shared scenarios

`tests/shared/confine_scenarios.rs`, at the repository root and outside
every crate's source tree, is one list of scenarios over a small `Confined`
trait. It holds only test contracts, fixtures and expectations: no
implementation and no crate-private item. Both implementations include it
by `#[path]`: the crate's `Root` (`crates/signex-io-platform-fs/tests/scenarios.rs`)
and the frozen copy
(`crates/signex-app/src/app/document_ids/confine_scenarios_tests.rs`); the
app does not depend on the crate. An outcome is compared at the level both
give the same answer: missing, taken, or refused.

The neutral place is the maintainer's route (decided by Hakan): an include
by `#[path]`, `include!`, `include_str!` or `include_bytes!` into the source
tree of a crate the including crate may not depend on (rule 8: only an
adapter depends on an io-block crate, no adapter on another adapter) is
refused by `scripts/check_arch_guard.sh` (rule 9); an include from
`tests/shared/` or within the same crate is not.

On both: a read inside; a missing file; a file outside; the read cap; a
replace inside leaving no temp file; a write into a missing folder (no folder
made); a new file never replacing one; a write outside; a read-only file.
Unix only, on both: a link to a folder inside followed; a link at the name
that leaves the root (read and write; the file outside and the link kept); a
dangling link on write (nothing created); a link inside on read; a FIFO
refused without blocking.

Only in the crate's own tests, because the copies differ by design or the
frozen copy has no seam for it:

- a link at the name that stays inside is written through and kept (the
  frozen copy refuses it; B7 requires following it);
- a dangling link on read (the frozen copy answers not found, the crate
  refuses the reference);
- a folder moved while its handle is held gets nothing and answers a
  missing folder, and a folder swapped for a link likewise (they need a hook
  between the check and the rename, which the frozen copy lacks; its own
  two-phase tests stay);
- a new file is never seen empty (the frozen copy claims the name with an
  empty file first);
- the exact error kinds (the frozen copy answers `io::Error`s);
- the Windows folder hold, which no test on another platform can move.

The five handle-based confine scenarios decided 2026-12-16 (Hakan;
write-ledger.md, B7) are, with their exact outcomes, in
`crates/signex-io-platform-fs/src/tests_unix.rs`:

1. `a_link_inside_is_written_through_and_kept`;
2. `a_link_out_of_the_root_is_a_refused_reference`;
3. `a_dangling_link_is_refused_and_creates_nothing`;
4. `a_folder_moved_while_held_is_a_missing_parent_and_gets_nothing` (with
   `a_folder_swapped_for_a_link_while_held_gets_nothing`);
5. `a_new_file_is_never_seen_empty`.

## What the crate does

The review of PR 3 set these as merge criteria (decided 2026-12-17, Hakan;
in English: create Unix temporary files with safe permissions from the first
moment and keep the final permission behaviour; bind the confine roots to
trusted handles the configurator opens, never take a root's identity again
during a write, and give reads the same guarantee; on Windows keep the
existing target's DACL and never pass over a failure to keep it, verified in
Windows CI; a regression test for each). The frozen copy does not get them:
its callers move instead (above).

- **Roots bound from the grant.** `Root::open` takes the root folder's
  identity once; every check is made against it. `signex-io-native`'s
  `ScopedFs::open` and `ScopedFs::bind` are what the configurator calls at
  grant time, `ScopedFs::release` when a grant ends, and
  `ScopedFs::rebind` after a rename it authorized; no read or write takes a
  root's identity from its path again. Each read and write first checks the
  bound root is still the folder at its path: gone is `MissingParentDir`,
  anything else there (another folder, a link) is refused (decided
  2026-12-17, Hakan). Tests: the root swapped for a link, the root removed
  (and recreated), the rebind after a rename and the rebind refused for
  another folder, in `crates/signex-io-native/src/tests.rs`; on Unix,
  `a_new_folder_at_the_root_path_is_refused` (`src/tests_unix.rs`) is
  refused by this check alone. A write checks the root again once its folder
  is held, so a root swapped between the first check and the hold is
  refused (Windows test
  `a_root_swapped_before_its_folder_is_held_moves_nothing`).
- **Shared roots.** `ScopedFs` keeps its roots behind a lock and hands each
  port the `Scoped` root it asked for as a shared reference, so the
  configurator binds, releases and rebinds through `&ScopedFs` while ports
  work; a root handed out before a release stays usable until it is
  dropped.
- **An identity-checked rebind.** `ScopedFs::rebind(from, to)` opens the
  folder at `to` and takes it only when `Root::is_same_folder` says it is
  the folder bound for `from`; another folder at `to` is refused and the old
  binding stays.
- **Temporary files private from the start.** Unix: created `0o600`, given
  the final mode (the replaced file's, or what a plain create in that folder
  gives, read from an empty probe file) once all bytes are in. Windows:
  opened with no sharing, so no other process opens it before its DACL and
  bytes are in (Windows test
  `a_temporary_file_cannot_be_opened_while_it_is_written`).
- **The Windows DACL kept.** A replace copies the replaced file's DACL to
  the temporary file before any byte is written; a DACL that cannot be kept
  fails the write (`ConfineError::PermissionsNotKept`).
- **No default permissions on a replace.** When a regular file is at the
  target and its Unix mode or Windows DACL cannot be read or copied, the
  replace is refused with `PermissionsNotKept` and the old file stays as it
  was; the defaults are never used in its place (decided 2026-12-17,
  Hakan). Tests:
  `a_mode_that_cannot_be_copied_refuses_the_replace_and_keeps_the_old_file`
  (Unix) and
  `a_replace_refused_inside_the_hold_keeps_the_old_file_and_releases_its_handles`
  (Windows), through a test-only failure hook.
- **A new file left owner-only.** A new file whose default mode cannot be
  read or given lands owner-only (Unix `0o600`), never wider, and the write
  answers a typed warning (`WriteWarning::LeftPrivate`) that the adapter
  logs (decided 2026-12-17, Hakan: "Yeni dosyanın izin ayarlanamadığında
  0600 ile kalmasını kabul ediyorum", a new file whose permissions cannot
  be set may stay at `0o600`). Test:
  `a_new_file_whose_mode_cannot_be_given_lands_private_with_a_warning`.

The mechanisms the security work on the native adapters builds on. Each is
mechanism only: it enforces what the caller gives it (a cap, a place) and
decides no policy.

- **Folders beneath a held root.** `Root::create_folders` resolves the part
  that exists, requires it inside, and makes each missing name relative to
  the held folder above it, opening it without following a link; a link at
  a name being made is refused, and a part that is not a plain name
  (`..`) is refused before anything is made.
- **A sub-root.** `Root::sub_root` opens a folder inside the root (for the
  adapter, a kept document's folder in a project) through the held handles
  and binds it as a root of its own, as `Root::open` binds one.
- **Identity.** `Root::is_same_folder` compares two bindings; the rebind
  above is its caller.
- **Append and rename inside the root** (what a journal needs).
  `Root::append` adds to a regular file with one name (a hard-linked file is
  refused), created owner-only (Unix `0o600`) when missing, never through a
  link, and syncs it; `Root::rename` moves a regular file to a name inside
  the root with both folders held, as the caller's `RenameLanding` says:
  `Replace` (a read-only target refused, as a write refuses it) or
  `NoReplace`, the platform's exclusive rename, failing closed with
  `NoReplaceUnsupported` where there is none. On Unix both, and making
  folders, check the held folder is still in place right before they change
  anything, as a write does.
- **Containment before existence.** A place that does not resolve is judged
  by the deepest part of it that does: under a part outside the root, or a
  link that does not resolve, it is `Outside` whatever the error there, so
  a refusal says nothing about paths outside the root.
- **No temporary file left.** A write's temporary file (and the Unix mode
  probe) is removed by a drop guard unless it landed, also when the write
  returns early or its thread unwinds.
- **A capped head read.** `Root::read_head` reads the first bytes of a file
  up to a cap and cuts the rest, where `Root::read` refuses a file over it.

### Windows binding

Decided 2026-12-17 (Hakan): a root is identified by its volume serial number
plus its 128-bit file id (`FILE_ID_INFO`, from
`GetFileInformationByHandleEx`), and no handle that blocks a rename of the
folder or its parent is held between operations. A folder is held only
during an active operation: `Root::open` and `Root::sub_root` take the
identity and release the handle, each use opens what is at the root's path
with delete sharing to compare it, and a write, an append, a rename, making
folders or a read holds its folders (without delete sharing) only until it
returns.

So renaming the project folder or its parent is:

- free while a root is bound and nothing runs;
- refused for the length of one operation that holds a folder below it,
  the protection that operation needs. No duration is promised: on a slow
  disk or a network drive a write takes longer;
- free again once the operation has landed, failed or been cancelled (its
  thread unwound): its handles are released.

A file `open_read` returns is the caller's handle; while it is open, a
rename of its folder or an ancestor is expected to be refused, as for any
open file on Windows, and once it is dropped the rename is free.

A root's identity is as exact as the file system's file ids. A volume that
does not report `FILE_SUPPORTS_OPEN_BY_FILE_ID` (FAT, exFAT, and a share or
file system that does not say so) keeps no stable file id: a folder removed
and made again at the same place can carry the id the root was bound to.
There `Root::open` and `Root::sub_root` fail closed with
`ConfineError::NoStableIdentity`, and a zero or invalid id is refused the
same way; no root is bound on such a volume, so nothing is read or written
there through this crate. `FILE_SUPPORTS_OPEN_BY_FILE_ID` is treated as a
necessary condition, not as proof of a persistent identity, and whether
these volumes are supported is decided before PR 2 wires the block into
the app. `NoStableIdentity` stays its own typed kind, never folded into a
transient IO or permission error (`ConfineKind::NoStableIdentity`, kept in
`RootRefused::cause`); there is no weaker mode (decided by Hakan). Unix
binds device and inode and holds the root folder, so the inode is not
reused while it is bound.

Windows names: under `\\?\` a stream (`name:x`), a device (`CON`, `NUL`,
`COM1`, ..., with or without an extension) or a name ending in a dot or a
space is taken literally, so every name of a path the block is given must
be a plain file name; anything else is `UnsupportedName` before any open.

Windows tests, run in CI only (`signex-io-platform-fs`,
`src/tests_windows.rs`):

- an idle bound root does not block renaming its parent or the folder
  itself: `a_bound_root_does_not_block_renaming_its_parent`,
  `a_bound_root_does_not_block_renaming_the_project_folder`,
  `an_idle_sub_root_does_not_block_renaming_its_ancestors`;
- handles are released after success, failure and cancellation:
  `a_landed_write_releases_its_handles`,
  `folders_appends_and_renames_release_their_handles`,
  `a_replace_refused_inside_the_hold_keeps_the_old_file_and_releases_its_handles`,
  `a_cancelled_write_releases_its_handles`,
  `a_dropped_read_releases_its_folder`;
- a swapped folder with another id is refused:
  `a_root_renamed_and_replaced_after_it_was_opened_moves_nothing`,
  `a_root_swapped_before_its_folder_is_held_moves_nothing`;
- the hold during an operation: `an_ancestor_of_a_held_folder_cannot_be_renamed`,
  `a_live_read_handle_keeps_its_folder_in_place`;
- names and reopens: `stream_device_and_trailing_names_are_refused_before_any_open`,
  `a_reopen_takes_only_the_same_file_and_never_creates`.

The volume check itself is `only_a_volume_with_stable_file_ids_binds_a_root`
(`src/tests.rs`, every platform); CI has no FAT volume to bind.

## Removal

The PR that moves the last caller behind a port deletes the frozen copies,
the scenario runner in the app, `scripts/check_confine_freeze.sh`, its
controls, its baseline and its two CI steps, and this page.
