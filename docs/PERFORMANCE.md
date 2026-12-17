# Performance measurement

How to measure Signex's frame rate on a real machine. These are dev/QA
tools: they add no menu, button or setting, and a normal launch never runs
them.

Other benches, all run from `cargo test`:

- PCB render baseline and the GPU frame bench on a 10,000-track board:
  `docs/architecture/pcb-render-bench.md`.
- Schematic render bench: `docs/architecture/schematic-render-bench.md`.
- Router soak and bench: "Router soak and bench" at the end of this page.

## From the mouse to the screen (#3946)

The other benches time a frame. This one times the wait a person feels: from
a mouse event until the frame that shows it has been handed to the screen. It
has two forms, and both print one table to the terminal. The table names no
file, folder, project or person, so it can be pasted into an issue.

### Recording a person

Works on every system and moves nothing by itself:

```sh
SIGNEX_BENCH_RECORD=60 cargo run --release -p signex-app --features input-bench
```

On Windows, in PowerShell: `$env:SIGNEX_BENCH_RECORD = 60`, then the `cargo`
line. Open a project and use the mouse as usual. The recording starts three
seconds after the window opens, and the terminal says so. After 60 seconds it
prints the table, and the app runs on. It keeps times and kinds of events only:
no keys, no text, no positions.

The time starts when the event arrives in the window. How long the event
waited in the system's queue before that isn't in it.

### Playing a script

Linux (X11) and Windows. It moves the real pointer, so it is only in a build
with the `input-bench` feature; a release build has none of it and refuses the
variables. Leave the mouse alone for about a minute:

```sh
cargo build --release -p signex-app --features input-bench
SIGNEX_BENCH_INPUT=sample target/release/signex
```

