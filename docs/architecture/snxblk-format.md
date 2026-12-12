# `.snxblk` block diagram format

A `.snxblk` file holds one block diagram (mockup row 171, #2796): blocks,
their ports, signal-flow connections with protocol labels, groups, and the
link from a block to the schematic sheet it stands for. The model is
`signex_types::block_diagram`; the reader is `block_diagram::file`, the
writer `block_diagram::writer`.

## Layout

TOML. The first two keys are the format token and the document id, then
the arrays of tables in a fixed order: every `[[groups]]`, every
`[[blocks]]` with its `[[blocks.ports]]` after it, every `[[connections]]`.
A blank line goes before each table header.

```toml
format = "snxblk/1"
diagram_id = "0193a6c0-0000-7000-8000-000000000000"

[[groups]]
id = "…"
name = "Power"
color = "#d0453aff"

[[blocks]]
id = "…"
name = "DC/DC Buck"
function = "Buck converter"
note = "3 A buck, 570 kHz"
shape = "rounded_rectangle"
x_nm = 70000000
y_nm = 30000000
width_nm = 40000000
height_nm = 25000000
color = "#2f6fdbff"
group = "…"
rails = ["VIN_12V", "VOUT_3V3"]
specs = { "Fsw" = "570 kHz", "Vout" = "3.30 V" }
sheet = "…"
sheet_path = "dcdc.snxsch"
sheet_state = "linked"

[[blocks.ports]]
id = "…"
name = "VIN_12V"
side = "left"
offset_nm = 8000000
direction = "input"

[[connections]]
id = "…"
from_block = "…"
from_port = "…"
to_block = "…"
interface = "power"
label = "VIN_12V 12.0 V"
derived_from = "VIN_12V"
```

| Key | Values | Written |
|---|---|---|
| `shape` | `rectangle`, `rounded_rectangle`, `ellipse`, `hexagon` | always |
| `x_nm`, `y_nm` | the block's top-left corner, integer nm | always |
| `width_nm`, `height_nm` | integer nm, above zero | always |
| `function`, `note`, `label` | text | when not empty |
| `color` | `#rrggbbaa` | when the person picked one |
| `group`, `from_port`, `to_port` | an id in the same file | when set |
| `rails` | net names, in the block's order | when not empty |
| `specs` | an inline table, name to value, sorted by name | when not empty |
| `sheet`, `sheet_path`, `sheet_state` | the sheet's document id, its project-relative path with `/`, `linked` or `unlinked` | together, when the block is linked |
| `side` | `left`, `right`, `top`, `bottom` | always |
| `offset_nm` | along the side from its top or left end | always |
| `direction` | `input`, `output`, `bidirectional` | always |
| `interface` | `signal`, `bus`, `power`, `analog`, `spi`, `i2c`, `uart`, `usb`, `lvds`, or any other name as given | always |
| `derived_from` | the net, bus or harness a generated connection came from | for a generated connection |

Lengths are integer nanometres on disk and `f64` mm in memory, converted
with the same helpers as the schematic and board formats
(`format::mm_as_stored_nm`, `format::nm_to_mm`).

## Determinism

The writer builds the text itself instead of handing the model to a
serializer, so one diagram always gives the same bytes: keys in the order of
the table above, objects in diagram order, specs sorted, an optional key left
out when it is empty, strings as TOML basic strings with `"`, `\` and the
control characters escaped. The corpus under
`crates/signex-types/tests/corpus/block_diagram/` pins it: every fixture
must re-save byte for byte.

## Consistency

Every id is unique in the file, every `group`, `from_*` and `to_*` names an
object in the same file, a connection's two ends differ, names are not
blank and sizes are above zero. `BlockDiagram::fault` is the one check: the
writer refuses a diagram that fails it and the reader refuses such a file,
naming the object. The edit methods (`add_block`, `connect`, …) run the same
check on the diagram they would leave and change nothing when it fails.

An interface name this build does not know reads as `Interface::Other` and
is written back as it was, so a newer build's interface survives a save.

## Generate and regenerate

`generate_block_diagram` and `regenerate_block_diagram` (#2968, `docs/CLI.md`,
"Block diagrams from the hierarchy") make the diagram from the sheet
hierarchy. `signex_net::derive_block_diagram` reads the compiled design into a
`DerivedDiagram`; `signex_types::block_diagram::regenerate_block_diagram`
merges it into a diagram (generate merges it into an empty one). No new file
key: a generated connection is the one with `derived_from`, a linked block
the one with `sheet`.

**Blocks.** One per sheet file the hierarchy reaches, in walk order, named
after the sheet symbol that first places it (the file stem for a page no
symbol places). A sheet that places other sheets and has no parts of its own
on any occurrence is the frame the blocks sit in, not a block. A repeated
sheet is one block. A sheet whose file carries no document id cannot be
linked and is left out. Ports are the sheet symbol's entries, a
`Repeat(<net>)` entry by its net (a page no symbol places: its Hierarchical
labels); inputs sit on the left side, outputs and the rest on the right,
`PORT_PITCH_MM` apart, the block growing to fit. Rails are the power nets the
sheet touches.

**Connections.** Each net touching two or more blocks joins a signal group,
the first rule that applies naming it:

| Group | When | Interface | Label |
|---|---|---|---|
| the bus text | the net is a member of a bus an entry or a label writes (`D[0..7]`) | `bus` | the bus text |
| the net | a power net | `power` | the net |
| the harness type | the net is named `TYPE.ENTRY` | `bus` | the type |
| the text before the last `_` | any other net (`I2C_SDA` is `I2C`, `VOUT_3V3_CH1` is `VOUT_3V3`) | the protocol the prefix names, trailing digits ignored (`SPI1` is `spi`), else `signal` | the signals after the prefix (`SCL, SDA`) for a protocol, the prefix for another group of several nets, the net for one |

A group of one net goes by the net's own name. The flow starts at the first
block whose port for the group is an output, else the first block, and runs
to each other block: one connection per pair. A port matches the group by
name, or as a bus entry that carries one of its nets or shares its prefix.

**Regenerate.** A sheet with no block gets one, laid out in rows by depth
below every existing block. A linked block follows its sheet: a renamed or
moved file updates `sheet_path` (the document id stays), a sheet that left
the project marks the block `unlinked` (it stays, with its ports and
hand-drawn connections), a sheet that comes back links it again. Rails and
ports follow the sheet; a hand-drawn connection on a port the sheet lost
ends on the block's edge. Generated connections are matched by
`derived_from` and their two blocks: changed in place, added or removed.
Positions, sizes, colours, notes, groups and every hand-drawn block and
connection stay. A name stays too, except that a block still named after
its old file (the stem a sheet with no symbol name gives) follows a renamed
sheet (`name_followed`); no key in the file records whether a name was
typed, so the format is unchanged. With `RegenerateOptions { unlink: false
}` (the tab's Re-sync, `unlink=skip`) a block whose sheet left the project
stays linked with its generated connections and is listed in `skipped`;
`unlink_blocks` unlinks chosen blocks afterwards, as the review's Apply
selected does (mockup row 210). The changes are listed (`DiagramChange`) and
written only when asked. A sheet that is there but does not read refuses
the run.

**Writes.** A run that writes the file is a project write: it is refused
while its project folder is being renamed, and a rename waits for it. A run
that would write under a diagram held open is refused, except the tab's own
Re-sync, which merges into the open diagram as one undo step (answer key
`into_tab`) and leaves the write to Save. An edit made while Re-sync reads
the hierarchy wins: the merge is dropped and Messages says so.

**Parts (#3180).** The read also lists each block sheet's parts
(`DerivedBlock::parts`: designator and value, in placement order, each part
once, power ports left out), by sheet id. The tab reads them from its sync
check's read (`SyncStatus::derived`), so they show from the check on open,
with no Re-sync (#3384); a Re-sync shows the parts its follow-up check
reads. A linked block draws its sheet's file and a parts line (the first
two parts with their values, then `… N parts` when there are more; mockup
row 171), Properties lists them under Parts, and the Hierarchy section at the
top of the side pane lists the linked blocks and picks one on click. The
parts are view state: no key in the file holds them, so a changed part list
is no change to the diagram.

## Routing

`BlockDiagram::route` (`block_diagram/route.rs`, #3181) is the one route a
connection is drawn along, on the canvas and in the SVG and PDF exports.
Each end starts on its port, or in the middle of the side of its block that
faces the other end, and leaves square to that side. When nothing is in the
way the route turns halfway between two ends that leave along one axis
(four points), and once where the lines of two ends on crossing axes meet.
When that route would pass through a block it does not end on, it goes
around instead: each end leaves straight for `ROUTE_CLEARANCE_MM` (4 mm),
and the route runs along lines that clearance outside every block, keeping
half of it off each block, the shortest such route with a turn costing as
much as 10 mm of length, never arriving with a last leg that doubles
back. Where no such route exists (blocks closer than the clearance) the
plain route is drawn, as it is in a diagram of more than 64 blocks, which
is not searched. The label sits on the middle of the longest level segment
no block covers, else of the longest segment no block covers, else of the
longest segment; the first of equal ones. A straight run is one segment
however many points it passes, so a straight connection carries its label
at its middle.

Connections between the same two blocks with no port at either end
(`route/lanes.rs`, #3385) each run in their own lane. The group, in the
diagram's connection order, is spread `ROUTE_CLEARANCE_MM` apart, centred
on the route the first of them takes; the step shrinks so every lane ends
on the side of each block. A lane is that shared route moved sideways:
every segment keeps its direction, so each lane turns at its own place and
two lanes neither share a stretch nor cross, and its label sits on its own
longest level segment. A label is drawn above its point, except that of
the lowest lane on the screen when it lies below the shared route, which
is drawn below it (#3466): the lanes of a pair are closer than a label is
tall at most zooms, so a label above the lower lane would sit across the
upper one, and across a route that leaves the same side between them. The
canvas and the SVG and PDF export read the side from
`RoutedConnection::label_side`, so they agree. With three or more lanes
the middle ones keep their label above, and the 4 mm step stays. A
connection drawn the other way runs in its lane reversed. A ground
connection is counted whether Show GND draws it or not, so the other lanes
stay where they are when it is toggled; the label side counts only the
lanes drawn (`BlockDiagram::routes_drawn`, Caner 2026-12-12), so with Show
GND off a lone "+5V" beside a hidden ground keeps its label above. The
export draws every connection. A connection on a port is never in a group:
the port gives it its own end.

`BlockDiagram::routes` works out every connection's route and label point
at once. The canvas keeps them for the diagram as it is and Show GND, and
works them out again only when either differs, so a pan, a zoom or a hit test does
not search again; the steps of the search grid that pass through a block
are closed once, when the grid is made.

## Version

`snxblk/1` (`SNXBLK_VERSION`). A newer minor opens read-only and its saves
are refused, as for the other document formats; a newer major, a foreign
token and a file with no token are refused on load
(`docs/FORMAT_VERSIONS.md`). A file with no `diagram_id`, or the nil one, is
given a new id on read and the next save writes it (`docs/DOCUMENT_IDS.md`).
