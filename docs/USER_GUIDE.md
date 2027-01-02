# Signex user guide

This guide takes you from a downloaded Signex package to a saved schematic
and an exported PDF, and then from that schematic to a routed board and the
files a board house needs. It assumes you have never used an EDA tool and have never
installed Rust. You do not need either.

<!-- The screenshots in this guide are rendered headlessly, not captured by hand.
Regenerate assets/screenshots/guide-*.png with:
cargo test -p signex-app --test screens -- --ignored guide_screenshots::
(needs a GPU adapter; the test skips itself without one). -->

It describes the application as it is on the `trunk` branch. Where a step
depends on work that has not shipped yet, the guide says so and links the
tracking issue. Menu paths are written `Menu ▸ Item`.

Contents:

1. [Install](#1-install)
2. [First launch](#2-first-launch)
3. [Create a project](#3-create-a-project)
4. [Canvas basics](#4-canvas-basics)
5. [Place a symbol](#5-place-a-symbol)
6. [Wire](#6-wire)
7. [Label a net](#7-label-a-net)
8. [Annotate](#8-annotate)
9. [Run ERC](#9-run-erc)
10. [Save](#10-save)
11. [Export PDF and BOM](#11-export-pdf-and-bom)
12. [File types](#12-file-types)
13. [Keyboard shortcuts](#13-keyboard-shortcuts)
14. [Where to get help](#14-where-to-get-help)
15. [Preferences](#15-preferences)

For the whole flow in one pass, see the
[walkthrough](#walkthrough-a-saved-schematic-with-a-wired-symbol).

The board chapters follow the walkthrough:

- [Board 1. Create the board from the schematic](#board-1-create-the-board-from-the-schematic)
- [Board 2. Outline, layer stack and the Layers panel](#board-2-outline-layer-stack-and-the-layers-panel)
- [Board 3. Place the parts](#board-3-place-the-parts)
- [Board 4. Route and pour copper](#board-4-route-and-pour-copper)
- [Board 5. Design rules and DRC](#board-5-design-rules-and-drc)
- [Board 6. Fabrication outputs](#board-6-fabrication-outputs)

## 1. Install

Follow the [Download section of the README](../README.md#download). It lists
the package for each platform, the first-launch warnings on Windows and macOS,
and how to verify a download. This guide does not repeat it. A release
candidate such as `v1.0.0-rc.1` (or `v26.11.0-rc.1`) is a GitHub pre-release: get it from the
[Releases page](https://github.com/alplabai/signex/releases), because the
"latest release" link skips pre-releases.

## 2. First launch

Start Signex. With no document open you see the start screen. Its left
column has:

- **New project**
- **Open…** (with its keyboard shortcut shown next to it)
- **Home**, **Projects** and **Libraries**, the three pages of the start
  screen. **Projects** and **Libraries** show how many there are.
- **Parts search**, greyed: it is not available yet.
- **Keyboard Shortcuts**, with its key (`F1`) at the right.
- A **Libraries** card at the bottom, which opens the Libraries page.

**Home** has the **Sample project** card (press it or its **Open** button to
open the bundled example), your pinned projects and up to five recent
projects. When there are more, **Show all** opens the Projects page. Each
project row shows a small preview of the project, its path and when you last
opened it ("today 09:12", "yesterday" or a date; "—" when it is not known).
Hover a row for **Pin** or **Unpin**; right-click it for the same actions.

**Projects** lists every pinned and recent project. Type in **Filter by name
or folder** to narrow the list, and use **All**, **Pinned** or **Missing** to
pick which projects show. **Libraries** lists the libraries loaded for every
project, with their scope, number of components and version control;
**Open** opens a library in the Library Browser (the Stock library opens
read-only), **Add library…** adds a global library, and **Open Library
Browser** opens the browser.

The **Version control** column says `git` for a library under git and `off`
for one that is not; press **off** to turn version control on for it. A
library whose repository has uncommitted changes, or that needs `git` or
`git-lfs` and cannot find it on your `PATH`, says **needs attention** and why.
The row's **⋯** menu has **Remove from Signex**, for global and installed
libraries: after you confirm, Signex closes the library (asking about unsaved
edits first) and stops loading it. Its files stay on disk, and **Add
library…** adds it back.

When a project is open but no document is shown, the centre says so and
offers **New sheet**, **New PCB** and **Project Options…**. A project with no
documents yet says that instead.

![The start screen on first launch, with the Welcome to Signex card in the bottom-right corner](../assets/screenshots/guide-first-run.png)

On your very first launch a small card titled **Welcome to Signex** also
appears in the bottom-right corner of the window. It lists what you need
immediately, each with its gesture or key:

- **Pan**: right-drag
- **Zoom**: the mouse wheel (with the wheel set to Scroll, Ctrl + wheel, or
  Cmd + wheel on macOS)
- **Find any command**: the command palette key (`Ctrl+Shift+P` in the
  default profile)
- **All keyboard shortcuts**: `F1`

Its footer says what the mouse wheel is set to; **change** opens
**Preferences ▸ Appearance**, where the Mouse wheel setting is, and leaves the
card open. Close it with **Got it**, the ✕ in its corner or `Esc`. It is a
reminder only; nothing else changes when you dismiss it, and it does not come
back on its own. **Help ▸ Show Welcome Tips** opens it again.

`F1` (or **Help ▸ Keyboard Shortcuts**) opens a reference of every working
binding in the active shortcut profile, grouped by category in two columns.
Type in the filter field to find a shortcut by its action or its key; the
match is highlighted and the count under the list says how many match. The
**Schematic / PCB / All** switch picks which editor's shortcuts are listed; it
starts on the editor you are in (on **All** in a footprint or library
editor, or with no editor open). **Edit in Preferences…** closes the sheet
and opens **Preferences ▸ Keyboard shortcuts**. `F1` again, **Close** or
`Esc` closes it.

## 3. Create a project

Choose **File ▸ New Project** (or press **New project** on the start screen).

The **New Project** dialog opens. Nothing is written until you press
**Create project**.

- **Project name** starts as `Untitled`, selected so you can type over it.
  A name cannot contain `\ / : * ? " < > |` or end with a dot or a space.
- **Location** is the folder the project goes in: beside the open project's
  folder, else a `Signex` folder in your documents folder. **Browse…** picks
  another one; the folder must already exist.
- **Create "<name>" folder** (on by default) puts the project in a new folder
  `<location>/<name>/`. Turn it off to create the project directly in a
  folder you already made.
- **Start from a profile** sets the board rules: the fab tiers
  **Standard** (the default), **Advanced** and **HDI**, or **Custom**. The
  copper layer count is a separate stepper on each card. Hover a card and
  press the pencil to edit a built-in profile; **Reset to default** in its
  menu brings the shipped values back. **Customize settings** opens the values
  behind the profile: the **Fab tier** (or **Import rules…**), copper layers, board
  thickness, clearance, track width, via size and drill, and the schematic's
  sheet size, orientation, title block and designators. The **Preview** shows
  the stack-up and sheet you will get. You can change all of it later in
  Project Options.

Press **Create project** (or Enter) to create the project; **Cancel** or Esc
closes the dialog and writes nothing.

Signex writes these files into the project folder:

| File | What it is |
|---|---|
| `<name>.snxprj` | The project file, holding the setup you chose and the project's rules. Signex builds the project from the files in the folder. |
| `<name>.snxsch` | A blank schematic sheet with the sheet size and title block you chose (A3 by default). |
| `.gitignore` | A Signex-managed block of patterns for files that should not be versioned. |

A folder that holds only OS files such as `.DS_Store`, `Thumbs.db` or
`desktop.ini` counts as empty. The dialog checks the target while you type,
and **Create project** stays unavailable, with the reason shown, when:

- the location is empty or does not exist;
- the project file is already there;
- the project folder `<location>/<name>/` already exists and is not empty;
- the folder already contains a `.snxprj` (open it with **File ▸ Open…**
  instead; the dialog accepts `.snxprj` and `.snxsch`);
- the project would sit inside another project's folder (a folder `<name>/`
  that holds `<name>.snxprj`; a loose `.snxprj` in your Desktop or home
  folder does not count).

If the write itself fails, the dialog stays open with your setup and says
why. On success it closes, the project loads and the blank schematic opens in
a tab, ready to draw on.

**Enable Version Control** refuses to start a git repository in your home
folder, in Desktop, Documents or Downloads, in a filesystem root, in a folder that holds more than this one project, or in a folder
that has other projects in its subfolders (two levels are checked). A folder
that cannot be fully read is refused too. Such a repository would commit
every file in the folder. Move the project into its own folder first. A
project that already lives in a shared folder still opens normally.

The dialog lists the project's files and library folders, all ticked; untick
one to keep it out of the repository (it goes into `.gitignore`), or click
**Select all** to tick every row again. **First commit message** is the
subject of the repository's first commit, "Initial version of" and the
project's name until you change it; **Enable** waits while it is blank.
**Commit every save** (on by default) commits each later save of a project
file. Turn it off to create the repository without that: saves are then not
committed until you turn it on in the Project tab's Version control section.

**Rename** shows the file's name without its extension, which stays as it is.
Renaming a sheet that sheet symbols of the same project place says so, and
those symbols are pointed at the new name. A name another file of the folder
already has is shown at once, and **Rename** waits for a different one. Right
after a branch switch the rename of a sheet, and **Save As** of a sheet beside
itself, wait until the open sheets were read again. When that takes more than 30
seconds they are refused with the reason and no file changes.

To come back later use **File ▸ Open…** or **File ▸ Open Recent**.

> **Sample project.** **Help ▸ Open Sample Project** (or the **Sample project**
> card on the start screen's Home page) opens a small bundled design, a linear regulator. Signex copies
> it into your per-user configuration folder the first time, so your edits to it
> are kept. A copy that is already there is never overwritten, so one opened
> before an update keeps its old layout until you delete its folder under the
> app configuration directory.

## 4. Canvas basics

- **Pan:** hold the right mouse button and drag.
  A right-click without dragging opens the context menu, unless you are in the
  middle of drawing a wire, where it cancels the wire.
- **Pan at the edge:** while a tool is armed or you drag something (a wire,
  a part, a route, a move, a selection box), hold the pointer near an edge
  of the canvas and the view moves that way, faster the closer you are to
  the edge. It keeps going when the pointer leaves the canvas, over a panel,
  the tab bar, the status bar or outside the window, and the further out the
  pointer is, the faster it pans: 2.5 times the speed at the edge 100 px
  out, and four times from 200 px out.
  What you are placing or dragging stays at the canvas edge, never past it.
  Outside the window the view keeps the speed it had until the pointer comes
  back, you click or you press Esc. Esc, releasing the button or ending the
  tool stops it, and it pauses while you type in a panel field. It works the
  same on schematics, boards, footprints and symbols. **Preferences ▸
  Editing** turns it off and sets its speed.
- **Zoom:** scroll the mouse wheel. Zoom is centred on the pointer. Or hold the
  middle mouse button (the wheel button) and drag: up zooms in, down zooms out,
  about the point you pressed. A tool you have armed stays armed. In the 3D
  view the middle button still slides the view.
- **Fit the sheet:** **View ▸ Fit All**.
- **Grid:** the status bar at the bottom shows the grid size with its unit
  (**Grid 1.27 mm**) and whether snapping is on (**Snap on**) or off
  (**Snap off**). Click the grid value to show or hide the grid, and click the
  Snap pill to switch snapping. **View ▸ Toggle Grid** does the same as the
  grid click. Placed objects snap to the grid while snapping is on. On a
  board the grid value opens the **Grid** popover instead; see the board
  counters below.
  Right-click the grid value on a schematic to open **Grid & Snap**: Visible
  Grid, Snap Grid and Snap to Hotspots, each with its switch, and a Pitch for
  the two grids. These are the settings of **Properties ▸ Document Options ▸
  General**, so a change in one place shows in the other. The small drawing at
  the top shows what the settings do and redraws as you change them. It
  closes when you press Esc, click outside it, switch to another document or
  open any dialog, an error card, a print or BOM preview, the netlist prompt,
  the net colour picker and the command palette included, and does not come
  back after it.
- **Status bar:** at the left, the cursor's X and Y followed by the unit
  (click the unit to step through mm, mil, in and um), then the grid and snap,
  then the active tool and what it is doing. At the right, the selection
  (click it to open Properties), the zoom and the **Panels** button. The
  Panels list groups the panels under Project, Inspect, Verify, Library and
  PCB; an open panel has a check and says where it is (left, right, bottom,
  floating or window). Click a panel to open it, or to bring an open one
  forward.
- **Cursor:** on every canvas the pointer is the normal arrow while nothing
  is being placed or drawn. It turns into a crosshair while a placement,
  drawing or routing tool or Measure is active, and back to the arrow when
  `Esc` ends the tool. Dragging and resize handles show their own cursors.
- **Board counters:** on a board the status bar also shows how far the
  board is: **Routed** (routed connections of all, with a bar and the
  percent), **Unrouted**, **DRC** (the violations of the last **Run DRC** and
  how long ago it ran, or *not run yet*) and **Selected**, which takes the
  place of the selection summary. A count of zero shows as a grey 0. Each of
  them is a button that opens a popover above it. The active layer pill is
  a plain label under the **Strip** layer switcher; under **Dropdown**
  (**Preferences ▸ Appearance ▸ Layer switcher**) the layer tabs are hidden
  and a click on the pill lists the visible layers by group, with the layer
  sets above them. A click on the grid value still shows or hides the grid;
  right-click it or the pill to open its popover. Esc or a click elsewhere
  closes a popover:
  - **Active layer:** the board's shown layers; click one to make it the
    active layer. **Layers panel** opens the panel. The `+` and `-` keys
    (**View ▸ Next Layer** and **Previous Layer**) step the layer too.
  - **Grid:** pick 0.100, 0.250, 0.500 or 1.270 mm, or type a pitch in mm
    into **Custom…** and press Enter (a pitch under 0.025 mm is refused and
    shows red; a board saved with a finer grid keeps it). **Snap to grid** switches snapping; **Grids…** opens the
    board's grid settings in Properties.
  - **Unrouted connections:** each net with what it still has to join, for
    example `C1-1 → U1-2`, and *pour will connect* when a pour of that net is
    on the board (those connections count as unrouted until the pour reaches
    the pads). **Zoom** shows the net's connections; **Route next** zooms to
    the first one and starts Interactive Routing. **Show only unrouted** dims
    the board except its unrouted connection lines; it changes nothing in the
    document and turns off when the board closes.
  - **DRC:** when the last check ran and how many edits the board has had
    since, its violations with a **Zoom** each, **Run DRC** and **Open
    Messages**.
  - **Selection:** the selected objects with a **Zoom** each, then
    **Properties**, **Select in schematic** (for a board in a project) and
    **Clear**.

  In a board's own window the counters and popovers are that board's.

**View ▸ Cycle Grid Size** steps the grid of the schematic. In the Signex Standard
profile `G` (forward) acts only in the footprint editor, while `Shift+G` steps
the grid backward on a schematic too. In the Classic profile `N` / `Shift+N`
cycle it on a schematic. The menu item runs `next_grid`, so it works on a
schematic and a PCB in either profile. **View ▸ Zoom In** and **Zoom Out**
zoom about the centre of the view. `PageUp` / `PageDown` (Signex Standard profile) or
`F1` / `F2` (Classic profile) and the scroll wheel zoom about the pointer.

**Fast grids.** The Fast grid 1 and Fast grid 2 commands snap to two grids
you choose in **Tools ▸ Preferences… ▸ Editing ▸ Grid** (1.27 mm and 2.54 mm
out of the box). Each field shows the grid in mil as you type, and a value
that cannot be a grid (not a number above zero, or finer than 1 nm) is marked
on its row with the reason; Save refuses it until you fix it. A board takes no
grid finer than 0.025 mm, so a finer fast grid is refused there. The snap preview
under the fields draws Fast grid 1 as dots and Fast grid 2 as rings. Click a
pitch on the drawing to type it (Enter commits, Tab moves to the other pitch,
Esc cancels), or drag its handle; the field follows, and the other way round.

**How the canvas looks.** **Tools ▸ Preferences… ▸ Appearance** holds the
theme (Graphite Light or Graphite Dark), the UI font, the interface scale,
**Selected option** (how every selected chip, row, tab and cell looks, in
both themes: Neutral, the default, a neutral fill a step stronger than the
selection, or Accent, the solid accent with white text; in the dark theme it
also sets the picked option of an Off / On / Mono style switch), **Active bar
size** (Small, the default, Medium or Large: the floating Active Bar's
buttons, icons and menus in every editor grow with the interface type scale),
the grid style of the schematic and of the symbol editor (dots, lines or
small crosses, shown side by side in the grid preview), the symbol editor's
default grid, pin selection, the GPU render and anti-aliasing, the mouse
wheel (Zoom or Scroll), two-finger scroll panning and zoom speed. A setting
marked **Restart** applies the next time Signex starts.

### Tabs and panels

- **Document tabs:** right-click a tab for Close, Close All Other Documents,
  Close Tabs to the Right, Close All Documents, Open In New Window, Copy Path
  (the file's path on the clipboard) and Reveal in Projects (selects the file
  in the Projects panel). Close Tabs to the Right closes only the tabs after
  it on the strip; a tab open in its own window stays open. When the tabs no
  longer fit, the strip ends in a
  **+N** button; it lists the hidden tabs, and picking one brings it to the
  front.
- **Find a tab:** with two tabs or more, the field at the right of the tab
  strip filters the strip to the tabs whose name or kind code (SCH, PCB, …)
  holds what you type. Enter brings the first match to the front and empties
  the field; the cross in the field empties it.
- **Pinning the Project tab:** right-click a Project tab and pick **Pin Tab**.
  A pinned tab stays first on the strip, shows a pin where its close button
  was, and comes back first when you open it again. **Unpin Tab** lets it
  move again; Close in the same menu still closes it.
- **Unsaved pill:** while any document has unsaved changes, the title bar
  shows **● N unsaved** left of the theme switch. Click it to save all.
- **Panel tabs:** right-click a panel's tab to float it (**Undock / Float**),
  move it to another dock, or close it. While you drag a floating panel, the
  docks it can go into are outlined and the one it would land in is filled.
- **A panel in its own window:** drag a floating panel out of the main window.
  Its title strip shows the panel and the document in view; **Dock back** (or
  closing the window) puts the panel back in its dock.
- **Workspace layouts:** **View ▸ Window ▸ Layouts** arranges the panels for
  a kind of work in one step: **Schematic**, **Layout** (board work),
  **Review** or **Notebook**, or a layout of your own. Your open documents
  stay as they are; only the panels move. **Save Layout…** names the
  arrangement on screen (giving one of your names again replaces that
  layout), and **Manage Layouts…** renames, duplicates, deletes (with Undo),
  reorders by dragging a row's grip, imports and exports your layouts.
  **Update from current** there changes a built-in to your arrangement, and
  **Reset** in the menu brings it back. Layouts are kept in your preferences,
  not in the project. Details: [WORKSPACE_LAYOUTS.md](WORKSPACE_LAYOUTS.md).

### The Command Log

**View ▸ Command Log** opens a panel at the bottom that lists every command
you ran in this session, newest last: from a menu, a key, a tool, the command
palette or a context menu, and every command `signex-cli` or an agent sent to
this window. Each row shows the time, where it came from (GUI, CLI or Agent),
the command, its arguments, the result and how long it took. A failed command
is tinted red; an undone one is struck through.

- Type in the search field to find a command by name, id or argument; the
  GUI, CLI and Agent socket chips and the **All / Failed / Undone** switch
  narrow the list.
- Click a row to see its arguments, the full error of a failed command
  (**Copy error** copies it), and the command as a `signex-cli run` line
  (**Copy as CLI**). **Replay** runs it again on the items it acted on and
  leaves your selection as it was. If one of those items is gone or its
  document is closed, Replay says what is missing and changes nothing;
  **Jump to** shows the part, net or point it named.
- Once a command acted on a document, the **Document** list narrows the log
  to one document. An extension's own commands are listed under an
  **Extension** source of their own.
- A command whose answer says something that matters (where a part was
  placed, how many edits ran) prints it under the command.
- Ctrl+click (Cmd on macOS) picks several rows. **Copy as script** copies
  them, oldest first, as a script for `signex-cli run <project> <
  script.jsonl`, which makes the same edits on a copy of the project; rows a
  script cannot repeat (failed, undone, or acting on your selection) are
  listed as left out. Undo, redo and revert are left out too: the script
  holds only the commands still in effect.
- Zoom, pan and selection commands are hidden until you press **More** and turn
  on the **Show view commands** switch.
- **Pause logging**, **Save log as…** (a `.jsonl` file), **Clear** and
  **More** are at the right end of the filter bar. The log is kept for this
  session only; nothing is written to disk unless you save it. Details:
  `docs/COMMAND_LOG.md`.

### Annotations

**View ▸ Annotations** opens a panel that lists the notes, calculations,
measurements, issues and decisions written in the project's Design Notebook
files (`.snxnbk` files in the project's `notebook/` folder). A block is
written like this:

```text
#annotation(kind: "issue", status: "open", date: "2026-11-17")[
  U3 runs warm at 300 mA; check the copper under #component("U3").
]
```

- The rows are grouped by file, newest first. Filter them by kind (the
  chips), by part, status and date, or type in the search field.
- Click a row to see the block as written. Click a part chip such as **U3**
  to open its sheet with the part selected; an amber chip names a part the
  design no longer has. A net chip highlights that net.
- The panel reads the files when it opens and when you open a project;
  press the refresh button beside the search field after editing a file.
- Above the notebook's files, the panel lists the notes placed on the
  design: each text note on a sheet (**Sheet note**) and each string on the
  board's Notes layer (**Board note**), grouped by sheet and board. Click
  one to open its sheet or board with the note selected and the view
  centred on it. Notes you add or change on an open sheet or board show at
  once.
  Anything it cannot read is listed in the Messages panel with the file and
  the line.

The full grammar is in [NOTEBOOK_ANNOTATIONS.md](NOTEBOOK_ANNOTATIONS.md).

### Timing diagrams in the Design Notebook

A timing block draws a timing or register diagram from a WaveJSON
description, as a numbered figure in the preview and the exported PDF:

````text
#wavedrom(label: "rd-handshake", caption: "Read handshake")[```json
{ "signal": [ { "name": "clk", "wave": "p......." } ] }
```]
````

- **Insert one** from the toolbar's **Block ▾ ▸ Timing diagram ▸**: it lists
  18 templates in five groups (Basic, Bus protocols, Memory, Debug and test,
  Annotations). Picking one adds a new block holding a copy of it. Or type
  `#wav` in the editor and pick the timing or register skeleton (↑↓ choose,
  Enter inserts, Esc closes).
- **The page redraws as you type.** A source that does not read keeps its
  last good drawing, greyed, with the error line under it. The editor marks
  the line with a red dot and a wavy underline at the column, and the peek
  under the line and the Problems strip give the error. The status bar
  reads "1 timing block does not parse · line 217".
- **A block needs a label.** Without one it is not drawn: the editor marks
  it in amber with "Not drawn: give the block a label." and the status bar
  reads "1 timing block not drawn: no label · line 212".
- **Right-click a timing figure** in the preview for **Copy as SVG**,
  **Save SVG…** and **Show in source**. The SVG is the printed drawing on a
  transparent background. A click on the figure also moves the cursor to
  its block.
- **Export PDF…** prints each diagram as a vector figure. A block that does
  not read prints greyed with its error, and the done card lists it.
  **Print block source** prints the WaveJSON (and a Python cell's source)
  above its drawing.
- From the command line or an agent, `notebook_timing_svg document=<project>
  label=<block> [path=<file.svg>]` gives the SVG, or writes it to `path`;
  `notebook_insert kind=timing name=<template>` inserts a template.

The WaveJSON subset and the Signex extensions are in
[WAVEFORMS.md](WAVEFORMS.md).

### Timing diagrams on a sheet

A timing diagram can also sit on a schematic sheet, beside the circuit it
describes, drawn in the sheet's own colours.

- **Place one** with **Place ▸ Timing Diagram** (the menu bar, or the
  canvas right-click menu under Directives and text, after Text Frame). The
  timing skeleton, one lane `clk`, follows the cursor by its top-left
  corner; one click places it as one undo step, Esc cancels.
- **Properties** shows the diagram's header ("Timing diagram 1 · 1 lane"),
  then **Name**, **Location** (Position, Rotation 0° / 90° / 180° / 270°,
  Scale in percent), **Diagram** (Template ▾ and Source) and **State**
  (Locked). An empty Name shows what the diagram goes by: its head text,
  else "Timing diagram N". A diagram is never mirrored.
- **Template ▾** lists the 18 templates in their five groups. Picking one
  replaces the source as one undo step.
- **Source** is the WaveJSON, with line numbers. The sheet follows as you
  type; there is no separate preview. What you type is a draft: it becomes
  one undo step when you leave the field (Ctrl+Enter, Esc, another row or
  another selection), and before a save, an undo, a tab switch, a close or
  a quit, so nothing typed is lost. A source that does not read is kept as
  typed and saved with the sheet: the field marks the line and the column,
  the error line under it gives the message, and the sheet keeps the last
  good drawing, greyed.
- A locked diagram, or one on a read-only sheet, shows its rows but takes
  no edit; Locked unlocks it.
- From the command line or an agent: `place_timing_diagram at=x,y
  [template=<id> | source=<WaveJSON>] [scale=<percent>] [name=..]
  [document=..]` places one, and `set_timing_diagram id=.. [source=.. |
  template=..] [scale=..] [rotation=0|90|180|270] [name=..] [document=..]`
  sets what Properties sets; see [CLI.md](CLI.md), "Timing diagrams".

### To-Do panel

The To-Do panel keeps a task list for the project's design work. Open it
from the status bar's **Panels** list (Project group, under Snippets); it is
offered while a project is open and shows the tasks of the project in view.

- Type a task in the field at the top and press Enter to add it. To link
  the task to an object, select one object on a sheet or the board of the
  project first (a part, a label or any other sheet object; a part on the
  board), type the task and press the flag button beside the field.
- Tick a task's box to check it off; it moves to the **Done** group. Tick
  it again to open it again. Click a group's heading to fold it.
- Click a task's text to edit it: Enter saves, Esc puts the text back.
  Point at a task and click the bin at its end to delete it. An edit
  belongs to the project it was opened in: when another project comes into
  view, its box hides and the text waits until that project is in view
  again, and Enter always saves it into its own project. Closing the panel
  or the project, or an undo that removes the task, drops an unsaved edit.
- A linked task shows its link under the text, such as **R4 · power_in**.
  Click it to open that sheet or board with the object selected. When the
  object is no longer in the design, the link turns amber and reads **no
  longer in the design**; the task stays until you delete it.
- Adding, editing, checking off and deleting are each one undo step of the
  project, the same history as the Project tab's settings: Ctrl+Z steps it
  while the Project tab is in front. Each marks the project unsaved, and
  the tasks are written to the `.snxprj` when you save the project.
- A project with tasks is saved in a newer project format (`snxprj/1.7`).
  An older Signex opens such a project read-only, so it cannot lose the
  tasks. Details: [FORMAT_VERSIONS.md](FORMAT_VERSIONS.md).

### The footprint and symbol editors

The floating bar over a footprint or a symbol is grouped: the selection tools
(Selection Filter, Snap, Move, Select, Align) first, then the placement tools,
then, in the footprint editor, Shapes. In Sketch mode the footprint editor shows
the sketch bar instead. A small corner triangle marks a button with a dropdown;
right-click it to open the dropdown.

In the symbol editor, the Selection Filter dropdown is the schematic's: **All**
and **None** turn every kind on or off at once, and a chip per kind (Pins,
Drawings, Texts, Designators, Values, Parameters, Other) toggles that kind.
**All** is lit when every kind is on, **None** when none is, and neither for a
mix. The filter is not part of the document, so changing it is not an undo
step. The Snap dropdown's rows are not built yet.

In the symbol editor, the Place Pin dropdown lists pin types under **Pin
type** (Input, Output, Passive, Bidirectional, Power input). Picking one arms
Place Pin, and every pin you place after that gets that type until you pick
another; the picked type shows checked. Pick the checked type again to go back
to unclassified pins. Every type is still offered in the pin's Properties.

Right-click a pad in the footprint editor for the selection menu: **Move
Selection By…** (type an X and a Y offset in mm, then **Move**), **Align ▸**
(the **Align…** dialog, which aligns or spaces the selection per axis, the
single align and distribute operations, and **Align To Grid**), **Rotate
Selection** (`Space`), **Flip Selection** (`X`), **Rectangular Pattern…**,
**Edit Sketch**, Properties, Pad Actions, Cut, Copy, Paste (while a pad is
on the clipboard), Find Similar, and **Delete** last. **Pad Actions ▸ Renumber
Pads…** (`Shift+R` in Signex Standard; Classic has no key for it, as `Shift+R` is
Rotate Clockwise there) starts the Renumber Pads tool, and Properties shows its
panel. **Click to renumber** takes a Start (a number, or a row letter and number
for a BGA such as `A1`), a Step, a Prefix and a Suffix: each click gives the pad
the next number, a tag at the cursor reads "next: N", pads done are ticked and
the rest are dimmed, `Backspace` undoes the last click and `Esc` finishes; a row
warns when the next number is still on a pad you have not clicked. **Re-enumerate**
numbers the selected pads in one go: row by row, column by column,
counter-clockwise from pin 1 (the exposed pad of a QFN is left out and keeps its
number) or down then up (DIP), from the start corner you pick, with Start and
Step and, for a BGA, row letters that skip I, O, Q, S, X and Z. The canvas
previews each pad as "old → new" along a dashed path, the Before → After list
names the symbol pin mapped to each pad that changes, read from the part you
opened the footprint from (the Open button of its Footprint pane), else from the
one part that uses the footprint (its pin map applies; a symbol that is not open
is read in the background and the column fills when it arrives); with several
parts and no origin, or a symbol that cannot be read, the column stays empty
and a line under the list says so. A
number that would sit on two pads is flagged (Apply still works), and Apply is
one undo step. A pad of a pattern takes its number as a per-pad override of the
pattern. On an empty spot the
menu's **Selection ▸** rows run from their keys too: **Select All** (`Ctrl+A`)
selects every pad and **Deselect All** (`Ctrl+Shift+A` in the Classic profile)
clears the selection. In the symbol editor the menu starts with **Place ▸**, then
**Move Selection** (the same Move Selection By dialog), **Rotate Selection**,
**Flip Selection** (left to right, about the middle of the selection) and
**Align ▸ Align To Grid**, then Join into Polygon, Select All, Deselect All,
Fit to Window and **Delete**. Each key the symbol menu shows is the one your
keyboard profile binds to that command (`Space` or `R` for Rotate, `X` for
Flip, `Ctrl+A` for Select All), and that key runs the row over the symbol;
change the binding in Preferences ▸ Keyboard Shortcuts and the menu changes
with it. Move Selection has no key until you bind one to Move Selection by
X, Y.

A footprint can carry graphics on board layers other than the silkscreen and
the assembly outline: mechanical layers, the board's assembly layers, the
courtyard and the documentation layers, for example from a converted library.
The footprint editor and the footprint previews draw them in their board
layer's colour, under the silkscreen, and Fit to Window frames them. The
Layers panel lists each such layer the footprint uses under its side, with an
eye that hides or shows its graphics; Show all and Top side only include
them. Click one with the Select tool, or drag a box over several, to select
them, and press `Delete` to remove them with the rest of the selection (one
undo step). The drawing tools still draw on the silkscreen only; drawing on
another layer is planned (#3205). Placing the part, Update PCB and Change
Footprint copy each graphic to the same board layer; when the board does not
list one of those mechanical layers, the Messages panel names it and the
graphics are placed on it anyway.

In both editors, **Undo** and **Redo** bring back the selection you had when
the step was made: undoing a move selects the moved pins and graphics again.
An item that no longer exists after the step is left out of the selection.

`Ctrl+G` in the footprint editor opens **Grid Properties**. Set the **Step**
(both axes, in mm), the **Multiplier** (1, 2, 5 or 10; the coarse spacing shows
beside it), and how the fine and the coarse grid draw (**Lines**, **Dots** or
**Hidden**). The preview at the top draws the grids as you set them, with a pad
for scale, on the board colours in the light theme as in the dark one; click the step or the coarse label on it to type a new value and
press `Enter` or click elsewhere, or `Esc` to leave it. Text that is not a
length is outlined red and the preview says why; `Enter` and **OK** wait until
it is fixed or `Esc` closes the label. Typing in the **Step** field or picking
a **Multiplier** closes an open label without using its text. The button in
its corner draws it taller. **OK** applies; a step that is not a number, or is
under 0.01 mm, is refused and the dialog stays open. **Cancel** closes the dialog and
discards the changes.

The **Grid Manager** in the footprint Properties panel (Snap & Grid) lists
the editor's grids. The order is the priority, top highest, as the caption
under the rows says: drag a row by its handle onto another to change it (one
undo step). Each row's **⋯** menu has **Color** (the next colour), **Origin**
(X and Y in mm), **Properties** (the name, the origin and a button for the
Step, Display and Multiplier dialog above), **Move Up**, **Move Down** and
**Delete**; the last row is the footprint's own grid and has **Properties**
only. **+ Add** puts a new grid at the top. The grids are saved in the
footprint file; a footprint that keeps the one default grid saves as before,
and one with changed grids needs a Signex that knows `snxfpt/1.10` (older
versions refuse it by name).

### The footprint's STEP model

Two places attach a `.step` or `.stp` file to the footprint you are editing:
**Attach STEP…** in the **3D model** section of the Properties panel (shown
with nothing selected, in the Pads, Sketch and 3D modes alike), and **Tools ▸
Attach STEP Model…** (greyed when no footprint editor is in front). Pick the
file; it is
read without holding up the window and stored inside the footprint file, so
the footprint carries its model to any computer. The attach is one undo step
and makes the tab unsaved; **Save** writes the model. A file that is not a
STEP file, or is over the 268,435,456-byte model limit, is not attached, and
the Messages panel says which file and why. With a model attached the 3D
model section shows its file name and the start of its SHA-256; **Attach
STEP…** then replaces it, and **Remove** takes it off the footprint, again one
undo step.

A STEP model is read in the length unit its file declares (mm, cm, m, inch
and other SI or converted lengths), so a model written in inches or metres is
drawn, and measured for the DRC height check, at its true size. A model whose
parts use different units has each part read in its own unit. A face that no
part of the file places in a unit, and a part whose unit is unknown (its
context is missing, left empty, or names no length unit), take the file's
unit only when every length unit written in the file is the same, whether a
part uses it or not (the base an inch is defined over does not count);
otherwise the file is not read. A file whose parts name no length unit is
read as mm only when every length unit written in it is mm; an inch or any
other unit there is named and the file is not read. A file is also not read
when it gives one face in two different units, uses a length unit Signex
cannot read (the Messages panel names it), declares more than 64 different
length units, or has a point too large to hold once converted to mm. A file
refused for its units says so and asks you to export the model again with
one length unit. Like any model that cannot be read, DRC then measures the
part by its stored height. A damaged unit is not guessed either: a converted
length unit whose definition, base unit or value is missing or cannot be
read, a converted unit defined over itself, a metre whose prefix is missing
or unknown, and one context that lists two different length units: the file
is refused the same way, the unit named in the message. A model whose parts
each name one unit of their own still reads, each part in its unit.

A STEP model built as an assembly (a connector exported as a housing, pins
and a shell, say) is drawn with each part where the assembly places it,
turned and moved as the file says, once for every time the assembly uses it,
and assemblies inside assemblies are followed. A file that does not record
which side of a placement is the assembly is read the way the STEP
standard writes it, or the way the file's other placements are written. A
model you turned or moved by hand to make up for parts that earlier versions
drew in the wrong place now needs that correction taken off. The heights and outlines DRC takes from
such a model can change with it. When a placement cannot be read (it names
something that is not in the file, or it reaches past the number range),
that copy of the part is missing; only when none of a part's placements can
be read, or the parts place only each other in a loop, is the part drawn
where its own file puts it. Assemblies nested more than 32 deep, more than
10,000 part copies, or more than 2,000,000 triangles are cut at that limit;
only the parts below the cut are left out.

## 5. Place a symbol

A symbol is a part on the sheet: a resistor, a connector, a chip. Symbols come
from libraries.

**Libraries.** The Components panel (**View ▸ Components**) shows every
mounted part in one table, one category at a time. The **Stock** library ships
with Signex and is mounted on every launch (34 component rows: resistors,
capacitors, inductors, diodes, LEDs, transistors, connectors, 74HC logic and
more); **File ▸ Library ▸ Open Library…** mounts a `.snxlib` library. If the
installer's copy of the Stock library cannot be found or does not open, the
panel says "Stock library not found. Reinstall Signex to restore the bundled
parts." over the table, or in the empty card. With no library mounted the
panel offers **Add Library…** (Project, Installed or Global) and **Open
Project…**.

The tool line picks the category: **All parts**, **Recently placed** (the
parts you placed from the panel this session, most recent first, up to five),
or a component class such as Capacitor, each with its part count. The panel
opens on the category you showed last. A category opens with the columns, sort
and grouping its class template sets (the bundled capacitor view groups by
package, then value, and sorts by voltage). A library can carry its own
template for a class; its parts then read that one, and a column only it
adds is marked with the library's name in the Columns picker. Each class has its own parameter
columns:

- **Sort**: click a header to sort by it (again for descending, a third time
  for no sort). **Shift**+click adds the column as a nested sort key; the
  header shows its arrow and, with two or more keys, its order number.
- **Group**: right-click a header for **Group by this**, or use **+ Group** in
  the group bar. Each level is a chip, outermost first; its arrow flips the
  order and its ✕ removes it. Click a group line to open or close it;
  **Expand all** and **Collapse all** do every group.
- **Columns**: right-click a header to hide it, reset its width or open
  **Columns…**; the **Columns** button opens the same picker. It lists the
  category's parameters and the shared fields, each with how many parts hold
  it; tick to show, ↑ ↓ to move. Drag the handle at a header's right edge to
  resize a column.
- Your changes are saved for you, per category, and come back next time. The
  Columns picker says whether the category uses its default or your saved
  setup; **Reset to category default** returns to the default.

**Filter** holds **In stock only** and range filters on measurement columns.
**Add range filter…** picks a column; pick an operator (≥, ≤, =, between) and
type a number. A new filter is on **Any prefix**: `100` keeps 100 pF, 100 nF
and 100 µF. Pick a prefix from the menu right of the number to compare the
true value. A min-to-max column such
as supply voltage filters on **Covers** (`3.3` keeps the parts that run at
3.3 V), **Min** or **Max**. A part without a value in the column is left out,
and the filter says how many. **Clear filters** removes them all; the status
line under the table counts the results.

A value a part does not set shows as — in the table and **Not set** in a group
line and in Details, and sorts last. A min-to-max value with one end set shows
that end, as "≥ 2.7 V" or "≤ 5.5 V".

**Previews** in the tool line adds a symbol preview column and taller rows;
the choice is remembered. With a popover open (Columns, Filter, a header
menu, + Group), `Esc` closes it first.

Type in the search field to narrow the table; every word must match. The
search reads values: `100n`, `0.1u` and `0.1 µF` all find a 100 nF part, `4k7`
a 4.7 kΩ one, and a unit limits the match (`16V`). Prefixes are
case-sensitive, so `1m` is milli and `1M` mega. A bare number such as `100`
finds every value that shows 100 (100 pF, 100 nF, 100 µF), and a line under the
header counts what it matched.

Click a part to select it. **List** hides the details; **Details** shows them
under the splitter: the part's symbol and footprint, the footprint the next
placement uses, every parameter with its value, references and part choices
(distributor, stock, price, SKU). Pinned parameters come first; the star
beside a parameter pins it to the top for that category, and **Show all**
lists the rest.

**The Library panel.** One panel browses what the open libraries hold. Its
chips switch between **Symbols** (the symbols of the `.snxsym` open in the
symbol editor), **Footprints** (the footprints of the `.snxfpt` open in the
footprint editor) and **Parts** (the rows of every open library), each with
its count. It opens on the kind of the editor tab in front: Symbols in the
symbol editor, Footprints in the footprint editor, Parts anywhere else; a chip
you click holds while that tab stays in front. Under the chips sit the
breadcrumb (library, file and count), one filter and the toolbar: **Place**,
**Add**, **Edit** and, at the right end, **Delete**. In Parts the filter
matches part numbers, MPNs and manufacturers and opens each library with a
match. In Parts and Footprints the toolbar acts on the highlighted row, and
only while the filter shows it (a greyed tool has nothing it can do there); in
Footprints the row the editor shows is not a target until you highlight it. The folder button in the panel's title bar is **Open
Library…**. The **SCH Library** and **Footprint Library** rows of the panel
list open this panel in Symbols or Footprints.

The stock library is read-only. Opening one of its **symbols** or
**footprints** for editing does not open the original: the first time, a
**Copy to Library** dialog lists the writable libraries. A click on a library
copies into it at once (or **New Library…** creates one); Signex remembers the
choice and opens the copy for editing under the stock name. The stock original is never changed. If no
writable library is open, the dialog says so and offers **New Library…**.

**Pick Symbol** (and Pick Footprint, Pick Sim Model) binds a primitive to a
component row. The list is grouped: each open library, then each library that
holds one of the project's symbol files but is not open ("In library …
(not open)"), then "Not in a library". A click on a row picks it. A symbol of
a library that is not open is tagged **Library not open** and asks **Link without copying** (the library opens
and the row points at its symbol, so the link breaks if that library is not
open) or **Copy into** the row's library. A symbol in no library can only be
copied; the original file stays as it is. **Cancel** goes back to the list.

**Deleting a symbol that is still in use.** The SCH Library panel's Delete
asks first when component rows bind the symbol or sheets place it. The
**Delete Symbol?** dialog says how many component rows will show a broken
symbol binding, and lists the rows, open sheets, closed sheets and anything it
could not read as key / value rows; the first six rows are listed, **Show
all** lists the rest. **Re-bind all to…** opens the symbol picker once and
binds the picked symbol to every listed row; a row's own **Re-bind…** does it
for that row. A re-bound row takes the new symbol wherever it used the old one,
as its default symbol or as an alternate, and keeps everything else. The
dialog then comes back with the new count; once nothing uses the symbol its
button reads **Delete**. Cancelling the picker writes nothing. A picked symbol
is pinned at its current version, here and for a Pick Symbol in the Library
Browser. When the listed rows are in several libraries, pick a symbol from a
library: one from outside every library cannot be copied into them. While an
open project with sheets is being read again after a branch switch, or when one
changed after you pressed Delete, the symbol is not deleted and the dialog
closes: Messages names the project. Press Delete again once it was read.

**Typed values and the range filter.** A measurement such as a resistance or a
capacitance is a number, an SI prefix and a unit: you type the number and pick
the prefix (`k`, `µ`, ...) and the unit from the menu at the right of the same
field, which reads them joined (`kΩ`). The menu lists the prefixes, then the
units with their names, and marks the current ones with a check; the empty
choice reads **no unit**. A unit fixed by the part's template leaves only the
prefixes in the menu. You do not type the unit, and `4k7` or `4.7uF` in the
number field is refused with a message. The Library Browser opens the **Edit
Component Details** modal for a measurement cell, and the component editor's
**Parameters** tab uses the same field, laid across its Value and Unit
columns. A unit this version does not know is shown as written and kept. Esc
closes an open menu and nothing else. Parameters that come from the class
template are marked **template** and cannot be removed there, except one you
added in this edit with its **+ name** offer and have not edited yet, which
keeps its **✕** until you change its value, unit or prefix; your own parameters keep their **✕**. If the **Internal PN** you type is already used by
another component in the library, the field turns red, says which table has
it, and the footer counts the problem; **Save** waits until the PN is unique.
A save the library refuses shows its reason in the same footer spot. In the
Library Browser and in the **Place Component** picker, **Add range filter…**
filters a measurement column with an operator (`≥`, `≤`, `=` or `between`) and
the same number-and-prefix field, compared in base units, so 4.7 kΩ and 4700 Ω match. Rows
whose cell is not a measurement in that unit are left out, and the filter says
how many ("N excluded: not a measurement in Ω."). **✕** removes the filter.

**The Library Browser tab.** The header line shows the library with its
component and table counts, the search field, the **Show** lifecycle filter
and **Add Component**. Saved changes that git does not hold yet show in a
warning banner under it with **Commit now**. The left column lists the open libraries and the
library's tables (**+ Class** adds a table). The grid's narrow **Sym** and
**Fpt** columns mark a row with an amber dot when it has no symbol or
footprint bound (a red dot when the bound one is missing; clicking an amber
dot opens the picker). Selecting a row opens its preview on the right: the
symbol and footprint drawings, **Edit Details**, **Pick Symbol…**,
**Pick Footprint…** and, under **⋯**, **Delete Selected** (which asks first).
In a narrow window the tab scrolls sideways.

**The component editor.** Opening a row shows its internal PN, version and
location, with the tabs General, Parameters, Supply, Datasheet, Simulation,
Pin Map and Alternates. General shows the symbol and the footprint (each with
**Change…**) beside the pin-to-pad table; clicking a pad cell overrides the
pad that pin lands on. The footer has **Reload saved version**, **Release…**
(not available yet), **Save & Close**, **Cancel** and **Save** (`Ctrl+S`).
While a typed value does not parse, the header says how many fields do not
parse (click it to jump to the first one), the field is outlined with its
error under it, and **Save** stays disabled with a tooltip naming the field.
A component of a read-only library shows a read-only footer with **Copy to
Library…**, disabled until copying a component to another library exists.

**Pin Map buttons.** Under the PIN TO PAD heading on General:

- **Match by number** drops every override, so each pin takes the pad of its
  own number. **Clear overrides** does the same. Both are greyed while there
  is no override.
- **Match by name** (once the symbol and the footprint are loaded) gives each
  pin the pad whose number equals the pin's name, with case and spaces
  ignored, as one undo step. Your own overrides stay unless you press
  **Replace my overrides too** after the run, and then only where a name
  matches exactly. A name that two pins share, or that two pads have (say
  `EP` and `ep`), is reported and left for you to pick by hand. So is a
  name whose pad another pin stays on after the run (by its number or an
  override), so a run never puts two pins on one pad.
- After the run a line says how many pins matched, how many are left without
  a pad and why, and which overrides were kept; a run that finds nothing
  makes no undo step. The pads it set are tinted.
- Near matches are only suggested, under **Suggested matches**, with **Accept**
  per row and **Accept all** (each one undo step). A pin that lands on no pad
  is offered the one free pad its name is near by the strongest of these
  rules: equal without `_ - . /` (`V_BUS`, `VBUS`); equal without leading
  zeros (`PA01`, `PA1`); one is the other plus a separator and more
  (`SBU1_A`, `SBU1`); an abbreviation, two letters or more from the same
  first letter in order and the same digits (`SH`, `SHIELD`). Two pads
  equally near, or one pad near two pins, are reported instead.
- **Accept** and **Accept all** check the pad against the map as it is
  then, not as it was at the run: when another pin is on it now (you typed
  that pad, removed an override that put a pin back on the pad of its own
  number, or an earlier suggestion of the same Accept all took it), the
  suggestion is not set and the report says which pin holds the pad. So an
  Accept never puts two pins on one pad either.
- Binding another symbol or footprint, or a re-read of the bound one, drops
  the report and its suggestions, which named the old pins and pads.
- Matched and accepted pads are stored as overrides, so they show
  **override** and are saved with the component.

To place a part, open a schematic sheet, then either:

- choose **Place ▸ Component…** (or **File ▸ Library ▸ Place Component…**,
  `P` then `P` in the default profile (`A` in Classic), or the Active Bar's
  **Part** button, which all open the same picker), select a part and press
  **Place**, or press `Enter` in the search field; or
- point at a part's row in the Components panel and press **Place** in its
  first cell, double-click the row, press **Place** in its details, or
  right-click the row and pick **Place**. The menu shows the key that places
  from it, the one your shortcut profile binds to accepting a placement
  (`Enter` in the default profile; Classic binds none); or
- point at a part in the Favorites panel and press **Place**, double-click
  it, or drag it onto the sheet.

**Favorites.** Point at a part's row in the Components panel and click the
star at the end of its first cell to keep the part in the Favorites panel
(the status bar's **Panels** list, Project group); a starred row keeps its
star lit, and clicking it again takes the part off. The panel lists the
starred parts in the order you starred them, each with its library, under a
search field that matches a part number or a library name. Favorites are
yours, kept in your preferences on this computer rather than in a project,
and starring is not an undo step. Each star or unstar is added to the list
your preferences hold, so a part starred in another Signex window open at
the same time stays starred. A starred part whose library is no longer
open stays listed in grey with the library it came from: open that library
again, or remove the part with the bin at the end of its row. A library
opened again under another spelling of its path is the same library to its
favorites when it is the same file: a `.` folder always, other letter case
only on a disk that ignores letter case. On a disk that keeps case, two
paths that differ only in case are two libraries.

The picker's header counts the open libraries and their parts. Its search
field and **Add range filter…** share the top row, and the list shows each
part's internal PN, lifecycle state, MPN and description.

The placed part's value is the row's **Value** parameter (any letter case,
so a class template's `value` counts). A row without one gives its MPN, and a
row with neither gives the symbol's comment. Rows that share one symbol, such
as the resistor values of a database library, each place with their own
value. Change Component, a part placed on a board and the `place_component`
and `change_component` commands take the value the same way. **Update from
library** leaves a placed part's value alone.

The part attaches to the cursor and follows it on the grid. While it is
attached:

- **Rotate and mirror** it with the keys that rotate and mirror a selection
  (section 13: `Space` rotates in the default profile; `X` and `Y` mirror). They
  turn the part on the cursor, not whatever is selected on the sheet.
- Press `Tab` to pause placement and open the pre-placement properties in the
  Properties panel: the value, the designator and the rotation. **Resume**,
  `Enter` or the form's **OK** goes on placing with your edits. `Esc` goes on
  placing without them: the part keeps the values it had when you pressed
  `Tab`, and stays on the cursor. A second `Esc` lets go of it.
- The Position X and Y in that form follow the cursor. Type a position (in
  the panel's unit; Y counts from the sheet's page origin) and press **OK** or
  `Enter`: the next object is placed there without a click. A field that is
  not a number is outlined and **OK** places nothing until it is fixed or
  cleared. `Esc` drops a typed position with the other edits and places
  nothing. The wire tool takes a Start and an End and places one straight
  wire between them. A typed position is used once; the object after it
  starts from the cursor again. Every placement tool has this form.
- With a sheet undocked into its own window, a paused tool belongs to the
  window you pressed `Tab` in, whatever the tool. Only that window's `Esc`
  resumes it; clicks and double-clicks on other sheets are ignored, and their
  Properties show the form read-only. `Tab` in a detached Properties acts on
  that window. Picking another tool in any window ends the pause.
- Click to place it. One click is one **Undo** step. The part stays on the
  cursor, and each further click places another copy with the next free
  designator (R1, R2, R3...). A designator typed in the `Tab` form is used for
  the next click and then counts up from it. If that designator is already on
  the sheet, the click uses the next free one and the Messages panel says so.
  A blank value in the `Tab` form is ignored: the part keeps its value.
  Pressing on the sheet while a part is on the cursor always places it; it
  never moves or selects what is already there.
  A part with several units places unit 1 under a new number at each click.
- Press `Esc` or right-click to let go of the part.

The part belongs to the sheet that was showing when you picked it. Switching to
another tab, or closing the sheet, lets go of it, and a click on another sheet
never places into it. A sheet written by a newer Signex is read-only in this
build: Signex says so in the Messages panel and does not attach the part. With
no schematic open, Signex shows a **Place Failed** notice instead.

### Importing a library

A component library made in another EDA tool can be turned into a Signex
library with a library converter. Signex ships no converter: each one is a
separate program you install, and Signex finds it on `PATH` (a program named
`signex-<format>-import`) or in the `SIGNEX_LIBRARY_CONVERTERS` variable, a
list of converter programs in `PATH` syntax. Open the dialog with
**File ▸ Import ▸ Library…**, with **Import…** at the top of the Library
Browser's library list, or with **Import library…** in the **Libraries**
section of a project's Project tab.

**Supported sources.** The dialog asks every installed converter what it
reads, so the kinds offered are the ones your converters name: library
files (one or several picked together), or a database link file, whose
database is read once during the import and never linked to afterwards. When
no converter reads the file you picked, the dialog says so, lists any
converter it set aside and why (for example one written for a newer Signex),
and offers **Look again** once you have installed one. **Next** stays off
until a converter reads every picked file.

**Where the library goes.** The new library is a folder, by default
`~/Signex/Libraries/<name>`, following the name until you change the
location. The folder must be new or empty, or hold a library you imported
before (see updating below); the dialog refuses any other folder, or a link,
and changes nothing in it. The library is mounted for all
projects, or only for the project when **Mount for all projects** is off
(off by default when you open the dialog from a project). Signex keeps the
library under version control from the start: the import is its first
commit, so a later update is one change you can compare or revert.

**Preview, import and the loss report.** **Next** runs the converter once
and writes the library into a hidden folder beside the one you chose
(`.<name>.signex-preview-…`), so step 2 shows what you will get: the parts
with their symbol, footprint and up to two alternate footprints, and for the
part you select its symbol and footprint drawn, its manufacturer and part
number, its suppliers and its parameters. **Report items** lists what the
converter approximated, dropped or skipped. Nothing goes into the folder you
chose until **Import**, which moves the previewed library there without
converting again. When that folder was created or changed after the preview,
Import refuses, says why and keeps the preview: empty or remove the folder
and press Import again, or go back. **Back**, **Cancel**, closing the dialog
and quitting Signex remove the hidden folder, and one a crash left is
removed the next time the dialog opens. If the move into your folder fails
half way and cannot be undone, the dialog says the library is split
between your folder and a `.<name>.signex-split-…` folder beside it and
removes neither: move the files together by hand, or remove both and import
again. Going back and changing the
name, folder, models or database means the next **Next** previews again.
The preview of an update only reads the source and lists the report items.
During the conversion **Cancel** stops after the current item and removes
what was written (an empty folder you chose is kept, emptied). When
it finishes, the result card says how many parts were imported, where the
library went, where it is mounted and which commit holds it. **View loss report** lists every item that did not come
across unchanged, grouped by how much was lost and by the converter's code
for the problem:

- **Info**: nothing was lost; the converter notes something, such as a
  default it applied.
- **Approximated**: the item was imported, drawn as close as Signex can.
- **Dropped**: the item was imported without part of it, such as a third
  body style.
- **Skipped** (an error in the report file): the item was not imported, for
  example a part whose footprint the source does not hold.

An import that skipped or dropped items says so on the result card. The
report is stored in the library folder as `import-report.json` and
`import-report.md`; **Save report…** saves a copy where you choose and
**Open report** opens it. Later, right-click the library in the Library
Browser's list and choose **View import report** to see it again. When the
converter fails, the dialog says why and shows the end of its error output.

**Updating an import.** Import the same source into the folder of a library
you imported earlier, and the dialog offers **Update this library**. An
update is one new commit: the converter deletes or overwrites only the items
it wrote itself, so rows and files you added to the library stay. It is
refused, before anything is written, when the folder has no version history,
when it has uncommitted changes (commit or discard them first), when the
library has unsaved changes open in Signex, and when a row you added has the
same part number as one the update would write. When the library has commits
of its own since the last import, the dialog warns that the update replaces
their content; the commits stay in the history. A failed or cancelled update
puts the library back to its last import. To change an imported part for
good, copy it into a library of your own.

**Quitting during an import.** Quitting Signex stops a running import at
once. Signex waits up to 10 s for the converter to stop, then for the
clean-up to finish: an update is put back to its last import, and a new
import removes what it wrote, before Signex exits. Whatever the converter
started is stopped with it, on Windows too.

**Licences of imported libraries.** An imported library keeps the licence of
its source. A converter records it in the library's manifest (the `license`
and `source` keys), and the Library Browser shows both under the library's
name. Converters may also write `LICENSE` and `NOTICE` files into the
library folder; Signex commits them with the library. Keep them with the
library when you share it.

### Normal and alternate (De Morgan) bodies

Some library symbols, mostly logic gates, have a second body that draws the
same part in its De Morgan form. Select a placed symbol and use the **Body**
row of **Properties**: **Normal** or **Alternate (De Morgan)**. The row is
read-only, with a tooltip, when the library symbol has no alternate body. A
symbol that stores Alternate but whose library symbol has none reads
"Alternate (not in symbol; drawn as Normal)" and can be set back to Normal.

Switching body redraws the symbol, and the netlist, ERC, exports and
hit-testing all follow the body shown. Pins that are not wired may move.
Signex refuses the switch, and says why in the **Messages** panel, when a
wired pin would be lost, moved, or land on a new connection; remove those
wires first. One **Undo** reverts a switch.

In the symbol editor, the toolbar **Body** buttons (**Normal**, **Alternate**)
choose which body is shown and which body new pins and shapes are added to.
**Both bodies** marks the selection as common to both; **This body only**
pins it to the body shown. Updating a library symbol from its library never
silently drops a placed symbol's Alternate choice: the update is refused when
it would disturb a wired pin, and otherwise the choice is kept.

With nothing selected, the symbol editor's **Properties** panel has two tabs.
**Symbol** shows a drawing of the current part and the symbol's name, UUID,
parts (the part stepper and the **Body** choice), Mirrored, the local colours
and the Reference field. **Pins** lists every pin with its number, name, type
and part: type in the filter to find a pin by number or name, pick a part
chip to list one part, and **+ Pin** arms the Add Pin tool. A row whose number
is empty or used twice on one body shows the number in red (the normal and the
De Morgan body may reuse the same numbers; a pin common to both bodies counts
on each); a pin with no name reads
*no name*. Click a row to select that pin: Properties shows its fields, under
a drawing of the pin whose labels light up as you point at the fields.
**‹ Pins** clears the selection and goes back to the list. Pin names and the
Hidden flag are edited in the pin's fields, or for many pins at once with
**Edit pins in table…**, which turns the list into a table (number, name,
electrical type, part, hidden, length, orientation) where each name is typed
in place and **Shown / Hidden** toggles; **Back to the pin list** returns.
A selected rectangle has a
**Width / Height** pair next to its Start and End corners; changing it moves
the End corner.

**Datasheets.** A part's Component Preview tab has a **Datasheet** tab that
holds one or more documents: a datasheet per manufacturer, an errata, an
application note. Each document is a URL or a pinned PDF, with an optional
label. **Add document** appends one; **Make primary**, **Up**, **Down** and
**Remove** reorder and remove them. The first document is the primary: it is
the one the schematic treats as the part's datasheet. Selecting a placed part
lists all of its documents in the Properties panel. A document left empty is
not saved.

**Library updates.** When a schematic opens and some of its placed parts are
older than their library rows, a library in the Personal workflow updates them
silently, except a part with a conflict (below). Otherwise **Library Updates
Available** opens, with a pill per change size (major, minor, patch) beside the
count. Its table lists each part: the designator and Internal PN, the library,
the version change (`1.4.2 → 2.0.0`) and a **Major**, **Minor** or **Patch**
pill. Instances of one part at the same version change share one row that
lists every designator (`R10, R11`), unless a field conflicts. Patch and minor
changes start ticked, major changes unticked. Parts that share one library
symbol share one tick. The checkbox in the table heading
ticks every row, or clears them all when every row is ticked. When both your
part and the library row changed a field, a line under the part shows
**yours** and **library now**; choose **Keep mine** (the default) or **Use
library value**, and answering ticks the part. **Update Selected Components**
updates the ticked parts, each answer in the same **Undo** step as its part;
**Skip All** and **Cancel** both close without updating. **Skip All** also
remembers the offered versions for that sheet, so the dialog does not offer
them again this session; a part is offered again once its library row moves to
another version. **Cancel** remembers nothing, and the dialog asks again the
next time the sheet is checked.

**Copy and paste.** Select items and use **Edit ▸ Copy** or **Edit ▸ Cut**,
then **Edit ▸ Paste**. The copy attaches to the cursor, centred on it and
snapped to the grid. The rotate and mirror keys turn the whole group about the
cursor (a single pasted part turns about the cursor too, not about itself), a
click places it as one **Undo** step, and the paste then ends: paste again to
place another copy. `Esc` or a right-click drops it. A pasted part keeps
its designator unless the project already uses it; then it takes the next free
number (a pasted `R2` becomes `R3`, the original stays `R2`), and the units of
a multi-unit part stay together. An unannotated `R?` stays `R?`. The
**Designators on paste** preference can instead keep every designator, reset
them to `R?`, or always take the next free number. Right after a branch switch
a copy that needs the numbers in use waits until the open sheets were read
again; when that takes more than 30 seconds, nothing is placed and Messages
says why. The
copy carries the library symbols its parts use, so it can be pasted into another
sheet; if that sheet already holds a different version of one of those symbols,
Signex says so in the Messages panel and the pasted parts use the sheet's
version. A group of more than 60 items follows the cursor as an outline.
**Edit ▸ Paste Special** (`Ctrl+Shift+V`) opens the **Smart Paste** dialog:
place one copy at an offset (in mm) or an array of copies with a step, give the
parts the next free designators or keep theirs unless the project already
uses one (a taken designator takes the next free number), and keep the
net labels (the pasted nets join the originals) or rewrite them with a pattern
such as `${Net}_${n}`; power nets are never rewritten, nor is a label named
after a power port or power label of the sheet you paste onto (a sheet entry of
that name is, as it does not join the port). The pattern needs `${n}`
for several copies and `${Net}` for several signal nets. If a rewritten name
already exists in the project, the dialog names it and **Paste** stays off until
you change the pattern or **Start n at**, so nets never join by accident. The
drawing on the right shows where the copies land, and you can drag the first copy to set the
offset. **Paste** puts every copy on the cursor; one click places them all as
one **Undo** step, and `Esc` cancels. A sheet written by a newer Signex is
read-only in this build, so nothing is pasted into it.

### Unions

A union is a named group of objects on one sheet. Select the objects and press
`Ctrl+G` (or right-click ▸ **Unions ▸ Create Union…**), type a name and any
tags, and press **Create**. On the sheet a union shows as a dashed outline with
its name on a tab; clicking any member selects the whole union. The **Unions**
panel (**View ▸ Unions**) lists the unions of the sheet or of the whole
project, filtered by name or `#tag`; each row selects, locks or hides its
union. A locked union's members cannot be moved, turned, edited or deleted
until you unlock it. Hiding fades the members on the canvas only: printing and
exporting are unchanged, and hiding is not an undo step. Details:
[SCHEMATIC_UNIONS.md](SCHEMATIC_UNIONS.md).

### Modules

A module names the parts that belong together, such as one regulator and
its inductor, capacitors and resistors. Modules belong to the project and
only say who belongs where; they change no net. Select the parts and choose
**Design ▸ Modules ▸ New Module from Selection** (or the **+** of the
**Modules** panel, **View ▸ Modules**, or right-click ▸ **Module ▸ New
Module from Selection**), then type its title. The part with the most pins
becomes its core (★). The panel lists every module with its core and part
count, and how many parts are in no module; click a module to select its
parts on the sheet. Its foot renames the module, sets the core from the
selection, adds or removes the selected parts, selects the members and
deletes the module; **Make Core** on a member row makes that part the core.
A part belongs to one module: adding it to another moves it, and Messages
says from where. Every action is one **Undo** step. Details:
[ERC_RULES.md](ERC_RULES.md#layout-policy-in-the-app).

**Paste array** (from the command palette, `Ctrl+Shift+P`) places many copies
of what you copied in a row or grid. Set **Copies**, the new copies placed
beside the original (1 to 999, so Copies 3 gives four in all), and the X and
Y **Spacing**, typed in the display unit; copy *k* sits *k* spacings from the
copied original. Under **Numbering**, **Count up label numbers** moves the
numbers in labels by the **Text increment step** per copy, and **Designators**
chooses what the copies' parts are numbered, as the **Designators on paste**
preference does. The preview draws the first copies on the sheet grid, with the
spacing marked. **OK** places every copy as one **Undo** step. The dialog closes
if you switch to another sheet.

### Reuse blocks (snippets)

A reuse block is a snippet: a piece of circuit saved with the **Save as
Snippet** command (`save_snippet`, from the command palette) into the
project's `snippets/` folder (or your library's). To place
one, pick **Reuse Block…** from the Active Bar's Sheet Symbol menu (or
**Place ▸ Ports & Connectors ▸ Reuse Block…**). A picker opens under the bar
with the same list as the **Snippets** panel: search by name, click a card and
press **Place**, or double-click the card. The block then follows the cursor
on the grid; `Space` turns it, `X` and `Y` mirror it, a click places it as one
**Undo** step, and `Esc` closes the picker or drops the block.

Its parts always keep their designators unless the project already uses
them, and then take the next free number, whatever the **Designators on
paste** preference says, so placing the same block twice never gives two
`R1`s. A plain paste keeps following the preference. Its net labels keep
their names, so a block's `SDA` label joins the sheet's `SDA` net; global
labels and power ports also join their nets across the project, as they
always do. Details: [SNIPPETS_AND_TEMPLATES.md](SNIPPETS_AND_TEMPLATES.md),
"The Reuse Block tool".

## 6. Wire

Wires connect pins and each other.

1. Choose the wire tool: **Place ▸ Wire**, or the keyboard shortcut. In the
   default profile (see [section 13](#13-keyboard-shortcuts)) press `P` then
   `W`, one after the other, or press `Ctrl+W`. With the Classic profile press
   `W`.
2. Click on the sheet to start a wire.
3. Click again to end it. The second click places the wire, with the corner
   the wiring mode gives it (for example an L that goes horizontal first, or
   one straight leg), and connects it. One **Undo** removes the whole wire.
4. The tool stays on with no wire in progress: the next click starts a new
   wire. To fix a corner and carry on drawing the same wire, press the add
   vertex key (`Insert`, `Alt+I` on macOS) instead of clicking.
5. `Esc` cancels the wire you are drawing. A right-click cancels it too and
   keeps the tool on; a second right-click ends the tool, as on a board.
   Shapes and sheets work the same way: the first right-click drops the
   corner you clicked, the next one ends the tool.

Wires snap to the grid while snapping is on. The status bar shows the active
tool.

A wire you start on the end or the middle of another wire takes that wire's
colour and width, so a red wire carries on red. A wire that only ends on it
keeps its own look, and a wire started on a plain wire stays plain.

Once you have placed parts (section 5), connect the wires to their pins.

A pin end placed or moved onto the middle of a wire joins it: Signex adds a
junction dot there. It adds none where the dot would join two of the part's
own pins, or where wires of different nets meet (overlapping, crossing, or
one ending there with no dot); in that case Messages names the pin and both
nets. A sheet saved by an older Signex or
another tool may have pins that touch a wire with no dot, which are not
connected. Signex leaves them as they are when it opens the sheet, and
Messages says how many there are. Choose **Tools ▸ Repair Pin Junctions** for
the sheet in view, or the link on that Messages row for the sheet it names, to
add their dots in one undo step. The Messages row follows the sheet: it goes
once no such pin is left, however the dots were added, and states the new
count when some are left.

Where two wires end on the same pin end, a part's or a power port's, Signex
adds a junction dot too, as it does where wires meet in a T. One wire on a pin
gets no dot.

![A resistor R1 with a wire from its lower pin to the net label SENSE](../assets/screenshots/guide-wired-symbol.png)

## 7. Label a net

A net label gives a wire a name. Wires with the same net label on the same
sheet are connected, even if they are not drawn touching.

A net label connects only on its own sheet. Two net labels named `SDA` on two
sheets are two separate nets. To connect across sheets, use a Port (a global
name, joined everywhere in the project) or a sheet entry wired to a pin on the
parent's sheet symbol. This is fixed; there is no setting for it. ERC warns
with "Local label name on other sheets" when the same net label name appears on
more than one sheet.

To follow a net across sheets, select a port, global label, hierarchical label
or sheet entry and run **Go to net partner on another sheet** from the command
palette; run it again to cycle through the other ends. The highlight commands
keep a net bright on every sheet while the rest fades, and step through its pins
and labels. Resting the pointer on a wire, pin or label shows its net, class and
pins (Preferences ▸ Editing ▸ Show net info on hover turns it off). See
[NET_NAVIGATION.md](NET_NAVIGATION.md).

1. Choose **Place ▸ Net Label**, or press `P` then `N` in the default profile
   (`L` in the Classic profile).
2. Click where you want the label. It is placed with the default text `NET`.
3. Press `Esc` to leave the tool, then double-click the label, type the new
   name, and press `Enter`.

### Editing text in place

Double-click a part's designator or value to edit it where it sits: type, then
press `Enter` to apply (one undo step) or `Esc` to cancel. The same editor opens
from the keyboard on the object under the pointer, or on the one selected part:
`F2` (Default profile) edits a label, a text note or a part's designator; the
Classic profile has `U` for the designator, `V` for the value and `F` for the
footprint. A part's footprint has no text on the sheet, so its editor opens at
the part. A command with nothing to act on says so in the Messages panel.

### Editing a wire or a text note in Properties

Select one wire or bus and its **Location** shows **Start** and **End**, each
an X / Y row in the panel's unit (Y counts from the sheet's page origin), and
the **Length** they make. Type a value and press `Enter`: Start moves only the
start point and End moves only the end point. The other end stays where it is,
wires attached at the moved end do not follow, and a straight wire may turn.
Each value is one undo step, and Length follows. A new end on another wire
gets a junction, as a drawn wire does.

Select one text note and its **Text** box takes several lines (`Enter` starts
a new line). What you type is applied as one undo step when the box loses
focus (`Esc`, or a click outside it), on `Ctrl+Enter`, or when you select
something else. Moving the pointer out of the box applies nothing. Typed text
is never lost: a save, a tab switch or closing the tab applies it to its own
sheet first. **Rotation** (0°, 90°, 180°, 270°) and **Justify H** / **Justify
V** are switches; a click sets the value at once, one undo step each.

### Editing several objects at once

With more than one object selected, Properties lists the fields they share, a
group each for parts, labels and wires. A value the objects disagree on reads
`<mixed>`. Type a new value and press `Enter` (or flip a checkbox) to set it on
every object of that group in one undo step. Parts offer value, footprint, DNP,
In BOM, On board and their custom parameters; labels size, justification and
rotation (0, 90, 180 or 270); wires width, picked from the Smallest, Small,
Medium and Large presets or typed as an Exact Width in the panel's unit. Label
text is not edited in bulk,
because giving labels one name would merge their nets. Value, footprint and
parameter edits skip locked parts and the Messages panel says which; DNP, In BOM
and On board apply to locked parts too. An empty parameter value removes that
parameter from every selected part.

### Bus labels

A bus carries the signals its label names. Put a label on the bus (anywhere
along it) with one of these forms:

| Label | Signals it carries |
|---|---|
| `D[0..7]` | `D0`, `D1`, ... `D7` |
| `D[7..0]` or `D[7:0]` | the same eight signals, written high to low |
| `{SDA SCL}` | `SDA` and `SCL` (a group; items are separated by blanks) |
| `{A[0..1] CLK}` | `A0`, `A1` and `CLK` (a group may hold ranges) |

Numbers are plain unsigned integers without leading zeros (`D03` is not the same
signal as `D3`), and matching is case-sensitive (`d3` is not `D3`). There is no
space around the numbers or around
the label, a range needs a name before the `[`, and nothing may follow the `]`
(`D[0..7]A` is refused). A bare name such as `VCC`
is a net label, not a bus label.

Unlike wires, which need a junction dot to join at a T, bus segments join wherever
one ends on another (at its end or along it), dot or not. A bus never joins its
signals together. A wire that leaves the bus through a
bus entry connects to a signal only through its own net label, so label each
entry wire with one signal of the bus (for example `D3`). ERC checks this, see
section 9.

### Buses across sheets

A sheet pin, a Port (global label) or a hierarchical label can carry a bus: name
it with a bus label such as `D[0..7]` and place it on a bus. The signals join
one by one, never the bus as a whole:

- A bus sheet pin joins the hierarchical label or Port with the same bus name on
  its child sheet. `D[0..7]` and `D[0..3]` are the same bus at two widths; the
  signals both name (`D0` to `D3`) join, and ERC reports the width mismatch,
  naming the pin and the port.
- A Port bus joins every Port bus of the same name in the project, signal by
  signal. ERC reports a Port bus that appears at two widths in the project
  (`D[0..7]` and `D[0..3]`), since only the shared signals join.
- A local net label bus never leaves its sheet.

A signal joins through the net label on its bus-entry wire, so each side needs
its entry wires labelled. A group (`{SDA SCL}`) joins only a group with the same
content. Still to come: a bus joined to another bus by geometry across sheets,
and bus-aware rendering of the pin (see #1049).

### Timing lanes and nets

Each named lane of a timing diagram on a sheet stands for a net. Properties ▸
**Lanes and nets** lists the lanes of the selected diagram with the net each
one has:

- **auto (SCK):** a net carries the lane's name, or exactly one net does
  when case is ignored. The sheet's own nets are asked first, then the
  project's.
- **A net with the bound pill:** you picked it. Open the lane's list to bind
  it to any net or bus member (a bus `D[0..7]` offers `D0` to `D7`); "auto"
  or "no net" at the top of the list removes the binding. Each pick is one
  undo step.
- **2 matches · choose:** two nets match ignoring case (`HOLD_N` and
  `Hold_N`). The lane is never bound by itself; the line under it says which
  nets and where, and its list shows them first.
- **A net with the stale pill:** the lane was bound under another name and
  has been renamed since. The binding stays on its net and never moves to
  another lane; **Keep for DQ2** records the new name in one undo step, and
  picking a net again rebinds it too.
- **no net:** nothing matches.

On the canvas, rest the pointer on a lane to light its net, with a line
such as "SCK lane ↔ net SCK · 2 pins (U2 PA5, U5 CLK)"; it goes when the
pointer leaves. Click a lane of the selected diagram to highlight its net on
every sheet, and, with **Tools ▸ Cross Select Mode** on, the net of the same
name on the board. The other way, highlighting a net or selecting one of its
wires or labels lights the lanes that stand for it, and dims the diagram's
other lanes. ERC reports a lane that matches no net and a stale binding as
information (see [ERC_RULES.md](ERC_RULES.md), "Timing lanes"). From the
command line or an agent, `bind_timing_lane` binds a lane and
`query_timing_diagrams` lists each lane's net ([CLI.md](CLI.md), "Timing
lanes and nets").

### Net colours

The net colour palette (`F5` in the default profile, or **Net Color...** in the
sheet's right-click menu) lists every net on the active sheet named by a net
label or a power port (a supply net such as `+3V3` with no label is listed
too; a power flag names no net), coloured nets first, then by name. It opens
centred, not at the pointer; the Active Bar's Net Color menu colours the net
under the pointer. Type in **Filter nets** to narrow the list.
Click a row to open its chooser: a swatch colours the wires and junctions of
that net, **Clear** takes the colour off, and **Custom…** opens the colour
picker (swatches, R / G / B, **Hex**, and the old and new colour side by side).
**Use Color** colours the net on the sheet the picker was opened from; if
another sheet is active by then, nothing changes and the Messages panel says
so. **Clear all colors** at the foot of the palette clears the active sheet
only. After **Clear** or **Clear all colors**, a toast in the palette says
what was cleared; its **Undo** takes the clear back while it is still the
sheet's newest edit, and the toast closes after a few seconds. Each colour
change is one **Undo** step and is saved with the sheet. A
sheet written by a newer Signex is read-only in this build and keeps its
colours.

## 8. Annotate

Annotation gives every symbol a unique reference designator such as `R1`, `R2`.
It acts on placed symbols, so with none on the sheet there is nothing to
annotate (section 5).

- **Tools ▸ Annotation ▸ Annotate Schematics…** opens the annotation dialog.
  Its right side lists the proposed changes (current and proposed designator
  for each symbol). Press **Accept Changes** to apply them, then **Close**.
- **Tools ▸ Annotation ▸ Annotate Schematics Quietly** (`Alt+A`) applies the
  changes without opening the dialog.
- **Reset & Renumber** in the dialog, or **Force Annotate All Schematics**
  (`Shift+Alt+A`), renumbers everything from scratch.

When a run went on without a sheet of the project (its file is missing, could
not be read, or is outside the folder of the sheet that places it), a notice
names the sheet and says why. New designators may then repeat the ones on that
sheet: put the sheet right and check for duplicates before you update the board.

By default a placed part takes its reference letters from the library symbol
(`U?`, `R?`). A project can instead follow a designator standard: right-click
the project in the Projects panel and choose **Project Options...** (or press
the gear on the project's card at the top of the panel), then pick a
**Designator standard** (IEEE 315, DIN 40719-2, IEC 81346-2 or IEC 81346-2
(full); the standard is published as EN IEC 81346-2). New parts then get the standard's letters for their
component class, for example a diode is `D` under IEEE 315 and `V` under DIN
40719-2. Power ports and flags keep their `#` references, and a class the
standard does not name (such as Generic, or a crystal under EN IEC 81346-2)
uses the symbol's own letters. Annotate does not number a power port, so one
placed in Signex keeps the literal reference `#PWR?` and appears in the
netlist listing as `#PWR?.1` on its net; that is not a part left
unannotated. EN IEC 81346-2 uses its single-letter main
classes. EN IEC 81346-2 (full codes) uses the three-letter class codes, for
example `QAC` for a transistor, and each code is numbered on its own
(`QAC1`, `QAC2`). The project stores `QAC1`; the schematic and PCB canvases,
the BOM, the netlist, the PDF and the board and fabrication outputs
(IPC-2581, ODB++ and the board STEP model included) show it with the
product-aspect sign, `-QAC1`. The IPC-D-356 test netlist is the exception: it
writes `QAC1`, because its 6-character field would cut `-QAC100` into
`-QAC10`. Typing `-QAC9` as a reference stores `QAC9`. A spreadsheet program
may read a pick-and-place or BOM CSV cell that starts with `-` as a formula;
import the file as text, or set the designator column to text, to keep
`-QAC1`. The codes for display (`PH`), sensor (`B`) and battery (`GBA`) are
provisional and may change. The letters and the pages of the standards they
come from are listed in
`docs/architecture/designator-standards.md`. Editing a reference by hand always
wins, and **Library designator** switches the project back to the default.
The choice is saved in the project file when you save the project.

Parts that are already placed keep their prefix when the standard changes.
**Re-prefix to standard** in the Annotate dialog applies it to them (the button
is disabled while the project follows no standard). It first shows a list of
the changes (each part's old and new prefix, how many parts across how many
sheets, and how many parts stay as they are); nothing changes until you press
**Re-prefix**, and Cancel or Esc changes nothing. Confirmed, every part gets the
standard's letters for its class and is renumbered, across the whole project,
as one undo step: **Ctrl+Z** on any sheet the run changed undoes it on all of
them (the Messages panel names those sheets; on a sheet the run did not change,
Ctrl+Z undoes your previous edit instead). Sheets that are not open are loaded
in memory and stay unsaved like any edited sheet: nothing is written to disk
until you save, and undo reverts them too. Once such a sheet is saved, undo of the
run is refused for every sheet and the Messages panel names it. If a sheet cannot be read, the run stops
before anything changes and the Messages panel names that sheet; fix it and
press the button again. If one sheet cannot be converted while numbering, the
whole run is undone and cannot be redone.

The component class comes from the library row the part was placed from, which
the sheet file stores. For a part on a sheet saved before the file kept that
link, the row is found through its library symbol instead: when every mounted row
binding that symbol has the same class and prefix override, that is the
answer (the list marks such parts "matched by symbol"); when they disagree the
part is left alone.

A part is left alone, and listed in the Messages panel, when it has a locked
unit (the lock column, or the symbol's own lock), sits on a read-only sheet,
was not placed from a library row, comes from a library that is not mounted or
whose row is gone, has a per-placement designator, or carries a prefix you
typed yourself. A prefix counts as typed by you when it is one that no
standard, no library row override and no library symbol would issue for that
part. That is all that is detected: a prefix you typed that happens to equal
one of those letters cannot be told apart from an issued one and is rewritten,
which is why the confirm list shows every change first. Power ports and flags
are never touched. The PCB is not updated: its references keep the old
designators, as after Annotate.

A library row can pin its own letters with a text parameter named
`designator_prefix` (ASCII letters only, for example `ZD`; it is upper-cased).
It beats the standard for new placements and for Re-prefix, but never a
reference you edited by hand, and never a `#` power part. A value that is not
letters only (digits, spaces or `#`) is ignored and reported in the Messages
panel. The parameter editor does not offer a way to name a custom
parameter yet, so the key has to be set in the row data directly.

Parts of the dialog are marked in the dialog itself as not active yet (the
multi-sheet columns and the parameter-matching checkboxes).

### Find and Replace

**Edit ▸ Find** (`Ctrl+F`) and **Find and Replace** (`Ctrl+H` in the Signex Standard
profile) search the text of labels, text notes, designators and values. The
**Find / Replace** switch in the dialog's header changes between the two in
place. The pill inside the Find field counts the matches. The three toggles
beside it choose how the text matches:

- **Match case** (`Aa`): upper and lower case differ. Off, case is ignored.
- **Whole word** (`ab`), on by default: a match may not touch a letter, digit
  or `_` on either side, so `VOUT` does not find `VOUT_3V3` or `VOUT_SENSE`.
  Turn it off to find text inside longer names.
- **Regular expression** (`.*`): the Find text is a regular expression, and
  the replacement may use its groups (`$1`, `${name}`). An invalid expression
  marks the field and finds nothing. An expression is used as typed, spaces
  included; plain Find text drops the spaces at its ends.

The **Scope** switch chooses how far the search reaches:

- **Sheet** searches the active sheet only.
- **Project** searches every sheet of the project, including sheets you have
  not opened. A sheet that cannot be read, or that was written by a newer
  Signex and is read-only in this build, is not searched; a warning line under
  the results says so and the Messages panel names it.

Results are grouped by kind (Net Label, Text Note, Designator, Value), each
with its matches highlighted and its sheet in the right-hand column. Click a
result to open its sheet and zoom to the item; the footer reads "Match 2 of 5".
`F3` steps to the next result and `Shift+F3` to the previous one (in both
profiles), wrapping at the ends. A sheet placed more than once shows one
designator result per placement, labelled "placement 2 of 3".

In Replace mode every result has an include box, all set at first, and shows
what it becomes (`VOUT → VOUT_3V3`). The primary button counts the included
results ("Replace 1 of 5") and replaces only those; a cleared row stays as it
is. Changing the Find text, a toggle or the scope sets every box again.
**Replace Current** replaces the selected result.

**Replace Current** and **Replace All** replace only the matched text, not the
whole field. A Replace All is one undo step; in **Project** scope `Ctrl+Z` on
any of the changed sheets reverts every one of
them together. If one of those sheets was edited afterwards, the undo is
refused and the Messages panel names the sheet; undo the newer edit first.

A replace never writes a sheet you have not opened. It loads the sheet, changes
it in memory and leaves it unsaved, like any other edit, so save it (or discard
it) when you are ready. The Messages panel logs "Replaced N on M sheets" and
names them. The text replaced is always read from the sheet as it is when you
press Replace, never from the search results, so an edit made after the search
is not overwritten with stale text. If you open, save or close a document, or close the
project, while a project Replace is still reading the sheets, it is cancelled with a
Messages line and changes nothing; run it again.

### Find Similar Objects

**Edit ▸ Find Similar Objects…** (`Shift+F`, or the right-click menu) starts
from the object under the cursor, or the one selected object. The dialog lists
its properties with the object's value for each, and a **Same** / **Any**
choice: **Kind** starts at Same and the rest at Any, so at first every object
of the same kind matches. A placed part reads as **Part**. **Current sheet**
counts the matches on the sheet; **Whole project** also counts them on the
project's other sheets, including closed ones. **Select N** selects the matches
on the dialog's own sheet; matches elsewhere are listed in Messages, one row
each (the first 50, then a count of the rest), and a row's **Show** opens its
sheet and selects the object. Opened on a
board, it searches that board.

### Search everywhere

The command palette (`Ctrl+Shift+P`) is also the project's search box. Type a
designator, a net name or a sheet name and the palette lists, besides the
commands and panels:

- **Designators** from every sheet of the project, including sheets you have
  not opened. A sheet placed more than once gives one row per placement,
  labelled "placement 2 of 3".
- **Nets**, from the project's connectivity. A net's row jumps to one of its
  terminals.
- **Sheets**: child sheets that the project's page list does not name, and a
  row for each placement of a sheet that is placed more than once. A page
  placed once is already listed as a file.

Choosing a row opens its sheet at that placement, selects the item and zooms
to where it is now. This only moves the view; nothing in any document changes.

The designator, net and sheet rows come from an index the palette builds in the
background when it opens, so for a moment after opening it may show only the
active sheet's designators. The index is rebuilt when documents change, and
rows from the index of a different project are never shown. If a row points at
a sheet that has since been renamed or deleted, the Messages panel says it
could not be opened and nothing else is opened in its place; if the symbol is
gone but the sheet is still there, the sheet opens and the Messages panel says
the item is no longer on it.

The palette opens in the title bar's search field: you type in the field
itself, its key cap reads `Esc` while the palette is open, and the results hang
just under it. A typed query lists the group with the best match first (a net
name puts **NETS** first); with nothing typed, commands come first. The footer
says how many rows matched. When the window is too narrow to show the field
with its whole placeholder and key cap at the current text size, the field
becomes a search icon button beside the theme toggle, so a larger text size
switches to the button on a wider window; click it, or press the palette's
shortcut, and type in the box at the top of the results.

## 9. Run ERC

ERC (electrical rules check) scans the design for wiring mistakes, such as
pins that connect nothing or two outputs wired together.

1. Press `F8`. This runs the check on the project immediately.
   Alternatively choose **Project ▸ Electrical Rules Check**, which opens a
   dialog where you can set the severity of each rule and press **Run ERC**.
2. The **ERC** panel opens with the results, as a tab beside **Messages**
   in the bottom dock. At its top are the **Run ERC**
   button, with its key, and three count tiles for errors, warnings and info.
   Press a tile with findings to list only that severity; press it again to list all. A
   clean run shows "No problems found." with what it checked.
3. The findings are grouped by rule: each group's heading shows the rule, its
   severity letter (`E` error, `W` warning, `I` info) and how many findings
   it holds; click the heading to fold the group. Each row shows its severity
   letter, the message, and the sheet and position. Click a row to jump to
   the item on the canvas. Hover a row, or select it, for its buttons:
   **Show** selects and frames the item; **Add No-Connect**, on an unused
   pin, places a no-connect marker on that pin; **Waive net**, on a finding
   about a net, waives the rule for that net; **Waive** asks for a reason, then waives that one
   finding. Waived findings and nets are listed in the **Waived** group at
   the end, each with **Restore**.
4. To empty the list, press the clear button in the panel's title bar (its
   tooltip says "Clear the ERC results"). It shows once ERC has run.

Besides wiring mistakes, ERC runs completeness checks (a part with no
footprint or value, an unannotated designator, a single-pin net, a net with no
driver, an off-grid pin), and a finding you accept can be **waived** with a
reason instead of switching its rule off. The rules, their default severities
and the waiver rules are in [ERC_RULES.md](ERC_RULES.md).

ERC also checks buses (section 7): a wire from a bus entry with no net label,
a label that is not one of the signals the bus carries (for example `D33` on
`D[0..7]`), a bus with no valid bus label, a label on a bus that looks like a bus
name but is malformed (such as `D[0 .. 7]`, anywhere along the bus), and two names
on one bus that carry
different signals (`D[0..7]` and `D[8..15]`) are each reported as warnings. A
bus-name label placed on a wire instead of a bus is also a warning: it still
names that wire's net, which is almost always a mistake.

The **Messages** panel (**View ▸ Messages**) is the application's runtime
log, not the ERC results. Read ERC results in the ERC panel.

Before you run the check the panel shows
"Run ERC to populate project-wide diagnostics". Run `F8`
again after each round of edits. Until you do, the panel keeps the last run's
results and warns "Results may be out of date": a finding whose part, wire or
label you have deleted disappears from the panel and the sheet, and **Undo**
brings it back. A wire that was split or merged can still show or hide a
finding until the next run, so trust only a fresh run.

In the picture below the check has run on the sheet from section 6. The wire
ends on the lower pin of `R1`, but the upper pin connects to nothing, so the
**ERC** panel lists one warning in the "Unused pin" group; its row offers
**Add No-Connect**.

![The ERC panel at the bottom of the window listing one unused-pin warning for R1](../assets/screenshots/guide-erc.png)

### Schematic layout rules

**Design ▸ Schematic Layout Rules…** opens the ERC dialog on its **Layout**
page. Under **Net drawing policies** choose how nets are drawn: a default for
every net, then a row per net class or net, each **Direct** (one wired tree
per sheet), **Label** (a net label at each pin), **Power** (power ports) or
**Port** (sheet ports across sheets). The default is **None (not checked)**.
A net row wins over its class row, and a class row over the default. Under
**Sheet rules** choose a template, a sheet size or "All other sheets", then
its minimum spacing between part bodies and its keepouts, areas no part may
cover, in mm from the top-left corner of the frame's inner border. **Apply**
stores the page as one **Undo** step. To draw a keepout instead, choose
**Draw on a sheet** (or right-click the sheet ▸ **Sheet Rules ▸ Draw
Keepout**) and click two corners on the sheet; **View ▸ Show Sheet Keepouts**
shows them dashed. Right-click a wire or label ▸ **Drawing Policy** sets its
net's policy at once. The findings are listed under **Layout policy** in the
ERC panel; their **Edit Drawing Policy…** and **Edit Sheet Rules…** buttons
open the page on their rule. Details:
[ERC_RULES.md](ERC_RULES.md#layout-policy-in-the-app).

## 10. Save

Press `Ctrl+S` or choose **File ▸ Save**. Signex writes the sheet to its
`.snxsch` file. **File ▸ Save As…** saves a copy under a new name. Both are
greyed out when no schematic is open.

Edits are held in memory until you save. Undo is `Ctrl+Z` and redo is
`Ctrl+Y` or `Ctrl+Shift+Z`.

**A file another program changed.** When a save finds that the sheet's file
changed on disk since it was opened or last saved, nothing is written and the
**File Changed on Disk** card asks: **Save As…** writes your document to a new
file, **Overwrite** replaces the file with your document, **Reload from disk**
loads the file and drops your unsaved edits, and **Cancel** keeps everything as
it is (the next save asks again). A symbol (`.snxsym`) or footprint (`.snxfpt`)
file holds several primitives, so its save, with `Ctrl+S` or with **Save As…**
onto its own file, merges your edits into the file on disk: a primitive another
program changed that you did not edit keeps their version, with no card. Only
when the other program changed a primitive you changed too does the card ask,
naming that primitive. There **Overwrite** writes your version of what you
changed and still keeps their other changes (Messages names what was replaced),
**Reload from disk** loads the whole file into the editor with an empty undo
history, and **Save As…** writes the editor to a new file. The file on disk is
not touched while the card is open; saving other documents works as usual.

**Closing a project with unsaved edits.** **Close Project** lists every
unsaved document of the project with what it is (Schematic, PCB, Project
settings, Library, Component). **Save All** (or `Enter`) saves them and closes
the project; **Discard All**, alone at the left, drops the edits; **Cancel**
(or `Esc`) keeps everything open. A document another open project may use
stays open, and the dialog says so. While a sheet cannot be read, Discard All
is not offered and the dialog says why.

**Removing a file from the project.** Right-click a file in the Projects panel
and choose **Remove from Project**. Pick a card, then press the button:
**Exclude** keeps the file on disk (and in Git, when the project folder is a
repository) and only takes it off the project's list; **Delete file** also
moves it to the Recycle Bin (Windows) or the Trash (macOS, Linux), and
Messages says where it went. Signex never deletes a file permanently: where
there is no bin (a network share) or the move fails, Delete refuses and the
file stays. When the file has unsaved edits, or a folder holds files that do,
the Delete card names them (the first three, then how many more), also when
their tabs are closed: Delete does not save them, so they are lost. **Cancel**
keeps everything. A library is not deleted while its parts, symbols or
footprints have unsaved edits; its card says which to save or close first.
Exclude is selected when the dialog opens;
`Enter` does nothing here, only the button acts. A choice that does not apply (the file
is placed by another sheet, it is a shared library, or it is not a page of the
project) is not shown, and a note says why.

**Library saves are different.** A component library (`.snxlib`) is a git
repository, and each library save writes the file and then commits it. If the
write succeeds but git refuses the commit, the change is still saved. The
Messages panel says "Saved, not committed" once per cause, and the Library
Browser shows a banner, "Uncommitted changes: N saved file(s) not in version
control" with the cause and a **Commit now** button that retries the commit.
The next successful commit records the pending files too.

**Footprint changes in History.** **Show differences…** in the History panel
shows a footprint file (`.snxfpt`) with each embedded 3D model as one line, its
encoding, size and the start of its SHA-256, the same line `git diff` shows in
the library's repository, so a changed model reads as that line before and
after instead of thousands of lines of model data. The size and SHA-256 are
those of the model the data holds; if the file's own `hash` or `size` line
says otherwise, the line says it does not match. Line numbers count the
lines as shown. A footprint file without a model, or one that is not valid
TOML, shows every changed line as stored, and so does a change inside a
model's data that leaves the model the same, under a note saying so.

**Where a new library goes.** **New Library…** suggests
`<project folder>/<project>-lib/<project>-lib.snxlib`: a folder of its own, made
when the library is created, so that a library with version control gets its own
repository and never touches the project's. After you pick the path, the
**New Library** dialog shows it and asks whether the library gets version
control (**Enable version control (Git)**, off by default) and, with Git on,
**Use Git LFS for binary 3D models** (greyed while Git is off). If you turn on
version control and pick the project folder itself while the project is already
under version control, **Create Library** is refused: the dialog stays open with
the reason in a red banner, **Create Library** is greyed, and nothing is
written. **Choose another location…** in the banner closes the dialog and opens
the save-as picker again (the version-control switches start off again there),
or turn version control off to create the library where it is. A library with
version control off at the
new subfolder default is not committed by the project's own repository: its
edits stay untracked by Signex in the project repo.

A sheet written by a newer Signex opens read-only. Its tab shows a muted
"read-only" label (the tooltip gives the reason) and a badge sits in the corner
of the canvas. Edits to it are refused and the tab never turns dirty, so there
is nothing to lose at save time. Messages says once per opened sheet which file
was not changed. Open the file in the newer Signex to edit it.

## 11. Export PDF and BOM
The PDF is under **File ▸ Export**; the BOM, netlist and ERC report are under **Tools ▸ Reports**. Both need a schematic open.

**PDF**

1. Choose **File ▸ Export ▸ PDF…** (or press `Ctrl+P`).
2. The **Export PDF** window opens on one screen: the sheets as thumbnails on
   the left, the page in the middle, the settings on the right. Tick the sheets
   to print under **Sheets** (an unticked sheet's thumbnail is dimmed), choose
   the pages, the page setup and the colour under **Output**, and the variant.
   **Watermark** prints DRAFT, CONFIDENTIAL or your own text over the pages
   (off by default; the preview shows it), **PDF Layers** lets a PDF reader
   switch groups such as wires or parts on and off, and **Bookmarks** adds one
   bookmark per sheet, per part or per net. The rarely changed sections start
   folded and show a summary.
3. Press **Export PDF…**. A save dialog titled **Export PDF** opens in the
   project's folder with the name `<project or document>.pdf` (`schematic.pdf`
   only when neither is known). Choose where to save. When the file is written,
   the footer of the export window names the written file (a long path is
   shortened in the middle; the Messages panel has the full path) and
   **Cancel** becomes **Close**. Changing a setting brings the page count back.

**BOM (bill of materials)**

1. Choose **File ▸ Export ▸ Export BOM…**. (**Tools ▸ Reports ▸ Bill of
   Materials…** opens the BOM Studio tab of the project instead.)
2. The Bill of Materials dialog opens on the table. The toolbar holds the
   **Filter lines** field, the **Variant** picker, the **Grouped** /
   **Ungrouped** / **Flat** switch and, when validation finds something, a
   chip such as **2 warnings** that opens the **Rules** tab. The filter only
   hides lines on screen; the file always lists every line. Click a column
   head to sort, drag it to move the column, or drag the line between two
   heads to resize. Lines a validation rule flags are tinted, with a mark in
   the line-number column.
3. The Properties side bar has three tabs. **General**: **Include not-fitted
   (DNP), excluded-from-BOM and off-board parts** lists the parts a BOM
   leaves out (DNP parts and parts the variant marks not fitted, parts
   excluded from the BOM and parts not on the board) instead of leaving them
   out, and **Format** picks CSV, XLSX or
   HTML. **Columns**: the ticked columns are exported, in the order shown;
   drag a ticked column by its grip to move it. **Rules**: the validation
   rules and the issues they found; click an issue to select its line.
4. The footer shows how many lines are shown, how many parts the BOM lists
   and, with a price column, the total. Press **Export CSV…** (or **Export
   XLSX…** / **Export HTML…**) and name the file in the save dialog, or
   **Cancel**. Issues never stop the export.

A schematic without placed parts produces an empty BOM.

Export save dialogs open in the project's folder, **File ▸ New Project** beside
it, and **Save As** in the document's own folder. With no project open, or for
the bundled Sample Project (which lives in the app's config folder), the export
and New Project dialogs leave the folder to the operating system.

**Tools ▸ Reports** also offers **Netlist (.NET)…** and **ERC Report…**.
When some pages cannot go into the netlist (a missing or unreadable sheet file,
a sheet cycle), the netlist export stops and lists them with the reason.
**Cancel**, the default, writes nothing; **Export anyway (incomplete)** writes
the partial netlist and reports the omitted pages in the Messages panel.
The ERC report writes the results of the newest ERC run and does not run ERC
itself: run it first (section 9), or the menu says so and writes nothing. A run
of another open project does not count for the project in view. It
lists the rows the ERC panel shows, and when you have edited the sheet since the
run it says so in the file and in the Messages panel. The
save dialog is titled **Export ERC Report**, proposes
`<project or document>-erc-report.html` (`erc-report.html` when neither is
known), and the extension you choose sets the format: `.html`, `.pdf`, `.json`, `.csv` or
`.txt`. See [ERC_REPORT.md](ERC_REPORT.md).

### Title block, project parameters and special strings

The title block of every sheet is filled from **project parameters**. Open the
project's **Project** tab (project tree, **Project Options**) and choose
**Parameters**: the **Title block** group (title, document number, revision,
date, company, drawn by, checked by, approved by, author, engineer,
organization and address 1 to 4) applies to every sheet, and
the **Variables** group holds your own name/value pairs (the project
variables). A name is letters, digits and `_`, not starting with a digit, and
is not `pi`: expressions read that as the constant π, so a new variable named
`pi` is refused with a line in **Messages** (this holds for sheet variables
too). A file that already has one keeps its value, and **Messages** says so
each time the file opens; rename it to use its value. Add
one with the Name field and **Add** at the end of the list, remove one with ×
on its row, and rename one by typing over its name and pressing Enter. A value
that is an `=` expression shows what it evaluates to, or why it does not, under
its row. A rename changes only
the project's name for the value: sheet text that uses the old name as a special
string, and a sheet value with the old name, keep it and stop showing the
project value until you change them, which the row warns about before you press
Enter. The filter above the
list finds a row by its name or value, and a group's header folds it shut.
Edits there are undoable with `Ctrl+Z` and are saved to the `.snxprj` with
`Ctrl+S`.

A sheet's own parameters are in one list: click an empty spot of the sheet so
the **Properties** panel shows **Document Options**, and open its
**Parameters** tab. Each row shows its current value. Type in **Filter
parameters** to show only the rows whose name holds that text; the **All**,
**Parameters** and **Rules** chips carry their counts (a sheet has no rules
yet, so **Rules** shows an empty card). Click a group's header to fold it.

- The **Title block** group: **Title**, **Document No.**, **Revision**,
  **Date**, **Company**, **Drawn By**, **Checked By**, **Approved By**,
  **Author**, **Engineer**, **Organization** and **Address 1** to
  **Address 4**. Type a value and press `Enter` to apply it; each applied
  field is one undo step, and the title block on the sheet shows it. A field
  you leave empty is not saved and reads *Not set*. While the sheet leaves a
  field empty and the project has a value, the row shows the project's value
  greyed with a **project** pill; typing a value overrides it for this sheet.
  Clear the field to fall back to the project's value.
- An empty **Date** with no project value shows today's date, greyed, and
  its name says `(today)`; nothing is saved for it, so it always shows the
  current day. Type a date to store it.
- The **Built-in** group is read-only: **Document Name**, **Sheet Name**,
  **Sheet Number**, **Sheet Count**, **Project Name**, **Current Time**,
  **Current Date**, **Time**, **Document Full Path** and **Modified Date**.
  The clock rows show the time the panel was last refreshed, to the minute;
  **Modified Date** is the date the sheet's file was last read from disk or
  saved. A row with no value is empty.

Every row name is also a special string you can type in any text, note or
title block: `${Title}`, `${CompanyName}`, `${DrawnBy}`, `${Author}`,
`${Address1}`, `${CurrentDate}`, `${CurrentTime}` (or `${Time}`),
`${ModifiedDate}`, `${DocumentFullPathAndName}`, `${DocumentName}` and
so on. The names are matched exactly, before any variable of the same name.

A sheet has its own variables too, in the **Sheet variables** group of the
same tab. Type a name, press **Add variable**, type the value and press
`Enter`; the ✕ button deletes a variable. A sheet variable replaces the
project variable of the same name on that sheet only; it is saved in the
`.snxsch`.

A value that starts with `=` is an expression: `= VCC / 2` with `VCC` set to
`3.3V` shows `1.65V`. An expression may use other variables, units and the
functions of the footprint parameters. The value you typed is what is saved;
the result is what is drawn; in the Parameters list it shows in a pill beside
the field. A value that does not evaluate (an unknown name, or two variables
that refer to each other) is drawn as typed, shows `?` in the pill and its
error under the field, and is reported in the **Messages** panel when you
press `Enter`. To start a plain value with `=`, type `==`.

A part's value and its fields take expressions too. A bare name is the
part's own field first (`= Rbase * 2`), then a variable; `R1.Value` is the
value of part R1 on the same sheet. The sheet, PDF and SVG show the result
with its unit (`20kΩ`), and so do the BOM, the netlist export, ERC and the
Net Inspector: the BOM lists and groups parts by that result. The
**Properties** panel shows the expression in the **Value** row and the
result, or the error, under it.

A reference follows its part. When annotation renumbers R1, when you reset
the designators and annotate again, or when you change or swap a designator
by hand, `= R1.Value` is rewritten to the part's new designator in the same
undo step. While a part has no number (`R?`), or shares its designator with
another part, the reference shows it by an internal id (`_u…`) until it is
numbered again.

Under the EN IEC 81346-2 full-codes standard the leading `-` of a designator
is only how it is shown: write `= QAC1.Value`, not `= -QAC1.Value`, which is
an error. An expression that cannot be calculated is drawn and exported as
typed and listed in **Messages** when you save the sheet (also by Save All
or a save before closing) and when you export a BOM or a netlist.

Any text note, the title block and a part's value can use these special
strings. They resolve the same way on the canvas, in the PDF and in the SVG
page; the field itself keeps the string. A text note that starts with `=` is
an expression too. A power port's value is a net name and is never resolved,
and neither are net labels, ports and sheet entries:

| String | Value |
|---|---|
| `${PROJECT_NAME}` | the project's name |
| `${TITLE}` | title |
| `${DOCUMENTNUMBER}` | document number |
| `${REVISION}` (or `${REV}`) | revision |
| `${DATE}` | date |
| `${COMPANY}` | company |
| `${DRAWNBY}`, `${CHECKEDBY}`, `${APPROVEDBY}` | the sign-off names |
| `${COMMENT1}` to `${COMMENT4}` | the four comment lines |
| `${SHEETNUMBER}`, `${SHEETCOUNT}` | this sheet's number and the sheet count |
| `${SHEETNAME}`, `${FILENAME}` | the sheet's name and file name |
| `${NAME}` | the variable `NAME`: the sheet's, else the project's (an exact match first, then one in any letter case) |

An unknown string prints as empty text. The standard title block prints the
title, document number, revision, sheet, date, company, file name and the
Drawn / Checked / Approved row.

## Walkthrough: a saved schematic with a wired symbol

This is sections 3 to 11 as one run, from an empty window to a saved sheet and
a PDF. Each step names the section with the detail. The shortcuts are those of
the default Signex Standard profile; the menu path always works.

1. **Create the project.** Choose **File ▸ New Project**, name it in the
   **New Project** dialog (**Project name**, **Location**) and press
   **Create project** (section 3). Signex creates a
   folder named after the project; a blank `.snxsch` in it opens in a tab.
2. **Find a part.** Open **View ▸ Components** and expand **Stock**
   (section 5). Type in the search field (a part number or a value such as
   `100n`) to find the part.
3. **Place it.** Choose **Place ▸ Component…** (or **File ▸ Library ▸ Place
   Component…**), select the
   part and press **Place** (or press **Place** on the part's row in the
   Components panel). The part follows the cursor; click to drop it and press
   `Esc` to let go (section 5).
4. **Wire it.** Choose **Place ▸ Wire** (or press `P` then `W`, or `Ctrl+W`),
   click to start, click again to end it (the second click places the wire);
   press `Insert` to add a corner and keep drawing (section 6). End
   each wire on a pin end of the part.
5. **Name the net.** Choose **Place ▸ Net Label** (or press `P` then `N`),
   click the wire, press `Esc`, double-click the label, type the name, and press
   `Enter` (section 7).
6. **Annotate.** Press `Alt+A` (**Tools ▸ Annotation ▸ Annotate Schematics
   Quietly**) to give every part a unique reference designator (section 8).
   **Tools ▸ Annotation ▸ Annotate Schematics…** shows the proposed changes
   first.
7. **Run ERC.** Press `F8`, read the **ERC** panel, and click a row to jump to
   the item (section 9). Fix what it reports, then run it again.
8. **Save.** Press `Ctrl+S` or choose **File ▸ Save** (section 10). Signex
   writes the sheet to its `.snxsch` file. Close the tab and reopen it with
   **File ▸ Open Recent** to check that the wires and labels came back.
9. **Export a PDF.** Press `Ctrl+P` or choose **File ▸ Export ▸ PDF…**, check
   the preview, press **Export PDF…** and pick where to save (section 11).

**Place ▸ Sheet Entry** selects the same **Sheet Entry** tool as the Active
Bar's sheet-symbol menu. **Place ▸ Power Port**, **Text** and **No Connect**
select their tools. A pin can also be marked as intentionally unconnected with
**Add No-Connect** in the **ERC** panel (section 9).

This walkthrough has not yet been followed end to end by a person with a fresh
install; tell us in [Discussions](https://github.com/alplabai/signex/discussions)
if a step does not match what you see.

## Board 1. Create the board from the schematic

A project holds one board, a `.snxpcb` file. You make it from the schematic
and keep it in step with the schematic through **Update PCB**. The board
chapters give the keys of the default shortcut profile; the menu path always
works.

Before you start, every part needs a footprint and a unique designator:

- **Tools ▸ Assign Footprints** lists the project's parts with their
  footprints. A part can take the footprints its library row offers.
- Annotate the schematic (section 8), so no part is still `R?`.

**Create the board and bring the parts over**

1. With a schematic of the project open, choose **Design ▸ Update PCB
   Document**. The dialog **Update PCB from Schematic** opens.
2. A project with no board yet shows **This project has no board yet.** and a
   **Create PCB** button. Press it.
3. The **New PCB** dialog opens with the project's setup: a **From project
   setup** row (**Use another profile…** shows the profile cards), then
   **Copper layers**, **Clearance**, **Track width**, **Via size**, **Via
   drill**, **Board thickness** and a preview of the stack-up. Change what you need and press **Create PCB**.
4. The board is created as `<project name>.snxpcb` next to the `.snxprj`, and
   the Update PCB list is read for it. A new board lists only adds: one row
   per part (**Components**), per net (**Nets**) and per pad that gets a net
   (**Pad nets**).
5. Press **Execute** (it reads **Execute 12 changes**, for example). The
   footprints land on the board with their nets, as one undo step.

<!-- screenshot: the Update PCB from Schematic dialog on a new board, with the Add chip and the three groups -->

The new board opens as an unsaved tab. Nothing is written to disk until you
save it with `Ctrl+S` or **File ▸ Save**. **File ▸ New ▸ PCB** opens the same
**New PCB** dialog directly.

**Reading the list**

- The chips **Add**, **Change**, **Remove** and **Problems** count the rows. A
  click on a chip lists only those rows; a second click lists all of them.
  **Show problems only** does what it says.
- A row that cannot run is greyed and unticked, and its **Status** says why.
  The fix sits next to it: **Choose footprint...** for a part with no
  footprint, **Annotate...** for a part that is not annotated or shares its
  designator, and the Cross Probe icon to show the part on its sheet.
- **Validate** tries the ticked rows on a copy of the board and marks each
  row that applies with ✓. **Report...** saves the list as text.
- Keys: `Space` ticks the row you clicked last, `Enter` executes, `Esc`
  closes.

**After you change the schematic**

Run **Design ▸ Update PCB Document** again. The list now holds only what
changed: new parts, removed parts, a new footprint or value, renamed nets and
pad nets. Untick a row to leave that change out. On the board itself the
same command reads **Design ▸ Import Changes From `<project>`**.

The schematic wins: a designator you changed on the board is renamed back by
the next update. To carry board changes to the schematic instead, use
**Design ▸ Update Schematics** (or **Tools ▸ Annotation ▸ Back Annotate
Schematics…**).

### Compare the board with the schematic

To see every difference both ways and pick a side per row, use **Project ▸
Compare Board with Schematic…** (or **Compare with Schematic** in the
right-click menu of an object on the board). The report groups the differences: Missing on
board, Extra on board, Net differences, Footprint mismatches and Value
changes. Click a chip to show one kind. Each row has **Update PCB** (the
schematic wins), **Update schematic** (the board wins) or **Skip**; a choice
that is greyed says why in its tooltip. Extra parts on the board and
footprint mismatches start skipped, since they are often deliberate board
edits. **Set shown rows** sets every shown row at once.

The **Schematic** and **Board** links show the object in that editor and
keep the report open. **Apply** asks first when it would remove something
from the board, then makes one undo step on the board and one on the
schematic. **Export report…** saves the report as text.

More detail: [UPDATE_PCB.md](UPDATE_PCB.md).

## Board 2. Outline, layer stack and the Layers panel

**Draw the board outline**

A new board has no outline. The fabrication outputs refuse a board without
one, so draw it first.

1. Choose **Design ▸ Board Sketch** (or press `1` on the board). The board
   enters sketch mode and the Active Bar shows the sketch tools.
2. Draw the shape with **Line**, **Rectangle**, **Circle** or **Arc**. Add
   dimensions and constraints as you would in the footprint editor.
3. Select one edge of the shape. In the **Properties** panel, under
   **Board**, tick **Board outline**. One tagged edge is enough for a closed
   shape.
4. Press **Leave** (or `Esc` with no tool armed) to apply the sketch to the
   board and end the mode. **Apply** applies and stays in the mode;
   **Discard** drops the changes.

<!-- screenshot: sketch mode on a board, a rectangle with one edge selected and Board outline ticked in Properties -->

The same sketch draws keepouts and cutouts (with **Role** in Properties) and
mounting holes (tick **Mounting hole** on a circle, then set **Drill**,
**Plated** and **Net**). The whole commit is one undo step. If the sketch
cannot be turned into a board shape, for example an open loop, the reason is
shown and the board stays as it was.

A keepout or cutout selected in a sketch (on a board or in the footprint
editor) shows its own form in Properties, with a drawing at the top. A
keepout's **Layer** picks **Top Layer** or **Bottom Layer**, and its
**Keepout kinds** say what it blocks; the drawing names each blocked kind.
A cutout goes through the board unless **Limit depth (pocket)** is ticked.

To drive sizes by name, press **Parameters** in the bar at the canvas's top
right: the table lists each parameter with its expression, value, unit and
what uses it. Type an expression to re-solve the drawing; use a row's **⋯**
to rename or delete a parameter. **Make parameter** on a dimension names its
value. The footprint sketch has the same table
([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#parameters)).

Right-click a constraint's mark or value for its menu. **Show conflicts**
selects what the conflicting constraints hold and zooms to it; it is greyed
("No conflicts") while the sketch has none. Each row of the Properties
conflict list has the same button. In the footprint sketch,
**Suppress** switches a constraint off for now, to see what the sketch does
without it: the solver and the bake ignore it, and it draws dimmed and
struck through. **Unsuppress**, or clearing its **Suppressed** box in the
Properties **Suppressed constraints** section, switches it on again. Each is one undo step, and
the setting is saved with the footprint. A board sketch cannot suppress a
constraint yet.

**Suppressed pads in a pattern.** A footprint pattern's **Numbering** section
lists the instances you suppressed as chips (row and column), and a click on a
chip brings the instance back; right-clicking an instance on the sketch canvas
suppresses it or brings it back too. **Suppressed pads** chooses what happens
to the numbers: **Skip their numbers** leaves a gap (1 to 5, then 8 to 12), and
**Close up** numbers the pads that remain one after another. The two previews
under the choice show both results, and under Close up a line tells how many
pads change number; pins mapped to them follow, because pad numbers map to
symbol pins by number. A footprint that closes up a pattern is saved as
`snxfpt/1.9`; older Signex versions refuse it by name. On a pad that belongs to
a pattern, the **Pad attributes ↔ sketch** table marks each field that differs
from the pattern as **This pad**, with a ↺ to give that field back and **↺ Reset
all** above the table; the canvas puts a small dot on such a pad.

Two other ways to get an outline:

- **File ▸ Import ▸ DXF as Board Outline…** reads the outline from a DXF
  file.
- Select closed lines on the board and choose **Tools ▸ Board Shape from
  Selection**.

**The board origin**

Coordinates on a board count from its origin, with X to the right and Y up.
A new board starts at the bottom-left corner of its area. **Edit ▸ Origin**
moves it: **Set** (`E O S`, or `Shift+O` with the Classic keys) puts it
where you click next, **Reset** puts it at the bottom-left of the board
outline, and **Snap to Outline Corner** puts it at the outline corner
nearest the pointer. Each is one undo step and is saved with the board.

**The layer stack**

The number of copper layers comes from the **New PCB** dialog. To change the
stack later, choose **Design ▸ Layer Stack Manager…**. The **Layer Stack**
panel lists the layers top to bottom with **Name**, **Type**, **Material**,
**Thickness (mm)**, **Er** and **Weight (oz)**, and the total thickness
above them.

- **Add Signal**, **Add Plane** and **Add Dielectric** insert a layer below
  the selected row. A new copper layer brings a dielectric with it.
- **Remove** takes the selected row. A copper layer with items on it stays.
- **Move Up** and **Move Down** swap a row with its neighbour.
- Type a value and press `Enter`. Each edit is one undo step, and the board
  thickness follows the stack's total.

<!-- screenshot: the Layer Stack panel of a four-layer board -->

**Layer tabs and the Layers panel**

The tabs under the board list every layer the Layers panel shows; a hidden
layer has no tab and gets it back when you show it again. When the tabs do
not fit, scroll the strip sideways. Click a tab to make that layer active;
new tracks, pours and text go on the active layer, and its tab has the
accent bar along the top. `+` and `-` step to the next and previous layer,
`*` to the next signal layer. A right-click on a tab hides, highlights or
shows layers, sets the layer's colour (**Layer color...**, saved with the
board), sets the tab names (Short, Medium or Long) and the layer numbers,
and its **Layer stack...** row opens the Layer Stack panel. The button at
the left end of the tabs picks a layer set.

**View ▸ Layers** opens the **Layers** panel. Its **Layers & Colors** tab
has an eye per layer to show or hide it, and an eye per section for all the
layers it lists (a search or Used On leaves the others alone). Click a
layer's colour dot to pick a colour from the board palette or type a hex
value such as `#C8A02C`; the colour is saved with the board, one undo step.
**Used On**, beside the search field, lists only the layers the board uses.
The **Active** row shows the active layer, and its **Set** dropdown switches
between sets of layers. The **⋯** button beside the search field saves and
deletes sets, flips the view to the bottom side and opens the layer stack.
The **View Options** tab shows or hides each kind of object and switches 3D
and **Single Layer Mode**. The layer colours are part of the board: a
colour picked in the colour card or typed in its hex field is one undo
step, marks the board changed and is saved in the board file. The other
settings on both tabs are view settings; they never change the board file.

<!-- screenshot: the Layers panel, Layers & Colors tab, on a four-layer board -->

Other view rows: **View ▸ Toggle Ratsnest** (`N`), **View ▸ Single Layer
Mode** (`Shift+S`), **View ▸ Flip Board View** to look from below, and
**View ▸ 3D View** (`3`) to see the board in 3D.

In 3D, drag to turn the board, right-drag to slide it, use the wheel to
zoom and click a part to select it. The toolbar at the top of the view
switches back with **2D**, looks from **Top**, **Iso**, **Front**,
**Left**, **Right** or **Back**, resets the camera
and fits the board. **Flip** turns the board over to show its bottom side;
**Explode** opens a slider that moves the copper, mask and parts apart. The
lighting button steps through four lighting presets (Studio, Workshop,
Outdoor, Dark), which also set the backdrop. The camera button copies a
screenshot of the view to the clipboard; its arrow opens **Save PNG…**.
None of this changes the board file.

More detail: [PCB_SKETCH.md](PCB_SKETCH.md) and
[PCB_LAYER_STACK.md](PCB_LAYER_STACK.md).

## Board 3. Place the parts

Update PCB puts new footprints beside the board, or inside the board area
when the board is still empty. Thin lines, the ratsnest, join the pads that
still need a connection.

<!-- screenshot: a board after Update PCB, footprints beside the outline with the ratsnest -->

Parts come from the schematic through Update PCB. To put a part on the board
without one, choose **Place ▸ Component…** on the board and pick it: its
footprint follows the cursor, `Space` turns it, `L` flips it to the other
side, and each click places a copy. Such a footprint is not linked to a
schematic part; Update PCB lists it as unlinked and keeps it.

- **Move:** drag a footprint, or select it and choose **Edit ▸ Move ▸
  Move**. Tracks joined to its pads come along. Hold `Ctrl` (`Cmd` on macOS)
  while you drag to move the part alone: its tracks stay where they are, so
  their ends no longer reach the pads and DRC and the ratsnest show the open
  connections. Press or release `Ctrl` during the drag to switch; the status
  bar says which. The move is one undo step.
- **Turn:** `Space` turns the selection 90° counter-clockwise, `Shift+Space`
  clockwise.
- **Other side:** `L` (**Edit ▸ Move ▸ Flip Selection**) puts the part on the
  bottom side, and a part on the cursor too.
- **Exact position:** with one footprint selected, the **Properties** panel
  shows its designator, value and position. Press `Enter` to apply a typed
  value.
- **Line up:** the Active Bar's Align button lines up two or more selected
  footprints (Align Left, Distribute Horizontally, Align To Grid, ...).
  **Tools ▸ Arrange in Box** packs the selected parts into a box you draw.
- **Find a part:** select it on the schematic. With **Tools ▸ Cross Select
  Mode** on (the default) it is selected on the board too. **Tools ▸ Cross
  Probe** brings the other side forward and frames it.
- **Find a net:** select a wire, net label or sheet entry on the schematic;
  the net's pads, tracks, vias and copper areas (pours, fills, solid
  regions) are selected on the board. Selecting any of those on the board
  selects the net's wires, labels and sheet entries on the schematic. A
  keepout or pour cutout has no net and selects nothing.
- **Move a designator:** drag the text; the part stays where it is.

**Tools ▸ Re-Annotate Board…** renumbers designators by position on the
board. Run **Design ▸ Update Schematics** afterwards to carry the new names
to the schematic; otherwise the next Update PCB renames them back.

**Rooms** group the parts of each sheet:

- **Design ▸ Rooms ▸ Create Rooms from Sheets…** makes one room per sheet
  (`name_CH1`, `name_CH2`, … for a sheet placed several times), shows them
  on a preview, and on **Create** draws them and moves the parts that Update
  PCB left beside the board into their rooms. One undo takes it all back.
- **Place ▸ Room** draws a room by two corners.
- Select a room to edit it in **Properties**: name, sheet, side, position and
  size. Moving a room moves its parts. **Keep parts inside** makes a part
  outside the room, or inside its margin, a DRC error; **Pull parts into
  room** moves them back in.

More: [PCB_ROOMS.md](PCB_ROOMS.md).

## Board 4. Route and pour copper

**Route a connection**

1. Make the layer you want active (a layer tab, `+` or `-`).
2. Choose **Place ▸ Interactive Routing**.
3. Click on a pad. The route takes the pad's net. While you route, the
   ratsnest line of that net runs from the route's end to the nearest pad
   it still has to reach.
4. Click to add each leg. The route keeps the clearance the design rules ask
   from other nets and finds its way around copper in the way. `Space` flips
   the bend; `Shift+Space` steps the corner mode (90°, 45°, any angle).
5. To change layer mid-route, make another copper layer active. A via goes
   in at the end of the route.
6. Click on the route's end, press `Esc` or right-click to finish. The whole
   route lands as one undo step. Press `Esc` again to end the tool.

The width comes from the net's class (**Design ▸ Net Classes**), else the
board's setup.

Press `Tab` while routing, or while any board tool is armed, to pause it and
edit its values in **Properties**. The route on the cursor stays where it was
and the Placement Paused banner shows, as on a sheet. **Resume**, `Enter` or
`Tab` goes on with your edits; `Esc` goes on without them.

<!-- screenshot: Interactive Routing between two pads, the route preview on the cursor -->

**The Interactive Routing page**

While **Interactive Routing** or **Differential Pair Routing** is armed,
**Properties** shows the Interactive Routing page instead of the Track form:

- The header names the net (or the pair) and the active layer. If the net is
  one half of a differential pair, a notice says so and **Route as pair**
  switches to the diff-pair tool, starting from the route's start point. Legs
  of the single route that have not landed are dropped.
- **Preview** draws the track entering its via from the top, and the via from
  the side on the board's own layer stack: the drilled span of the chosen
  **Via Style** and a pad on every layer it spans. **Via Diameter**, **Via
  Hole Size**, **Width** (and **Gap** for a pair) show the values the rules
  give the net. Type a value and press `Enter` to use it for this route only;
  it turns bold, and the arrow next to it puts the rule's value back. These
  values are never saved. **Hide** folds the drawings away and the page
  remembers it.
- **Conflict Resolution** (`Shift+W` cycles it): **Ignore obstacles** routes
  straight through other nets' copper and leaves it to the design rule check,
  **Walk around** goes around it, **Push** pushes other nets' tracks aside,
  and **Stop at first obstacle** stops the leg short of the first conflict.
  Hug and push, Auto-route on this layer and Auto-route across layers are
  listed greyed, with the reason: they come with the new router.
- **Corner Style**: 90°, 45° (the default) or any angle. The arc styles are
  shown but not available yet. `Space` flips the 45° bend.
- **Behaviour**: **Automatically terminate routing** (on until you turn it
  off) ends the route when a leg reaches a pad of its net. **Display clearance boundaries** (`Shift+K`) draws
  the clearance round the route; **Reduce clearance display area** draws it
  round the leg on the pointer only. **Show length gauge** (`Shift+L`) shows
  the net's length and the leg's beside the pointer. **Remove loops** (on
  until you turn it off): when a route joins two pads or vias that an older
  run of tracks already joins, the older run is removed as the route lands,
  in the same undo step, and Messages says how many segments went. Under
  it, **Also with vias** (off) lets an older run through vias go too, and
  **Remove net antennas** (on) removes the dead-ended stubs left on it.
  Locked tracks, copper on a pour and runs with a branch are always kept;
  Track never removes a loop. **Gloss route** (Weak until you change it)
  and **Gloss pushed tracks** (Off) smooth the route, and the tracks it
  pushed aside, as it lands: Weak cuts corners only where the straight
  track keeps the corner rule, Strong cuts at any angle (the page warns
  that it ignores the corner rule). The route you draw shows its gloss
  after each click; if the board changes under it, the route lands without
  gloss and Messages says so. A gloss that would break a rule, a
  connection or a tuned length is not made. Differential pairs and
  Multi-Route are not glossed yet.
- **Rules** lists the rules the router applies to the net (width, pair gap,
  via, clearance). The arrow on a card opens it in the Rules tab.

The conflict mode, the corner, the Behaviour switches and Hide are remembered
for your next session.

**Push and shove**

By default the route walks around other nets' tracks. To push them aside
instead, pick **Push** under **Conflict Resolution**, or press `Shift+W`
(**Cycle Interactive Routing's conflict resolution**) until it is chosen.
Pushed tracks move just far enough to keep the clearance. A
locked track, a pad or a via is never pushed; the route walks around it.

**Other routing tools**, all under **Place**:

- **Track** (`P T`) draws exactly where you click and does not keep the
  clearance.
- **Differential Pair Routing** routes a `_P`/`_N` pair side by side.
- **Multi-Route** routes the selected nets side by side as a bus.
- **Quick Route** routes straight from the first click to the second.
- **Via** (`P V`) places a through via per click.
- **Pad** places a free pad per click on the active layer: with Top Layer or
  Bottom Layer active it is a surface pad on that side, with its solder mask
  and paste; with any other layer active it is a through-hole pad.

**Copper pours**

1. Make the copper layer active.
2. Choose **Place ▸ Polygon Pour** (`P G`).
3. Click the corners. Start on a pad or track of the net you want, for
   example `GND`; the pour takes the net under its first corner. From the
   first corner a line follows the cursor; from the second the closed shape
   does. Click the first corner again to close the shape.
4. The pour fills its area and keeps clear of other nets' copper.

Select a pour to change its net, clearance, priority and island removal in
**Properties**. **Place ▸ Pour Cutout** places a cutout region that every
pour on its layer leaves empty; select it to move it, change its layer or
delete it, and the pour's copper follows. **Place ▸ Slice Pour** cuts a pour in two. The fill follows every board edit by
itself; **Tools ▸ Repour All** and **Tools ▸ Repour Selected** fill again and
report the result in the Messages panel.

<!-- screenshot: a ground pour on the bottom layer with clearance around other nets -->

More detail: [PCB_TOOLS.md](PCB_TOOLS.md).

## Board 5. Design rules and DRC

**Pick a fab tier**

The rules start from a manufacturing tier, chosen in **Fab tier** in the
New Project or **New PCB** dialog: **Standard**,
**Advanced** or **HDI**; the field mirrors the picked profile card. The tier writes seven `fab_*` rules (the
floor of what the board house can build) into the project's rules:

| Tier | Clearance | Track | Via / drill | Hole | Edge |
|---|---|---|---|---|---|
| Standard | 0.15 mm | 0.15 mm | 0.5 / 0.25 mm | 0.25 mm | 0.3 mm |
| Advanced | 0.1 mm | 0.1 mm | 0.4 / 0.2 mm | 0.2 mm | 0.25 mm |
| HDI | 0.075 mm | 0.075 mm | 0.25 / 0.1 mm | 0.1 mm | 0.2 mm |

These are generic process classes, not one maker's numbers. Check them
against your board house's published limits.

**Edit the rules**

**Design ▸ Rules…** opens the project's rules as a **Rules** tab. The
sub-tabs **Clearance**, **Routing**, **Holes**, **Mask & paste** and
**Silkscreen & courtyard** list the rules as a table. Edit a cell, or switch
to **Text** to write rules, for example:

```text
rule hv_spacing on clearance when class == "HV" require clearance >= 0.8mm
  then error "HV nets need 0.8 mm"
```

**Presets** applies a different tier (**Standard tier**, **Advanced tier**,
**HDI tier**) and shows what changes first. A rule that asks less than the
fab floor is still applied, but flagged. Save the project with `Ctrl+S` to
keep the rules.

Net classes give a group of nets its own width, clearance and via size:
**Design ▸ Net Classes** opens the **Net Classes** panel, where **Add Class**
adds one and **Add net** puts nets in it.

<!-- screenshot: the Rules tab, Clearance sub-tab, with the fab_* rules -->

**Run DRC**

1. With the board in view, choose **Tools ▸ Design Rule Check** (`T D`), or
   press **Run DRC** in the Messages panel.
2. Choose **Tools ▸ DRC** to open the results, grouped by rule.
3. Click a row: its objects are selected and the view centres on them.
4. Fix the board and run DRC again. Results go stale when the board changes.

DRC reports clearance violations, shorts, unconnected links (the ratsnest
lines still open), keepout violations and every written rule. To accept a
violation on purpose, press **Waive**, type why, and press **Waive** again.
**Show waived** lists waived ones; **Unwaive** takes a waiver back.

<!-- screenshot: the DRC panel with a clearance violation selected on the board -->

More detail: [DRC_RULES.md](DRC_RULES.md).

## Board 6. Fabrication outputs

Run DRC until it is clean, save the board, then make the files.

**Gerber, drill, pick-and-place and the whole-job files**

1. Choose **File ▸ Fabrication Outputs…**.
2. Tick what to write. The kinds come in four groups, each counting its
   ticks:
   - **Fabrication**: **Gerber RS-274X**, **Excellon drill** and the
     **IPC-D-356 test netlist**
   - **Single-file job**: **IPC-2581 revision C** and the **ODB++ job**
     (tick **As a folder instead of one archive** under it for the folder
     form; it is greyed until ODB++ is ticked)
   - **Assembly**: **Pick and place (CSV)**, **Assembly drawing (PDF)** and
     **Assembly drawings (SVG)**
   - **3D**: the **STEP model of the board and its parts**

   The footer counts the kinds ticked. Your ticks are saved with the
   project.
3. Under **Destination**, check **File name** (the board's name) and
   **Output folder** (a `fabrication` folder beside the board; **Browse…**
   picks another). The line under them shows how the files are named.
4. Press **Generate**. A green banner says how many files were written and
   where; **Open folder** shows them. Notes follow: what the files leave
   out, and in red any older files in the folder that are not part of this
   set. **Generate again** runs it once more; **Close** closes the dialog.

<!-- screenshot: the Fabrication Outputs dialog after Generate -->

With a fabrication file ticked, Generate also writes the Gerber job file
`<name>-job.gbrjob`. Send the board house either the Gerber and drill files
or one of the IPC-2581 and ODB++ files, whichever it asks for. The
pick-and-place file is `<name>-centroid.csv`; it goes to the assembler.

Generate writes the board as it is in memory, unsaved edits included, and
replaces files of the same name. It never deletes: older files of the same
name that this run did not write are listed, so you can remove them before
you send the folder. Without a board outline nothing is written (Board 2).
With a panel (**Tools ▸ Panelize Board**) a blue banner at the top holds the
**Whole panel** box, which writes the whole panel.

**Assembly drawings**

- **Tools ▸ Reports ▸ Assembly SVG** asks for a folder and writes
  `<board>-assembly-top.svg` and `<board>-assembly-bottom.svg`.
- For a PDF, choose **File ▸ Export ▸ PDF…** on the board. In **Board Print
  / PDF**, tick **Assembly Drawing, Top** and **Assembly Drawing, Bottom**
  under **Layer Sets** and press **Export PDF…**. The same dialog prints the
  copper and mechanical layers. The **Page plan** on the right shows a card
  for each page as you change the options; with no set ticked, Export PDF…
  is greyed. **Mirror the Bottom Side** is greyed until a bottom set is
  ticked.

**STEP model**

**File ▸ Export ▸ STEP 3D Model…** asks where to save and writes the board
and its parts as a STEP file for a mechanical CAD tool. The board body has
its holes and cutouts; each part is the body the 3D view shows.

**Board reports**

**Tools ▸ Reports ▸ Board BOM**, **Board Netlist**, **Net Lengths…**
and **Components** show the board's tables; **Export Report as CSV…**
saves the one in view. In **Board Reports**, switch tables at the top, type
in **Filter rows** to narrow the rows, and click a column heading to sort by
it (click again to turn the order round). The filter and the sort only
change what you see: **Export CSV…** always saves every row.

More detail: [FABRICATION_OUTPUTS.md](FABRICATION_OUTPUTS.md) and
[BOARD_OUTPUT.md](BOARD_OUTPUT.md).

## 12. File types

| Extension | What it is |
|---|---|
| `.snxprj` | A Signex project. Open this to load a project. |
| `.snxsch` | One schematic sheet. This is what you edit and save. |
| `.snxpcb` | The project's board. |
| `.snxlib` | A component library: one file, with its symbols and footprints in the `symbols/` and `footprints/` folders beside it. |
| `.snxsym` | A schematic symbol, edited in the symbol editor. |
| `.snxfpt` | A PCB footprint, edited in the footprint editor. |
| `.snxnbk` | A Design Notebook file in the project's `notebook/` folder; the Annotations panel lists its annotation blocks. |

## 13. Keyboard shortcuts

Signex ships two shortcut profiles, **Signex Standard** and **Classic**. Signex Standard is
the default. Change the profile, or edit any binding, in **Tools ▸
Preferences…** (`Ctrl+,`) under the keyboard shortcuts page.

A binding written with spaces, such as `P W`, is a sequence: press `P`, release
it, then press `W`. A binding written with `+`, such as `Ctrl+S`, is pressed
together.

Shortcuts used in this guide, in the default Signex Standard profile:

| Action | Shortcut |
|---|---|
| New project | `Ctrl+N` |
| Open | `Ctrl+O` |
| Save | `Ctrl+S` |
| Print / export PDF | `Ctrl+P` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z` |
| Place wire | `P W` or `Ctrl+W` |
| Place net label | `P N` |
| Cancel the current tool | `Esc` |
| Rotate selection | `Space` |
| Mirror selection | `X` / `Y` |
| Delete selection | `Delete` |
| Run ERC | `F8` |
| Annotate | `T A` |
| Annotate quietly | `Alt+A` |
| Find / Find and Replace | `Ctrl+F` / `Ctrl+H` |
| Next / previous Find result | `F3` / `Shift+F3` |
| Toggle visible grid | `Ctrl+Shift+G` |
| Board sketch (on a board) | `1` |
| Next / previous layer (on a board) | `+` / `-` |
| Toggle ratsnest (on a board) | `N` |
| Flip to the other side (on a board) | `L` |
| Place track / via / polygon pour | `P T` / `P V` / `P G` |
| Run DRC (on a board) | `T D` |
| 3D view (on a board) | `3` |
| Keyboard shortcut reference | `F1` |
| Preferences | `Ctrl+,` |

The Classic profile uses single keys, for example `W` for wire and `L` for
label. The complete lists are in the
[command reference](COMMANDS.md), generated from the shipped profiles.

**File ▸ New Project** is `Ctrl+N` in both profiles.

## 14. Where to get help

- Ask a question or share an idea in
  [Discussions](https://github.com/alplabai/signex/discussions).
- Report a bug or request a feature in the
  [issue tracker](https://github.com/alplabai/signex/issues). **Help ▸ Report
  an Issue** opens it from inside the application.

## 15. Preferences

<!-- Preferences: the dialog (shell), Language and Annotation pages. -->

**Tools ▸ Preferences…** (`Ctrl+,`) opens the Preferences dialog in its own
window. The pages are listed on the left in four groups: **System**
(Appearance, Language, Keyboard shortcuts), **Schematic** (Annotation,
Editing), **Validation** (Rule Profiles) and **Library** (Distributor APIs,
Component Classes). The search field above the list filters it by page or group
name; the former names Theme and Graphical editing still find their pages.

A change is not kept until you press **Apply** (the dialog stays open) or
**OK** (it closes). **Cancel** drops every change. While a change is not
applied, the footer shows **Unsaved changes** and the page it is on gets a dot
in the list. Rule Profiles is the exception: its edits are saved to the profile
file at once.

If your preferences file cannot be read, a red banner under the title names the
file and the reason. Until it is fixed, appearance, ERC severities, component
classes and panel layout show their defaults and are not saved; the file itself
is not changed. **Start a fresh preferences file** moves the unreadable file
aside and starts a new one; **Open folder** shows the folder that holds it, so
you can repair it by hand.

**Language** sets the language of menus, panels, dialogs and messages. **Follow
the system** uses your operating system's language and names the one it
picks. The preview under the list shows the menu titles, three buttons and a
message in the language you chose. The language changes in every window when
you press Apply or OK; there is no restart. Text on the canvas (designators,
values, net names) is your own and is never translated, and numbers always use a
point. Developer builds also list the pseudo-locale (en-XA), which brackets and
lengthens every string to show text that cannot be translated yet or that is cut
off.

**Annotation** sets how many undo steps one annotate run is: **One step for the
whole project** (one Undo reverts every sheet the run changed) or **Per sheet**
(each sheet is undone on its own). It applies to the next annotate run. What a
pasted part is called is set on Editing (Designators on paste); the Annotation
page links to it.

<!-- Preferences: Keyboard shortcuts page (mockup row 145); belongs with section 13. -->
### Editing keyboard shortcuts

**Tools ▸ Preferences… ▸ Keyboard shortcuts** shows the active profile's
bindings in one table sorted by command. Pick a profile in the Profile list
(each entry says how many bindings it has); **Create** makes an editable copy
of it, **Delete** removes a custom profile, and **Import…** / **Export…** read
and write a profile file.

When two commands share the same keys, a warning banner names them; **Show**
lists only the clashing rows. The chips next to the search field narrow the
table to one context (Global, Schematic, PCB, Footprint, Library) or to the
conflicts.

In a custom profile, point at a row and press **Edit**. Press the keys you want
(Esc counts as a key), then **OK**; **Clear** starts over, **Stop** ends the
recording and **Cancel** closes without a change. The new keys are saved when
you press **Apply** or **OK** in Preferences.

If the shortcuts could not be saved (for example the file was changed by
another Signex window since this one read it), a warning banner at the top of
the page says why and offers **Reload from disk**. It loads the saved file and
resets the page to it. Your unsaved changes on the page are discarded, so when
there are any Signex asks first: **Reload** goes ahead, **Cancel** keeps the
page as it is. To keep your changes instead, **Export…** each profile you
changed before reloading, then **Import…** it again. If the Preferences window
was closed while a save was still being written and that save failed, the next
time you open Preferences the page shows your changes again, unsaved, with the
banner. Quitting Signex before that asks first: the unsaved list names
**Keyboard shortcuts** under Preferences. **Discard All** drops the changes and
**Cancel** keeps Signex open; open Preferences to save them.

<!-- Preferences: Distributor APIs and Component Classes pages -->
## Preferences: Distributor APIs

**Preferences ▸ Library ▸ Distributor APIs** holds the accounts Signex uses to
fetch prices, stock and part data. Keys and tokens are kept in the OS keyring,
never in a project file. Each distributor has a card with its state:

- **DigiKey** shows *Connected as …* once connected. **Connect via OAuth**
  opens your browser to sign in and stores the refresh token in the keyring;
  **Cancel** stops a sign-in that is still waiting. **Disconnect** removes the
  stored token and forgets the account; if the keyring refuses, the card says
  why and the message is also in the Messages panel. A release build carries
  its own DigiKey client id but no client secret; Signex then signs in
  without one. To use your own DigiKey app, set `SIGNEX_DIGIKEY_CLIENT_ID`
  (and `SIGNEX_DIGIKEY_CLIENT_SECRET` if the app has a secret); it overrides
  the built-in id. If a sign-in without a secret is refused, the failure
  names `SIGNEX_DIGIKEY_CLIENT_SECRET`. Only a build without a built-in id,
  started without that variable, shows *Not configured* with Connect off.
- **Mouser** takes an API key. **Test** checks it with one lookup and, if it
  works, saves it in the keyring; the card then shows *Key verified*. Editing
  the key makes it *Not tested* again.
- **LCSC, JLCPCB** need no key.

**Order of Preference**, beside the cards, decides which distributor's adapter
is tried first when you paste a distributor URL into the Supply tab. Drag a
row by its handle to move it; the order is saved at once to the
`distributors.toml` file named under the list.

## Preferences: Component Classes

**Preferences ▸ Library ▸ Component Classes** lists the classes a new library
starts with. They appear in the class picker of New Component and Edit
Component. It is a seed list for new libraries: removing a class here does
not change existing libraries; a library's own list is edited in that library.

- The **Key** is what a part stores; the **Label** is what pickers show. Click
  a cell to edit it.
- **+ Add Class** adds a row at the bottom, marked *new*, with its key ready
  to type. Type the label and the key is made from it in lower snake case
  (*Ferrite bead* gives `ferrite_bead`); type a key yourself and it stays.
- Drag a row by its handle to change the order the picker shows. The filter
  field only hides rows; it does not change the order.
- Point at a row and press **×** to remove it.
- A key that is empty or used by another row is marked in red with the
  reason. Save keeps one class per key: when two rows share a key, the lower
  row's label is kept.
- **Reset to Defaults…** asks before it replaces the list with the default
  classes.

Nothing on this page is kept until you save Preferences; discarding drops the
changes.
