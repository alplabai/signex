# Design Notebook Python cells (mockup row 200): the tab's Run cell, Run all and
# Stop, the status-bar line, the questions asked before cells run, the
# slim-install notice and Install Python runtime…, and the run command's answers.

## Toolbar
notebook-cells-run-cell = Run cell
notebook-cells-run-cell-tip = Run the Python cell under the cursor (Shift+Enter)
notebook-cells-run-all = Run all
notebook-cells-run-all-tip = Run every cell with no result or an out-of-date one (Ctrl+Shift+Enter)
notebook-cells-stop = Stop
notebook-cells-stop-tip = Stop the running cell (Esc)

## Status bar
notebook-cells-status-ready = { $version } runtime ready
notebook-cells-status-missing = Python not installed
notebook-cells-status-no-confinement = Cells off on this platform
notebook-cells-status-checking = Checking the Python runtime…
notebook-cells-status-counts = { $cells ->
    [one] 1 cell
   *[other] { $cells } cells
} · { $ran } ran, { $cached } cached
notebook-cells-status-out-of-date = { $count } out of date
notebook-cells-status-blocked = { $count } blocked
notebook-cells-status-failed = { $count } failed
notebook-cells-status-not-run = { $count } not run
notebook-cells-status-running = Running cells…
# The notebook status bar with the cells line after it.
notebook-cells-footer = { $status } · { $cells }

## Asking before cells run
notebook-cells-trust-notebook = This notebook is outside the project. Run its cells?
notebook-cells-trust-allow-once = Allow once
notebook-cells-trust-always = Always for this notebook
notebook-cells-trust-dont-run = Don't run
notebook-cells-trust-project = This project's notebook has Python cells, which run code that came with the project. Run them?
notebook-cells-trust-project-allow = Run cells in this project

## The slim install
notebook-cells-not-installed = Python is not installed, so cells show their last results greyed.
notebook-cells-install = Install Python runtime…
notebook-cells-install-size = Install Python runtime… ({ $size } MB)
notebook-cells-installing = Installing the Python runtime…
notebook-cells-install-failed = The Python runtime was not installed: { $why }
notebook-cells-not-published = No Python runtime is published for this build of { -brand-name } yet.
# Windows and macOS until the OS confinement there lands (#3215).
notebook-cells-no-confinement = OS confinement for cells is not available on this platform yet, so cells do not run here and show their last results greyed.

## Why an export off the window printed the cached results
notebook-cells-export-no-confinement = Python cells were not run: OS confinement for cells is not available on this platform yet. The PDF prints their cached results.
notebook-cells-export-no-capability = Python cells were not run: this run does not hold the run-cells capability. The PDF prints their cached results.
notebook-cells-export-not-allowed = Python cells were not run: no answer is kept that allows these cells in this project folder (run them once in { -brand-name } and allow them). The PDF prints their cached results.
notebook-cells-export-not-saved = Python cells ran for this PDF only: their results were not saved in the project. Run them in { -brand-name } to save them.

## Why the runtime cannot be used
notebook-cells-problem-unreadable = The Python runtime's manifest could not be read: { $why }
notebook-cells-problem-other-format = The Python runtime was made for another { -brand-name } ({ $found }).
notebook-cells-problem-other-platform = The Python runtime is for { $found }, not this computer.
notebook-cells-problem-changed = The Python runtime changed since it was installed: { $file }. Install it again.

