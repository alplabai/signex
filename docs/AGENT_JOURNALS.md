# Agent journals (#2253)

A project keeps a persistent record of what agents did in it, so a person can
see later which changes an agent made, under which rights and when, and replay
them. Three files under `.signex/` in the project folder, all JSON Lines (one
event per line, never YAML: an append that is cut short leaves at most one
partial last line, and YAML's implicit typing reads `NO` as `false`).

| File | What |
|---|---|
| `agent-edits.jsonl` | every agent command that changes a document, or writes or closes one (a `mutates_doc` command, `save_document`, `save_document_as`, `new_document`, `new_project_with_profile`, `close_active_document`), whatever came of it |
| `agent-access.jsonl` | a connection accepted, refused (with the reason) or closed; the rights a client reported; a headless run's start and end; the permission mode's asks, answers, timeouts and mode changes (#2274) |
| `agent-admission.jsonl` | admission's decisions (ADR-0008 D7): every one that is not Allow, and every one for a subject that is not the person, reads included |

Read queries are not in the edit or access journal: an agent's read over
the socket is two lines of the admission journal, its gate's decision and
the request path's, and a headless run's read is one. A line goes to the
project of the document the request names, and to every open project only
when it names none. Journals are not documents: they never mark
one dirty and are not part of Save All. They are written when the event
happens.

## Lines

Every line carries `"v": 1` first. Readers skip a line with a newer `v`, say
so, and never rewrite it.

An edit line: `ts` (UTC, to the millisecond, taken when the command ran),
`session`, `pid`, `client`, `document` (the persistent `DocumentId`), `path` (at
the time of the event), `command`, `operands` (by name, as the wire carries
them), `revision_before`, `revision_after`, `group` (the undo group of the step,
when it made one), `outcome` (`ran`, `refused` or `failed`), `reason`,
`truncated` and `replayable`.

An `apply_edits` call that edits several sheets (#2178) is one line per sheet that got a
step, in order of first use (a sheet the call named but did not change has none): each has its own `document`, `path`,
`revision_before` and `revision_after`, and all share the `group`. The
operands are the whole call's. A multi-sheet group is recorded but not
replayable line by line (`replayable: false`: one line alone cannot replay the
all-or-nothing group); group replay is future work.

An access line: `ts`, `event` (`accepted`, `refused`, `closed`, `grants`,
`started`, `ended`, and for the permission modes `approval_asked`, `approved`,
`approved_for_session`, `denied`, `approval_timed_out` and `mode`, #2274),
`mode` (`socket` or `headless`), `pid`, `client`, `reason` (for a permission
line the command and the document's name, or the new mode's name),
`capabilities` (`read`, `edit`, `save`, ..., `allow-path:<dir>`) and, when
something was cut, `truncated`.

An admission line: `ts`, `pid` and `client` (an agent's), `subject` (the
origin class: `person`, `agent` or `service`), `command`, `verdict`
(`allow`, `ask` or `deny`) and `rule` (the rule id that decided,
`docs/AGENT_SOCKET.md`, "Admission"). The person's Allow is not a line: its rule goes on the undo
step instead (`docs/PROVENANCE.md`), so a drag writes nothing per tick.
Every decision is a line, so one request can be several: a socket request
is decided at its gate, which meets the permission mode, and again on the
request path; each edit of an `apply_edits` list is decided on its own; and
owed work is decided again before it runs (ADR-0008 D9), once per update
while it is owed. An answer the person gives that admission refuses
(`person-only`, `not-the-requester`), and a consent ticket refused when the
work it allowed runs (`consent-stale`, `consent-used`), are lines too. A
policy snapshot is a line once the core takes one (ADR-0008 SS-6); none does
yet.

A line with `beyond` is not a decision. The check after a run (ADR-0008 D10)
writes it, for any subject, when a command changed documents outside the class
its catalog row declares. It repeats the `verdict` and `rule` the command was
let in by, and `beyond` holds the `class` (`named`, `named+board` or
`project`) and how many `documents` were outside it, in whichever project. It
names none of them; the program's own log does, at debug level. The check
only reports: nothing is refused or undone. It covers runs through the request path, but not yet a row replayed from the Command Log. It
does not see work that lands later by its own message, or a file written
straight to disk (an edit of a closed job, notebook or diagram is one), so no
line is no proof that a command stayed inside its class. A row that declares
no class writes none of these lines.

Of the 686 built-in rows, 252 declare a class (2027-01-02): 180 `named` and 72
`project`. The class comes from reading the command's code; the ones a run has
confirmed are listed apart, in `write_footprint_confirmed.txt`. The last column
of `catalog.golden.tsv` shows each row's class. The other 434 rows declare none:

- 347 write no document of their own, or are window commands whose edit has a
  command of its own. No class says so, and whether to add one waits for a
  decision;
- 29 are unclear: reading their code gave no single class;
- 27 write a file no class covers, such as an Export Job or a notebook;
- 25 were given a class that is not settled yet;
- 6 are held back one by one. The reach of `undo`, `redo`, `revert` and
  `restore_revisions` is not settled yet. `update_pcb_from_schematic` picks its
  project itself. `set_job_gerber_legend_clip` came after the census and writes
  an Export Job file.

A line is at most 64 KiB. An edit over that first drops its `sub_steps`
(#4132; the `group` still names the call, and the line stays whole and
replayable). Still over, it keeps its `summary` and drops its other
operands, with `"truncated": true, "replayable": false`. An access line
over it keeps the first 64 rights, each at most 1,024 characters, and drops them
all if it is still too long, with `"truncated": true`.

**Replay and sessions.** The engine's revision counter starts again in every
process, so a revision means something only within the session that recorded
it. Each edit line carries a `session` (an id minted when the app, or a headless
run, starts), and `EditEntry::replay_request(session, current_revision)` returns
the command and operands to send again only if the line is of that session,
the document is at `revision_before` (the `expect_revision` rule of
`apply_edits`, #2178), the entry ran, and its operands were not dropped. A line
of another session is refused with that reason, never accepted at a number that
happens to match. A line with no session (an older build) and a `revert` line
(its undo group exists only in its session) are never replayable. The
document's content is not compared: a line of an earlier session can only be
replayed by reading the document again, not blindly. A content hash that would
let a replay cross sessions is a later change.

A headless `--save` run journals its edits as `ran` when they ran in memory,
even if the run never saves them: the journal records what the agent did, not
what reached the disk (the run's end-of-run log names the unsaved documents).

A session token never reaches a journal: it is replaced by `[redacted]` in every
text of an entry before the free fields are cut to length (so a token cut at the
boundary cannot survive as a prefix), and again in the encoded line before it is
queued, so no field of any journal can carry it, whether an echoed operand, a
client name or a right.

## Append

Every line is written through the `JournalSink` port (IO grant series S4;
ADR-0006, port table). The port takes a project root, one of the three
journals and the line; it never takes a path, so nothing written through it
lands anywhere but `.signex/agent-edits.jsonl`, `agent-access.jsonl`,
`agent-admission.jsonl` and their lock file. The native adapter
(`signex-io-native`, `NativeJournalSink`) reaches each file through the
project's held root (`ScopedFs`, `signex-io-platform-fs`), under the scope
admission stamped for the line:

0. The line must be one line: a line break in it, or a line of 65,536
   bytes or more before its newline (so over 64 KiB with it), is refused before anything is made (the port
   checks it, whatever the caller checked).
1. `.signex/` is made beneath the held root when it is missing; a link or
   anything but a folder at that name is refused as out of reach of the
   permitted project folder (`RefusedReference`), and nothing is written
   through it.
2. The sibling `agent-journal.lock` is opened, or made owner-only, never
   through a link or a hard link (`Root::open_lock`), and an exclusive
   advisory lock is taken on it (`File::try_lock`, tried again every
   20 ms while another holder has it). The wait ends at the append's
   cutoff (`AppendCutoff`, set by the quit or the project's close): then
   the line is refused (`TimedOut`) and nothing is written. Once the lock
   is taken, a cutoff that has come refuses the line too, so no line is
   written after the caller stopped waiting (#4223). Its handle is open to
   write, so the lock holds on a network file system too, and it shares
   the file with every other opener, so two writers each open it. Its
   holder keeps one record per journal in it, the rotation under way (see
   "A rotation's leftover"); nothing else is written to it. Every journal
   shares it.
3. If the journal ends without a newline (a crash cut its last line), the
   write starts with one.
4. The line and its newline are appended in one write to the journal, made
   owner-only when it is new; a link or a hard-linked file at its name is
   refused and its target untouched. The append is not synced, as the
   journal writer before S4 did not sync it either.
5. Still under the lock, the temporary file an interrupted rotation left
   is removed when it is proven the sink's own (see "A rotation's
   leftover"); a failure there leaves it and never stops the append.
6. Still under the lock, the journal is rotated if it is over the cap.

### Failures

What Messages says of a line follows what is known of it (Hakan,
2026-12-21; `journal/said.rs`):

- **Refused before any byte was written**: "a line for
  `<folder>/.signex/<journal>` was not written: `<why>`". Only this class
  says "was not written".
- **Written, then the rotation failed**: "a line for `<path>` was written,
  but the journal was not kept to its line limit: `<why>`". The line is in
  the journal.
- **Written, then a proven leftover could not be removed** (#4173): "a
  line for `<path>` was written, but the temporary file an interrupted
  rotation of it left was not removed: `<why>`". Said once; the file stays.
- **Not known either way** (a write that began and did not finish, a lost
  or late answer from the sink, a write still running when the quit or a
  close stopped waiting, a worker that did not finish): "Journal write
  could not be confirmed for `<path>`: `<why>`", or "Journal write could
  not be confirmed: `<what was running>`" where no one line is named.

Two reasons have their own words: a link or a second name at the journal's
or the lock's name is "the journal or its lock file is a symbolic link or
has multiple hard links"; a journal out of reach is "the journal cannot be
reached within the permitted project folder", which names no bind, so it
says nothing of whether a folder is bound. A missing permission keeps the
path and the operating system's reason.

The caller gets no rename, delete or other write through the port: the
rotation's temporary file and rename are the adapter's own.

The lock, the cut-line check and the rotation open the journal and the lock
the way the append does (`Root::open_read_own`): no link at the name and a
file with one link only, so a hard link to a file kept elsewhere is neither
written nor read. The lock is a sibling because rotation renames the
journal, which would orphan a lock on the old file; it is in the managed
`.gitignore` block always. Each step reaches `.signex/` through the held
root's folder handles (`signex-io-platform-fs`), so a folder swapped for a
link is refused, never followed. A new file or `.signex/` made at the same
moment by another writer is not an error: the append checks again, or
appends once more.

The direct writer the app used before S4 (`append_line`, `rotate.rs` and the
write half of `safe_fs.rs`) is removed (maintainer decision, 2026-12-21);
its tests run against the adapter now (`app/agent/journal/tests/`, through
the `NativeJournalSink` the app installs). The direct reader and its
read-only `.signex/` handle (`read_journal`, `safe_fs.rs`) are removed in
S5a: journals are read through the `JournalReader` port (see "Reading").

Two processes (a window and a headless run) append safely: the lock is the
operating system's, so it holds across processes, and the #1924 project hold
already allows one writer per project.

## Rotation

The cap is the project setting (default 10,000 lines). A file of `n` bytes holds
at most `n / 64` lines (no entry is shorter), so the lines are only counted
above that. Over the cap, the journal is rotated down to 90 % of it (so a
journal that was just rotated is not rewritten by the next append, only once it
is past the cap again): two passes over the file in 64 KiB chunks, the first
counting its lines, the second streaming all but the oldest into a private
temporary file that is renamed over the journal (`Root::write_from` of
`signex-io-platform-fs`, which syncs the folder after the rename). On
Windows the rename replaces with POSIX semantics where the file system has
them, so a reader holding the journal open (the agent log, the viewer) does
not stop the rotation, as on Unix; it is the platform layer's one replace,
which a document save and an export land through too. A temporary file a crash left behind is
removed by a later append only when it is proven the sink's own (see "A
rotation's leftover"). Memory stays constant, whatever the
size, and there is no size at which rotation gives up; the one exception is
the cleanup, which reads a leftover whole (at most the journal's size). A
reader sees the old
file or the new one. Lines a reader does not understand are kept as the bytes
they are while they are within the newest lines. Lines dropped stay in git
history while the journals are kept in git; with git off they are discarded.

## A rotation's leftover

A rotation that a crash stops (between its temporary file and the rename)
leaves that file in `.signex/`, holding a copy of the journal's newest
lines (#4173). A process id or a file name alone never grants removing a
file (Hakan, 2026-12-22), so the sink removes such a file only with three
proofs (`journal_leftover` of `signex-io-native`):

1. **A record.** Before it lands, a rotation writes in the journal's own
   slot of `agent-journal.lock`, under the exclusive lock, a random 128-bit
   mark and the journal offset its temporary file starts at; once the write
   returned, landed or not, it sets the slot back to none. A slot is a
   fixed 128 bytes written in place through the held lock handle in one
   write, never truncated. A slot that does not parse (a torn write, an
   older build's empty lock file) is no proof.
2. **The marked name.** The rotation writes through a temporary file named
   from the mark, `agent-*.jsonl.<mark>.tmp` (`Root::write_from_marked`),
   so only a file at exactly the recorded name is a candidate.
3. **Redundant bytes.** The candidate's bytes, read through the handle that
   would remove it and at most the journal's bytes from the recorded
   offset, are the journal's own bytes from there, the offset at a line's
   start: the file holds nothing the journal does not, so removing it loses
   nothing.

Each append, after its line is written and before it rotates, reads its
journal's slot. With a record, the candidate is removed when all three
hold (`Root::remove_file_if`: opened without following a link, judged and
removed as the same file), and kept otherwise: no file, a link or anything
but a regular file at the name, more bytes than the journal's run, or other
bytes. The slot is then set back to none, so a removal that failed is said
once in Messages (see "Failures") and the file stays, never retried. The
caller gets no delete through the port: this is the adapter's own, for
this one file. A rotation that could not write its record, or found no
randomness for a mark, writes through an unmarked temporary file as before,
and a crash's leftover of it stays. The candidate is read into memory once,
bounded by the journal's size.

The removal works through the journal's own write grant: its `Root` removes
a sibling name the journal's key does not cover, as the lock file is opened
through it. The record's slot is cleared after every attempt; if that write
fails, the failure is only logged when the file was removed, and a removal
that failed behind such a record is said once per leftover.

- **Residual race (Unix).** The bytes are judged through the handle opened
  at the name, and the name is unlinked after a second look at its device
  and inode, two calls apart: a write into the file between the read and
  the unlink is lost with it, and a file renamed onto the name between that
  second look and the unlink is removed in its place. Either needs a process
  that knows the rotation's 128-bit mark and writes in `.signex/` at that
  moment; a process of the same user racing inside the project folder is out
  of scope, as in `docs/CLI.md`, "Residual race". On Windows the file is read
  and removed through one handle that shares neither writing nor deleting.
- **The journal replaced.** The journal the bytes are compared with is
  opened by name before the candidate is judged; a journal replaced by
  another program meanwhile is compared as it was opened, and a candidate
  that matches the replaced journal is removed. That too needs the mark.

## Reading

A journal is read through the `JournalReader` port (IO grant series S5a)
under a journal read stamp only admission makes (`admit_journal_read`): it
reaches the project's root alone, tied to its bind, and issues a read of
that project's one journal and nothing else. The adapter
(`NativeJournalReader`) opens the file as the append does (no link at
`.signex` or at the name, one link only, a regular file) and reads it whole,
capped at 512 MiB. A lookup that a rotation's rename races is made again,
up to five times 10 ms apart (`Root::read_own_in`). On Windows that
includes "access is denied" and a file still being deleted
(`STATUS_DELETE_PENDING`, #4264), because a rotation's replace can briefly
deny an open; a refusal that lasts past the attempts is still reported as
a missing permission, with its own code and text. A missing `.signex` or
journal is the empty journal; a journal that cannot be read is a refusal,
never the empty journal. The bytes are parsed in `journal/read.rs`
(`report`): a trailing partial line, a line
of a newer `v` and a whole line that is not an entry are skipped, and each
is reported (`Report::problems`).

The readers are the commit message summary (below) and `signex-cli agent-log
<project> [--access]`, which prints the table and the problems on standard
error. `agent-log` binds, at its start, the one project folder named on the
command line and reads as an agent for the local user: it binds no other
folder, writes nothing (no `.signex`, no lock file, no journal line) and
journals nothing. A path that does not exist exits 2 and never falls back to
the parent folder; a folder that cannot be bound safely, a link and a
journal over the cap exit 2 with the reason (`docs/CLI.md`).

## Who writes

- **The window** journals every agent request it serves (the socket) and every
  connection it sees. The CLI never writes journals in an attached run: it sends
  its name and rights (`client` and `claimed_rights` on each request, `grants`
  in a request without a protocol version, see `docs/AGENT_SOCKET.md`) and the
  app records them. A `hello` request is in no journal.
- **A headless run** journals only with `--save`. A run without it writes
  nothing in the project folder: no `.signex/`, no journals. That is the
  existing promise of `docs/CLI.md`, "No writes without `--save`". A run with
  `--save` writes an access line at start and end, an edit line per command
  that changes a document, and an admission line per decision.
- **Which project an admission line goes to.** The project of the document
  the request names; a request that names none, or a document in no open
  project, goes to every open project. A line names no path, only the
  command, so it says nothing of another project. A line with `beyond` adds a
  class and a count, no name.
- **Which project an access event goes to.** A project's journal never names
  another project's place:
  - `accepted` and `closed` carry only a pid and go to every project the app has
    open when the connection opens; `closed` goes only to those of them that
    are still open. A project opened while the connection lasts has no
    `accepted`, so it gets no `closed`; one closed meanwhile simply has no
    journal to write it to.
  - `grants` (the rights a client reports) go only to the project the request
    names (its `document`), and only the `allow-path:` roots inside that
    project's folder are kept; the others are replaced by a count
    (`allow-path:(2 outside this project not recorded)`).
  - A request turned away goes to the project it names; one that names none (a
    bad token, a malformed line) goes to every open project, and a reason that
    contains another open project's folder has it replaced by `[another
    project]`. The same holds for a connection refused at connect.
  - A headless run's `started` line lists only the roots inside the project.

## Writing without blocking

`update` only puts a line on an ordered per-project queue
(`journal/queue.rs`), stamped first (`journal/enqueue.rs`). Admission stamps
each line for the project instance it belongs to (`admit_journal`): the
stamp reaches that project's root alone, is tied to the project's own bind
(ADR-0008 D4), issues nothing but the append, and is made for the subject
the line is about (the agent for an edit or access line, the decision's
subject for an admission line). Making it runs no decision and journals
nothing, so writing an admission line never journals itself. Two projects
open in one folder have a queue each: their lines, stamps and closes stay
apart.

- **While the project's bind runs**, its lines wait, in order, and are
  stamped when it lands.
- **While the project's folder is renamed**, its lines wait too, from the
  rename's start: the lines stamped that no task has taken yet are taken
  back and wait before the ones made since, to be stamped again by
  admission (an old stamp is never re-pointed). The lines a task already
  took are written before the folder moves: the move waits for them first,
  for at most 10 seconds, and when they have not finished by then the
  rename is refused and nothing moves ("An agent journal write is still
  running. Rename the project once it has finished."). A bind that lands
  during the rename stamps nothing. When the folder moved, the rebind to
  the new folder stamps the waiting lines when it answers; a rebind that
  is refused, not issued or whose answer is lost writes none of them and
  says each. When the move failed, the folder is where it was and the
  waiting lines are stamped under its bind (or wait for a first bind still
  running). A close during the rename stamps the waiting lines under the
  root the project still has and writes them with its other lines, after
  its writes in flight and in order: in the old folder when the close runs
  before the move; when the move ran first, the store refuses them and each
  is said once, never written. That close (the folder moved on disk, the
  rename's result not handled yet) is the one exception to every line
  being written once: such a line goes to no other project instance and is
  not tried again when the project is opened again (DECISIONS,
  2026-12-22). The project's counted lines follow it to
  the new folder, so a commit there waits for them.
- **A project with no bind** (the bind was refused, on a volume without a
  stable identity for instance, or never made) gets no journal: each line is
  not written, and that is said in Messages as a line that was not written,
  in the words of a journal out of reach ("the journal cannot be reached
  within the permitted project folder"), which say nothing of the bind, in
  the window and in a headless reply alike; a line taken at a close is "the
  project closed before the line was written" (DECISIONS, 2026-12-22).
  It is not kept for a later open: a line is only ever written under the
  stamp of the open it belongs to. Before S4 these lines were written by the
  direct writer (DECISIONS, 2026-12-21).
- **At a project's close** its lines that had not started are taken, its own
  writes in flight are waited for, the taken lines are written under the
  stamps they were queued with, and only then is its folder released; all
  within 10 s in total, also while another process holds the journal lock
  (#4223). From the close on, the project's appends stop a little before
  the end of those 10 s (half a second, or half the limit if that is
  less), so a write blocked on the lock gives up while the close still
  waits and its line is said once, as not written. A taken line whose
  turn did not come by then is not written and said so; a write in flight
  that has not answered is said as not confirmed; none is tried again. What the close could not write is said
  by lane: each edit and access line, and the admission lines by the
  once-per-run rule below, so a failure Messages already named in the
  project's run is not named again while a different one is (#4224). A
  close that comes while the project's folder is being renamed says every
  line not written, admission lines included. Lines waiting for a rename are stamped and
  written with them when the root still recorded is their folder's; lines
  waiting for a bind that has not landed are not written, and said. Until
  that flush has run, the quit waits for it. Another project's writes are
  never waited for.

One task per project at a time appends what waits, on a
worker, in the order the events happened; the time of a line is taken in
`update`, when the event happens, not by the task. An admission line is often
decided where no task can be returned (a socket request's gate, owed work met
again), so it waits unstarted on a queue of its own until the update, or the
request of a headless run, ends and starts it; its time comes from the app's
clock port. The two queues share one gate, so the quit path waits for and
flushes both, and a commit's summary waits (at most 5 s) for the project's
admission lines too, and for lines still waiting for their project's bind.
A failure (a read-only folder, a refused link, a lock error) is said in
Messages as "Agent journal: ..." in the words of "Failures" above, and on
standard error for the CLI, each time. The admission journal, which writes
at every agent request, is the one exception in the window: its failure is
said once per project instance (a failure repeated within one write once;
two projects open in one folder each have their own), then not again until
a write of that project's admission lines succeeds, so it does not flood
Messages; a headless run says it in the reply of every request that met it.
A failure never stops the command, which answers as it would without a
journal.

At quit the queue is flushed like the preference writes (`wait_for_journal_then`
in `flush_quit_writes_then`): the lines that had not started are taken, the
writes in flight are waited for, and the taken lines are written, all before
the process exits and within 10 s in total, also while another process holds
a journal lock (#4223, Hakan 2026-12-22). From the flush's start every
project's appends stop a little before the end of those 10 s, so a write
blocked on a lock gives up while the quit still waits and no worker is left
waiting. What such a write has to say it hands to the quit before it counts
as ended, and the quit says it, once, before the app exits; its own answer
then says nothing more. Each project's lines wait only for that project's
writes in flight, side by side with the other projects', so one project's
blocked journal does not use up another's time. A line whose turn did not
come in time is not written and said so; a write in flight that has not
answered is said as not confirmed (once, "still running"); none is tried
again. The quit takes the lines when it builds its chain, which runs
later; a line queued in between starts no write of its own but goes to
the quit's flush. The lines the quit takes go to the same place, so every
line not started has one owner. Each line there waits only for its own
project's earlier lines, fixed when it was collected (lines collected
before it, a close's lines, writes in flight, lines waiting for a bind),
never for later work or for another project, and is then written; one
quit job per project at a time writes them in that order, and a line
queued while it runs waits in the same place for the next job. A
project's lines reach that place in id order (lines taken back for a bind
wait again in id order across both queues), so when a job takes a higher
line a lower one is already there, taken (by a drain task, a quit job or
a close) or ended, never still to come. A
project closed meanwhile counts itself running, then takes all of its
lines not started, those the quit took included, and writes them in its
close in the order they were queued, so its folder is released only after
they are written or said. The flush ends when none is left and no write
runs, its own writes included, in one step, so no line slips between; a line queued after that, or
still waiting when the 10 s are over, is not written and is said so
(#4229). A line still waiting for its project's bind at the end is said
once as not written (the bind did not answer in time), and its later stamp
or refusal says nothing more; only a write that began is said as still
running. The flush runs even when the quit took nothing. The 10 s cover waiting for the lock and for each line's turn; a write
or folder call that hangs inside the operating system (a network share that
stopped answering) is not bounded by them, because the native sink answers
inside its call and the quit joins its per-project threads. A thread the
system refuses to start writes nothing; its lines are said as not written. The 10 s are
counted from when the flush runs, not from when the quit's chain is built.
A connection still open at quit gets its `closed` line (reason `app quit`):
queued after the lines are taken, so it goes to the flush and is bounded by
the same 10 s. What a project's close could not write is kept in the gate
until said: by the close's own answer, or, when the app quits before that
answer is handled, by the quit; each line once. Project commits still
queued or running have up to 10 s of their own before the flush, or share the
flush's when no window is left (`docs/DECISIONS.md`, "Commits waiting at
quit").

## Settings

Stored in the `.snxprj` as one optional object `agent_journal`, skipped while
untouched, so an old project re-saves byte-identical and the format token
(`snxprj/1`) does not change. An older Signex keeps the key in `unknown`.

| Setting | Default | Meaning |
|---|---|---|
| `keep_in_git` | on | off adds `.signex/agent-*.jsonl` to the managed `.gitignore` block |
| `summarise_in_commit` | off | on lists the agent edits in a save commit's body (see "Commit message summary") |
| `max_lines` | 10,000 | lines per journal, 100 to 1,000,000 |

The `.gitignore` block follows `keep_in_git` when the project is saved, not when
the box is ticked: the setting is not saved until then, and the person may
discard it. It applies where the project is under a git repository: git reads a
`.gitignore` in every folder and the rule is anchored, so the block goes into
the project folder's own `.gitignore` whether the repository's root is that
folder or any folder above it (a project in a subfolder of a repository, or
under a dotfiles repository in `$HOME`, is handled the same way, with no
warning). A project under no repository is not touched. Enable Version Control
writes the same block from the setting. Turning it off does not untrack
journals already committed: Signex never runs `git rm`. Do that yourself if you
want them gone from the index.

The keys of `agent_journal` are read strictly (`max_lines` must be a whole
number, in range or clamped into 100 to 1,000,000). A stored value this build
cannot read, a wrong type such as `"max_lines": "5000"` included, is not
silently reset: the defaults apply, Messages says so, and the raw value is
written back untouched until the settings are edited. Keys a newer build stored
beside the known ones are kept across a re-save.

## Commit message summary

With "Summarise agent changes in the commit message" on, the commit a save
makes carries the agent edits in its body (`app/agent/journal/summary.rs`). The
subject is the one the save would have used; the author is the person (the
`git_identity` rule), always. With the setting off, or with nothing to list, the
message is byte for byte what it was.

- **Per committed file.** Commits are per file, so each body lists only the
  edits whose journal `path` is that file, newer than the last commit that
  touched that file (`git log -1 -- <path>`, the committer time, read through
  the `VersionHistory` port), or every one of them when the
  file was never committed. An edit of a document that was saved but not yet
  committed waits for that document's own commit. A command that changes the
  project file whatever sheet it names (`assign_net_class`, even a sheet outside
  the project folder: the journal is per project) and an entry that names no
  document belong to the `.snxprj` commit. Edits made to a document before its
  first save are not summarised (known gap): they have no path, and no commit
  would be theirs.
- **Which commits.** A save's commit, and the other project commits made the
  same way (add, remove, rename). A History restore commit is never summarised,
  and when a later save merges into a queued commit the setting as it is at the
  later save decides.
- **Format.** A header line, then one line per edit: `- <time> client=<client>
  command=<command> doc=<path in the project> outcome=<outcome>` and the
  reason in parentheses when there is one. No operands. At most 20 lines (the
  newest), then `and K more earlier edit(s) not listed`. Control characters
  (newlines included), the Unicode line and paragraph separators and the
  bidirectional controls become spaces and each text is cut to 120 characters.
  Every edit line starts with `- `, so no text of an entry can begin a line of
  its own, which is what a trailer needs.
- **Where it runs.** In the worker that makes the commit, never in `update`
  (`handlers/document_files/git_record.rs`), before the commit goes to the
  `VersionRecorder` port with its finished message; `update` only copies the
  setting when the commit is queued. The worker first
  waits, at most 5 seconds, until every journal line queued by then has been
  written (a line still on the queue is not on disk to read). The wait is for
  those very lines, each by its id, so a line queued later and written first
  does not end it (#4230); if that runs out,
  the plain message is used and Messages says so. A journal or a last-commit
  time that cannot be read (or lines the reader skipped) is said in Messages;
  the commit is still made, with the plain message.
- **How the journal is read.** Through the `JournalReader` port (see
  "Reading"), under a read stamp for whoever asked for the save (the window's
  person when the save names nobody) and the project's bind. While the
  project's bind is running, all its commits wait in the queue, in order,
  until it answers. When the project closes with summarised commits left, the
  close reads the edit journal once for them, within the close's 10 seconds
  and before the folder is released; those commits use that answer. A commit
  that waited for its bind at the close, a read that did not finish in time
  and a read refused by the adapter give the plain message and a Messages
  warning, reason first. A commit whose project has no bind, or whose bind
  does not answer within the close's or the quit's wait, is not made at all
  (`docs/DECISIONS.md`, "Commits waiting for a project's folder").
- **Known gaps.** The comparison is in whole seconds, strictly after the last
  commit's second, so an edit made in that same second after the commit is not
  listed (the other choice lists an edit twice). A clock stepped backwards hides
  the edits made before the last commit's time, and an edit stamped in the
  future is listed again by the next commit of its file. The last-commit lookup
  walks at most 2,000 commits back from HEAD (`LAST_COMMIT_WALK`); a file last
  committed further back reads as never committed, and the journal itself is
  line-capped. Lines dropped by rotation are not in the working file, so they
  cannot be listed. The `path` is the one at the time of the event: an edit of
  a document later renamed is listed under no commit of the new name.

## Not covered

A person with write access to the project folder can edit or delete a journal:
it is a record, not a tamper-proof log. A link planted in a parent of the
project folder is out of scope, as in `docs/CLI.md`, "Residual race"; the
`.signex/` folder itself and what is in it are checked and opened through one
handle, as above.
