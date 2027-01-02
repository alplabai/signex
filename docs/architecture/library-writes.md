# Library writes off the UI thread (#893)

`update` never takes a library's write lock or runs its git work. Every
library mutation snapshots what it needs, asks the library store on the
blocking pool and comes back as `LibraryMessage::WriteFinished`
(`signex-app` `library/writes/`). The store (`LibraryStore`) holds the
adapter of each open library and the row edit locks; the app holds a
`LibraryAccess`, the way to one library for one job and one subject.

## Order: one queue per library

Each write, and each refresh read that follows one, takes a numbered
`Turn` on its library's `WriteGate` while `update` still has the message.
The worker waits for its number. Two quick edits of one library therefore
land in the order they were made, and a read sees the writes before it.
Rejecting a second edit while one runs would drop it and make the user
retype it, so edits queue. The owed work is Model state
(`LibraryState.writes`, ADR-0003 D1). A turn is released on `Drop`: a
dropped task or a panicking worker cannot stall the writes behind it (D5).

Every row write of this app goes through `row_edit_task` (cell edit, modal
Save, primitive binds, Component Preview Save including Save All and
close-with-save), and the primitive container saves of a mounted library
take a turn too. Nothing blocks `update` to wait for them.

One exception: the Refresh All Pricing walk (`signex-library`
`pricing_refresh.rs`) stores each row's prices through `store_pricing`
on its own worker, without a turn. It is not a silent overwrite:
`store_pricing` checks each update against the row as stored, under the
library write lock and after a reload, writes only the cached prices, and
drops (and reports) an update whose row no longer matches. Closing the
library cancels the walk (`cancel_pricing_refresh_of`).

## The save ledger's order slot (#2326)

A write of a library inside an open project also joins the save ledger
([write-ledger.md](write-ledger.md), Stage D). `admit_library_write` admits
it for the subject that asked; the permit's `SaveClaim` keeps that stamp and
counts the write as saving. The worker asks the store under that stamp and
inside `Turn::hold`, under the order slot a document save of the same file
holds (`DocumentSaves`, keyed by `order_key`), so the two never run at once.
The adapter in the store does the IO.

- **One slot at a time.** A worker takes a slot only once its turn is up,
  holds it around one adapter call, and waits for no turn meanwhile. A save
  that writes several libraries (the version cascade, a SPICE model in
  another library) takes and releases each library's slot in turn, so two
  such saves cannot wait for each other.
- **A symbol or footprint container** holds the slot of its own file for the
  container write, then its cascade takes the slots of the libraries.
- **Refresh All Pricing, the BOM Studio's Refresh prices and a library
  import** hold the claim until their end was handled, but not the slot:
  most of their time goes to the network or the converter. The price write
  is checked under the library write lock, as above. Refresh prices skips a
  library that is refused and names it in Messages.
- **A library outside every open project** has no claim and keeps only its
  turn. Its container files still take their own slot.

## Rebase on this app's own writes

The gate keeps, per row, the revision this app's latest write produced
(`OwnRevisions`). A queued cell edit or browser bind was built from the row
the user saw; if an earlier write of this app moved the row on, the edit's
patch is applied on top of the stored row instead of being refused. A row
that changed for any other reason (another process or user) does not match
the ledger, so the adapter's `RowChanged` check still refuses the edit and
the typed text stays for a retry. Whole-row writes (modal Save, Component
Preview Save and bind) are never rebased.

The worker returns the row it actually wrote and the completion caches that
whole row with its revision, so a cached copy and its revision always
describe the same stored row.

## Boundaries (ADR-0003 D2)

- Quit waits (bounded) for every library's queue, looking at the libraries
  when the wait starts.
- Closing a library with writes pending is deferred until they finish; it
  never unmounts under a running write. See "Closing a library" below.
- Rename library is refused while the library has writes pending, and the
  blocking primitive save is refused the same way, instead of waiting on a
  worker from the UI thread.

## Symbol and footprint saves: merge, then the conflict card (#902, #3197)

