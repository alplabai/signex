# Board options (#2374)

The board Properties panel (nothing selected) edits these board-level
settings. They are document data: stored in `PcbBoard::options`
(`signex_types::pcb_options::BoardOptions`), saved in the `.snxpcb`, and
changed only through `BoardCommand::SetBoardOptions`, one undo step per edit.

| Setting | What it does |
|---|---|
| Guides | Endless lines through a point: vertical, horizontal, +45° (rising to the right) or -45°. Each has an enabled flag and a colour. Enabled guides are drawn across the view and are snap targets while Snap Options ▸ Guides is on. |
| Extra grids | Snap grids above the board's own step (`PcbSetup::grid_size`), in priority order (first = priority 1). Each has a name, step, origin, colour, and applies to components, non-components or both. The Global Snap Grid (priority 50, the first card of the Grid Manager, which lists the extra grids under it highest priority first) is the board's own step counted from the board origin and applies to everything no extra grid claims. Extra grids are drawn over the board area in their colour. |
| Sheet | The rectangle drawn behind the board area. With Size From Board on (the default) it is the box around the board shape: a board has no separate sheet layer. Turned off, the stored X, Y, Width and Height are used; turning it off keeps the current box, so nothing jumps. |
| Pour Names | How a polygon pour is named: `NET NAME_LXX_PXXX` (default), `LXX_NET NAME_PXXX`, `Board Layer_NET NAME_PXXX` or `NET NAME_Board Layer_PXXX`. `PolygonNaming::name` builds the name; pours are named by the pour tool (#2373). |
| Designators | Physical or Logical. Stored for multi-channel designs; boards have one designator per part today, so both show the same text. |
| Angle step | Off (the default), 1°, 5°, 15°, 30°, 45° or 90° (`AngleStep`, #3672). While on, a rotation typed in the Component view's Rotation row, and `set_footprint_rotation ... snap=true`, lands on the nearest multiple of it (see "Which grid snaps what"). |

## Panel layout (#2523)

The panel reads top to bottom in the order every PCB Properties panel uses:

1. The header row: 'Board', the file name, and the Selection Filter button
   (kinds on of all; it opens the Active Bar's Selection Filter dropdown).
2. The tabs: General, Parameters (disabled: boards hold no parameters yet)
   and Health Check, whose badge counts the design and electrical rule
   findings.
3. Search. A typed search keeps the rows whose label holds it and opens
   every section that keeps one.
4. The illustration: line art of the board outline from the board shape
   (its bounding box when the shape is not a rectangle), the origin, each
   extra grid's origin in its colour, the snap grid with its step, and the
   grid lines while Visible Grid is on. Hovering a callout lights its tile
   or card, and hovering a tile or card lights its callout. Nothing on the
   drawing edits.
5. The size row: 'Size W × H' ('Bounding box W × H' for a shape that is not a
   rectangle), '· from board shape', and Edit board shape…, which runs
   `board_sketch` as Design ▸ Board Sketch does. The size is read-only here;
   it follows the board shape.
6. The sections: Selection Filter, Snap Options, Board Information, Grid
   Manager, Guide Manager, Panel and Other.

Selection Filter, Snap Options, Guide Manager and Panel start closed, with a
summary in their header (the kinds on, the Snapping scope, the guide count,
'none' without a panel). A section closed by default keeps the key
`<section>.open` in the panel's collapsed-section set while it is open.

Board Information is a grid of stat tiles, three to a row (two in a narrow
dock): Width and Height (from the board shape), Thickness, Area, Parts Area,
Density, Components, Top and Bottom (a click selects those components), Nets,
Unrouted nets and DRC Violations (both tinted as a warning above zero; the
DRC count opens the results). Layers, Signal, the hidden nets and the
primitive counts sit in a fold under the tiles, closed by default. Reports
sits in the section header.

The Grid Manager starts with the Visible Grid switch, then one card per grid.
An extra grid's card has a drag handle, a swatch, the name, the step and a ⋯
menu with Color (the next color), Origin (Origin X and Y), Properties (Name,
Origin X and Y), Move Up, Move Down and Delete; the board's own grid has
Properties only. Dragging a card by its handle onto another puts it in that
place of the order (#2600). The order is the priority, top is highest, and the
caption under the cards says so. A drop is one undo step on the board, and the
canvas draws the grids by that priority. After Fast Grids comes Angle step
(#3672), a dropdown of Off, 1°, 5°, 15°, 30°, 45° and 90°; while a step is on,
the line 'Footprint rotation lands on multiples of this angle.' sits under it.
A pick is one Board options undo step and marks the board changed. '+ Add
Grid' ends the section.

Every Grid Manager field (the Global Snap Grid's step, in its card header
and in its Properties, and an extra grid's step, Name and Origin X and Y)
applies what was typed on Enter and when the field is left by a click
elsewhere or Tab, as one undo step (#3477). Esc drops what was typed: the
field shows the grid's value again and the board is not changed or marked
modified (#3519), as Esc does in a drawing's number field (#2768). What is
typed in any of these fields on one board and left after a switch to another
board edits neither board, even a copy of the board holding a grid of the
same id, and the typed text is dropped without a message (#3477, #3519).
Other ends with 'Board materials & finish → Open Layer Stack': solder mask,
silkscreen, surface finish, copper weights and materials live in the Layer
Stack, so Board Options holds none of them.

The Health Check tab has one card per check. Design rules: the finding
count (a link to the results), when DRC last ran on the board ("Last run
14:02:19", local time as the DRC popover shows it, or "Never run" before
the first run, #2583), Run DRC and Show results. Electrical rules: the
project's schematic check. Each reads 'Not run' until its check has run.
The run time is kept for the session, as the DRC results are; the
Electrical rules card shows none.

## Origin

The board origin (#2384), `BoardOptions::origin` (`signex_types::pcb_origin::BoardOrigin`), is the point a board shows as (0, 0). Shown coordinates run with X to the right and Y up the screen; the model's y grows down the screen, so `BoardOrigin::to_user` and `from_user` mirror Y about the origin. The status bar, the Component view's X and Y, the track, via and pad X/Y fields, and the Guide Manager, Grid Manager and Sheet coordinates read and type through it; the sheet's X and Y are its bottom-left corner.

A new board (`PcbDefaults::new_board`, the New PCB setup dialog included) has no outline yet, so its board area is `EMPTY_BOARD_AREA` (100 × 80 mm) and its origin is that area's bottom-left corner (`board_area_bottom_left`). A board saved without an origin keeps counting from the model's zero. The origin marker is drawn at the origin, and the board's own grid (drawn and snapped) counts from it.

Edit ▸ Origin moves it (2026-11-18): **Set** (`set_board_origin`) takes the next click on the board, on the non-component grid; **Reset** (`reset_board_origin`) puts it at the bottom-left of the outline, or of the board area without one; **Snap to Outline Corner** (`snap_board_origin_to_corner`) puts it at the outline or board-area corner nearest the pointer. Each is one `SetBoardOptions` undo step, marks the board changed and is written on Save; all three are greyed on a read-only board. Set and Snap find the point and run `move_board_origin document=<board> at=x,y` (#4418), which an agent and the CLI run too: `at` counts from the origin the board has, and a move to where it is makes no undo step. This is how a board saved without an origin is given one.

Update PCB stages new parts to the right of the board; on a board with no outline and no parts it stages them inside the board area from its bottom-left corner, rows going up (`pcb_geom::stage_up`).

## Which grid snaps what

`placement::grid_for(board, GridUse)` is the one place that decides. A carried
footprint, a placed library part and a paste holding a footprint use
`GridUse::Components`; a paste of only tracks and vias, and a guide placed with
Place, use `GridUse::NonComponents`. The first extra grid that applies wins;
with none, the board's own step counted from the board origin. Extra grids have no extents: a
grid that applies to components governs every component carry on the board.

Angles have one step, the board's Angle step (#3672), and one place that
applies it: `signex_engine::pcb::component::location_commands_snapped` with
`RotationSnap::BoardStep`, through `AngleStep::snap`. The angle is rounded to
the nearest multiple of the step; after the angle is taken into 0..360, a tie
goes to the larger multiple, and 360 is stored as 0 (359° on a 15° step is
0°, -7.5° is 0°, 7.5° is 15°). The Component view's typed
Rotation always asks for it; `set_footprint_rotation` asks only with
`snap=true`, and is exact without it. With the step Off both are exact.
Space / Shift+Space, the Active Bar's Rotate and the part on the cursor stay
quarter turns: every preset divides 90, so they stay on the step.

## Snapping order while footprints are carried

`pcb_canvas::carry_delta`, in order:

1. An object point within the snap distance takes the grab point exactly
   onto it. The snap distance is Snap Distance, a length in the board's unit
   (default 1 mm, #2879), or 8 screen pixels when that is more; it does not
   depend on the grid. Snapping Off skips this step and step 4.
2. Otherwise the nearest footprint origin lands on the components grid (with
   Grids on).
3. With Guides on, a crossing of two enabled guides within the snap distance
   takes the grab point onto it; a vertical guide fixes x, a horizontal one
   fixes y, a diagonal one takes the grab point onto its nearest point.
4. With Axes on, an axis no guide fixed lines up with the nearest fixed object
   point (a vertex, centre, origin, crossing or text, not the nearest point of
   a line or edge) that is within Axis Range of the pointer and within the
   snap distance on that axis.

The object kinds are the Objects for snapping list; every supported kind starts
on (#2879). Track/Arc Lines snap to the nearest point of a track, a free arc, a
board drawing or a footprint drawing (lines, arcs, circles and the sides of
rectangles and polygons); Intersections to where two of those, a region edge or
the board edge cross near the pointer (line-line, line-arc and arc-arc); Arc
Centers to the centres of free, board and footprint arcs and circles; Pad
Vertices to the corners of rectangular and polygon pads; Pad Edges to the
nearest point of a pad's outline; Regions/Polygons/Fills and Board Shape to
their vertices and the nearest point of their edges. 3D Body Snap Points stays
disabled: a board holds no 3D bodies.

Snapping All Layers takes objects on every shown layer. Current Layer takes
objects of any kind on the active layer only, copper or not (texts, drawings,
regions); a through pad or via counts on every copper layer. Shift+E
(`cycle_board_snapping`, in every built-in profile) steps All Layers, Current
Layer and Off; elsewhere Shift+E stays `toggle_electrical_grid`.

## Settings kept for the session

Grids / Guides / Axes, Snapping, the object list, Snap Distance (default 1 mm)
and Axis Range (default 2 mm) are editor settings in `UiState::pcb_snap`, as
#2353 decided for the snap options. They are not written to the board or to
the preferences, so there is no stored value of the old grid-multiple Distance
to carry over: a new session starts on the defaults.

## Mechanical layer pairs

A board can pair two mechanical layers (#4331), such as an assembly layer
for the top with one for the bottom, or a courtyard pair. When a footprint
changes side, its graphics and property texts on one layer of a pair move to
the other, and back on the next flip; an unpaired mechanical layer stays,
and copper and the sided technical layers flip as before. A pair is two
different layers, and a layer is in at most one pair
(`signex_types::pcb_mechanical_pairs::MechanicalPairs`, held in
`BoardOptions::mechanical_pairs`).

Setting or changing the pairs leaves the parts already on the board alone
(maintainer, 2026-12-28; `signex_engine::pcb::mechanical_pairs`): the pairs
apply to parts that change side afterwards. A bottom part may hold its
drawings on the right layer already, as an imported design does, so none is
moved. The answer names, in `bottom_parts_left`, each bottom part with a
drawing (a graphic or a property text) on a layer whose partner the change
alters: a layer paired anew or with another layer, or one left without its
partner. The same parts are named in one Messages line. A named part may
be right already (an imported one); if its drawing is on the wrong layer,
move it to the other layer of the pair it had. Flipping the part does not
repair it, since two flips bring it back. One undo puts the pairs back.

An older build that edits the file keeps the pairs but flips without them:
a part it flips keeps its paired drawings on the same layer, so after such
an edit a part may hold a drawing on the wrong layer of a pair until it is
moved there by hand.

`set_mechanical_pair document=<board> layer=<n> partner=<n>` pairs two
layers, by number (`13`) or name (`Mechanical13`); without `partner` it
clears the pair `layer` is in. Each change is one `SetBoardOptions` undo
step; a layer already in another pair, or a pair of one layer, is refused
with nothing changed. It answers the board's pairs and the bottom parts
left on a layer whose partner changed (`MechanicalPairsReply`: `pairs`,
`bottom_parts_left` with each part's `id` and `reference`). No panel edits the pairs yet.

In the file the pairs are `[[extras.board.mechanical_pairs]]`, one table per
pair with `first` and `second` layer numbers, lower first, in layer order,
written only when the board has one. They need no new format token: an
older build keeps `[extras.board]` keys it does not recognise and writes
them back on save, so it does not lose the pairs (it flips without them). A
number that is not a mechanical layer, a pair of one layer, a layer in two
pairs or a key in a pair row this build does not know (as for rooms, #4209;
from a newer minor the board opens read-only instead) refuses the file,
naming the row.

```toml
[[extras.board.mechanical_pairs]]
first = 13
second = 15
```

## File format

`[board_options]`, written after `[board_sketch]` and only when the options
differ from the default, so a board without any re-saves byte-identical. The
section did not change the format token (it was `snxpcb/1.3` then). Lengths are integer nm, colours `#rrggbbaa`.
`angle_step` is whole degrees (1, 5, 15, 30, 45 or 90), written only while a
step is on, and a board that has it writes `snxpcb/1.22` (#3672,
`docs/FORMAT_VERSIONS.md`). A value this build does not offer, in a file of a
newer minor token, loads as Off: such a board opens read-only and its save is
refused, so the step is never dropped. In a file of this build's token or an
older one it is damage (this build writes only its presets, and Off as no
key), and the file is refused with a load error naming the key.

```toml
[board_options]
polygon_naming = "layer_net_pour"
designator_display = "logical"
angle_step = 15          # absent while Off

[board_options.sheet]
from_board = false
x = -5000000
y = -5000000
width = 210000000
height = 297000000

[[board_options.guides]]
uuid = "…"
kind = "plus45"          # vertical | horizontal | plus45 | minus45
x = 1500000
y = -2250000
enabled = true
color = "#2ec4d8ff"

[[board_options.grids]]
uuid = "…"
name = "Fine"
step = 125000
origin_x = 500000
origin_y = 750000
color = "#e8c43aff"
components = true
non_components = false
```

The origin is `[board_options.origin]` with `x` and `y` in nm, written only when it is not the model's zero.

Layer colours (2026-11-18) are `[board_options.layer_colors]`: one key per
layer the user gave a colour, its `.snxpcb` token, to `#rrggbbaa`, sorted by
token and written only when some layer has one. A board with layer colours
is written as `snxpcb/1.5` (`docs/FORMAT_VERSIONS.md`); a token or colour
this build cannot read refuses the file. Layer colour... and the reset rows
of a layer tab, the Layers panel's colour chips and `set_layer_color` /
`reset_layer_colors` set them, each as one `SetBoardOptions` undo step.

Length-matching groups (#2797) are `[[board_options.length_groups]]`, written
only when the board has one, and then the board writes `snxpcb/1.12`; a
group's `skew` (#4365) is written only when set and raises it to
`snxpcb/1.24`; a skew-only group leaves out `target` and `tolerance`. The
Length Matching tab and `set_length_group` / `remove_length_group` set them,
each as one `SetBoardOptions` undo step ([PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md)).

Waived design-rule findings (#2399) are `[[board_options.drc_waivers]]`, one
table per waiver with `key` (`signex_drc::waiver_key`), `rule`, `note` and
`fingerprint`, written only when the board waives one. The DRC results panel
and the `waive_drc_violation` and `unwaive_drc_violation` commands set them,
each as one `SetBoardOptions` undo step. `fingerprint` (#2307, 32 hex digits,
`signex_drc::fingerprint`) is the geometry of the finding's objects when it
was waived; when they change the waiver lapses. A waiver saved before #2307
(26.11.0) has no `fingerprint` key and loads with an empty one; it lapses
once and is waived again. A board whose waivers all lack it is re-saved byte-identical.
`author` (AV-13) names who accepted the finding; the DRC panel's waiver
form asks for it (it starts as the user identity) and `waive_drc_violation`
takes it as `author=`. A waiver with no author writes no `author` key, so a
board saved before it re-saves byte-identical.
See `docs/architecture/pcb-drc.md`, "Waivers".

The panel (#2410) is `[board_options.panel]`, written only when the board has one; the panel edits run its own `SetBoardPanel` command, and the options edits here carry it unchanged. See [PANELISATION.md](PANELISATION.md).

The teardrop rule is `[board_options.teardrops]`, written only when it is not the default (`snxpcb/1.12`); `set_teardrop_rule` and `set_pad_teardrop` change it, each as one `SetBoardOptions` undo step. See [PCB_TOOLS.md](PCB_TOOLS.md), "Teardrop rule".

The pad solder mask and paste expansion rule is `[board_options.mask_expansion]` (#3228), `solder` and `paste` keys each a length in whole nm (`"50000"`) or a percentage of the pad (`"-40%"`), written only when not none (`snxpcb/1.17`). No panel or command changes it yet. See [PCB_TOOLS.md](PCB_TOOLS.md), "Pad mask and paste expansion".

The legend clip (#4426) is `[board_options.legend_clip]`: `clip = true` cuts each legend Gerber image at its side's solder mask openings, and `clearance` (whole nm, 0 to 10 mm, left out at 0) grows each cut. Written only while the clip is on or the clearance is not 0 (`snxpcb/1.29`); off by default. File ▸ Fabrication Outputs writes with it, and an Export Job's Gerber output takes it for each part it leaves unset. No panel or command changes it yet. See [OUTPUT_JOBS.md](OUTPUT_JOBS.md), "Gerber settings".

The layout plan (#2942) is `[board_options.layout_plan]`, written only when it
sets anything (the board then writes `snxpcb/1.12`); `layout_plan_set` changes
it as one `SetBoardOptions` undo step, and the options edits here carry it
unchanged. See [CLI.md](CLI.md), "Layout plan".

A colour that is not `#rrggbb` or `#rrggbbaa` refuses the load; a length that
is not finite refuses the save.
