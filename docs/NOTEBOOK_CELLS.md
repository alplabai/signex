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
and Stop while cells run (DECISIONS 2026-11-27, Q69). Shift+Enter runs the
cell under the cursor, Ctrl+Shift+Enter runs all and Esc stops, only while
the tab has focus; the editor types no line break for Shift+Enter (Q68).
The status bar adds the runtime and the counts: "Python 3.12 runtime ready ·
3 cells · 1 ran, 2 cached", with out of date, blocked, failed and not run
when there are any. The preview prints each cell's cached result and the
last run's states; compiling never runs a cell. The catalog command
`run_notebook_cells {document, cell?, stop?}` runs one cell by its label,
all of them, or stops the run.

## Sandbox

Cells read files inside their project and the runtime's own library, and
write only under `notebook/` and `.signex/cells/`, never a Signex document
(a file whose extension starts with `snx`, in any case, with trailing dots
and spaces and an NTFS stream name taken off as Windows does) (Q64). They
cannot start programs (`subprocess`, `os.system`, `os.exec*`, `os.fork`,
...), open network connections or look up hosts, load native code
(`ctypes`, `cffi`, an extension module from outside the runtime folder, the
C-API test modules, the sub-interpreter modules) (Q65), or open, list,
change or remove files outside the project folder. A refused attempt raises
a `PermissionError` with one plain sentence; only that cell fails and the
rest of the page compiles.

