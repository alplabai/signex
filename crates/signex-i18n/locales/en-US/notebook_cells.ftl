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
notebook-cells-not-published = No Python runtime is published for this build of Signex yet.
notebook-cells-runtime-problem = The Python runtime cannot be used: { $why }
# Windows and macOS until the OS confinement there lands (#3215).
notebook-cells-no-confinement = OS confinement for cells is not available on this platform yet, so cells do not run here and show their last results greyed.

## Why an export off the window printed the cached results
notebook-cells-export-no-confinement = Python cells were not run: OS confinement for cells is not available on this platform yet. The PDF prints their cached results.
notebook-cells-export-no-capability = Python cells were not run: this run does not hold the run-cells capability. The PDF prints their cached results.
notebook-cells-export-not-allowed = Python cells were not run: no answer is kept that allows these cells in this project folder (run them once in Signex and allow them). The PDF prints their cached results.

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
