# Design Notebook Python cells

A Python cell (mockup row 200) computes from schematic values and prints its
result into the notebook page: the values it read, each named with its
schematic source, what it printed and its figures as numbered vector plots.
The rules live in the UI-free `signex-notebook` crate, module `cell`
(`crates/signex-notebook/src/cell/`); the runner that runs each cell in a
worker process of the installed Python runtime is `signex-cell-runtime`
(`ProcessRunner`), the worker itself `crates/signex-cell-worker`, and the
notebook tab's part `crates/signex-app/src/app/notebook_cells/`.

## The cell

```text
== Ripple versus input voltage <sec:rvin>

#python(label: "ripple-vs-vin")[```python
from signex import component, units as u
L = component("L1").value          # 4.7 µH
esr = component("C15").param("ESR") # 5 mΩ
print(L)
```]
```

- The cell is a `#python` call whose body opens with a raw block of three or
  more backticks with the language `python`. The indent its lines share is
  taken off, so a cell may be indented inside the brackets.
- `label:` names the cell to the cache, the page and the run commands. Run
  cell and Run all write a label into a cell that has none, `cell-1`,
  `cell-2`, ... (the lowest number no label uses), as one edit the person can
  undo and that is written on Save (DECISIONS 2026-11-27, Q71); until then
  the page says the cell has no label. Labels are unique across the notebook
  and its chapters; a second cell with a used label is not run.
- Every `#python` call that is not a runnable cell is a problem on its line:
  no label, a label that is not a quoted string, a used label, no raw block,
  a raw block in another language, an argument a cell does not take.
- The file stays plain Typst: the bundled `@signex/notebook` package defines
  `python`. A cell needs no new `.snxnbk` token.

## Values with units

`component("L1").value` reads the part's value and `.param("ESR")` a part
parameter. A value arrives as a quantity with its unit, so the arithmetic in
the cell keeps the units. The crate reads the value text as written in the
schematic: `4.7µH`, `22 uF`, `5mΩ`, `500kHz`, the letter-for-point forms
`4k7` and `2R2`, and a bare number, which takes the unit of its part kind
(`R` ohms, `C` farads, `L` henries). It prints a value in engineering form
with three significant digits at most (`4.7 µH`, `16.7 mV`). The values a
cell reads are found in its source before it runs (`value_reads`); the
runtime may report the values it actually read, which then replace them.

## When cells run

Cells run only on **Run cell** (Shift+Enter in the mockup), **Run all**
(Ctrl+Shift+Enter) and **PDF export**, never as the text is typed, and
compiling the page never runs a cell (DECISIONS, 2026-11-25).

- **Run cell** runs that cell, cached or not.
- **Run all** and export run every cell that has no result or an out-of-date
  one; every other cell keeps its cached result.
- A cell's result is kept with the hash of the source it ran, the values it
  read and the runtime it ran in. When one of them changes, the cell is
  **out of date**: its result stays on the page, greyed, with the change
  named ("C15 changed from 22 µF to 47 µF in the schematic") until it runs
  again. A change to a part the cell does not read leaves it current.
- A run that was stopped or ran past its time limit keeps the last result.
- The run answer (`RunReport`) is JSON: the trigger, the runtime, each cell
  with its state, and the counts the status bar shows (cells, ran, cached,
  out of date, blocked, failed, not run).

The states a cell shows: not run yet, ran (`ran in 212 ms · 14:20`), cached
(`cached · inputs unchanged since 2026-11-24 14:02`), out of date, blocked
by the sandbox (`blocked, line 141`), error, not run without a runtime,
waiting for permission, and not allowed.

## The cache

The project keeps the last result of each cell in
`.signex/notebook-cells.json`, beside the other files Signex keeps for a
project (`docs/FORMAT_VERSIONS.md`). It is a cache, not a document: a file
this build cannot read, or one with another format token, is set aside, and
the cells show as not run until they run. The same results write the same
file. A deleted cell's result leaves the file on the next run.

## On the tab

The toolbar shows Run cell while the cursor is in a cell and Run all always,
and Stop while cells run (DECISIONS 2026-11-27, Q69); where cells do not
run (Windows, macOS) it offers none. Shift+Enter runs the cell under the
cursor, Ctrl+Shift+Enter runs all and Esc stops, only while the tab has
focus (Q68). Shift+Enter is Run cell only while the cursor is in a cell,
its `#python` line and closing fence included, and then types no line
break; anywhere else it types a line break (Caner, 2026-11-28). Where cells
do not run, Shift+Enter in a cell types no line break either, writes no
label and the tab says why.
The status bar adds the runtime and the counts: "Python 3.12 runtime ready ·
3 cells · 1 ran, 2 cached", with out of date, blocked, failed and not run
when there are any. The preview prints each cell's cached result and the
last run's states; compiling never runs a cell. The catalog command
`run_notebook_cells {document, cell?, stop?}` runs one cell by its label,
all of them, or stops the run.