A `.snxsym` / `.snxfpt` holds several primitives and its editor holds the
whole container, so a save (Ctrl+S, or File ▸ Save As onto the editor's own
file) never writes that copy back whole. The worker re-reads the file under
the library's write lock and merges at primitive granularity
(`signex_library::primitive::container_merge`, fed the bytes the app read):
what the editor changed since it loaded or last saved the file is applied,
every other primitive keeps its version on disk. A sibling another program
changed is therefore kept, with no question. The snap grids of a footprint file
count as one more item, named by the file's id (#4576).

When the other program changed or removed a primitive the editor changed too
(`ContainerMerge::overwritten` is not empty), the save writes nothing
(`container_save::stops_for_conflict`) and returns
`PrimitiveSaveOutcome::SamePrimitiveChanged`. The completion keeps the draft
modified (its save point is forgotten), records the failure in the save
ledger, drops a queued follow-up save, logs the primitives to Messages and
raises the sheets' File Changed on Disk card
(`ErrorNotice::primitive_changed`, `app/dispatch/library/editor/primitive_conflict.rs`).
The bytes on disk stay as the other program left them while the card is
open: a repeated Ctrl+S stops at the same conflict, and saves of other
documents are not affected. The card's choices run the sheet card's handlers
(`handlers/document_files/external_change.rs`):

- **Overwrite** saves again with `overwrite_their_changes`: still a merge, so
  siblings changed on disk survive, and the editor's version of the
  conflicting primitives replaces theirs; Messages names each one replaced or
  deleted.
- **Reload from disk** reads and parses the file on a worker
  (`restore_job::read_document`) and installs a new editor, as a History
  restore does, so the undo history starts empty, like a sheet's Reload
  installing a new engine. The edits are dropped only when the read succeeded
  and the editor was not edited meanwhile. No disk baseline is recorded:
  primitive saves merge instead of comparing, and the disk poll reads only
  files that have one.
- **Save As…** writes the editor to a new file through the regular Save As; a
  pick of the changed file itself brings the card back.
- **Cancel** changes nothing; the next save asks again.

A Save As to another file replaces that file whole and never stops for a
conflict. The Exclude prompt's Save writes through Save All (#3734): a changed
container stays unsaved with the same reason, and the prompt comes back
instead of excluding it.

## Closing a library (#1728)

Close Library asks about dirty Component Preview editors first. With none,
a library that still has writes queued records the close in
`LibraryState.closing` and says so in Messages; the library stays usable
meanwhile.

- **When it comes due.** `close_libraries_whose_writes_are_done` runs
  wherever a turn is released: a row write, a refresh, a container save, a
  git re-init. It also runs on the external-edit poll tick, which catches a
  turn released by a task the runtime dropped (no message arrives for
  that).
- **The check runs again.** Editors can be opened or edited while the
  close waits. When the close comes due, a dirty editor cancels it and
  raises the same Save All / Discard All / Cancel prompt; nothing dirty is
  dropped silently. Clean editors close with the library. Discard All
  drops the library's editors at once, so a close it defers does not ask
  again.
- **Opening again cancels it.** Any re-mount of the library while its
  close waits clears the close: both mount entry points
  (`LibraryState::open_library`, `request_mount`) call
  `cancel_pending_close`, so Open Library, a Library Browser tab, a
  project-open auto-mount and Add Library all count. Cancel in the close
  prompt clears it too.
- Each step (deferred, closed, stopped by unsaved editors, cancelled by a
  re-open) is one Messages line naming the library.

## Library repositories and the commit ledger (#1729)

A versioned library's repository carries the managed `.gitignore` block
projects get (`signex_types::project_vcs_files::GITIGNORE_BLOCK_BODY`:
`*.tmp`, `.*.signex-writelock`, `.DS_Store`, `Thumbs.db`, `desktop.ini`),
so OS and temp clutter never reaches the commit ledger or a commit. As in
projects, the block between the `# >>> signex (managed) >>>` markers is
Signex-maintained and merged back on the next write; the user's own rules
go outside it. The rule lives in the `.gitignore` the user can read, not
in a hidden filter by file extension.

