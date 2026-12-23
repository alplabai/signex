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
  `read_confined`, `write_cache`, `write_bytes`), and a wrapper of those
  (`read_library_sheet`,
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
- with `--no-growth <base>`, the baseline's total is above the base's total.
  The total, not each line, so a file renamed or split (its sites moved to
  other lines) passes and only more sites in all fail; a base that is not a
  commit fails;
- a file a private wrapper is listed for (`FILE_WRAPPERS`) no longer exists.

The standard library's `ptr::write_bytes` is not counted (a name reached
through `ptr::`).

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
by `#[path]`, `include!`, `include_str!` or `include_bytes!` (bare or
path-qualified, `std::include!`) into the source tree of a crate the
including crate may not depend on (rule 8: only an adapter depends on an
io-block crate, no adapter on another adapter) is refused by
`scripts/check_arch_guard.sh` (rule 9). So are:

- any include from an io-block crate into another crate, and an absolute
  include path;
- a `#[path]` or `include!` whose argument is not a plain string;
- any include inside `tests/shared/` itself (shared files stand alone);
- Rust source from outside every crate unless it comes from `tests/shared/`
  into test code: a file under a crate's `tests/`, a `src/` file named like
  a test file whose `mod` line is test-gated (`#[cfg(test)]` or
  `#[cfg(all(.., test, ..))]`), or a file a test-gated `#[path]` module, or
  one in test code, names; a file only named like a test is not test code.

An include from `tests/shared/` in test code, or any other include within
the same crate, is not. An include macro is matched whatever its delimiter
(`include!(..)`, `include![..]`, `include!{..}`, qualified or not). There is
no exception list.

What rule 9 does not catch. Rule 8, the dependency graph, is the boundary;
rule 9 is a syntax check over written include sites, and it narrows the side
doors without closing all of them. After the PR 1 review (item 14), Hakan
allowed on 2026-12-18 that rule 9 be simplified as long as the
crate-boundary and `tests/shared/` checks above stay, with no new exception
list. Within that allowance, the implementation dropped the earlier
token-tree, macro-fragment and same-crate alias checks:

- an include or `path =` attribute written inside a macro's tokens (a
  `macro_rules!` body, the arguments of any macro call such as `cfg_if!`),
  or built from macro fragments (`$m!(..)`, `#[$a] mod`): the guard reads
  only syntax outside token trees, so such an include, across a crate
  boundary included, passes;
- a raw identifier `r#include!(..)`;
- a test-named file of the same crate compiled in a second time under a
  `#[path]` module that is not test-gated (test code in production; within
  one crate, so no rule 8 line is crossed);
- text inside the value string of a `cfg(all(..))`.

Review catches these: an include across a crate line written through a
macro is as visible in a diff as one written plainly.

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
  gives, read from an empty probe file) once all bytes are in. A replace
  keeps the permission bits (`mode & 0o777`) only, as `atomic_io` does:
  not the owner, the group, ACLs or extended attributes, and not setuid,
  setgid or sticky; the mode is taken only from a regular file (a name
  swapped for a link or anything else meanwhile is refused). Windows:
  opened with no sharing, so no other process opens it before its DACL and
  bytes are in (Windows test
  `a_temporary_file_cannot_be_opened_while_it_is_written`).
- **The Windows DACL kept.** A replace copies the replaced file's DACL to
  the temporary file before any byte is written and reads it back. What is
  compared is the access it grants, not its bytes (`dacl_entries.rs`: the
  same allow entries in any order, inherit-only entries and inheritance
  flags ignored on a file, entries in order once a deny is present). Access
  masks are compared raw: the access check does not map a generic right
  stored in a file's ACE, so such an entry grants nothing and is never
  taken for the file rights it names; a refusal where the two would be
  equal is accepted. A DACL that does not come out granting the same
  access (an inheritable entry of a wider folder would join it, say) fails
  the write (`ConfineError::PermissionsNotKept`) and the old file stays, so
  access is never widened (Windows test
  `a_save_that_would_change_the_dacl_is_refused`, a file moved from a
  private folder into a shared one).
