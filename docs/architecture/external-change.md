# Saves and the file behind a document (#1826, #1827, #1828)

A save must write the file the document is, and must not overwrite or invent
what the user did not mean.

This page describes today's code. The decided end state (every write carries
an expectation, one write ledger, `SaveBarrier` removed) is in
[write-ledger.md](write-ledger.md) (ADR-0006 port design decision 1). Sheet,
board and project file saves already carry one (write-ledger.md, Stage D), and
so does a History restore of a sheet, a board or a block diagram (B8).

## Missing folder (#1828)

`atomic_write` creates parent folders, which is right for New Project, exports
and caches. Document saves go through the document store, which makes no folder,
or through `atomic_write_existing_dir` (`signex-types/src/atomic_io.rs`): the
engine's own saves use it, as do the library
adapter's primitive, symbol-container and manifest writes and `rewrite_file`
(a library that means to create a folder does so first), so a save after the
project or library folder moved fails with `MissingParentDir` instead of
scattering files into a re-created half project. The failure keeps the sheet modified
and reaches Messages like any save failure.

## Symlinks (#1827)

Only the document-save variant (`atomic_write_existing_dir`) writes through a
symlink, and only to a regular file: the temp file goes beside the target so the
rename stays on one filesystem, the link survives and the read-only refusal
applies to the target. A dangling link, or a link to anything else, is refused.
Plain `atomic_write` replaces a link and never follows it: its callers (caches,
sidecars, prefs) must not be steered outside their folder by a planted link.

