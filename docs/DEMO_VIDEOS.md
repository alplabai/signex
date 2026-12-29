# Demo videos (#2437)

The README, the docs and the website show short videos of Signex at work.
They are recorded by scripts, not by hand, so every release records them again
and they never go stale.

## Record

```bash
cargo build --release -p signex-app -p signex-cli
scripts/demo/record_all.sh
```

This records every story in `scripts/demo/stories/` into `docs/media/`, one
after another in one run with one release build: `<story>.mp4` and an 800
px, 10 fps `<story>.gif` for the README, the edited cut
`<story>-landscape.mp4` (see "Edit pass"), then the website hero loop
(`hero.mp4`, `hero.webm` when it is smaller, `hero-poster.webp`) and the
overview reel `signex-community.mp4` (see "Overview reel"). Before
recording, it runs each story's headless check (as `--check` does) and
records only the stories that pass; a story that fails the check, or its
recording, is named at the end and the run exits 1, and the others are
still recorded (`DEMO_STRICT=1` records nothing when a check fails). Commit the new files with the release; the raw captures it keeps
in `docs/media/.raw/` and the reel's clips in `docs/media/.edit/` are
ignored by git.

### Caner (2026-11-27)

| Decision | Where |
|---|---|
| The default output is Graphite Light, landscape 1280x720 only. The dark theme, the 4:5 phone cut and the GIF preview stay, behind `DEMO_THEME=graphite_dark`, `DEMO_PHONE=1` and `DEMO_GIF=1`. | `record_story.sh`, `edit_story.sh` |
| `record_all.sh` records every story in `stories/` with the same window fit check, in one run. | `record_all.sh`, `drive_story.py order` |
| More stories, for the Community surfaces the agent channel can drive today: panelization and assembly variants. Surfaces it cannot drive yet are listed under "Stories". | `stories/` |
| Shorter videos, about 20 to 30 s a story: dead time cut, long actions sped up 1.5 to 2 times, every caption at least 2 s on screen. | `edit_timeline.py` |
| One overview reel, "Signex Community": a title card, a clip around each story's highlight step with the story's title, an end card. | `reel.sh`, `reel.py` |

The recording is set by environment variables, which `record_all.sh` passes
to every story:

| Variable | Default | Sets |
|---|---|---|
| `DEMO_THEME` | `graphite_light` | the app's theme, `graphite_light` or `graphite_dark` (the ids the app stores; any other value stops the recording, since the app would read it as its default without a word), and the colours of the edit pass's cards |
| `DEMO_SIZE` | `1280x720` | the virtual screen |
| `DEMO_UI_SCALE` | `1.5` | the app's interface scale, 0.8 to 2.0; at 1.5 on a 1280x720 screen text and symbols stay readable on a phone |
| `DEMO_DOCKS` | `auto` | the side docks: `open`, `collapsed`, or `auto` (collapsed when the window is under 1200 logical px wide, see "Window size") |
| `DEMO_EDIT` | `1` | `0` skips the edit pass (and the reel) |
| `DEMO_PHONE` | `0` | `1` also writes the 1080x1350 phone cut, `<story>-phone.mp4` |
| `DEMO_GIF` | `0` | `1` also writes the edit pass's GIF preview, `<story>-preview.gif` |
| `DEMO_REEL` | `1` | `0` makes `record_all.sh` skip the overview reel |
| `DEMO_REEL_CLIP` | `6` | seconds of each story in the reel |
| `DEMO_PRECHECK` | `1` | `0` makes `record_all.sh` record without running each story's headless check first |
| `DEMO_STRICT` | `0` | `1` makes `record_all.sh` record nothing when a story fails its headless check |
| `DEMO_ONLY` | all | `record_all.sh` runs (or `--check`s) only these stories, comma separated, e.g. `DEMO_ONLY=block-diagram,design-notebook`; the reel still takes every story already edited in the output folder |
| `DEMO_RAW_DIR` | `<out>/.raw` | where the raw capture and its step log are kept |
| `DEMO_SKIP_FIT_CHECK` | `0` | `1` skips the window fit check and does not need `x11-utils` (a stopgap, see "Window size") |