## Sandbox

Cells read files inside their project and the runtime's own library, and
write only under `notebook/cell-output/` and `.signex/cells/` (Caner,
2026-11-28: the rest of `notebook/`, the notebook, its chapters, its
attachments and the helper `.py` files a cell imports, is read only to
cells, at the OS too), never a Signex document
(a file whose extension starts with `snx`, in any case, with trailing dots
and spaces and an NTFS stream name taken off as Windows does) (Q64). They
cannot start programs (`subprocess`, `os.system`, `os.exec*`, `os.fork`,
...), open network connections or look up hosts, load native code
(`ctypes`, `cffi`, an extension module from outside the runtime folder, the
C-API test modules, the sub-interpreter modules) (Q65), make a link
(`os.symlink`, `os.link`, `_winapi.CreateJunction`), change the working
folder (`os.chdir`) or hold a folder handle (a `dir_fd`, `os.open` of a
folder, `os.listdir` of a handle), open files through a layer of their own
(every `_winapi` call, `sqlite3`, the `dbm` stores, `_overlapped`,
`msvcrt`), or open, list, change or remove files outside the project
folder. Nor can they signal or limit a process (`os.kill`, `os.killpg`,
`signal.pthread_kill`, `resource.prlimit`, `resource.setrlimit`: the app is
the worker's parent) or map memory (`mmap`: its audit event does not carry
the protection, and executable memory is native code). A refused attempt
raises a `PermissionError` with one plain sentence; only that cell fails and
the rest of the page compiles. A cell that needs `shutil.rmtree` finds it
refused too: it walks folders by handle. `shutil.copy` and `shutil.copy2`
fail (they copy the mode, and no cell changes a file's mode, owner, times or
attributes); `shutil.copyfile` copies the contents and works. Renaming or
moving a folder is refused (a file still moves), and nothing is written
inside a folder whose name is a Signex document's (`*.snx*`). A cell can
still learn whether a file outside the project exists, its size and times,
and where a link outside the project points (`os.stat`, `os.lstat`,
`os.access` and `os.readlink`, that is `stat`/`statx`/`newfstatat`,
`faccessat` and `readlink`/`readlinkat`: they raise no audit event, and
Landlock does not hold them), and print that into a notebook someone
shares. A cell takes no file lock (`fcntl` locks are refused, so a cell
cannot stall a program that locks a file to write it): `sqlite3` works on
`:memory:` only. Extension modules load only before
the cell (the libraries and a fixed list of standard ones, `PRELOADED` in
the worker's bridge): once the cell runs no code is mapped executable, so
an extension module not loaded by then cannot load.

The worker reports each attempt as a Python audit event; the crate decides
(`SandboxPolicy::check_raw_event`, `classify`, `rules_on`,
`path_positions`), and is the only place that does. What is refused
whatever its paths (a link, a folder handle, the layers above) is refused
before any path is looked at. A path is then decided by its text first,
with no filesystem call: `.` and `..` applied (never past a drive or a
share), `\` read as `/`, the verbatim forms `\\?\C:\` and
`\\?\UNC\server\share` read as their plain form, a drive letter compared in
lower case, a relative path taken from the project folder (where the cell
stays). A device or verbatim form that is not a drive or a share
(`\\.\pipe\x`, `\\?\GLOBALROOT\x`, `\??\x`), a drive-relative path (`C:x`),
a path with a NUL, a Windows device name (`notebook\COM1`, on Windows) and
any path outside the project and the runtime folder are outside, decided
without touching the filesystem, so a UNC path never reaches the network to
be judged. Only a path already inside is resolved through the filesystem
(`FileProbe`), links and all; a write whose folder does not resolve is
refused, and so is a path argument that is not exact text (a lone surrogate,
bytes that are not UTF-8). Both paths of `os.rename` and the `shutil` copies
are checked, and `os.open` flags that write count as a write.

## Security boundary

A notebook is a project file people share, so a cell is code from whoever
sent the project. The boundary is three pieces and nothing else:
`signex_notebook::cell::sandbox` (the rules), `signex-cell-runtime` (the
worker process, its limits, the cell folders and the runtime install) and
`crates/signex-cell-worker` (the hook inside the worker). The layers do not
each hold on their own everywhere; what holds is per platform, below.

1. **A process per cell (Q60).** The app never loads Python. Each cell runs
   in a fresh worker started with an empty environment (no `PYTHONPATH`,
   `PYTHONHOME` or user site) and an isolated interpreter
   (`sys.flags.isolated`). The worker loads its libraries in an empty
   folder of the app's (`cell-cache/start` in the person's data folder),
   not in the project, with `MATPLOTLIBRC` set to the runtime's own
   `matplotlibrc`, and moves into the project only when the libraries are
   loaded, just before the sandbox closes: no file a received project ships
   is read while nothing confines the worker (review 3, blocker 1: a
   project's `matplotlibrc`, whose `axes.prop_cycle` Matplotlib evaluates,
   ran code there). The start-up reads nothing else from the working folder
   or the environment: NumPy and pint read their own package files,
   Python's path holds only the verified runtime, the environment is
   empty, and Matplotlib's other settings (`stylelib`, the font cache) are
   in the app's settings folder below. A crash, a hang or a cell
   that reads memory reaches only the worker. On timeout or Esc the worker
   is killed, native code included. Before each run the app refuses to run
   when `notebook/`, `notebook/cell-output/`, `.signex/` or `.signex/cells/` is a link or a
   junction, and makes its own folders under `.signex/` one real folder at a
   time, so nothing is written through a link a received project planted;
   the results file is neither read nor written through a link. Matplotlib's
   settings and caches go in the app's own folder beside the runtime
   (`cell-cache/matplotlib` in the person's data folder), never the
   project's, so settings a received project ships are never read; it is
   kept between runs so the font cache is built once, and only the start-up
   writes it (a cell's writes stay in the project's cell folders). While
   the cell runs and after it, the app looks
   at `notebook/cell-output/` and `.signex/cells/` without following links. A new link,
   FIFO, device or socket there is removed (never the person's data). A
   new Signex document is never deleted, since the person may have made it
   while the cell ran (a copy from the file
   manager): it is moved to `.signex/quarantine/<run>/<its path>` (made
   one real folder at a time, outside every folder a cell may write, so no
   later cell changes it) and named with its new place, and one that cannot
   be moved is left where it is. Either fails the cell. A Signex document
   changed in place or gone after the run fails the cell and is named, not
   moved. The main notebook, the files it includes as they are on disk
   when the sweep runs, and the files the app has open are never moved nor
   named, since the person may save them while the cell runs. Every byte
   under the two folders counts, and a cell is stopped once a run (all
   its cells) has grown them past 512 MiB: they are counted about every
   half second while it runs and once after, so what it wrote before the
   count saw it stays (a large file the person copies in while it runs
   counts too, and only stops the cell). A folder there the app cannot
   list stops the cell too, naming it (`FolderNotListed`), since what is
   in it cannot be counted; and no cell makes one (`os.mkdir` of a folder
   without its owner's read, write and enter, and every mode change, are
   refused by the hook; `mkdir`/`mkdirat` without them, `chmod` and
   `umask` by seccomp). This
   check does not depend on the hook. The notebook, its chapters and
   attachments are outside both folders (Caner, 2026-11-28): Landlock
   holds them read only, so no cell, native code included, overwrites,
   removes or moves one, and none renames `notebook/chapters`. Before a
   run the app makes `notebook/cell-output/` one real folder at a time and
   runs no cell when it, `notebook/` or `.signex/cells/` is a link; the
   worker opens it for writing only if it resolves to that very folder.
   Inside the two folders a cell can still change or remove what an
   earlier cell wrote there. Landlock holds paths, not files: a hard link
   a received project brought into either folder (tar, `rsync -H`, `cp
   -a`) would let a write land on the file's other name, the notebook
   perhaps, so the app before each run and the worker before Landlock
   refuse to run while any file there has another name (`HardLinkedFile`,
   naming it), and the sweep fails a run that made one. A cell makes no
   link itself, native code included (the seccomp allow-list has no
   `link`, `linkat`, `symlink` or `symlinkat`, the hook refuses `os.link`,
   and `notebook/` has no `REFER` or `MakeReg` right). A folder there that
   cannot be read, or more than 200 000 entries, also stops the run.
2. **The audit hook.** A C-level hook (`PySys_AddAuditHook`), put in before
   the interpreter starts, so it covers every interpreter and Python code
   cannot take it out; it allows the trusted start-up (NumPy, Matplotlib,
   pint) and from the cell on asks the policy about every event it has a
   rule for. Extension modules load only through a wrapped
   `_imp.create_dynamic` that checks the file's folder and loads exactly the
   file it checked; `_imp` cannot be made again; the `gc` heap walks that
   would hand back the old loader are refused. A path object counts only
   when it is one of the standard `pathlib` classes and neither they nor the
   modules their conversion calls were changed; any other object in a path
   argument is a path outside the project, so it is refused. The hook is a
   flag in the worker's own memory: a cell with raw memory access (NumPy's
   `__array_interface__`, `ctypes` objects NumPy already loaded, with no
   audit event) can turn it off, so on its own it is a guard against
   accident and plain Python, not a wall.
3. **The OS.** On Unix the worker has its own process group, killed whole,
   no second process (on Linux the seccomp filter below; `RLIMIT_NPROC`
   counts threads there, so 0 would stop Python's own threads; elsewhere
   `RLIMIT_NPROC` 0), at most 64 threads a cell starts (the hook counts
   them), at most 64 open files, a CPU-time cap one second past its time
   limit (its soft limit, which sends the time-out; the hard limit, the
   kernel's kill, a second later; a kill once the worker's threads spent
   the cell's CPU seconds is named a time-out, not the memory cap), an
   address-space cap of
   1 GiB, a file-size cap of 256 MiB per file (`RLIMIT_FSIZE`; a write past
   it fails with `EFBIG`), no core file and none of the app's descriptors
   but its three pipes; on Linux it dies with the app. Once the libraries
   are loaded and before the cell runs, Linux adds Landlock (read the
   project, the runtime and the system library folders; write the two cell
   folders, each resolved and required to be inside the resolved project,
   with no device, FIFO, socket or link made there; and, on a kernel with
   Landlock ABI 6, no signal out of the sandbox) and a seccomp
   **allow-list** on every thread: a cell may make only the system calls
   the real runtime makes after confinement (traced with strace: reading,
   writing and listing files, memory, threads, its own signals,
   time, random bytes) and a few more any Python program needs on other
   paths, each named with its reason in `crates/signex-cell-worker/src/seccomp.rs`;
   every other call fails with `EPERM` (the cell sees an `OSError`; the
   worker still answers). Within the list: `clone` only with
   `CLONE_THREAD` (threads start, processes do not; `clone3`, whose flags
   a filter cannot read, answers "not there" so glibc uses `clone`);
   `mmap` and `mprotect` never with `PROT_EXEC` (W^X); `fcntl` only to
   duplicate a descriptor and read and set its flags (no lock, and never
   `F_SETOWN`, `F_SETSIG`, `F_SETOWN_EX`, `F_SETLEASE` or `F_NOTIFY`);
   `ioctl` only `TCGETS`, `FIONREAD`, `FIOCLEX` and `FIONCLEX`;
   `prlimit64` only reading the worker's own limits and `setpriority` only
   on the worker itself. So no program,
   socket, signal to another process, mode/owner/attribute/time change,
   IPC, namespace, keyring, BPF, io_uring, memfd or device node, among the
   rest; and on x86_64 no x32-ABI call at all. Before Landlock closes, the
   worker also caps its thread starts with `RLIMIT_NPROC` (the bound: "What is
   not built yet" for the bound). The
   worker runs no cell as root or holding any effective capability, under
   `READ_IMPLIES_EXEC` (`setarch -X`, which makes every readable mapping
   executable past the W^X rules), with a
   second thread left when it closes
   the sandbox (Landlock holds the closing thread and those it starts
   after; the bridge joins the start-up's own threads first), or under a
   Landlock that does not enforce the rules in full (ABI 3, Linux 6.2 or
   later). On
   Windows the worker is in a Job object: one process, a 1 GiB memory cap,
   no use of the desktop or clipboard, killed with the job, and in an
   AppContainer (below).

**The Windows AppContainer (#3215).** Built, not yet switched on (see
"What holds"). `signex-cell-runtime::confine` starts the worker itself
(`CreateProcessW`), never through the standard library's spawn:

- One container per project folder, named `Signex.Cells.` and a hash of the
  resolved project path and the folder's creation time
  (`container::container_name`): one project's cells never reach another
  project's folders, and a new project at a moved project's old path gets
  another container. A project path that is not already the resolved one
  (it does not resolve, or resolves to another spelling) is refused
  (`container::resolved_as_given`), so one folder never gets a second
  container's grants. Only the SID is derived; no container profile is
  made, so the container has no folder or registry of its own to write in.
- Its grants (`container::container_policy`, pinned by tests on every
  platform): read and run under the project, the read-only roots (the
  runtime among them) and the app's empty start folder; read and write
  under `notebook/cell-output/` and `.signex/cells/`, and delete what is in
  them but not the two folders themselves (as under Landlock: `DELETE` is
  on an inherit-only entry, the folder's own entry has `FILE_DELETE_CHILD`).
  Never the access list or owner of anything. Only a folder on a drive or
  a share (`C:\…`, `\\?\C:\…`, `\\server\share\…`, `\\?\UNC\…`) below its
  root is granted: a relative path, `..`, a device or pipe path, a volume
  by its `GLOBALROOT` or `Volume{…}` name, or a whole drive or share is
  refused. Each grant is an inheritable entry in the folder's access list;
  a folder that already has it is not touched again. Setting it keeps
  whether the folder inherits from its parent as it was, and a spread that
  fails part way puts the old list back, so a half-made grant is never
  taken for a made one. Before the first grant spreads below a folder, a
  link or junction anywhere under it refuses the run (`LinkedFolder`): the
  spread must not reach what the link names. A folder with no access list
  at all is refused untouched.
- The grants stay on the folders after the run, for the next one (taking
  them off would rewrite every access list under the project twice a
  run). They name only that project's container, which no other program
  runs in. To remove them: the folder's Properties ▸ Security ▸ Advanced,
  the entries for the `Signex.Cells.…` package SID; or `icacls <folder>
  /remove:g *<SID> /t`.
- No capability, so no internet, home or private network and no loopback,
  and no child process (`PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`, and
  the job's one-process limit). Only the three pipe ends are inherited:
  they are made inheritable just before `CreateProcessW` and closed right
  after, and the handle list keeps them from anything else; another
  thread's standard-library spawn in that window still inherits them
  (which keeps the worker's pipes open until that program ends).
- The job also shuts the desktop: no window or other USER handle outside
  the job, no clipboard read or write, no global atoms, system or display
  settings, desktop switch or log-off (`windows::UI_LIMITS`). The worker
  shares the person's window station, which Linux's worker cannot reach
  at all (no socket); whether the job's limits also stop reading the
  screen through the desktop's device context is for the Windows escape
  run to show.
- Weaker than Linux, and recorded: an AppContainer with no capability can
  still reach a system service whose endpoint lets in every app package
  (RPC, named pipe, COM), which Linux's seccomp shuts with `socket()`.
  The DNS client service is the one that would leak data; the Windows
  escape run tries a name lookup and the app's own pipe, and a lookup that
  resolves reopens the choice of a plain AppContainer over LPAC.
- Started suspended. Before its first instruction the app reads its token
  (in an AppContainer, the expected one, no capability), puts it in the Job
  object and only then resumes it; a check that fails kills it
  (`NotConfined`), waiting at most 5 s for it to go (one the kill did not
  reach is killed with its job).
- Matplotlib's shared settings folder is not granted: the worker's
  Matplotlib, finding it read-only, falls back to a temporary folder under
  `TEMP` (the run's `.signex/cells/tmp`) and builds its font cache there on
  each run (slower; to measure on the Windows runner), so a cell
  leaves nothing outside its project for another project's cells.

What holds, per platform:

- **Linux:** all three. Landlock and seccomp hold files, network, other
  processes and executable memory in the kernel even if a cell turns the
  hook off, and the app's sweep of the cell folders catches what native
  code could still make there; cells run. Not held: memory outside the
  address-space cap is bounded by the file and open-file caps (a cgroup
  `memory.max` is not set).
- **Windows and macOS:** the process, the limits and the hook only. Neither
  confines the worker's files and network at the OS level, so a cell that
  turns the hook off through raw memory reaches any file and the network,
  and threads are not limited (link-swap races work). Cells therefore do not
  run on Windows and macOS (Caner, 2026-11-27): the tab, Preferences ▸
  Notebook and the CLI export say "OS confinement for cells is not available
  on this platform yet", and each cell shows its cached result. The one
  switch is `signex_cell_runtime::cells_run_here`. Windows has the
  AppContainer above (#3215), and the switch stays off there until the
  escape tests run against it on a Windows runner; macOS has no Seatbelt
  profile yet (#3215). macOS also does not hold a process to the
  address-space cap.

Inside the boundary a cell can change what it reports about itself (its
printed text, figures and the values it read, even the whole worker reply:
accepted, as it says nothing a cell could not print) and the files it may
write under `notebook/cell-output/` and `.signex/cells/`,
never a Signex document or what the app holds. Each escape route is a test:
"Testing the sandbox".

## Limits

10 s per cell and 120 s per Run all or export, 1 GiB of memory, 1 MB of
printed text, 20 figures of at most 5 MB of SVG each (Q63), no file past
256 MiB, a cell stopped once `notebook/cell-output/` and `.signex/cells/`
have grown past 512 MiB in one run (counted about every half second), and
64 open files (security reviews 2026-11-27; Windows has no
file caps). The two time limits are the person's to
change in Preferences ▸ Notebook ▸ Python cells; a cell's never passes its
run's. A cell past a limit fails with `TimeoutError`, `MemoryError`,
`OutputLimitError` or `OSError` (the file cap), its text cut and its extra
figures left out; a stopped or timed-out run keeps the last result.

## Who can run cells

The person runs cells (Run cell, Run all, the PDF export in the window), by
the answers they gave (Q66). `signex-cli notebook export-pdf` runs them only
when the run holds the `run-cells` capability as well as `export`, and then
only cells the person allowed for that project folder in Signex: the CLI
reads the person's kept answers from their own preferences (read-only, the
first carve-out from the throwaway config root, `docs/CLI.md`). What they
give goes into the PDF only: a standalone command line saves no results, and
its answer says so (#4205). Otherwise,
and wherever cells do not run, the export prints the results the app
itself cached (see below) and the run's Messages say why (no `run-cells`,
no kept answer, or no OS confinement). An agent runs them only when
Preferences ▸ Notebook ▸ Agents may run cells is on, which it is not by
default: without it the agent's export prints the cached results and
`run_notebook_cells` is refused. A CLI run of `run_notebook_cells` needs
`run-cells`, which no run holds unless it names it. Whoever passes
`--allow run-cells` to the CLI is the person (Caner, 2026-11-28, (b)): the
CLI is run by the person or by something the person set up to act for
them with a shell (a script, an agent), and passing the flag is the
person's own say-so, as running any program is; so a CLI run that holds
`run-cells` is not held to Agents may run cells, which is the window's
switch for agents that drive Signex without a shell of their own. It still
runs only cells the person allowed for that project folder in Signex.

## Asking before cells run

A notebook that is not inside the project folder asks in a banner on the
tab: "This notebook is outside the project. Run its cells?" with Allow once,
Always for this notebook and Don't run. Every project folder also asks on
its first run, since a project someone sent is inside its own folder (Q67).
A project folder's answer is kept with what it was given for
(`RunInputs`): a hash of the cells (`cells_hash`: each cell's file and
Python source, not its label; Caner, 2026-11-27), a hash of every `.py`
file under `notebook/` a cell may import (`helpers_hash`, a link inside
the project as what it leads to), and the state of the cached results (Caner,
2026-11-28, trust scope (a)). Cells or helpers that changed or were added
since (a pull of someone's branch, an unzip into the same folder, an
edit) ask once more before anything runs. The app keeps, in its own data
folder and never in the project (`cell-results/`), a record of the results
file it last wrote for each project folder and of the helpers that run
started with; a results file that does not match it (edited on disk,
brought by a pull, written by another copy of Signex) asks once more too,
and is never printed or reused: its cells run again, and until they do the
page shows them never run. Results written with helpers that changed since
are dropped the same way. The results file is written first and the record
last, so a record that could not be written, or that another Signex changed
in the meantime, leaves the new results untrusted, and Messages says so. A
record that cannot be read (damaged, a link, no permission) is never taken
for a missing one: the results are not used, and a run or an export says why.
A standalone command line reads the record once at its start and never writes
it (`docs/CLI.md`). The run checks all of this on disk again just
before it starts, so a change after the page last looked asks too. Allow
once and Don't run last for the session; Always for this notebook and Run
cells in this project are kept with the person's preferences, never in a
project (`TrustAnswers`), and Preferences ▸ Notebook ▸ Ask again before
cells run forgets them. Nothing runs before the answer; the page shows the
cells waiting for permission, or not allowed.

Every check on the helper files fails closed: no cell runs, and the page
names the file and why (`HelperFiles`), when `notebook/` holds compiled or
packed Python (a `__pycache__` folder, `.pyc`, `.pyo`, `.pyz`, `.zip`,
`.whl`, `.egg`), a link out of the project or to nowhere that a cell could
import through (a folder, or a Python file name), a folder or file that
cannot be read, more than 50 000 entries, a Python file over 8 MiB or
64 MiB of them in all, or when `notebook/` itself is a link. A link inside
the project counts as what it leads to. The files are hashed as they are
read, never loaded whole. The worker also imports source only from the
cell on, wherever the module is: no bytecode a project ships (a
`__pycache__` file, a sourceless `.pyc`) and no zip archive imports in place
of a source file, and no bytecode is looked up or written at all (no cache
tag). Not covered by the question: data a cell reads and `exec`s
itself, and Python files outside `notebook/` a cell puts on `sys.path` (they
import as source, the hook and Landlock holding them like any file).

So archives and compiled Python may not live under `notebook/` at all,
`notebook/cell-output/` included: a datasheet `.zip` belongs elsewhere in
the project, and a cell that writes a `.zip`, a `.pyc` or a `__pycache__`
into `notebook/cell-output/` fails, naming the file (`PackedFileWritten`),
since no later run starts while it is there; the run that stops names the
file and says to move it out of `notebook/` (or delete it, if a cell made
it). Each cell of a run also checks the helper files again before it
starts: one that changed since the run was allowed (an earlier cell wrote
a `.py` into `notebook/cell-output/`, or a pull changed one) stops it
(`HelpersChanged`), and the next run asks again.

## The slim install

A copy of Signex without the Python runtime runs no cell. Each cell shows
its last cached result greyed, with "Python is not installed" and the
date of that result, and the page still compiles. The tab and Preferences ▸
Notebook offer Install Python runtime… (not on Windows and macOS, where
cells do not run yet).

## The runtime download

The runtime is a separate download, installed per person in their own data
folder (`python-runtime/` under the platform's local data folder), so the
normal installer stays slim (Q61). This build pins one download per
platform by SHA-256 and checks its Ed25519 signature
(`signex_cell_runtime::RuntimePin`); it is unpacked beside the old runtime,
refused if an entry would land outside its folder or is a link, checked file
by file against its manifest (`signex-runtime.json`, every file with its
SHA-256, and no file the manifest does not name), made read-only (its files
and, on Unix, its folders), and only then swapped in. Each time the runtime
is opened every file is checked against its manifest (a changed
`libpython` or standard-library file stops it opening, not only a changed
worker) and a file the manifest does not name (a planted `.pth` or
`sitecustomize.py`) stops it opening too. It holds
CPython 3.12, the standard library, NumPy, Matplotlib (SVG output) and pint
(Q62), and the worker built against that CPython.

No published runtime exists yet (`PUBLISHED` in
`crates/signex-cell-runtime/src/install.rs` is empty), so Install Python
runtime… says none is published. Whatever builds one must hold it to the
app's glibc ceiling, because the oldest Linux Signex supports has to load
every binary in it, not only the worker: `scripts/check_glibc_ceiling.sh
<runtime folder>` checks every ELF file in the folder against
`scripts/glibc-ceiling.txt` (#3718). The test runtime below is held to it
already.

## Testing the sandbox

The rules are pinned without a runtime, so every CI run checks them:
`signex-notebook` `tests_cells_sandbox` (where a cell may write, native
code, the Windows forms, the two-path events, the questions) and
`tests_cells_escapes` (the 2026-11-27 security review: every `_winapi`
call, SQLite and `dbm`, folder handles and `os.chdir`, a path outside
decided with no filesystem call, links never made and followed to their
target, device and verbatim forms, writes whose folder does not resolve,
and a folder's answer held to its cells), with a table standing in for the
filesystem. `signex-cell-runtime` pins the planted cell-folder links, the
platform switch, the file-size cap and the runtime's planted files and
read-only folders in its unit tests, and `signex-app` who may run cells on
export.

`crates/signex-cell-runtime/tests/escapes.rs` tries each route against the
real runtime: `subprocess.run`, `os.system`, `os.exec*`, `os.fork` and
`posix_spawn`, a process started past the hook, a socket connect, a host
lookup, a `urllib` fetch, opening outside the project by an absolute path,
by `..` and through a link, the Windows drive, UNC and verbatim forms,
`_winapi.CreateFile` and `CreateJunction`, `sqlite3` and `dbm`, a folder
handle and `os.chdir`, making a link, a planted cell-folder link, a path
that is not exact text, listing, removing and renaming outside, writing a
Signex document and outside the cell folders, writing into the runtime
folder, `ctypes` and `cffi`, a native module from the project, the isolated
interpreter, an endless loop and a long NumPy call at the time limit, a
large allocation at the memory cap, the file-size cap, and the text and
figure caps, plus the issue's "done when": a cell that reads a part value
and computes. Point `SIGNEX_TEST_PYTHON_RUNTIME` at the data folder that
holds `python-runtime/` to run them; without it each test says it skipped
and passes, unless `SIGNEX_REQUIRE_PYTHON_RUNTIME=1`, when each fails. CI's
`test · cell sandbox escapes` job builds a test runtime
(`scripts/build_test_python_runtime.sh`: a SHA-256-pinned
python-build-standalone CPython, NumPy, Matplotlib and pint pinned by
version, the worker built against it) on `ubuntu-22.04`, the image of the
release's Linux legs, checks every binary in it against the glibc ceiling
(`scripts/check_glibc_ceiling.sh`, #3718), and runs them with both
variables set. The worker crate is outside the workspace (it links
CPython), so the `check · cell worker` job formats, checks, clippy-checks
and license-checks it against its own lockfile.

The Windows AppContainer (#3215) is proven on a Windows runner, before the
switch turns on there, in two steps:

- `cargo test -p signex-cell-runtime --lib -- --ignored escapes` (no
  runtime needed; it changes the access lists of temporary folders, so it
  is ignored by default): the test binary starts a copy of itself in a
  project's container through `confine::start` and, as native code a cell
  past the hook could run, tries to write outside, read another project
  granted to its own container, connect to loopback, look a name up, start
  a process, make a link and a junction out of `notebook/cell-output/`,
  open the app's named pipe, and read the clipboard and the screen; each
  must hold, while writing its cell folder and reading its project work.
- `cargo test -p signex-cell-runtime --features escape-tests --test escapes
  -- --test-threads=1` with the test runtime: the `escape-tests` feature
  lets the runner start workers where `cells_run_here` is off
  (`ProcessRunner::confining_for_escape_tests`, Windows only), so every
  Python route above runs in the AppContainer. No build of the app enables
  it.

The access-list grants (`grants_tests`), the job's desktop limits, the
command line and environment block, and the Windows path forms a grant
takes are unit tests that run in the ordinary Windows test job.

## In print

The Python source is hidden in print: the page shows the result only. An
export option prints the source above each result (`PageCells::print_source`,
for the Export PDF dialog of mockup row 202). The export reads the
notebook's attachments only from inside the project and through no link out
of it, the person's export too, so a link a cell or a received project
planted under `notebook/` never puts a file from outside into the PDF.

## Out-of-date plots

When a value a cell read is different in the design now, the tab's
preview draws it over the cell's last figure without running the cell
(Q70, #3214): a dashed line at the new value, labelled `C15 = 47 µF`, and
a thin solid line at the value the figure was drawn with. It is drawn
from what the notebook already holds, the cached figure and the design's
values, so it shows where cells do not run (Windows, macOS) too.

- A value is placed on an axis whose label names it, outside the unit in
  brackets at the label's end: the designator (`C15`), the Python name it
  was assigned to (`C` in `C = component("C15").value`) or the parameter
  (`ESR`). The unit in brackets scales it (`(µF)`, `(mΩ)`, `(kHz)`) and
  must be the value's unit; a label with no unit counts in the unit itself.
- The axis is read back from the Matplotlib SVG: its tick values and
  label are the comments Matplotlib writes before each text's glyphs.
  Linear and log axes are read; an axis whose ticks do not sit on one line,
  that has an offset (`1e−5`), or a figure drawn another way, is not.
- Both values must fall inside the plot area. A value with no such axis,
  one past the axis, or one that is not a quantity any more shows only the
  out-of-date note.
- Only the tab's preview draws it (`PageCells::with_change_previews`); the
  PDF export prints the figure as the cell drew it. Running the cell
  replaces the figure and the preview goes.

## What is not built yet

- File and network confinement of the worker at the OS level on macOS (a
  Seatbelt profile), and with it cells there (#3215); cells on Windows,
  once the escape tests run against the AppContainer on a Windows runner
  (a CI job with a Windows test runtime running the two steps in "Testing
  the sandbox") and pass; a desktop of the worker's own on Windows (the
  job's UI limits stand in); a memory cap macOS holds
  a process to; a disk quota on Windows.
- A cgroup v2 `memory.max` and `pids.max` for the worker (they would need
  a systemd user scope and the session bus the worker's clean environment
  does not have); with `memfd_create` refused, memory past the
  address-space cap is page cache of files under the caps above, which the
  kernel can drop. In place of `pids.max`: a cell's threads are capped at
  64 by the hook (soft) and, for native code past it, by `RLIMIT_NPROC`.
  Before Landlock closes `/proc` the worker counts the person's tasks
  (every thread of every process of the real uid) and sets its soft and
  hard limit to that count + 64 + 192, never above the soft limit the app
  runs under (a worker past it would make the app's own thread starts
  fail); the kernel checks the person's
  total at each of the worker's thread starts, so the worker adds at most
  256 tasks however small its threads' stacks (a few MiB of kernel
  memory), and the app and the person's other programs are not limited.
  The 192 is room for what the person's other programs start between the
  count and the cell's threads (the app's own threads, a desktop's
  churn): a session that starts more than that meanwhile leaves the cell
  fewer threads (its thread start fails), never more. In a container with
  a PID namespace but no user namespace of its own (Docker `--user 1000`),
  `/proc` shows only the container's tasks while the kernel counts every
  task of the uid on the host, so the count would be too low: the worker
  sees that (its PID namespace is not the first and its user namespace
  is) and runs no cell there, and the page says why. Files a cell holds
  open after removing them (`tempfile.TemporaryFile`)
  are not seen by the sweep: at most 64 open files of 256 MiB each, for the
  cell's run only.
- The quarantine holds at most 1 GiB in all; past it a new Signex document
  stays where it is and is named.
- The published runtime: this build's pin table is empty until the release
  that publishes the download fills it, so Install Python runtime… says no
  runtime is published yet, and the download-and-install path has no test
  yet. There is no builder of the shipped runtime in this repository yet,
  so it cannot be said to share the test runtime's pinning; the CI test
  runtime installs only the hash-pinned wheels of
  `scripts/test_python_runtime.lock` and fails without it.

## Decided by Caner (2026-11-28)

The four calls the security reviews left open:

- **The cell write root.** Cells write only under `notebook/cell-output/`
  and `.signex/cells/`, held there by the hook, by Landlock and by the
  sweep; the notebook, its chapters, attachments and helper files are read
  only to cells ("Sandbox", "Security boundary"). Was: all of `notebook/`
  (Q64).
- **Landlock ABI.** ABI 3 (Linux 6.2) with the seccomp filters, as built:
  no Linux 6.12 (ABI 6) requirement. On ABI 6 Landlock also scopes signals;
  below it seccomp and the hook refuse every call that signals another
  process.
- **What a project folder's answer covers.** The cells, every `.py` file
  under `notebook/` and the cached results ("Asking before cells run").
- **`--allow run-cells`.** Its caller is the person ("Who can run cells").