- **A new file never replaces one.** Unix: a new file lands through a
  create-only primitive only, the platform's rename that never replaces
  (Linux `renameat2(RENAME_NOREPLACE)`, macOS `renameatx_np(RENAME_EXCL)`),
  else a hard link (`linkat`, which fails on any name there). Where neither
  exists the write is refused with `NoReplaceUnsupported`; there is no
  claim-then-rename fallback, and the target name is never deleted or
  replaced by a new file. A temporary name is removed only while it still
  holds the write's own file (same device and inode; the file is kept open
  until then, so its inode cannot be reused). Limit: the check and the
  unlink are two calls, so a file another program renames onto this
  write's own temporary name (predictable, `<name>.<pid>-<counter>.tmp`)
  between them is deleted; the cleanup never touches the target name.
  Tests in `src/unix_landing_tests.rs`.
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
  a name being made is refused, and a parent name (`..`) anywhere in the
  path is refused (`UnsupportedName`) on the path itself, before anything
  is resolved or made: Windows folds `..` away before the file system is
  asked and Unix walks it, so resolving first would answer differently per
  platform.
- **A sub-root.** `Root::sub_root` opens a folder inside the root (for the
  adapter, a kept document's folder in a project) through the held handles
  and binds it as a root of its own, as `Root::open` binds one.
- **Identity.** `Root::is_same_folder` compares two bindings; the rebind
  above is its caller.
- **Append and rename inside the root** (what a journal needs).
  `Root::append` adds to a regular file with one name (a hard-linked file is
  refused), created owner-only (Unix `0o600`) when missing, never through a
  link, and syncs it (on Unix a file it creates also has its folder synced).
  An append is not atomic: when writing or syncing fails, part of the bytes
  may already be in the file. `Root::rename` moves a regular file to a name inside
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

A root's identity is as exact as the file system's file ids. The volume's
capability is checked first: a volume that does not report
`FILE_SUPPORTS_OPEN_BY_FILE_ID` (FAT, exFAT, a share or file system that
does not say so) keeps no stable file id, since a folder removed and made
again at the same place can carry the id the root was bound to. There, and
where the volume does not support an identity query (the flags,
`FileIdInfo`, a volume GUID path), `Root::open` and `Root::sub_root` fail
closed with `ConfineError::NoStableIdentity`; a zero or invalid id is
refused the same way. No root is bound on such a volume, so nothing is read
or written there through this crate. The identity also carries the volume
GUID path, since a cloned volume can share the serial; the in-place
re-check and the identity-checked rebind compare it.
`FILE_SUPPORTS_OPEN_BY_FILE_ID` is treated as a necessary condition, not as
proof of a persistent identity, and whether these volumes are supported is
decided before PR 2 wires the block into the app. `NoStableIdentity` stays
its own typed kind, never folded into a transient IO or permission error
(`ConfineKind::NoStableIdentity`, kept in `RootRefused::cause`); there is no
weaker mode (decided by Hakan).

Windows SMB shares and mapped network drives (a UNC path, no volume GUID
path) are refused with `NoStableIdentity`, even where an NTFS-backed
server reports `FILE_SUPPORTS_OPEN_BY_FILE_ID`: without a volume GUID the
binding cannot be told from a clone. macOS SMB and NFS mounts are expected
to be refused the same way (not measured). This follows the maintainer's
matrix: a network share or NAS is refused now, and gets a working copy
later (#4025); what cannot be verified fails closed.

Platform errors keep their class as well: `Busy` (a sharing or lock
violation, a cloud file in use or under a property lock), `Unavailable`
(a device not ready, a network share gone or timed out, a cloud file
provider not running or timed out),
`PermissionNeeded`, `ReadOnly`; the other cloud file codes (corruption,
not supported, pinned, ..) stay `Io` with their cause. A replace refused
because another process holds the target open comes back from Windows as
`ERROR_ACCESS_DENIED`, the same code as a missing permission; it is not
told apart, so it answers `PermissionNeeded`.

### Windows: every file-system call

Every call the crate makes on Windows, after the PR 1 review (Hakan;
Caner's review items 1 to 3): what it acts on, whether it can change
anything before the check on the opened handle runs, and what stops a swap
between check and use. A folder held for an operation is opened without
delete sharing, so neither it nor an ancestor can be renamed while it is
held. Every name below a held folder is opened, created and renamed
relative to that folder's handle (`NtCreateFile` and `NtSetInformationFile`
with `RootDirectory`, `windows_nt.rs`), one plain name at a time (a
separator, `.` or `..` is refused before the call), so no path to a file or
a child folder is ever built.

| Call | Path or handle | Changes before its check | What stops a swap |
|---|---|---|---|
| `root_in_place`: open the root's path as itself, read attributes, file id, volume GUID | path, read only, delete sharing | nothing | compared with the bound identity on the handle |
| `open_folder`: open a folder (links followed), final path | path, read only | nothing | the root checked again once held; the handle's final path must be exactly the resolved folder (a folder swapped for a link before the hold is refused), inside the root |
| `entry`, `real_name`, `folder_is_not_a_file`: open the name as itself for attributes | held folder handle + name, read only | nothing | advisory; every change is decided again on a handle |
| `open_file` (read): open the name as itself; a non-link reparse point reopened | held folder handle + name, never creates | nothing | link refused on the handle; the reopen must be the same file id; final path in the held folder |
| `replaced`: open the target as itself for `READ_CONTROL` (its DACL and its long name) | held folder handle + name, read only | nothing | link refused on the handle; final path in the held folder |
| `create_temp`: create a new temporary name (`FILE_CREATE`, as itself, unshared, `DELETE` access) | held folder handle + name | creates an empty file under a fresh name in the held folder | create-only never follows or replaces; final path checked before any byte or DACL |
| write landing (replace and new): `FileRenameInformation` with `RootDirectory` | the temporary file's handle into the held folder handle | renames that file, replacing only for a replace | the temporary handle is unshared; the target is a plain name in the held folder, the long name for a replace through an 8.3 alias |
| temporary file removal (failure, cancellation, the drop guard): `FileDispositionInfo` | the temporary file's handle | deletes that file only | as above; nothing is deleted by name |
| `append`: open the name as itself with `FILE_OPEN_IF`; a non-link reparse point reopened | held folder handle + name | may create an empty file at the name in the held folder | create opens a link as itself (never its target); final path, link count 1 and, for a reopen, the same file id are checked before any byte |
| `rename`: open the source as itself (`DELETE`, never creating), then `FileRenameInformation` with `RootDirectory` | handles | nothing before the check; then renames that handle into the held target folder | the source is checked on its own handle (not a link or folder, final path in its held folder) |
| `create_folder`: open the name as a folder, itself, with `FILE_OPEN_IF` | held folder handle + name | may create an empty folder at the name in the held folder | an existing link is opened as itself and refused; the folder's final path must lie in the held folder |
| `into_root` (`sub_root`): identity of the held folder | handle, read only | nothing | the folder was found through `open_folder` |
| `read_own_in` (the journal read, S5a): `root_in_place`, `open_folder` of the one folder name, `entry` and `open_file` (read) of the one file name, then the bytes, capped | held folder handle + names, read only, never creates | nothing | as `root_in_place`, `open_folder`, `entry` and `open_file`; the file must be a regular file with one link; a missing folder or file is missing only while the root is still in place; a lookup a rename raced is made again a few times and then refused |

What this guarantees: nothing is created, renamed or deleted outside the
root. The creating calls (`create_temp`, `append`, `create_folder`) create
only a plain name relative to a held folder's handle, a link at the name is
opened as itself and never followed, and every rename and delete acts on a
verified handle. A held folder that is empty can still be turned into a
junction in place (a junction is set on a folder, not by renaming it);
since every lookup is made relative to the held handle, nothing is then
opened, created or renamed outside the root through it (Windows tests in
`windows_link_tests.rs`, below).

What it does not: the folder itself is opened by its resolved path, before
it is held, so what that path leads to is checked after the open (the final
path must be exactly the folder resolved, inside the root), and what is
refused there is a typed refusal, never a fallback to a path-based call.
`OBJ_DONT_REPARSE` is not used: names are opened as themselves
(`FILE_OPEN_REPARSE_POINT`) and a link is refused on its handle, but an
ancestor of the root that is a junction or a mount point is followed as
the root's own path is. B6 (write-ledger.md) is not loosened: no handle
that blocks a rename of the root is held between operations.

### Platform support

How a root's identity is known on each platform, per the maintainer: the
capability is verified on the volume, never inferred from the file
system's name, and anything it cannot verify fails closed
(`NoStableIdentity`). Verified means measured here; Unverified means not
measured and not assumed either way.

| Platform and file system | Status | Basis |
|---|---|---|
| Windows NTFS | Verified | the Windows CI shard (`tests_windows.rs`) |
| Windows ReFS, FAT, exFAT | Unverified | not measured; the flag check refuses a volume that does not report `FILE_SUPPORTS_OPEN_BY_FILE_ID` or a GUID path |
| Windows SMB shares, mapped network drives | Unsupported | no volume GUID path, so `NoStableIdentity` even on an NTFS-backed server; working copy later (#4025) |
| macOS SMB and NFS mounts | Unverified | expected refused (`NoStableIdentity`), not measured; working copy later (#4025) |
| macOS APFS | Verified | `VOL_CAP_FMT_PERSISTENTOBJECTIDS` valid and set, measured 2026-12-18; every macOS test binds on it |
| macOS HFS+ | Verified | the bit valid and set on an `hdiutil` image, 2026-12-18 |
| macOS FAT32 (`msdos`) | Unsupported | the bit valid and clear on an `hdiutil` image (the filesystem compatibility analysis also saw a folder made again at the same path get the same inode while the old one was held); refused, test `a_fat32_volume_binds_no_root` |
| macOS exFAT | Unsupported | the bit valid and clear on an `hdiutil` image; refused |
| Linux ext4, btrfs, xfs, tmpfs | Unverified | Linux offers no volume capability query to trust, so a root binds on device and inode with the folder held; the Linux CI runs the tests on its own file system |
| Linux vfat | Unverified | inode numbers change after a cache drop or a remount; the bound root then no longer matches and is refused, which fails closed |

Unix binds device and inode and holds the root folder, so the inode is not
reused while it is bound.

Windows names: under `\\?\` a stream (`name:x`), a device (`CON`, `NUL`,
`CONIN$`, `CONOUT$`, `COM0`-`COM9`, `LPT0`-`LPT9` and the superscript-digit
forms, with or without an extension) or a name ending in a dot or a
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
  `a_reopen_takes_only_the_same_file_and_never_creates`;
- acting on verified handles:
  `a_temporary_file_cannot_be_renamed_or_deleted_by_name_before_it_lands`,
  `a_rename_by_handle_moves_to_a_free_name_and_refuses_a_taken_one`, and on
  every platform
  `a_rename_without_replacing_never_replaces_a_file_put_there_after_the_check`
  (a file put at the target after the check, kept out only by the
  platform's exclusive rename);
- links and junctions (`src/windows_link_tests.rs`):
  `a_junction_at_the_name_is_refused`,
  `a_link_that_stays_inside_is_followed`,
  `a_root_replaced_by_a_junction_is_refused`,
  `a_junction_swapped_before_the_hold_and_repointed_outside_lands_nothing`,
  and a held empty folder turned into a junction mid-operation:
  `a_held_target_folder_turned_into_a_junction_gets_no_rename_outside`,
  `a_held_folder_turned_into_a_junction_gets_no_append_outside`,
  `a_held_folder_turned_into_a_junction_gets_no_folder_outside`;
- the DACL and names: `a_save_that_would_change_the_dacl_is_refused`,
  `a_save_through_a_short_name_keeps_the_long_name` (skipped, with a
  message, on a volume that makes no 8.3 names).

The volume checks themselves are tested as pure functions on every
platform (`src/tests.rs`: `only_a_volume_with_stable_file_ids_binds_a_root`,
`an_unsupported_identity_query_is_no_stable_identity`,
`the_volume_guid_is_read_from_a_guid_final_path`); CI has no FAT volume or
cloned volume to bind on Windows.

## Removal

The PR that moves the last caller behind a port deletes the frozen copies,
the scenario runner in the app, `scripts/check_confine_freeze.sh`, its
controls, its baseline and its two CI steps, and this page.