One story, into a folder of its own (add `DEMO_THEME=graphite_dark` or
`DEMO_PHONE=1` for those cuts):

```bash
scripts/demo/record_story.sh scripts/demo/stories/schematic-capture.py /tmp/demo
```

`scripts/demo/record_all.sh --check` runs every story without a display, in a
headless `signex-cli` run, and stops each story at the first command that is
refused or fails; it says `ok` or names the stories that failed, and exits 1
if any did. It needs only Python 3 and `signex-cli` (`SIGNEX_CLI` names
another build, for example a debug one). Run it after changing a story or a
command a story uses. A headless run does not apply the agent allowlist and
has no window, so the check proves each step runs, not that an attached run
accepts it, and it skips the steps that only work in a window (`ctx.window`:
the window layout and the board's layer highlight). It also
checks the window size rule: the geometry a recording would write for
`DEMO_SIZE` and `DEMO_UI_SCALE` must fit the screen.

Recording needs, on Linux (Debian/Ubuntu packages):

| Package | For |
|---|---|
| `xvfb` | the virtual display the app draws on |
| `x11-utils` | `xwininfo`, which reads the app's window size for the size check |
| `ffmpeg`, built with libx264, libvpx, libwebp and libass (Debian's is) | the capture, the MP4 and GIF, the WebM hero and its poster, the burnt-in captions, the edit pass |
| `mesa-vulkan-drivers` | lavapipe, Mesa's software Vulkan driver, for wgpu |
| `python3-numpy` | `render.py`'s and the edit pass's frame comparison |
| `libxkbcommon-x11-0` (and `libvulkan1`, `libxcursor1`, `libxi6`, `libxrandr2`, usually present) | the libraries the app's X11 windowing loads at start; without `libxkbcommon-x11-0` the app stops before its window opens |

```bash
sudo apt install xvfb x11-utils ffmpeg mesa-vulkan-drivers python3-numpy libxkbcommon-x11-0
```

No GPU and no desktop are needed. `record_all.sh` and `record_story.sh`
check for these first (`check_tools.sh`) and stop, naming each one that is
missing, before anything starts. Only one recording runs at a time, and the
encodes run under `nice`.

## How a recording is made

`record_story.sh` records one story:

1. The story's set-up runs headless (`drive_story.py prepare`): it makes a new
   project or copies one from the repository into a temporary folder. The
   repository's files are never edited.
2. A virtual display (Xvfb, `DEMO_SIZE`) starts, then the release app,
   opening the story's project with a private configuration: agent
   connections on, `DEMO_THEME`, `DEMO_UI_SCALE`, the window filling the
   screen (see "Window size"), the Messages panel collapsed, its log at
   warnings (`SIGNEX_LOG=warn`; `DEMO_LOG` sets another level), since at
   info the libraries under the app log megabytes of window and D-Bus
   detail.
3. The window size check runs, then ffmpeg captures the display.
4. The story's steps run (`drive_story.py run`). Every action is a catalog
   command sent through the agent socket by one attached `signex-cli run`
   ([AGENT_SOCKET.md](AGENT_SOCKET.md), [CLI.md](CLI.md)); there is no other
   control channel. Each step has a caption and a hold so it can be read.
5. `render.py` cuts the app's start, speeds up any action that takes longer
   than two seconds, draws a pointer that moves to where each step changed
   the picture and a click ripple there, burns in the captions in Inter, and
   writes the MP4 and the GIF.
6. The raw capture and its step log are copied to `DEMO_RAW_DIR`, and the
   edit pass (`edit_story.sh`) cuts them into the landscape video (and the
   phone one with `DEMO_PHONE=1`).

The hero loop is the schematic story sped up to six seconds, faded into the
first seconds of the board story and back to the empty sheet, without
captions.

## Window size

The app keeps its window size in logical pixels and multiplies every logical
size by the interface scale, so a window recorded at the screen's size at a
scale of 1.25 comes out 1.25 times too large: the right dock, the window
controls and the status bar fall off the screen. The recording therefore
writes the screen size divided by `DEMO_UI_SCALE`, rounded down
(`demo_window.py geometry`): 1280x720 at 1.5 is an 853x480 window. It does
not ask for a maximized window instead, because maximizing is a request to a
window manager and the virtual display runs none.

Before the capture starts, `demo_window.py check` reads the app's window off
the display with `xwininfo`, waits until its size has settled (the app opens
at its default size and applies the saved geometry once it knows the
monitors), and stops the recording when the window is larger than the screen
or reaches past it. The agent socket has no query for the window's size, so
the check reads it from X.

`DEMO_SKIP_FIT_CHECK=1` is a stopgap for a host without `x11-utils`: that run
skips the check, does not ask for `xwininfo`, and prints a line marked
`!!!! WARNING` to stderr saying the check was skipped. A window that is cut
off then goes unnoticed, so look at the result, and install `x11-utils`
when you can. The check is on by default.

At 853 logical px the docks do not fit open: the left (240) and right (300)
docks and the canvas's minimum (360) need about 910, and the app would
narrow the docks and leave the canvas its minimum. Below 1200 logical px the
recording starts both side docks collapsed to their rails (`DEMO_DOCKS=auto`);
the bottom dock is always collapsed. The window stays above the app's
minimum of 640x400 at every allowed scale on a 1280x720 screen.

## Edit pass

`edit_story.sh <raw.mkv> <steps.json> <out dir> <name> <title>` turns a raw
capture into the published cuts and leaves the raw capture as it is.
`record_story.sh` runs it after `render.py`; to edit a kept capture again:

```bash
scripts/demo/edit_story.sh \
    docs/media/.raw/schematic-capture.mkv docs/media/.raw/schematic-capture.steps.json \
    docs/media schematic-capture "Schematic capture"
```

It writes `<name>-landscape.mp4` (1280x720, H.264), and for the reel the
captionless cut and the story's highlight step in `<out>/.edit/`. With
`DEMO_PHONE=1` it also writes `<name>-phone.mp4` (1080x1350, 4:5, H.264),
and with `DEMO_GIF=1` `<name>-preview.gif` (640 px, at most about twelve
seconds, the landscape cut sped up). The log names each cut's length.

- **Focus.** Each step's log in `steps.json` holds `world`, the box in mm of
  what it placed or edited, read from the command's operands and its answer
  (`focus.py`), and `view`, which counts the window-layout commands before
  it. The agent socket has no query for the view's camera, so the mm-to-pixel
  mapping is measured from the capture: within one view every step that
  changed the picture pairs its mm box with the box of pixels that changed,
  and one scale and offset are fitted to the pairs. A pair whose changed box
  caught only part of the step (two ground ports far apart, one of them
  found) is left out of the fit: the model that the most pairs agree with
  wins. Each step's whole mm box, padded, is mapped through it, so what it
  placed is in its rect: a net label's own position, not only the wire it
  sits on. Where a view cannot be fitted, the changed pixels stand in when
  they are at least 80 px long. A step with no box (a check, a layer
  toggle, a Fit) is an overview: the whole window, or on the phone the full
  height around the last focus. So is a step in a view zoomed out under 6
  raw px per mm (the whole sheet), where a part is a few pixels across and
  any zoom shows a smudge, and a step whose only change is a small marker.
  The rects land in `<name>.focus.json` in the work folder
  (`DEMO_KEEP_WORK=1` keeps it).
- **Zoom.** The crop around a step's rect keeps the output's aspect and
  enlarges a raw pixel at most 2.4 times. The camera eases from one crop to
  the next as a step begins. A readable zoom comes from the story, not the
  crop: a story frames its build area with `zoom_to_fit` before its small
  edits (the agent channel has no zoom-to-area command). The schematic story
  places the connector and the LED, the two ends of the circuit, first, and
  fits the view to them, so every later part and wire lands in a framed
  view.
- **Time.** About 20 to 30 s a story (Caner, 2026-11-27). The app's start
  is dropped. Each step keeps 0.25 s before its command and its action, and
  0.5 s after a visual step's answer for the window to draw it. A visual
  action longer than 1.5 s is sped up 1.5 to 2 times, and when it would
  still last more than 3 s its middle is cut. A query's wait (a check that
  draws nothing) is dead time: only its last 0.3 s is kept. Then a hold:
  every caption stays at least 2 s on screen, and as long as it takes to
  read (17 characters a second, at most 3 s), action and hold together; at
  least 0.8 s of the result. When the capture has less still time after a
  step than that, the hold is played slower, which on a still picture is a
  held frame. Idle time past the hold is cut.
- **Cards.** A title card (the Signex mark and the story's title) opens the
  video and an end card closes it, in the theme's colours, each faded in
  and out; the cut fades in and out of the same colour. The mark is blended
  with its transparency, in RGB.
- **Captions.** Bottom centre, in white Inter, about 6% of the height in
  landscape and 4.6% on the phone frame. A caption is wrapped into even
  lines by the font's own widths (`ttf_metrics.py`) and drawn on ONE
  rounded box around all of its lines. In Graphite Light the box is dark
  and translucent; in Graphite Dark it is a lighter slate with a faint light
  edge, since a dark box vanishes on the dark canvas.

## Overview reel

`scripts/demo/reel.sh [media dir]` (default `docs/media`) cuts one "Signex
Community" video, `signex-community.mp4`, 1280x720 in the stories' theme,
from what the edit pass left in `<media>/.edit/`: a title card, a 6 s clip
(`DEMO_REEL_CLIP`) of each story starting half a second before its
highlight step, with the story's title as its one-line caption, then the
end card, every piece faded in and out of the theme's background. Eight
stories make about a minute. `record_all.sh` runs it last; run it alone to
cut the reel again from edited stories:

```bash
scripts/demo/reel.sh docs/media
```

A story marks its highlight step with `ctx.step(..., highlight=True)`; one
that marks none gives its last zoomed step. The stories appear in
`drive_story.py`'s `ORDER`, then any other story by name.

The pure parts (the window size rule, the focus rects, the timeline, the
camera and the reel's plan) are unit-tested without a display:

```bash
python3 -m unittest discover -s scripts/demo/tests
```

## Stories

`scripts/demo/stories/<name>.py`, one per video. Each has a `TITLE`, a
`prepare(ctx)` that names the project and documents the window opens
(`ctx.show`), and a `run(ctx)` of steps:

```python
ctx.step("Add a green LED", lambda: ctx.edit(sheet, ("place_component", {...})))
ctx.step(lambda r: f"Design rules check: {count_findings(r)}",
         lambda: ctx.ask("check_drc", document=board), visual=False)
```

`ctx.edit` sends `apply_edits` (one undo step), `ctx.ask` any other command
on the agent channel, and `ctx.window` one that only works in a window
(`zoom_to_fit`, `set_dock_panel`, `highlight_layer`), which a headless check
skips. A caption may be a function
of the command's answer. `visual=False` marks a step that changes nothing on
the canvas (a query), so no pointer is drawn for it. A story whose commands
have not merged sets `PENDING` to the reason, and both `record_all.sh` modes
skip it with that reason; `DEMO_RUN_PENDING=1` runs it anyway, with a
`SIGNEX_CLI` built from the branch that has its commands. A story frames its
content with `ctx.window("zoom_to_fit")` once there is something to frame
(after the parts are placed, when a board opens), so the window shows the
work, not an empty sheet around it.

| Story | Shows |
|---|---|
| `schematic-capture` | a new project; a connector, a resistor and an LED from the stock library; wires, ground ports and a net label; ERC |
| `board-layout` | a routed two-layer microcontroller breakout from the test corpus; layer highlighting, teardrops, DRC, net status, the bill of materials |
| `routing-fab` | the regulator board with its LED net unrouted: Fit, the net routed pad to pad, the pours filled again, DRC, the fabrication files and a board PDF written into the project |
| `panelization` | the microcontroller breakout arrayed into a manufacturing panel: mouse bites, three columns, V-score lines, the panel's size, fiducials and tooling holes (`panelize_board`, `set_board_panel`, `board_panel`) |
| `variants` | the LED indicator gets an assembly variant without the LED and with another resistor value; made active, the sheet crosses the LED out; the variant compared with the base design and its BOM (`project_add_variant`, `project_set_variant_fit`, `project_set_variant_override`, `project_set_active_variant`, `compare_variants`, `variant_bom`) |
| `block-diagram` | a new project's empty block diagram: three blocks (input, regulator, MCU) are added, given ports, linked as power and USB, and the power path grouped, all inside the view the empty diagram holds (see "Limits") |
| `design-notebook` | a regulator board from the test corpus with its bring-up notebook: the Annotations panel (opened and its dock region expanded, since the side docks start collapsed), the notebook compiled, its measurements checked against their limits, its attachments, the design report generated |
| `automation` | a script driving the running app over the agent socket: it reads the parts, colours nets, names a net, runs ERC and reverts its own step |

Community surfaces without a story yet, and why:

| Surface | Commands it would need | Today |
|---|---|---|
| Symbol and footprint library editors | opening a library or footprint tab, and the editors' own edits | not on the agent channel (`open_document` opens only a sheet or a board there, #4147; the editor edits are window commands) |
| 3D view | turning the 3D view on, orbiting it | window-only view commands, refused on the channel; `export_board_step` is CLI only |
| BOM export to a file | a BOM writer into the project | `query_bom` and `bom_lines` answer on the channel but write nothing; no BOM writer is on it |
| Part search and swap | `search_parts`, `find_items`, `change_component`, `assign_footprint` | all on the channel; not written yet: the search reads only libraries open in the app, which a recording does not open for certain |
| Rules and DRC fixes | `rules_set`, `check_drc`, `show_drc_violation`, `fix_drc` | all on the channel; needs a corpus board with violations to fix |
| Rooms and auto-place | `create_rooms_from_sheets`, `auto_place`, `arrange_in_room` | all on the channel; needs a corpus project with sheets and an unplaced board |
| Length tuning | `tune_net_length`, `tune_diff_pair` | on the channel; needs a corpus board with a net to tune |
| Power tree, rail budget, requirements | `query_power_tree`, `query_rail_budget`, `check_requirements` | queries: nothing on the canvas changes, so a video shows only captions |

Captions are plain English about what the product does. They name no other
company or product.

## Limits

- A story can only show what the agent channel accepts
  ([AGENT_SOCKET.md](AGENT_SOCKET.md), "Allowlist"). Opening a document,
  making a new project and making a new board are not on it (each brings a
  tab to the front), so a story's set-up makes the project headless and the
  window opens it at start.
- There is no autorouter: the routing story routes its net pad to pad.
- The block diagram tab has no Fit on the agent channel: `zoom_to_fit` acts
  on a schematic or a board and is refused there, and the toolbar's Fit is
  not a catalog command. The tab fits the diagram until its first edit and
  then holds that view, so the Block Diagram story starts from an empty
  diagram (fitted as 0,0 to 120,80 mm) and draws every block inside it; a
  unit test keeps its blocks and group frame in that box.
- On the agent channel a story names a project by one of its documents (a
  sheet or the board), not by the `.snxprj`: the channel's document gate
  finds no open project for the project file itself, while a headless run
  takes it, so `--check` passes a story the window run would refuse.
- The GIFs are 800 px wide (the preview 640): small canvas text is not
  readable in them; the MP4s are.
- The edit pass zooms into a 1280x720 capture, so a tight crop enlarges raw
  pixels (at most 2.4 times) and is softer than the overview. The phone cut
  shows at most a 576 px wide strip of the capture.
- With the side docks collapsed, a story that opens a dock panel
  (`set_dock_panel`) must also expand its region, as the notebook story
  does; opened alone it stays behind the rail.