## What a worker says
notebook-cells-worker-linked-folder = { $path } is a link or not a folder, so cells do not run through it.
notebook-cells-worker-scratch-folder = The cells' folder could not be made: { $why }
notebook-cells-worker-did-not-start = The Python worker did not start: { $why }
notebook-cells-worker-not-confined = The Python worker could not be confined, so it did not run: { $why }
notebook-cells-worker-hand-off = The cell could not be handed to the worker: { $why }
notebook-cells-worker-not-watched = The Python worker could not be watched: { $why }
notebook-cells-worker-inside = The Python worker did not run the cell: { $why }
notebook-cells-worker-other-protocol = The Python worker speaks protocol { $found }; this { -brand-name } speaks { $expected }. Install the runtime again.
notebook-cells-worker-forged-reply = The reply did not come from the Python worker: the cell wrote it itself.
notebook-cells-worker-ended = The Python worker stopped ({ $status }) { $last }
notebook-cells-worker-crashed = The Python worker crashed (signal { $signal }).
# What the sweep after a run did, every part in one line. A Signex document
# that appeared in notebook/cell-output/ or .signex/cells/ while a cell ran is moved to
# .signex/quarantine/, never deleted: the person may have made it.
notebook-cells-worker-moved-place = { $from } to { $to }
notebook-cells-worker-planted = { $moved ->
    [0] {""}
    [one] A { -brand-name } document appeared while the cell ran and was moved, not deleted: { $place }.
   *[other] { $moved } { -brand-name } documents appeared while the cell ran and were moved, not deleted: { $place } and { $more } more.
}{ $kept ->
    [0] {""}
   *[other] {" "}{ $kept } could not be moved and stay where they are: { $kept_paths }.
}{ $removed ->
    [0] {""}
   *[other] {" "}The cell made { $removed } links, FIFOs or devices, which cells may not make; removed: { $removed_paths }.
}{ $changed ->
    [0] {""}
   *[other] {" "}A cell changed { $changed } { -brand-name } documents: { $changed_paths }.
}{ $gone ->
    [0] {""}
   *[other] {" "}{ $gone } { -brand-name } documents are gone after the cell ran: { $gone_paths }.
}
notebook-cells-worker-too-many-entries = { $folder } holds more than { $limit } files for the cell folders to be checked, so cells do not run until it is cleared.
notebook-cells-worker-privileged = Cells do not run as root or with raised privileges: the limits would not hold the worker.
notebook-cells-worker-threads-left = The worker still had { $count } threads when it closed the sandbox, where it must have one; the cell did not run.
notebook-cells-worker-weak-landlock = This computer's Landlock does not hold the cell's files in full (it needs Linux 6.2 or later), so the cell did not run.
notebook-cells-worker-read-implies-exec = The worker was started with all readable memory executable (setarch -X, READ_IMPLIES_EXEC), which would let native code run data, so the cell did not run.
notebook-cells-worker-hidden-tasks = { -brand-name } runs in a container whose process list does not show all of your processes, so the worker could not cap the threads a cell starts; the cell did not run. Run { -brand-name } outside the container, or in one with its own user namespace.
notebook-cells-worker-hard-linked-file = { $path } is another name of a file elsewhere (a hard link), so a cell could write through it to that file. Remove it, then run the cells.
notebook-cells-worker-helpers-too-many = { $path } holds too many files for { -brand-name } to check before a cell runs, so the cell did not run.
notebook-cells-worker-helpers-too-large = { $path } holds Python files too large for { -brand-name } to check before a cell imports them, so the cell did not run.
notebook-cells-worker-helpers-unreadable = { $path } could not be read, so { -brand-name } could not check it before a cell runs and the cell did not run.
notebook-cells-worker-helpers-link = { $path } is a link that leads out of the project or nowhere, where a cell could import from, so the cell did not run.
notebook-cells-worker-helpers-bytecode = { $path } is compiled or packed Python (a .pyc, __pycache__, .zip, .whl or .egg), which may not be under notebook/: it could run in place of the source you can read. Move it out of notebook/ (or delete it, if a cell made it), then run the cells.
notebook-cells-worker-helpers-not-a-folder = { $path } is a file where the notebook folder belongs, so the cell did not run.
notebook-cells-worker-packed-file-written = This cell wrote { $path }, compiled or packed Python, which may not be under notebook/: no cell runs until it is gone. Delete it, or move it out of notebook/.
notebook-cells-worker-helpers-changed = The Python files under notebook/ changed after the cells were allowed (a cell or someone else wrote one), so this cell did not run. Run again to be asked.
notebook-cells-worker-folder-not-listed = { $path } could not be listed, so what the cell wrote there could not be checked, and the cell was stopped. Give the folder back its owner's read, write and enter rights, or remove it.
notebook-cells-worker-text-cut = The cell printed more than { $limit } bytes; the rest was cut.
notebook-cells-worker-figure-too-large = A figure was larger than { $limit } bytes and was left out.
notebook-cells-worker-too-many-figures = The cell drew more than { $limit } figures; the rest were left out.
notebook-cells-worker-memory-cap = The cell went past its memory limit of { $mib } MiB.
notebook-cells-worker-over-quota = A cell wrote more than { $mib } MiB under notebook/cell-output/ and .signex/cells/ and was stopped.

## What a run says
notebook-cells-no-cell-here = Put the cursor in a Python cell to run it.
notebook-cells-labelled = { $count ->
    [one] Labelled 1 cell ({ $labels }) so it can run.
   *[other] Labelled { $count } cells ({ $labels }) so they can run.
}
notebook-cells-results-not-saved = The cell results were not saved: { $why }
notebook-cells-run-failed = The cells did not run: { $why }

## Commands
notebook-cells-cmd-agents-off = Agents may not run notebook cells. A person can turn this on in Preferences ▸ Notebook.
notebook-cells-cmd-unknown-cell = No cell is labelled { $label }.
notebook-cells-cmd-busy = Cells are running in this notebook already.
