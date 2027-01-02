# Renames and deletes off the UI thread (#859)

This page describes today's code. Why it has this shape, the walkthroughs of
the path operations and what is left for later are in
[write-ledger.md](write-ledger.md) (ADR-0006 port design decision 1, "Stages E
to G status").

## On disk (`app/path_op_jobs/`)

A rename, its undo, the re-point after a Save As and a delete are each one
effect of the document store, run on a worker:

- `RetargetEntry` moves a file, never over another one, and rewrites what names
  it: the project file, then the parent sheets. When the project file cannot
  follow, the store moves the file back. A project file rename only moves.
- `RemoveEntry` writes the project file without the entry, then moves the files
  to the bin and removes the emptied known folders of a library. When the first
  removal is refused, the store puts the project file back.

The job reads the files, works out the new bytes and says which version of each
file it expects; the store changes nothing when one differs. A project file or
an open document that is not what Signex last read or saved stops the
operation. The project folder must be bound for writing: there is no other
route to the disk.

An operation starts once the saves of its files that began before it have ended
(`held_path_ops.rs`), and is admitted for the subject that asked when it starts
and again when it runs. The project folder rename is not one of these: it moves
the folder itself (`project_rename_fs.rs`).

The rename of a sheet looks for the sheets that place it once every open project
with sheets is of one state (`rename_settled.rs`, #4445), and a Save As beside
the sheet once its own project is (`save_as_settled.rs`). They wait at most 30
seconds and are refused before the first file changes. No branch switch starts
while an operation or a save runs.

## Registry (`app/path_ops.rs`)

Filesystem moves and deletes that run off the UI thread (#859).

A rename or delete used to run inside one `update`, so nothing could touch
the file between the disk change and the in-memory re-key that followed it.
The disk work now runs on a worker (`path_op_jobs`) and the re-key happens
in the completion message, which opens a window the synchronous code never
had: the user can save, reopen or restore the same file while the move is
in flight, and a write landing then recreates the old path or is lost.

[`PendingPathOps`] closes it. `update` registers the path before it
returns the `Task`; every entry that writes to, opens, or starts another
move of a path asks [`Signex::refuse_while_path_op`] first and refuses with
a reason-first message. The completion drops the registration.
Edits to an open document are not refused: the completion re-keys engines,
tabs and dirty markers by moving them, so edits made meanwhile travel with
the document.

### The document epoch (#1401)

A move or delete changes what is on disk behind the engines, so it obeys the
`documents_epoch` contract in `state/mod.rs`: a background read of a sheet
(project Replace's `prepare`) records the epoch and applies only if it is
unchanged. Every operation moves the epoch twice. Starting it bumps it, so a
read already in flight is out of date before the worker touches the file.
Completing it bumps it again (`FileRenamed`, `LibraryRenamed` and its rollback,
a delete through `drop_deleted_documents`, a project-folder move), whether or
not an engine was
open for the path, and re-keyed or rewritten engines go through
`insert_engine` / `remove_engine`. Otherwise a Replace whose read finished
before the move would install a dirty tabless engine at the old path, and Save
All would write the moved or deleted sheet back.

A project-wide rewrite that starts while an operation runs is refused up front
with a card and a Messages line: project Replace (`refuse_replace_while_path_op`)
and Annotate / Reset Duplicate Designators (`refuse_annotate_while_path_op`).
Both use `refuse_project_wide_while_path_op`, which checks the sheets the pass
reads (Replace: the matched sheets and the root; Annotate: the parsed sheets),
the project's declared pages and its folder. Open sheets of other projects are
not read, so their operations do not refuse it. Between the worker's move and
the completion, a moved page is in neither the parsed sheets nor the unreadable
list, so the sheets alone would miss it.

The folder check is deliberately broad: any operation under the project folder
(a `.snxsym`, `.snxfpt` or library rename too) refuses these passes until it
finishes. It cannot tell an unlisted sheet mid-move from any other file, and the
refusal lasts only as long as the worker.

## Library rename (`handlers/dock/project_navigation/rename_library.rs`)

Renaming a project library's `.snxlib` from the project tree (#739).

The file move and the patch of the saved `.snxprj` entry are one
`RetargetEntry` (above). When it reports back, one `update`
re-points everything that knows the library by its path: the project's
`LibraryEntry`, the mounted adapter, and every record keyed by a path at or
under it, so nothing in memory ever names a path that does not exist. Each
document inside the folder goes through `rekey_document` (#2970): engines
and boards (open or parked), the active path, dirty marks, save revisions
and save records, undo groups, board sessions, undocked windows and the
autosave keys, an open row's recovery copy included. The owed sidecar moves
start at once. If that re-point fails (the project closed meanwhile, the
mount was busy), a second `RetargetEntry` undoes the project patch and the
move, and the in-memory state stays on the old path throughout: the only step
that can fail runs before anything moves. An undo that fails leaves the
library at its new name, and the card says so.

The rename is refused while a write to any document inside the library is
still running: that write names the old path, and a save queued behind it
would be dropped when the document's records move.

While the rename runs the library is registered in `pending_path_ops`:
saves, opens and a second move of it are refused, and library edits that
write through the mounted adapter are refused (`library_write_refusal`),
because the adapter still points at the old path until the re-point. A refused
edit shows a "Library Change Not Applied" card as well as a Messages line.

The one library entry of the saved `.snxprj` is patched atomically on
disk (so a Discard, quit or crash cannot leave the project listing a file
that no longer exists), but every other unsaved project edit stays in
memory and the project stays dirty for it. A project that was never saved
has no file to patch, so it is marked dirty and the Messages panel says it
needs saving.

Only project-local libraries that are one file are renameable here. Shared and
Global libraries live outside the project and stay refused (#657); a library
that is a folder is refused, since the store moves single files.

## Project file save (`handlers/document_files/project_save.rs`)

The `.snxprj` save runs no filesystem or git work in `update` (#859).
`begin_project_save` plans the write from the model (`persist::ProjectWritePlan`:
a snapshot of the project data, the pending libraries in a fixed order, the
new-library defaults) and returns one `Task`. Its worker creates each pending
library (`git init` included), lists the ones it created in a copy of the
snapshot, encodes that and writes the file through the document-save ledger.
`PortSaveMsg::ProjectEnded` carries every result back.

One job rather than two chained ones, because the file must come after the
libraries it lists, and a single completion then holds both outcomes for one
`update` to apply. It applies, in this order:

1. Each created library, if the same loaded project (by `ProjectId`, not by
   path) still has it pending: register the entry, drop it from
   `pending_libraries`, and mount it through the usual off-thread
   `request_mount`. This runs whatever the write's own result was, since the
   library is on disk and a retry would fail on "already exists". A library
   nothing asks for any more is reported and left on disk.
   `create_pending_library` accepts a library already at the path when its
   file has the same `library_id`, so a save lost between the init and the
   file write is finished by the retry. It adopts it only after
   `LocalGitAdapter::complete_init` has made the version control match the
   request (git repo with a commit, LFS rules). Its commit holds only the
   `.snxlib` and `.gitattributes`, built in memory, and is refused when the
   directory is a repository with history that does not track the library (the
   project's own); if anything fails the library stays pending and the refusal
   names the partly created library.
2. A library that could not be created stays pending and is reported (Messages
   panel and the Save Failed card); the file is still written without it and
   the project stays modified.
3. The write result. The project is marked clean only for the newest write
   begun, when it has nothing pending and still encodes to exactly the bytes
   written, so an edit made meanwhile keeps it dirty. A written file moves
   `documents_epoch` (#1401).

A save asked for while a write of the file runs (`is_saving`) queues one
follow-up in the ledger instead of starting a second writer; it starts when the
first completion is handled. Save All on close and quit starts the same job and
waits for its completion through the `SaveAllSettle` chain; one that finds the
write already running stays open and names it, as for a primitive. The quit
barrier covers the job from `begin` until it is dropped. Saves are refused
while a rename, delete or folder move touches the project or a pending
library's path.

## Annotate and Reset Duplicate Designators (`handlers/erc/annotate_job.rs`)

Neither pass reads a file in `update` (#859), and neither writes one at all
(#2760). A run has two steps: a worker reads the project's sheets
(`plan_project_sheets_of(..).assemble()`, the same reader ERC uses); ONE
`update` numbers them, open sheets in place through their engines and each
unopened sheet in a parked, unsaved engine, so undo restores it and its file
changes only on the user's save. `PassSheetsRead` (under `AnnotateMsg`) carries
the result back. The shared counters, the part grouping and the sheet order are
untouched, so the designators are the ones the synchronous pass produced
(`annotate_golden_tests.rs` pins them).

**Whose project** (`handlers/erc/annotated_project.rs`). Pages, root, folder,
scheme, sheet prefixes and Annotate undo come from one project: that of the
sheet the command names, else of the sheet in view, by the rule of #4338. The
run and the dialog's preview read by the same `NumberingPlan`. When the sheet
sits in the folder of an open project that does not list it, and a sheet of
that project is not in memory (`projects_in_doubt`), the worker reads that
project's sheets first. The project holds the sheet when one of them places
it; otherwise it is numbered on its own. When one of them cannot be read,
nobody can tell: the run is refused, naming that sheet, and the preview shows
the reason instead of rows.

**Stale results are all or nothing.** A partly applied run could give two
sheets the same designator, so when the read result arrives the run is dropped,
with a Messages line and a notice and nothing changed, if `documents_epoch`
moved (any open, save, close, rename, delete or folder move), if an open
sheet's child-sheet placements changed, if the active project or its root
changed, or if a rename, delete or folder move now holds one of the sheets.
Open sheets are always numbered from their live engines, never from the
snapshot the worker read, so a symbol typed meanwhile is counted and kept. A
sheet whose file a History restore, a read or a save still owns is skipped, as
before.

**One state of the project** (`annotate_settled.rs`, #4445). A run from the
menu or from operands waits while a branch switch or a reload of an open
document runs, and starts again when one came while it read, at most 30
seconds in all. It waits for the project whose sheets it reads first
(`numbered_project`, beside `NumberingPlan`). A run from the Annotate dialog or its reset confirm goes by
the list shown: it is refused when the project changed since that list was
read, and the list is read again.

**Guards.** The run is registered in `pending_path_ops` (`ProjectRead`) while
its sheets are read: the declared pages and root. A rename, delete or open of
them is refused meanwhile. Saving an open sheet during the read is allowed (a
History restore or Replace write is not): the save moves `documents_epoch` and
the run is dropped (#1753). The Annotate dialog disables Run, Reset and
Re-prefix while a run is going. A Reset & Renumber that would skip a sheet
(read-only, unreadable, or owned by a save, restore or read) refuses the whole
run. Reset All and Reset Duplicates refuse for an unreadable or owned sheet, and
leave a read-only one unchanged and named. Incremental still skips such a sheet.
A run that goes on without a sheet it did not read, a missing one or one outside
the folder names it in a notice, with why (`erc/annotate_unread.rs`). Reset
Duplicates says there that duplicates on such a sheet are not found and not reset.
One run at a time: a second request is refused with a notice rather than queued,
because a queued run would number the project as it was when the first started.

**Parked sheets** (`app/parked_sheets.rs`). Every run that loads a sheet into a
tabless engine records the hash of the bytes its read parsed as the save
baseline, so a save and the idle poll show the changed-on-disk card, and runs the
open-time recovery check before autosave may write for it. A rename carries an
unsaved parked sheet's undo groups with it.

**Undo until you save** (Caner, 2026-11-22). One undo restores every sheet of a
run while each is still in memory. A clean save of a tabless sheet releases its
engine, including the Save of the Exclude from Project prompt, which writes
through Save All (#3734). A later undo or redo of the group is then refused whole, before any sheet
moves, with one Messages line naming the sheets; the same holds for a sheet
reopened since (a fresh history) or trimmed past the undo depth. A sheet with an
open tab keeps its engine through the save, so it keeps its undo. If only the
open sheet was saved, the undo still reaches both: the saved sheet becomes unsaved
and the parked one goes back to its untouched file. A refused group stays on top
of the open sheets' undo stacks, so older steps there wait behind it.

**Failures.** A reset or re-prefix whose sheet fails while numbering rolls every
sheet back, and the parked engines it loaded are dropped. Incremental logs the
sheet and numbers the rest. A dead read worker changes nothing and releases the
guard. Reset Duplicates goes through `write_sheets_as_group`, one undo group
whatever the Annotate undo setting says; a refusal there changes nothing.

## Re-prefix to standard (`handlers/erc/reprefix_job.rs`)

Re-prefix reads through the same path-ops worker as Annotate and Reset
Duplicate Designators (#1756); no sheet is read in `update`. Both halves ask a
worker for the project's sheets first. The plan half
(`start_reprefix_plan_read`) reads them to build the confirm. The apply half is
an Annotate-style run (`start_shown_run(.., PassKind::Reprefix, ..)`,
registered as `ProjectRead` like any other run): the worker reads, then
ONE `update` re-plans over those sheets (open ones from their live engines),
compares the plan with what the user was shown, and numbers it. The plan read
waits for one state of the project and starts again, always for the sheet that
was in view when it was asked for; Confirm is refused when a
branch switch or a reload came after the list was read (#4445).

**All or nothing.** A sheet that exists but cannot be read stops the run before
anything is changed (it would be left out of the plan and split its parts
across two prefixes); the Messages panel and a notice name it. A sheet that
fails while numbering is rolled back whole by `roll_back_run`. Re-prefix
writes no file (unopened sheets are parked dirty, #669), so there is no
half-written disk state to restore.

## Closed-sheet scan (`library/closed_sheets.rs`)

The symbol delete warning (#1903) reads the sheets of the open projects that
are not open as tabs. It does not walk `child_sheets` itself: the worker calls
`project_sheets::assemble_from_seeds`, the same walk `ProjectSheetPlan::assemble`
runs, with the open sheets passed as `skip` (their content is counted from
memory) and a lookup that stamps each file just before it is read. Only one
hierarchy walker exists (#1990).

The walk drops nothing silently. `ProjectSheetSet` carries `absent` (not on
disk), `unreadable` (present but unusable) and `refused` (a reference leaving
its parent's folder). The assemblers' callers ignore the first and last, as
before (the stitcher reports `MissingChild`); the scan turns all three into its
unchecked list, so a failed read never makes a delete look safe.

The open sheets and the closed ones have to be of one state (`delete_holds.rs`,
#4445). The state of every open project with sheets is taken when Delete is
pressed. When one was changing then, or changed before the scan landed or the
warning was answered, the Delete is refused by the name of that project.