The worker reports each attempt as a Python audit event; the crate decides
(`SandboxPolicy::check_event`, `classify`, `rules_on`, `path_positions`),
and is the only place that does. Paths are compared by their folder names
after `.` and `..` are applied, `\` is read as `/`, the verbatim forms
(`\\?\C:\`, `\\?\UNC\server\share`) are read as their plain form and a
drive letter is compared in lower case; a relative path is taken from the
project folder. The worker hands over every path argument absolute and with
its links resolved. Both paths of `os.rename`, `os.link`, `os.symlink` and
the `shutil` copies are checked, and `os.open` flags that write count as a
write.

## Security boundary

A notebook is a project file people share, so a cell is code from whoever
sent the project. The boundary is three pieces and nothing else:
`signex_notebook::cell::sandbox` (the rules), `signex-cell-runtime` (the
worker process, its limits and the runtime install) and
`crates/signex-cell-worker` (the hook inside the worker). Each layer is
meant to hold on its own:

1. **A process per cell (Q60).** The app never loads Python. Each cell runs
   in a fresh worker started with an empty environment (no `PYTHONPATH`,
   `PYTHONHOME` or user site), the project as its working folder, and an
   isolated interpreter (`sys.flags.isolated`). A crash, a hang or a cell
   that reads memory reaches only the worker. On timeout or Esc the worker
   is killed, native code included.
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
   argument is a path outside the project, so it is refused.
3. **The OS.** On Linux and macOS the worker has its own process group,
   killed whole, no second process or thread (`RLIMIT_NPROC` 0), a CPU-time
   cap one second past its time limit, an address-space cap of 1 GiB and no
   core file; on Linux it dies with the app. Once the libraries are loaded
   and before the cell runs, Linux adds Landlock (read the project, the
   runtime and the system library folders; write the two cell folders) and
   a seccomp filter (no `execve`, no socket, no `connect`). On Windows the
   worker is in a Job object: one process, a 1 GiB memory cap, killed with
   the job.

What is known not to be covered: macOS does not hold a process to the
address-space cap, and neither macOS nor Windows confines the worker's files
and network at the OS level (the hook alone stands there); see "What is not
built yet". Inside the boundary a cell can change what it reports about
itself (its printed text, figures and the values it read) and the files it
may write under `notebook/` and `.signex/cells/` (an attachment there
included), never a Signex document or what the app holds. Each escape route
is a test against the real runtime: "Testing the sandbox".

## Limits

10 s per cell and 120 s per Run all or export, 1 GiB of memory, 1 MB of
printed text, 20 figures of at most 5 MB of SVG each (Q63). The two time
limits are the person's to change in Preferences ▸ Notebook ▸ Python cells;
a cell's never passes its run's. A cell past a limit fails with
`TimeoutError`, `MemoryError` or `OutputLimitError`, its text cut and its
extra figures left out; a stopped or timed-out run keeps the last result.

## Who can run cells

The person (Run cell, Run all, the PDF export) and `signex-cli notebook
export-pdf` run cells (Q66). An agent runs them only when Preferences ▸
Notebook ▸ Agents may run cells is on, which it is not by default: without
it the agent's export prints the cached results and `run_notebook_cells` is
refused. A CLI run of `run_notebook_cells` needs the `run-cells`
capability, which no run holds unless it names it.

## Asking before cells run

A notebook that is not inside the project folder asks in a banner on the
tab: "This notebook is outside the project. Run its cells?" with Allow once,
Always for this notebook and Don't run. Every project folder also asks once,
on its first run, since a project someone sent is inside its own folder
(Q67). Allow once and Don't run last for the session; Always for this
notebook and Run cells in this project are kept per path with the person's
preferences, never in a project (`TrustAnswers`), and Preferences ▸
Notebook ▸ Ask again before cells run forgets them. Nothing runs before the
answer; the page shows the cells waiting for permission, or not allowed.

## The slim install

A copy of Signex without the Python runtime runs no cell. Each cell shows
its last cached result greyed, with "Python is not installed" and the
date of that result, and the page still compiles. The tab and Preferences ▸
Notebook offer Install Python runtime….

## The runtime download

The runtime is a separate download, installed per person in their own data
folder (`python-runtime/` under the platform's local data folder), so the
normal installer stays slim (Q61). This build pins one download per
platform by SHA-256 and checks its Ed25519 signature
(`signex_cell_runtime::RuntimePin`); it is unpacked beside the old runtime,
refused if an entry would land outside its folder or is a link, checked file
by file against its manifest (`signex-runtime.json`, every file with its
SHA-256, and no file the manifest does not name), made read-only, and only
then swapped in. The worker's own checksum is checked each time the runtime
is opened. It holds CPython 3.12, the standard library, NumPy, Matplotlib
(SVG output) and pint (Q62), and the worker built against that CPython.

## Testing the sandbox

`crates/signex-cell-runtime/tests/escapes.rs` tries each escape route
against the real runtime: `subprocess.run`, `os.system`, `os.exec*`,
`os.fork` and `posix_spawn`, a process started past the hook, a socket
connect, a host lookup, a `urllib` fetch, opening outside the project by an
absolute path, by `..` and through a link, the Windows drive, UNC and
verbatim forms, listing, removing and renaming outside, writing a Signex
document and outside the cell folders, writing into the runtime folder,
`ctypes` and `cffi`, a native module from the project, the isolated
interpreter, an endless loop and a long NumPy call at the time limit, a
large allocation at the memory cap, and the text and figure caps, plus the
issue's "done when": a cell that reads a part value and computes. Point
`SIGNEX_TEST_PYTHON_RUNTIME` at the data folder that holds `python-runtime/`
to run them; without it each test says it skipped and passes, so they run
in the job that builds the runtime download. The rules themselves are pinned
without a runtime in `signex-notebook` `tests_cells_sandbox`.

## In print

The Python source is hidden in print: the page shows the result only. An
export option prints the source above each result (`PageCells::print_source`,
for the Export PDF dialog of mockup row 202).

## What is not built yet

- The dashed preview of the new value on an out-of-date plot (Q70: a
  follow-up issue).
- File and network confinement of the worker at the OS level on macOS and
  Windows (a sandbox profile, an AppContainer), and a memory cap macOS
  holds a process to.
- The published runtime: this build's pin table is empty until the release
  that publishes the download fills it, so Install Python runtime… says no
  runtime is published yet.