| Variable | Meaning | Default |
| --- | --- | --- |
| `SIGNEX_BENCH_INPUT` | `sample` for the sheet that comes with the app, or a `.snxsch`, `.snxpcb`, `.snxfpt`, `.snxsym` or `.snxlib` file. A library is copied with its folder. | unset: off |
| `SIGNEX_BENCH_VIEW` | `3d`: a board is measured in its 3D view, with a left drag that turns it. | unset: flat |
| `SIGNEX_BENCH_SELECTED` | `1`: the moves over the window run with the part selected, so the Properties panel shows it. | unset: nothing selected |
| `SIGNEX_BENCH_ALSO` | A second document, opened before the first: the two tabs are switched between. | unset: one document |
| `SIGNEX_BENCH_EDGE_PAN` | `off`: the canvas does not pan at its edge (the preference, set in the bench's own settings). | unset: on, as for a new user |
| `SIGNEX_BENCH_RECORD` | Seconds to record a person, 1 to 3600. Goes before the script. | unset: off |
| `SIGNEX_BENCH_OUT` | A file for the table, with every single time in a `.csv` beside it. | the terminal only |

- In the footprint and symbol editors, the library and the 3D view the app tells
  the bench no place and no zoom, so its checks compare the picture of the
  canvas there, and a click on the canvas is measured in place of a selection.
  The library has no zoom, so it has no wheel row. A copy of the stock library
  that comes with the app does not open (the app uses its own); point it at
  another library.
- It works on a copy in a temporary folder, with settings of its own in there,
  and the folder goes at the end. Your settings, recent files and documents are
  neither read nor changed.
- It points at its own window only. It stops, lets go of the button and quits
  when that window is no longer in front (on X11 it has lost the focus or,
  without a window manager, the pointer) or somebody moves the mouse.
- The time starts when the event is sent, so a wait in the system's queue is
  in it.
- After the script the app switches its theme ten times by itself, and the
  row `theme switch (by the app)` times each switch from its handling to its
  first frame. No input is sent for it.

### Every scenario at once on Windows

`scripts/input_bench.ps1` runs them all: the sheet and the board, each also
with a part selected, a larger board, the sheet and the board in two tabs, the
sheet with the edge pan off, a footprint, a symbol, a library and the board in
3D.
From the repository root in PowerShell:

```powershell
.\scripts\input_bench.ps1 -Board <board.snxpcb> -LargeBoard <larger.snxpcb>
```

- The script names no board of its own: the board scenarios run on the
  `-Board` given, the larger board's on `-LargeBoard`, and each is left out
  without its board.

- It builds a release `signex.exe` with the bench into `target\input-bench`,
  so a `signex.exe` of yours is left as it is. The first run is a full release
  build into that fresh folder: several GB and some minutes. It writes each table and its
  CSV into a new
  `input-bench-<date>` folder, with `summary.txt` holding all the tables.
- Close other programs and plug the laptop in first. Then do not touch the
  mouse or the keyboard until it says it is done, about 12 minutes: the bench
  moves the real mouse, and a move of yours stops the scenario that runs.
- A scenario without a table is named at the end; its `.log` says why.

### What it checks first

Before it measures, the script does each of its actions once and looks whether
it did something: X/Y changed, the part is selected, the zoom changed, and the
button, the menu, the panel and the dragged part look different. After each
one it has the app draw everything anew and compares the screen with what was
there before: both have to be the same, pixel by pixel. If one of these fails,
the run stops with the reason and gives no table.

With `SIGNEX_BENCH_OUT=run.txt` each action leaves a picture of the window
beside the table (`run.01-move-on-the-canvas.png`, ...). When the screen was
out of date, the picture drawn anew is there too (`....anew.png`).

The settings are those of a second day: the card of the first start is closed.

### Reading the table

- **n** and **no change:** how many events a frame followed, and how many
  changed nothing on the screen.
- **median, p95, longest:** milliseconds until the first frame that has the
  event. **over 33 ms:** how many took longer than two frames at 60 Hz.
- **at rest:** until the last frame the event caused.
- **views, layouts, draws each:** how often the widgets were built, laid out
  and drawn per event. These don't depend on the computer. An event that
  changes nothing should cause none.
- **update … present:** milliseconds of work in each part until that first
  frame. Work on a frame that was already under way counts too, so a move that
  comes while one is being made has two frames in it. `present` is the
  graphics, and is left out when no graphics processor is named.
- The head names the build, the system, the drawing path of the document
  (`gpu-mount` or `canvas`) and the graphics adapter.

A debug build is many times slower than a release build.

## Pan/zoom bench in the real app (#2472)

The PCB plan's exit criterion is 60 fps pan and zoom on the 10,000-track
board. The `cargo test` benches time frames offscreen; this mode times them in
the shipped binary, in its own window, through the real present path.

### Switches

Environment variables, read once at launch:

| Variable | Meaning | Default |
|---|---|---|
| `SIGNEX_BENCH_PAN_ZOOM` | The `.snxpcb` to open. Setting it turns the bench on. | unset: off |
| `SIGNEX_BENCH_OUT` | Where the per-frame CSV goes. | `<board>.pan-zoom.csv` beside the board |
| `SIGNEX_BENCH_SECONDS` | How long the timed run lasts, whole seconds above 0. | `20` |

A missing board file or a bad duration stops the launch with exit code 2 and
a line on stderr. When `SIGNEX_BENCH_PAN_ZOOM` is unset nothing below runs:
no subscription, no state, the launch is the normal one.

### What it does

1. Opens the board through the normal open flow (command-line documents
   are ignored).
2. Waits until the board is the active document and its view is laid out,
   fits the board to the view, then lets 60 untimed frames pass so the first
   upload and tessellation are not counted. If the board has not opened after
   120 s it gives up and writes a `FAILED` summary.
3. Runs a fixed script, one step per frame: zoom in 40 frames (x1.04 each),
   pan right two view widths (240 frames), down one view height (120), back
   left, back up, zoom out 40 frames. The cycle is 800 frames and ends where
   it started; it repeats until the time is up. Pans are fractions of the
   view, so the script does the same at any window size. Each step moves the
   board camera the way a right-button drag or a pinch does and then sends the
   same `ViewMoved` event the canvas sends.
4. Writes the CSV and the summary, prints the summary line on stdout and
   quits through the normal quit path.

The script and the maths are in `crates/signex-app/src/pan_zoom_bench/`; the
app side is `crates/signex-app/src/app/handlers/pan_zoom_bench.rs`. Headless
tests in `pan_zoom_bench/tests.rs` pin the script, the state machine and the
summary maths.

### What a frame time is

Each frame's start comes from iced's frame clock (the `RedrawRequested`
instant of the main window), and a frame's time is the gap to the frame
before. The clock is snapped to the display's refresh period and presenting
waits for vsync, so frame times are whole multiples of the refresh period:
16.67 ms on a 60 Hz panel, 8.33 ms on a 120 Hz one. A frame time of two
periods is a dropped frame. fps can therefore not exceed the refresh rate.

### Output

The CSV, one row per timed frame:

```text
frame,t_ms,frame_ms,action
0,16.667,16.667,zoom_in
```

`t_ms` is the frame's start from the start of the timed run, `frame_ms` the
gap to the frame before, `action` the script step the frame shows
(`zoom_in`, `pan_right`, `pan_down`, `pan_left`, `pan_up`, `zoom_out`).

The summary line, printed and saved as `<csv name>.summary.txt`:

```text
PAN-ZOOM-BENCH frames=1199 seconds=20.00 p50_ms=16.67 p95_ms=16.67 p99_ms=16.68 max_ms=33.34 fps=60.0 budget_60fps=ok mount=cpu msaa=x4 view=1544x861 adapter="AMD Radeon 880M (Vulkan)"
```

- Percentiles are nearest-rank over the frame times; `fps` is frames over
  the time they took.
- `budget_60fps` is `ok` when p95 is at most 16.67 ms.
- `mount` is the board mount Preferences selects (`cpu`: GPU render off,
  the default; `gpu`: on), or `cpu` where Signex draws with its software
  renderer. `msaa` is the anti-aliasing preference. Change
  either in Preferences, quit, and run again to measure the other.
- `view` is the board view's size in logical pixels.
- `adapter` is the `GPU-ADAPTER-SELECTED` diagnostic: adapter name and
  backend.

### The 10,000-track board

The board is generated, not committed (about 1.3 MB). The generator is
`crates/signex-renderer/tests/integration/pcb_10k_track_fixture.rs`; write
it out with:

```text
SIGNEX_PCB_BENCH_OUT=/path/pcb-10k.snxpcb cargo test -p signex-renderer --test integration pcb_10k_write_snxpcb -- --ignored --nocapture
```

What the board holds: `docs/architecture/pcb-render-bench.md`, "The board".

### Reproduce on Windows

1. Build or download a release build of `signex.exe` (a debug build is far
   too slow to measure).
2. Put `pcb-10k.snxpcb` next to it.
3. In PowerShell, from that folder:

   ```powershell
   $env:SIGNEX_BENCH_PAN_ZOOM = "$PWD\pcb-10k.snxpcb"
   $env:SIGNEX_BENCH_OUT = "$PWD\pan-zoom.csv"
   $env:SIGNEX_BENCH_SECONDS = "20"
   Start-Process -FilePath .\signex.exe -Wait -NoNewWindow
   Get-Content .\pan-zoom.summary.txt
   Remove-Item Env:SIGNEX_BENCH_PAN_ZOOM, Env:SIGNEX_BENCH_OUT, Env:SIGNEX_BENCH_SECONDS
   ```

4. Do not touch the window while it runs; a resize or a move changes what
   is measured. Plug the laptop in, since battery power lowers GPU clocks.

On Linux or macOS: `SIGNEX_BENCH_PAN_ZOOM=pcb-10k.snxpcb ./signex`.

The bench uses the person's normal settings folder: opening the board adds
it to the recent files, as File > Open would.

## Router soak and bench (#2482, #2483)

The router's quality bar, from the PCB Routing exit criteria in
`docs/ROADMAP.md`: on every routing corpus board, 10,000 random routing and
editing actions with no panic, stuck history or corrupted board; shoves that
converge within 8 rounds on at least 95% of actions; a median action latency
of at most 16 ms and a 95th percentile of at most 33 ms on the median board.
What the soak and the bench do: `docs/PCB_TOOLS.md`, "Router soak and bench".
The code is `crates/signex-engine/tests/routing/`.

### Runs

| Run | Where | What is asserted |
|---|---|---|
| `soak_short`, `bench_short`, `a_soak_seed_replays_exactly` | every `cargo test`, the fixed boards | the soak invariants, the file round trip, the DRC delta, shove convergence |
| `every_action_kind_runs_on_the_synthetic_board` and the stress report tests (`stress_tests.rs`) | every `cargo test` | every soak action kind lands with the invariants held; the connectivity and short checks; the report's fields |
| `soak_long` (ignored) | the weekly `routing-soak` workflow, every board | the soak invariants on 10,000 actions, the sampled DRC delta and round trip |
| `bench_thresholds` (ignored) | the weekly `routing-soak` workflow, every board | the DRC delta and shove convergence; latency only with `SIGNEX_ROUTING_ASSERT_LATENCY=1` |

Latency is asserted only in the scheduled job, which runs the bench alone on
the runner with one test thread. On a shared or debug machine the timings
are too noisy to fail on, so there the bench measures and reports them only.
The workflow is not a required check and never runs on a PR or a push.

Run the long versions locally in release:

```text
cargo test --release -p signex-engine --test routing -- --ignored --nocapture --test-threads 1
```

### Switches

| Variable | Meaning | Default |
|---|---|---|
| `SIGNEX_SOAK_SEED` | Seed of the soak and bench, decimal or `0x` hex. | `0x2482`; the workflow uses the run number |
| `SIGNEX_SOAK_ACTIONS` | Actions per board in `soak_long`. | `10000` |
| `SIGNEX_SOAK_BOARD` | One board by name, searched in every board. | unset: every board |
| `SIGNEX_SOAK_DRC_EVERY` | `soak_long` checks the DRC delta of every n-th route; `0` never. | `25` |
| `SIGNEX_SOAK_ROUND_TRIP_EVERY` | `soak_long` checks the file round trip every n actions and after the last; `0` after the last only. | `1000` |
| `SIGNEX_SOAK_JOBS` | Boards `soak_long` soaks side by side. | the machine's cores |
| `SIGNEX_BENCH_ACTIONS` | Route actions per board in `bench_thresholds`. | `300` |
| `SIGNEX_ROUTING_ASSERT_LATENCY` | `1` fails `bench_thresholds` on the latency thresholds. | unset: reported only |
| `SIGNEX_ROUTING_REPORT` | File the report lines are appended to. | unset: printed only |
| `SIGNEX_ROUTING_REPORT_JSON` | File the soak's JSON stress report is written to (#2967), replaced by each soak test. | unset: not written |
| `SIGNEX_REQUIRE_ROUTING_CORPUS` | `1` fails a run that finds a board left as a Git LFS pointer, or no boards. | unset: such a board is skipped |

An empty variable counts as unset. Every empty dispatch input reaches the tests
as an empty variable.

### Output

One line per board, printed and appended to `SIGNEX_ROUTING_REPORT`. The
scheduled job shows them in the run summary and uploads them, with the full
logs, as the artifact `routing-report-<run number>`.

```text
ROUTING-SOAK board=odrive-v3 seed=0x2a actions=10000 result=ok landed=2210 refused=771 edits=2381 undos=1290 redos=601 drc_checks=88 round_trips=10 seconds=412.7
ROUTING-BENCH board=odrive-v3 seed=0x2a actions=300 copper=4120 legs_landed=211 legs_refused=89 shoves=151 converged_pct=97.4 rounds_limit=8 cleared=96 max_rounds=11 p50_ms=6.12 p95_ms=21.40 latency_budget=ok breaks=0
ROUTING-BENCH-MEDIAN board=odrive-v3 p50_ms=6.12 p95_ms=21.40 latency_budget=ok latency_asserted=yes
```

The numbers above show the format only. They are not measurements.

- `ROUTING-SOAK`: `result` is `ok` or `FAILED`. A failed line has
  `at_action` and `action` in place of the counts and is followed by the
  failure and the command that replays it. `landed` and `refused` count
  route actions, and `edits` counts moves, drags, via placements and
  deletes. `drc_checks` and
  `round_trips` count the costlier checks that ran. A `round_trips` of 0 means
  the board did not round-trip as loaded, so the soak could not check it.
  `seconds` is the board's wall time.
- `ROUTING-BENCH`: `legs_landed` and `legs_refused` count the routed legs.
  `shoves` counts the shove actions that tried a push, and `converged_pct` is
  the share of them that settled within `rounds_limit` rounds. `cleared`
  counts the shoves that cleared the way, and `max_rounds` is the most rounds
  any shove took. `p50_ms` and `p95_ms` are nearest-rank percentiles of the
  click-to-landed-step time per leg. `latency_budget` is `ok` when the median
  is at most 16 ms and p95 is at most 33 ms. It is reported for every board,
  but asserted only on the median board. `breaks` counts routes whose DRC
  delta was off the route's own copper, or that the router itself refused to
  land.
- `ROUTING-BENCH-MEDIAN`: the median board by copper count, which the
  latency thresholds apply to. `latency_asserted` says whether this run
  failed on them.

### Stress report (#2967)

After the `ROUTING-SOAK` lines, every soak test prints a summary table, one
row per board, also appended to `SIGNEX_ROUTING_REPORT`:

```text
| board | result | actions run | landed | shoves | within 8 rounds % | p50 ms | p95 ms | p99 ms | failed at |
|---|---|---|---|---|---|---|---|---|---|
| odrive-v3 | ok | 10000 | 2210 | 1380 | 97.4 | 3.12 | 18.40 | 41.07 | - |
| watchy | FAILED | 4812 | 1033 | 640 | 98.1 | 1.90 | 9.75 | 22.31 | 4811 (DragTrack) |
```

The latency here is the soak's: the time of every action that changed the
board (a route or shove from click to landed step, an edit from picking the
item to the landed step, an undo, a redo), the checks not counted. The
latency thresholds are the bench's (`bench_thresholds`), on its own run.

With `SIGNEX_ROUTING_REPORT_JSON` set, the same run is written there as one
JSON document (numbers again only show the format):

```json
{
  "format": "signex-routing-stress",
  "version": 1,
  "seed": "0x2a",
  "actions": 10000,
  "failed": 0,
  "boards": [
    {
      "board": "odrive-v3",
      "result": "ok",
      "actions": 10000,
      "actions_run": 10000,
      "seconds": 412.7,
      "counts": {
        "landed": 2210, "refused": 771, "edits": 2381, "drags": 590,
        "vias_placed": 480, "vias_moved": 410, "undos": 1290, "redos": 601,
        "drc_checks": 88, "round_trips": 10, "link_checks": 8120
      },
      "shove": {
        "tries": 1380,
        "rounds_limit": 8,
        "rounds_histogram": [702, 311, 160, 80, 41, 22, 12, 9, 7, 36],
        "converged_pct": 97.4
      },
      "latency_ms": {"samples": 7950, "p50": 3.12, "p95": 18.4, "p99": 41.07},
      "latency_ms_by_action": {
        "Route": {"samples": 1700, "p50": 5.2, "p95": 21.0, "p99": 44.9}
      },
      "failure": null
    }
  ]
}
```

- `rounds_histogram` has `rounds_limit + 2` entries: the shoves that
  converged in 0, 1, ... `rounds_limit` rounds, then, last, the ones that
  did not (past the limit, or never settled).
- `latency_ms_by_action` has one entry per action kind that ran: `Route`,
  `Shove`, `MoveTrack`, `DragTrack`, `PlaceVia`, `MoveVia`,
  `MoveFootprint`, `Delete`, `Undo`, `Redo`. Percentiles are nearest rank,
  in milliseconds to the microsecond.
- `failure` is `null`, or the action `index`, the `action`, the `message`
  and the `replay` command line, which runs the same board, seed and
  actions again and fails at the same action.
- `link_checks` counts the actions after which the untouched nets' links
  were compared (`docs/PCB_TOOLS.md`, "Router soak and bench").

A reader checks `format` and `version`; a change to the document's shape
raises the version.

### Release check

Before a release, run the full stress run on every board and attach its
report to the release-prep PR:

```text
git lfs pull
bash scripts/routing_stress.sh --out target/routing-stress
```

It builds the routing tests in release, runs `soak_long` (10,000 actions per
board, seed `0x2482` unless `--seed` gives one) and then `bench_thresholds`
alone with the latency thresholds asserted. It writes `routing-stress.json`,
`routing-report.txt` (the report lines and the table), `soak.log` and
`bench.log` to the output directory, and exits non-zero when a board failed
or a threshold was missed. Attach `routing-stress.json` and
`routing-report.txt` to the PR. `--board`, `--seed` and `--actions` replay
one failure; `--no-bench` skips the bench. Per PR, the cheap mode is
`soak_short`: 150 actions with the fixed seed `0x2482` on the fixed
boards, with every `cargo test`.

## Hostile-operand walk timings (#3534, #3546)

`test_adapter::hostile_tests::every_id_survives_junk_in_each_operand` gives
each call under test 5 s (`DELIVER_LIMIT`) and the fixture's setup the
adapter's 30 s. A Windows run once failed in setup; whether that was a
runner stall or a real slow open is not settled. The walk prints every step
that takes 1 s or more:

- `SLOW setup open_document` / `SLOW setup open_from_tree` /
  `SLOW setup save_board_reuse_block`: one fixture open or the reuse
  fixture's block save, its handler and its delivery together.
- `SLOW handler <id>`: the synchronous part of a call. It runs before the
  5 s limit starts, so it is never counted as a hang.
- `SLOW delivery <id>`: the background work of a call, under the 5 s limit.

Every run also ends with one `hostile slowest <step> <what>: <time>` line
per step (`setup`, `handler`, `delivery`), whatever the times were. A run
with no `SLOW` line still shows its margin: the slowest setup step against
5 s says whether setup alone could have tripped the old shared limit, and
the slowest delivery against 5 s says how close the calls under test come
to a hang.

What the limit covers: one `TaskDriver::settle`, wall clock. The `update`
calls it feeds messages through run on the test thread between task polls
and cannot be interrupted, so a slow `update` uses up the limit and the next
poll that waits fails. Each fixture builds a new multi-thread tokio runtime;
document reads go through `spawn_blocking`, so a new fixture's first read
also starts a blocking-pool thread.

To settle it on Windows, run the walk alone with its output:

```text
cargo test -p signex-app --lib test_adapter::hostile_tests::every_id_survives_junk_in_each_operand -- --exact --nocapture
```

Read the result this way:

- No `SLOW` lines, the walk passes, and every `hostile slowest` line is
  well under 1 s: the earlier failure was a stall outside this test's
  control.
- `SLOW setup` lines spread across the run: opens are slow on that machine,
  a real slowdown that the 30 s setup limit hides. Look into the open path
  (file reads, scanning of new temp files) before raising any limit.
- One cluster of `SLOW` lines of any kind at the same moment: a machine
  stall. A cluster that reaches a call under test is the flake the issue
  describes, with the 5 s limit unchanged.
- `SLOW delivery` for the same ids on every run: that call is slow on that
  machine, and a hang waiting to happen.