- **New library with version control.** `commit_initial` writes the
  block and records it in the library's first commit, beside
  `.gitattributes` (see "Line endings and footprint diffs" below); `init`
  and `complete_init` (a left-behind pending library) both go through it.
  The New Library dialog suggests `<project>-lib/<project>-lib.snxlib`, a
  folder of its own, so the library gets its own repository (`git init` in a
  folder inside another repository makes a nested one). The library folder
  must not be the root of a repository that already has commits: `git init`
  would reopen that repo and the parentless first commit fails ("current tip
  is not the first parent"). `vcs_target_guard::library_repo_refusal` checks
  this when Create Library is pressed and again before the pending library
  is written at project save. On a refusal the New Library dialog stays
  open with the reason in an error banner, Create Library is disabled
  (turning version control off clears the refusal), and the banner's
  **Choose another location…** closes the dialog and reopens the save-as
  picker; nothing is written either way.
- **Enable Version Control.** Library scope stages the block too, and the
  library repository's `.gitattributes` lines (see "Line endings and
  footprint diffs" below); project scope also gets the managed
  `.gitattributes` block.
- **Older library repositories.** Opening a library writes nothing the
  repository tracks: an adapter is also opened for reads, and a write there
  would leave an uncommitted change in the user's repository. (A writable
  open adds untracked repository settings, see below.) The
  ledger seeding applies the block's rules in memory
  (`git2::Repository::add_ignore_rule`, not persisted), so clutter is not
  listed. The library's next commit (always a writable adapter: a
  read-only mount refuses every write) merges the block into `.gitignore`,
  keeping the user's lines, and records it in that same commit; the commit
  message lists it ("also commits: .gitignore"). A file the merge refuses
  (broken markers, a link, read-only) is left alone and warned about once.

The sweep that adds every ledger file to the next commit never lets one
bad file stall the library:

- Only clutter the managed block names, and only when HEAD does not track
  it, is dropped from the ledger. A file the user's own rules ignore is
  swept like any other: the caller committed it on purpose.
- Each swept file is hashed the way the commit hashes it
  (`lfs::blob_for_path`) before the commit. One that fails (unreadable, a
  directory, an LFS read error) is left out and stays pending; the others
  and the caller's own change are committed.
- Each file left out is returned by `LibraryAdapter::take_held_back_files`.
  The app reports it through one helper (`library::held_back`), on every
  commit it blocks: mounted adapters after each update and before an
  unmount, adapters opened for one job (a container save, a stock copy,
  the pricing walk)
  when the job ends. An adapter dropped with files nobody asked for names
  them itself, as a safety net.

## Line endings and footprint diffs (#2343, #3109)

A library repository gets the same line-ending guard and footprint diff
driver an import repository gets (`import_snapshot`), from
`local_git::repo_settings`. Each line and setting is written only when it is
missing, so a user's own value stays.

- **At `git init`** (`commit_initial`, so `init` and `complete_init`):
  `.gitattributes` gains `* -text` and `*.snxfpt diff=snxfpt`, and the first
  commit records it. The repository's own config gains
  `core.autocrlf = false`, which wins over a user's global setting, and,
  when `signex-textconv` (else `signex-cli`) is found,
  `diff.snxfpt.textconv`. A linked
  `.gitattributes` is neither read nor committed.
- **At Enable Version Control, library scope** (`vcs_init_files`): the same
  two lines go into the planned `.gitattributes` (after the LFS block when
  LFS is on), so the first commit records them and a refusal or failure
  puts the user's file back; the config settings follow once the commit
  has landed.
- **The first commit** records each file as the clean-filtered blob and
  mode of its index entry, as `stage_and_commit` does, so a filter that
  still applies (a `text` rule in `.git/info/attributes`, which outranks
  `.gitattributes`) never leaves a staged change behind. Before #2343 it
  committed the raw bytes, and a CRLF `.gitignore` or `.snxlib` read as
  changed straight after init wherever git converted line endings.
- **On a writable open** (`LocalGitAdapter::open`, not `open_to_read`) of a
  repository an older build made: the lines `.gitattributes` lacks go into
  `.git/info/attributes` and the settings into the repository's config,
  nothing tracked. The line-ending guard is left out while a conversion
  shapes the checkout (an effective `core.autocrlf` of `true` or `input`
  that no `* -text` line overrides, or a `text`, `eol` or `crlf` attribute
  that is set): turning conversion
  off under files git checked out with CRLF would show each of them as
  changed and sweep CRLF into the next commit. The diff driver is added
  either way. A failure here is logged and the open goes on.