An open that reads a path whose real file (`canonicalize`, taken on the read
worker) is the file of another open sheet shows that sheet and makes no second
engine (`focus_alias_if_open`). A project reached through a symlinked folder is
matched the same way in `load_or_activate_project`. Case and normalisation
variants stay with `held_spelling` (#1149); this is the part that needs the
disk.

## External change (#1826)

`DocumentSaves` keeps a baseline per open sheet: the SHA-256 of the bytes it was
read from, or last written as. Opens record it (`DiskRead`), a landed write
replaces it (only the newest write begun for the file may).

The save job (`DocumentSaveJob::run_through`, on the worker) hands the document
store the version it expects, and the store compares the file right before it
writes: the baseline, or a later write of this process to the same file, is
accepted. Anything else returns `SaveOutcome::DiskChanged`
with `DiskDrift::Changed` or `Missing` and writes nothing. A rapid second save
is therefore not drift, whatever order the jobs run in.

On `DiskChanged` the sheet stays modified, the failure goes to Messages and into
the save ledger (Save All lists it), and the notice card offers:

- **Save As…** (Changed only, the default; only for a sheet, symbol or
  footprint, the kinds with a Save As, so not on a board): the conflicted
  document is made the active tab and the regular Save As runs for it, so the
  changed file is left as it is. The document stays modified until that Save
  As lands; when the document is not a tab of the main window the card stays
  and Messages says why, and the card also stays when Save As does not start.
  A pick that names the changed file itself (in any spelling the volume treats
  as that file, or once links resolve) writes nothing: Messages says why and
  the card comes back, since replacing their version is what Overwrite is for.
  The links are followed in the dialog's Task, not in `update`. When the Save
  As to a new file lands (a sheet, symbol or footprint), the refused save's
  failure record goes with the old file. A File ▸ Save As of a sheet onto its
  own file name, exactly as it is open, is a plain save compared like Ctrl+S:
  after the card was cancelled, the changed file raises the card again instead
  of being replaced. A file deleted or moved away is written; a gone folder
  raises Folder Missing on Disk, as Ctrl+S does.
- **Overwrite** (Missing: Re-create): one save over the version the card was
  about. A sheet or board whose file changed once more since, or appeared
  where the card said it was missing, is not written and the card asks again
  (write-ledger.md C7). A failed write leaves the baseline, so the next save
  asks again.
- **Reload from disk**: read and parse the file on a worker, then replace the
  document as a History restore does. The unsaved edits are dropped only when
  the read succeeded and the document did not change meanwhile: the Reload
  records the document's edit stamp when chosen, and a different one at the
  end keeps the edits, warns in Messages and shows the card again (#1864).
- **Missing folder**: when the folder that held the file is gone too, the card
  says so and offers only Cancel; a save never re-creates it (#1828).
- **Cancel** (dismiss): nothing changes; the next save asks again.

One card shows at a time; a second drifted sheet of a Save All is in Messages
and asks on its next save. Close, quit and the Save of the Exclude from Project
prompt (#3734) go through the async Save All, which uses the job: a drifted
sheet stays unsaved, the Save All names it, and the prompt comes back instead
of excluding it.

## Symbols and footprints (#3197)

A symbol or footprint container has no baseline: its save merges with the
file on disk, and only a primitive changed both in the editor and on disk
stops the save. That stop shows this same card; Overwrite keeps merging the
siblings and Reload reads the container into a new editor. See
`library-writes.md`, "Symbol and footprint saves".

## Project files (#2326)

Opening a project records its file's baseline, and a project save expects it.
A changed file is found before the save creates any pending library, and again
by the store at the write. The card offers Overwrite (or Re-create) and Cancel;
nothing reloads a project in place, so its text says to close the project and
open it again to take the file as it is. The decided Reopen project choice
(write-ledger.md, B5) is not there yet.

What Signex writes to the file outside a save (a sheet added, renamed or
deleted, a library rename and its roll-back, a Save As that moves an entry)
advances the baseline only when the file it patched was the one the project
knew; a rename of the project's file or folder takes the baseline along. The
disk poll does not cover the project file: a change is found when it is saved.

## Boards, bookkeeping and symlinks (#1863, #1865)

PCB saves are compared exactly like sheet saves: opening a board records its
baseline, `begin_pcb_save` expects it, and the card offers the same choices
(Reload reads the board). A block diagram gets the card from its restore only;
its own save of a changed file keeps the notice that asks to close and open it.
A History restore of a sheet, a board or a block diagram is compared too: a file another program changed raises the card and nothing is restored; a
deleted file is written again. It records the restored bytes as the baseline.

A History restore of a symbol, a footprint or a library is compared as well
(#4566), under the library's write lock and with no recorded baseline: the file
must still hold the symbols or footprints its open editor loaded or last saved,
with the embedded models a footprint attaches, or carry the stamp of the library
file the open tables were really read from. Otherwise nothing is
restored. A symbol or footprint raises the card, which says so; a library, which
is no document to overwrite, is told in the restore's own error card, and one
being read again asks to try in a moment. Not noticed: a change of a footprint
file's snap grids alone once its editor has saved (that save keeps another
window's grids), and a change of a library of the same length within one clock
tick of the file system.

Such a file that cannot be read (another program left merge markers in it) is
known to nobody, also after the library poll passed it. The first restore is
refused and says that restoring again replaces the file; the same version
restored again goes ahead while the file holds the same bytes and the open
document is unchanged (`UnreadableRestore`). Other bytes ask again.

The baseline after a save is the hash of the bytes the job wrote (the
completion carries them to `DocumentState::land_document_save`), never a re-read. A read that
makes a running job's own-write hash stale does not wait for the job: the
request is queued in the ledger and the next holder of the file's slot applies
it (`DocumentSaves::forget_own_write_hashes`).
`DocumentSaves::knows`, which the update thread calls when a parent sheet is
re-pointed (#1849), also never waits: while a job holds the file's slot it
answers no, so a foreign change is never adopted as the baseline and the next
save asks. `drift_of` still reads the file and runs only after the barrier of
the blocking Save All leg, when no job is in flight. A Reload applies the
document without a "Restore" commit; opening a symlink to an open board shows
that board.

The `.snxprj` entry patch uses `atomic_write_existing_dir`: a symlink is written
through and a missing folder is refused. A History restore of a symbol, a
footprint or a library does the same through the writer of their saves
(`signex_library::rewrite_file`, under the library's lock when one holds it). The document store follows a symlink only inside the folder it bound
(write-ledger.md, Stage C). A rename or Save As re-derives the document's real path,
so a symlink to it still focuses the open tab. Closing a tab with nothing
parked drops its baseline, real path and own-write hashes, so a later tabless
engine for the file starts without a stale comparison.

Library folders linked from outside the library root stay refused on purpose:
a link planted in a library must not steer writes outside it (#1827). This is
the rule, not a gap; open the library at its real location instead.

## Not covered

- A sheet with no baseline (created in memory, or opened by a route that does
  not record one) is written only where no file is: one found there raises the
  card. A renamed sheet keeps its baseline; its real-path entry for symlink
  dedupe is dropped.
- A parent sheet re-pointed on disk by a rename (#1849) becomes the new baseline
  only when the text it patched was the file the document knew; otherwise the
  old baseline stays and the next save asks.
- The idle poll (#1877) reads the open sheets, boards and Design Notebooks. A
  change to a project file, a block diagram or an Export Job is found when it is
  saved.
