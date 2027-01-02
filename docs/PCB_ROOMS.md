# Rooms on a board

A room is a named area of a board that holds the parts of one schematic
sheet placement, or one channel of a sheet placed several times (#2457).
Rooms are drawn on the board, edited in Room Properties, made one by one with
Place ▸ Room or for the whole design with Design ▸ Rooms ▸ Create Rooms from
Sheets, and checked by the design rule `builtin::part_outside_room`.

## Model

`signex_types::pcb::room::Room`, kept in `PcbBoard::rooms`:

| Field | Meaning |
|---|---|
| `uuid`, `name` | Identity and the name drawn at its top-left. |
| `source` | The sheet placement (`InstancePath`) whose parts it holds, and for a channel its number from 1; `None` for a room drawn by hand. |
| `layer` | `top`, `bottom` or `both`: the side view that shows it. |
| `outline` | A rectangle (`x`, `y`, width, height) or a polygon of corners, board mm. |
| `colour` | `#RRGGBB`, from a fixed palette (`ROOM_PALETTE`) in creation order, stored in the room so it keeps its colour when other rooms come and go. |
| `keep_parts_inside`, `margin_mm` | The rule: a member part outside the outline shrunk by the margin is a DRC finding. |
| `locked` | A locked room refuses a move and a fit. |

**Membership.** A footprint is a member of a room when its schematic link
names a part on the room's sheet placement or a sheet below it
(`Room::holds`, the same "is under" rule Update PCB uses). A room without a
source holds no parts. The side of the board does not change membership; the
layer only says which side view shows the room.

## Edits

Every edit is one board command and one undo step
(`signex_engine::pcb::rooms`): `AddRoom`, `RemoveRoom`, `EditRoom` (name,
source, layer, shape and outline, colour, rule, margin, lock), `MoveRoom`,
`FitRoomToParts` and `PullPartsIntoRoom`. Each inverse restores absolute
values (`PlaceRoom` puts back the outline and every moved part's origin), so
undo is exact.

- **Move** moves the room so its box starts at the new X / Y and moves its
  unlocked member parts by the same distance. A locked room refuses it.
- **Fit room to parts** sets the outline to the rectangle round the members'
  bodies plus the margin. A locked room, or one without members, refuses it.
- **Pull parts into room** packs the unlocked members outside the room into
  its outline shrunk by the margin as Arrange in Box packs
  (`pcb_geom::pack_in_box`): in rows from its top-left, tallest first, each
  origin on the components grid, 0.5 mm apart and from the edge, and clear of
  the members already inside. Parts that do not fit go on in rows below the
  room. A polygon room is packed into the box round it.
- **Shape**: Rectangle ↔ Polygon. A rectangle becomes the polygon of its four
  corners; a polygon becomes the rectangle round it. A polygon's corners are
  edited on the canvas (below).
- **Delete** (#2693): Delete on the board removes the selected rooms with the
  rest of the selection, as one undo step (`RemoveRoom`, through
  `delete_selection`). The room's parts stay where they are. A locked room
  refuses it, and greys Delete while it is selected.

## Corners

A selected polygon room shows its handles on the canvas when it is the only
thing selected and is not locked (#2693): a square on each corner and a round
one on the middle of each edge, drawn above the copper as the sheet's Bezier
handles are. Each edit is one undo step (`EditRoom` holding the new outline,
built by `signex_engine::pcb::rooms::corner_edit`), and the parts stay where
they are.

- **Move a corner**: drag its square handle. The corner drops on the
  Non-Components grid under the pointer.
- **Add a corner**: drag the round handle of an edge. The new corner goes
  where it drops, between that edge's two corners.
- **Remove a corner**: double-click its square handle. A room keeps at least
  three corners: removing one of a triangle is refused in Messages.

While a handle is held the room is drawn as the drop would leave it, the held
corner filled; Esc drops the drag with nothing changed. A handle wins a press
and a plain click over whatever lies under it, so the room stays selected. A
corner that would land on the corner next to it is refused. A rectangle room
has no handles: switch its Shape to Polygon first. Handles do not show while a
tool, Measure or a Move is armed, on a read-only board, while the selection
filter's Rooms chip is off, or while the View Options hide rooms. An undocked
board window shows the handles of the room selected in it, and a drag there
edits that window's board.

## Place ▸ Room

`place_board_room`, the row after Keepout in Place on a board and in the PCB
Active Bar's copper-area group. The first click is a corner; the room follows
the pointer, drawn like a selected room; the second click places it as one
undo step, named `Room N` (the lowest free number) in the next palette colour,
with the default 0.5 mm margin and the rule off. The tool then ends and the
new room is selected, so Properties shows it. Esc drops the first corner,
then ends the tool.

## Room Properties

With exactly one room selected, the Properties panel shows Room Properties:

- the header: a swatch in the room's colour, "Room", the name as an accent
  pill and the lock button;
- a line-art illustration (the room's shape, its member parts, outside ones
  in the error ink, and the margin outline while Keep parts inside is on)
  with Width, Height, X, Y, Layer and Margin callouts linked to their fields:
  hovering either lights the other. There are no handles on the drawing; the
  fields edit;
- **Room**: Name, From sheet (the sheet placements the board's parts are
  linked under, named by the room made for them or by a short id), Layer,
  Shape and Colour;
- **Position**: X / Y and Width / Height, mm. X / Y moves the parts too;
- **Parts**: "N inside" or, in the warning colour, "N outside"; a chip per
  member, an outside one marked "· outside"; Pull parts into room and Fit
  room to parts;
- **Rule**: Keep parts inside heads the section as its switch; with it off
  the caption and Margin grey out. A part outside its room adds a warning
  banner naming the part, the distance and the room, with a Pull into room
  link.

Without the rule, a part counts as outside only past the outline itself.

## Create Rooms from Sheets

`create_rooms_from_sheets` (Design ▸ Rooms), greyed without a board in view
that belongs to an open project. It reads the project's sheets off the update
thread and opens the dialog for the sheets placed directly under the root.

The sheets that decide the rooms have to be read, because the rooms are laid
out together: the root, each page the project lists that the root does not
reach, and the sheets placed directly under one of these that gives rooms. (A
page below another top sheet may give none: see "proved safe" below.) While one is
missing, cannot be read, is over 64 MiB when read from the disk, lies outside
the project folder (also through a link) or is placed from outside its
parent's folder, no dialog opens, no room is made, and Messages names such
sheets and why. A headless run and an agent ask the same function
(`sheets_for_rooms` in `state/commands/rooms_from_sheets.rs`); they get the
cause of an unreadable sheet as a word where the window says it in full, but a
file outside the project folder is said in the same words to all three. The
read is the same for all three, a person included: only files in the project
folder, and of the open sheets only those in it, taken as they are held
whatever their size. A file refused for its size is named with its size and
the limit.

**A sheet kept outside the project folder.** A project could make rooms for a
sheet that is a link out of its folder, and for the sheets of a listed page
outside it. Now it cannot, and the reason names the file: `mcu.snxsch is
outside the project folder, or is a link out of it, so it is not read`. To
make the rooms, put the sheet into the project folder:

- **A link:** put the file itself in its place, under the same name. Delete the
  link first: Save As onto its name is refused, because it leads out of the
  folder, and writes nothing.
- **A sheet symbol that names a file outside:** put a copy beside the sheet
  that holds the symbol, or below it, and set **File** in the symbol's
  Properties to the copy. Keep the symbol: the parts on the board are linked
  to it, not to the file.
- **A listed page:** remove it from the project and add the copy.

Move or copy the file. For a sheet of another project, open it there and use
**File ▸ Save As…** into this folder: such a sheet can keep its symbols in its
project's file, so a plain copy may open read-only with its parts drawn as
missing bodies, and Save As writes them into the copy. A copy does not bring
the sheets it places: copy those the same way, into the same folders below it.
A copy does not follow later changes of the original. A sheet over 64 MiB has
to be made smaller or split.

**A sheet further down that was not read** does not stop the rooms while it is
proved to change none of these:

- **How many rooms:** one for each placement directly under a top sheet (the
  root, or a listed page the root does not reach), `placement.chain().len()` 1
  in `rooms/read_sheets.rs`. The channels of a repeated sheet come from the
  symbol in the top sheet.
- **What a room holds:** the parts whose link on the board starts with the
  room's placement (`is_under` in `signex-types`, `pcb/room.rs`). The plan
  (`plan_rooms_from_sheets`) takes the board and those placements and reads no
  sheet, so a part of a sheet that was not read, placed once or several times,
  is in its room all the same.
- **Where the rooms and parts are:** the same function computes them, from the
  board, the placements in their order and the options.

The rooms are then made, and the sheet is named as not read: in Messages when
the dialog opens, and in the answer's `unread_sheets`.

What it places is not known, though, and it may place a top sheet. That one is
then no top sheet any more (`order_roots` in `signex-net`; the root is not
exempt), so the sheets under it lose their rooms and the others move. So it is
refused, like a sheet directly under a top sheet, while it may place
**another** top sheet than the one it is below, and that one places sheets:
below the root a listed page, below a listed page the root or another listed
page. Two kinds of top sheet are proved safe and do not refuse:

- **One outside the folder of the sheet that was not read.** A sheet places
  only files in or below its own folder (`resolve_child_reference` in
  `signex-net`), and so do the sheets it places. What was not read in `sub/`
  cannot place a page beside `sub/`. The paths are compared as the volume
  compares them, letter case included. A link does not change this: a sheet is
  known by its path, not by the file a link leads to.
- **One below another top sheet, when nothing places that other one.** It is
  walked as a sheet of the other, so the sheets it places have no room to
  lose. Pages that place each other do not count as safe: one of them comes
  first, and its sheets get rooms.

A sheet placed from outside its parent's folder is refused while another top
sheet places sheets, in any folder: its own folder is not its parent's.

A sentence names the first 20 such sheets and counts the others. Create runs
on the sheets read when the dialog opened.

- **Rooms to create**: one row per sheet placed once, then the channels of
  each sheet placed N times, named `<sheet>_CH1`..`<sheet>_CHN`. Each row has
  a checkbox, its colour, its name, its sheet file and its part count.
- **Options**: Shape (Around parts, Even grid), Margin (0.500 mm), Layer,
  Move parts into their rooms (on), Add "Keep parts inside" rule (on),
  Replace existing rooms with the same name (off).
- **Preview**: the board outline on the board palette's dark ground, its
  parts, the planned rooms dashed, and the parts that will move drawn dashed
  where they are now.
- **Create N Rooms** runs the plan as one undo step; the footer counts the
  rooms and the parts that move.

The planner is pure (`plan_rooms_from_sheets`):

- *Around parts*: the box round the members already on the board (inside the
  board's outline box) plus the margin. With Move parts on, the members off
  the board are packed into it as Pull parts into room packs them, and the
  room grows over the rows they take. A sheet with no member on the board
  gets a grid cell.
- *Even grid*: the board's box split into one cell per room, rows of about
  the board's aspect.
- Colours follow the palette per sheet in order, after the rooms the board
  keeps; the channels of one sheet share its colour.
- A room of the same name already on the board stays and its sheet gets no
  new room, unless Replace is ticked: then the old room is removed and the new
  one takes its colour.
- With Move parts on, members outside their room are packed into it.

Create runs the command's operand handler (below) on the sheets the dialog
read, with the dialog's options and the ticked rooms by name.

While a branch switch or a reload of an open document runs, the dialog waits
before it opens, at most 30 seconds. When the project changed that way after
the list was read, the dialog says so and Create is off; close it and open it
again (#4445).

## Arrange in room

`arrange_in_room` (#2457), from the palette on the room Properties shows,
packs every unlocked member of the room inside it again
(`signex_engine::pcb::rooms::arrange_room`): Arrange in Box's packer, order,
gap and grid, into the outline shrunk by the margin, clear of the locked
members and of the other parts whose extent meets the room. What does not fit
goes in rows below the room, as Pull parts into room puts it. One undo step;
Messages says how many parts moved and how many did not fit. With no room
selected it says to select one.

## Auto place

`auto_place` (#2941), from the palette on the board in view, places the
unlocked members of every room (or the rooms named) inside the room, one at
a time, at the place of the lowest weighted score
(`signex_engine::pcb::rooms::auto_place`). Placement only: nothing is
routed, and no part turns or changes side.

- **Places tried:** origins on the components grid, at least 0.5 mm apart,
  whose body stays inside the outline shrunk by the margin and keeps the
  0.5 mm arrange gap from every part already settled on the same side
  (locked parts, parts of no room or of a room not placed, parts placed
  before it) and out of every keepout that forbids components: the board
  sketch's, the keepout zones and those a settled part owns, where that
  part now stands, but not the part's own; nor where the part's own
  keepout, moved with it, would cover a settled part (#4357). A part's own
  keepout keeps out only parts on a side whose outer copper it covers, as
  the design rule check reads a body (a top-copper keepout of a top part
  leaves bottom parts free); the board sketch's and the keepout zones keep
  parts out on either side. At most
  4096 places per part: the pitch doubles until they fit. Among equal
  scores the first in rows from the top-left wins.
- **Order:** the parts that share the most nets first, then the largest,
  then by designator and uuid.
- **A part's room** is the deepest room that holds it.
- **Priorities**, each in mm, lower is better:
  - *connection*: shared nets times the distance between the parts'
    centres, against every settled part;
  - *thermal*: how far a part marked `hot` comes inside the thermal gap
    (5 mm) of another hot part or one marked `heat_sensitive`;
  - *separation*: how far a part marked `noisy` comes inside the separation
    gap (10 mm) of one marked `sensitive`;
  - *edges*: how far a connector is from the nearest edge of the board's
    box.
- **Marks:** the words of the footprint's `Placement` property (comma or
  space separated, any case): `hot`, `heat_sensitive`, `noisy`, `sensitive`,
  `connector`. A part with designator J, P or CN and a number is a
  connector too. `marks=U3:hot,U5:quiet` gives parts' marks for one run in
  place of their property's (`quiet` is `sensitive`) and writes nothing to
  the board.
- **Weights:** each 1 by default; `weights=connection:3,edges:5` sets some,
  0 turns one off.
- A part with no free place, or whose body does not convert, stays where it
  is and is named in the answer. The answer has the score per priority
  before and after, over the parts placed.

The run is one undo step; `dry_run=true` only reports. The same board,
rooms and weights give the same placement. Reading the weights from a layout
plan stored with the board is #2942.

## From the command line

Every rooms command runs headless from operands on the board `document`
names (#2935): `place_board_room`, `create_rooms_from_sheets`,
`arrange_in_room` and `auto_place`, each answered with JSON, and
`set_board_room`, which has no window route: it moves or reshapes a room
(`MoveRoom`, then `EditRoom`) or sets its lock, as one step. Place ▸ Room's
second click, the dialog's Create, Arrange in Room and Auto Place in Rooms
run the same handlers. Operands and answers: `docs/CLI.md`, "Rooms and
placement".

## Design rule

`builtin::part_outside_room` ("Part outside its room"), error by default and
overridable like the other built-in rules. Only rooms with Keep parts inside
are checked, so a board without such rooms gets the report it got before. A
member part whose body box (`pcb_geom::checked_body`: the courtyard outline
without its display stroke, else the pads) is not inside the
room's outline shrunk by its margin is a finding; `measured_nm` is how far
the body reaches past that line, `required_nm` the margin, and the items are
the footprint and the room. Its check-report message names them:
`R2 is 1.2 mm outside room dcdc`.

## File format

Rooms are a top-level `[[rooms]]` array of the `.snxpcb`, written only when
the board has rooms, so a board without them saves byte-identical. Lengths
are integer nm like every other on-disk geometry.

```toml
[[rooms]]
uuid = "..."
name = "dcdc"
sheet = "/<placement uuid>"
layer = "top"
shape = "rectangle"
x = 20000000
y = 2000000
width = 24000000
height = 33000000
colour = "#A058C8"
keep_parts_inside = true
margin = 500000
locked = false
```

A polygon room has `shape = "polygon"` and `points = [[x, y], ...]` instead
of `x`, `y`, `width` and `height`; a channel room adds `channel = <n>`. A
room that cannot be read (an unknown layer or shape, a colour that is not
`#RRGGBB`, a rectangle without size, a polygon under three corners, a
negative margin, a bad sheet path) refuses the file, naming block `rooms` and
the room's row. A key this build does not know in a room refuses the file
the same way, naming block `rooms`, the room's row and name, and the key;
the file is left as it is (Caner, 2026-12-22, #4209). The format keeps no
unknown keys (Caner, 2026-11-08, #2207), so a save would drop the key: before
#4209 a room was read without it and saved without a word. A board whose
token is a newer minor than this build writes still opens with such a key,
read-only: the key is kept in the file and saving is blocked (Caner,
2026-12-26).

A board with rooms writes the format token `snxpcb/1.6` (`snxpcb_token`, from
content), so a build that reads only up to `snxpcb/1.5` opens it read-only
and refuses every save rather than writing the board without its rooms. A
board without rooms keeps `snxpcb/1.4`, or `snxpcb/1.5` with layer colours,
byte for byte, and removing the last room writes the lower token again
(maintainer decision 2026-11-20, `docs/FORMAT_VERSIONS.md`).

## Hiding rooms

The Rooms eye in the Layers panel's View Options, or `set_object_visible
kind=rooms`, hides every room of the board view (#2693): they are not drawn,
picked, boxed or grabbed (a press inside one starts a box), a selected one
shows no handles, and All Objects counts them. It is a view setting
like the other kinds, kept per board in the preferences (`hidden_objects`),
never in the `.snxpcb`. The selection filter's Rooms chip still turns only
their picking on and off.

## Not built yet

- From sheet names placements by the room made for them or a short id, not by
  their sheet file.