- **In the History panel** (`repo_diff::commit_file_diff`, #3109): the
  app does not run the git driver. When either side of a `.snxfpt` change
  holds a model's `data` block, both sides go through
  `textconv_footprint_text` in-process and are compared with
  `git2::Patch::from_buffers`, so Show differences… lists the summary line
  `signex-textconv` prints; its line numbers count the summarised
  text. The summary is computed from the data itself and only for values
  the TOML parser reads as a `[[models]]` entry's `data` (`docs/CLI.md`,
  "library textconv"). A side that is not UTF-8 or does not parse, or a
  file with no model, takes the plain tree diff. When the two blobs differ
  but summarise alike (data re-wrapped or re-compressed to the same bytes),
  the plain diff is shown with `FileDiff::inside_model_data` set, which the
  panel shows as a note, so a change is never shown as no change.

## Attaching a STEP model in the footprint editor (#3132)

Tools ▸ Attach STEP Model… (`footprint_attach_step`) and Attach STEP… in
the footprint Properties panel's 3D model section (`PanelMsg::FpModel`,
`body/model_section.rs`; its Remove sends `RemoveRequested`) send
`StepModelMsg::AttachRequested` to the footprint tab. The host
(`app/dispatch/library/step_model.rs`) opens the picker for the footprint
then being edited (its UUID travels with the answer), reads the file on the
blocking pool through `read_step_file_to_attach` (`step_file_read.rs`:
extension, regular file, `MAX_MODEL_BYTES`, the `ISO-10303-21` header; the
checks on the name and bytes are signex-library's `check_step_bytes`), and lands the bytes with
`step_attach::attach_to_editor`: one `push_history` step, then
`FootprintFile::attach_step_model`. Nothing is written until the tab is
saved, which embeds the model as #3107 does. A refusal, a footprint gone from
the file or a closed tab is a Messages line and changes nothing.

## Save All and rows with staged PDFs (#1728)

A staged-PDF row of a Save All stores its PDFs on a worker, and
`AssetsStored` then starts the row write as a task the batch's chain does not
hold. `LibraryState.batch_rows_in_flight` (keyed by save generation) lists
those rows until `preview_row_saved` or an early exit of
`finish_staged_asset_store` ends them. A `SaveAllSettled` that arrives while
its batch has one is parked in `DocumentState.parked_save_all_settles`; the last
write to end resumes it, so a late failure lands in that Save All's listing
and a closed editor or abandoned save cannot leave it parked. Plain rows are
unaffected: their write task is in the chain.

## The git index after a commit (#2337)

A commit is built from trees, never from the shared index. Afterwards the
index is updated so `git status` agrees with the commit, through
`index_lock::update_index_locked`. libgit2's `Index::write` takes
`index.lock` only for the write, so an index read before it can be one that
another git process replaced in the meantime, and writing it back drops what
that process staged. The update therefore follows git's own lock protocol:

1. Create `index.lock` with create-new. If it exists another process holds
   it: the update fails as `Locked` and `retry_on_git_lock` waits, refusing
   a lock older than 10 s as stale.
2. Read the repository's own index again (`read(true)`), now that nobody
   else can publish one. It is the repository's object, so
   `core.ignorecase`, `core.filemode` and `core.symlinks` apply to every
   `add_path` and lookup.
3. Apply the edit.
4. Copy the on-disk index to `index.signex-scratch`, carry over only the
   entries that differ (so the tree cache and resolve-undo records of other
   paths survive), and write it with the repository as owner, so libgit2
   smudges racily clean entries. libgit2 writes an index only to its own
   path, hence the scratch file.
5. Rename the scratch file onto `index.lock`, then `index.lock` onto
   `index`: one rename publishes and unlocks. On Windows a sharing violation
   on a rename is reported as `Locked` and the update retried.

If anything fails, or the edit panics, a guard removes the lock and scratch
file this call made, points the repository at its own index again and drops
the unpublished edits. Resolve-undo records the edit creates are not carried
over: git2 has no API for them.

The lock is held from step 1 to step 5, so large hashing stays outside it:
Re-init and a library's first commit hash their files (`staged_entries`),
and Re-init installs the LFS hook, before taking the lock; under it they
only apply the prepared entries. A save still stages its own few files with
`add_path` under the lock. A hold past the stale limit makes a waiting
writer give up with an error asking the user to remove a lock that is still
in use.
