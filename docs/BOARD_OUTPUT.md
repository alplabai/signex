# Board output: reports and print

What a board gives out besides its fabrication files: four report tables
(#2404) and a printed or PDF drawing of its layers (#2402). Both read the
board as it is in memory; neither changes it, so there is no undo step and no
dirty mark. Fabrication outputs (Gerber, drill) are a separate feature.

The domain code is in `signex-output`: `board_report` (the tables) and
`pdf::board` (the drawing). The app slice is `crates/signex-app/src/app/board_output/`
and its dialogs `crates/signex-app/src/app/view/dialogs/board_output/`.

## Reports

| Report | Columns | Rows |
|---|---|---|
| BOM (`bom`) | designators, quantity, value, footprint, description, type | One per value + footprint + description + type, designators in natural order (`R1, R2, R10`), lines ordered by their first designator. A type the BOM leaves out (`ComponentType::in_bom`, #2365: Standard (No BOM), Mechanical, Graphical, Net Tie) is not listed. |
| Netlist (`netlist`) | net, node count, nodes | Every net of the board's net table and every net a pad names, net 0 left out, in natural name order; nodes are `designator.pad`. |
| Net lengths (`net_length`) | net, length (mm), tracks, vias | The same nets; the length is every track on the net (`pcb_geom::net_routed_length_mm`), summed in integer nm. |
| Components (`components`) | designator, footprint, value, x, y (mm), rotation (degrees), side | Every footprint in designator order; X and Y count from the board origin with Y up (`BoardOrigin::to_user`), as the board panel shows them. |

Cells are typed (`ReportCell`): text, a count, millimetres, degrees, a side,
a component type, or missing. The dialog shows lengths in the user's unit
(mm or mil, as the board panel), sides and types in words. JSON carries
numbers as numbers and the column ids below. CSV is RFC 4180 with a UTF-8
byte-order mark and CRLF line ends, the BOM export's writer (quoting, and a
cell a spreadsheet would run as a formula is neutralised); the header row is
the column ids: `designators`, `quantity`, `value`, `footprint`,
`description`, `type`, `net`, `node_count`, `nodes`, `length_mm`, `tracks`,
`vias`, `designator`, `x_mm`, `y_mm`, `rotation_deg`, `side`. Millimetres are
written to the nm, degrees to a thousandth, trailing zeros dropped.

Surfaces: Tools ▸ Reports ▸ Board BOM, Board Netlist, Net
Lengths…, Components (`board_report_bom`, `board_report_netlist`,
`board_report_net_length`, `board_report_components`), the Board panel's
Reports button (the BOM), the palette; Board Reports switches between the
tables and has Export CSV (`export_board_report`: the table in view, the
BOM when the dialog is closed). A table is made from the board when its
kind is picked; Export CSV makes it again from the board as it is then.

The dialog (900 x 620, mockup row 117): a toolbar with the four kinds as a segmented
switch, a filter field and the row count ("18 rows", or "3 of 18 rows"
while the filter hides some); the table, whose header stays put while the
rows scroll; and a footer caption that says what the rows are and the unit
("Lengths in mm · routed copper only", "Positions in mil · rotation in
degrees"), with Cancel and Export CSV…. Rows are 26 px, one line each; a
long cell (the pads on a net, a BOM line's designators) ends in an ellipsis
and shows its whole text on hover. Numbers (Qty, Pads, Routed Length,
Tracks, Vias, X, Y, Rotation) sit right in the mono face, as do net names
and designators; lengths and positions are bare numbers in the user's unit,
since the caption names it. Each report lets one column take the spare
width (Description, Pads on the Net, Net in Net Lengths, Footprint in
Components); the others have fixed widths. A click on a heading sorts by
that column (numbers by value, text in designator order, a missing value
last either way), a second click turns the order round; Net Lengths opens
longest first, the others in the report's own order. The filter keeps a row
when one of its cells, as the CSV writes it, holds the text, ignoring case.
Filter and sort are view only: Export CSV writes every row in the report's
order, the same bytes as with neither. Picking another kind clears both;
picking the same kind keeps them. A report with no rows says "This report
has no rows for the board." centred in the table; a filter that matches
nothing says so instead. A row click does nothing (no cross-probe yet), and
the board BOM stays one of the four kinds.

Agents and the CLI: `board_report_<kind> document=<board>` answers with
`{kind, columns, rows, document}`; it is on the agent channel.
`export_board_report document=<board> kind=<kind> path=<file> [overwrite=true]`
writes the CSV
and answers, once it is written, with the path and row count (`export`
capability). The path follows the export rule of the notebook exports
(#2470): a `.csv` file, never a Signex document or inside `.git`, an existing
file replaced only with `overwrite=true`. On the agent channel it must lie in
the board's project folder ([AGENT_SOCKET.md](AGENT_SOCKET.md), "Allowlist").
The board must be open.

Tools ▸ Reports ▸ Export Net Lengths (CSV)… (`export_net_lengths_csv`, #2923)
writes the Net Lengths table as Export CSV writes it, whatever table Board
Reports shows. Tools ▸ Reports ▸ Board Print… (`board_print`) opens Board Print
/ PDF. Both are window-only; see [MENU_BAR.md](MENU_BAR.md#root-menus).

## Print and PDF

On a board, File ▸ Print (Ctrl+P), File ▸ Export ▸ PDF and
`export_board_pdf` open Board Print / PDF.

- **Layer sets** (`BoardLayerSet`): Top Side (top copper and every top-side
  technical layer), Bottom Side (the same below), Inner Copper, Outline and
  Mechanical (the outline, margin, mechanical and documentation layers), and
  the two assembly drawings, Assembly Drawing, Top and Assembly Drawing,
  Bottom (see "Assembly drawings" below). A layer the build does not know
  prints with no set.
- **Pages**: one page per chosen set, in that order, or every chosen layer
  set on one composite page (drawn mechanical, inner, bottom, top, so the top
  side is on top). An assembly drawing is always a page of its own, after the
  composite page.
- **Mirror the bottom side**: a page of the bottom set or of the bottom
  assembly drawing is drawn mirrored left to right, as seen from below. A
  composite page is never mirrored.
- **Scale**: Fit to Page fills the space inside the 10 mm margins and above
  the title block; 1:1 prints the board at its size, centred (a board larger
  than the page is cut at the page edge; the page is flagged and the export
  warns which pages run off). The board's extent is its outline's,
  or the default board area when it has none.
- **Ink**: each set in its colour on white paper, or everything black.
- **Show**: the board outline on every page, drill holes (pad and via holes
  drawn open), and the title block (the board name, the page's sets, each
  followed by the stack names of its copper, `Top Side (L1)`, `Inner Copper
  (L2, L3)` (#3331), the scale as `1:1`, `1:2.5` or `2:1`, and `n / N`).

Drawn per set: a polygon pour as its computed fill (clear of other nets'
copper, as on the canvas) with its outline stroked, a keepout or other rule
area as its outline only, any other zone filled (with its usable holes);
tracks and free arcs at their width, ending in their cap (round, PDF's
projecting square cap for Square, the butt cap for Flat; #2575), pads and
vias on the set's copper,
footprint and board drawings and texts on the set's layers. Texts are
placed and turned, not mirrored. Lines thinner than 0.25 pt print at 0.25 pt.

Defaults: Top, Bottom and Outline and Mechanical on their own pages, the
bottom mirrored, fitted, colour, outline, drill holes and title block on, A4
landscape. The dialog keeps its options for the next opening in the session.
Export PDF asks for the file and writes it off the UI thread, crash-safe.

The dialog (780 x 600, mockup row 116) puts the options on the left: Layer Sets with
how many of the six are ticked, a Layout group with Pages, Scale and Ink as
segmented controls on aligned labels, and Show. Mirror the Bottom Side is
greyed and deaf, with a hover note, while no bottom set (Bottom Side,
Assembly Drawing, Bottom) is ticked; its value is kept. On the right is the
page plan, live with the options: the page count, then one card per page
of `BoardPrintOptions::page_plan` (a schematic page, not a rendered
thumbnail), with the page number, the set names (joined with `+` on a
composite page), a "mirrored" tag on a mirrored bottom page only, and the
board's layers the page prints (`BoardPrintOptions::page_layers`: the
board's own layers each set holds, in the board's order, and the outline
when it is drawn on every page). While sets are left unticked a last card
lists them as not printed. With no set ticked the plan shows "Pick at least
one layer set to print." and Export PDF… is disabled. The footer has Export
Assembly SVG… on the left, Cancel and Export PDF… on the right.

Headless and CLI: `export_board_pdf document=<board> path=<file>
[overwrite=true]` with the
optional `layers` (comma-separated set ids `top`, `bottom`, `inner`,
`mechanical`, `assembly_top`, `assembly_bottom`), `pages` (`per_set`,
`composite`), `scale` (`fit`, `one_to_one`) and the switches `monochrome`,
`mirror_bottom`, `outline`, `drill_marks`, `title_block`; anything left out
is the default above. The answer lists each page's sets, mirror, scale,
printed size in mm and whether the board runs off the page, and the export's
warnings, once the file is written (`export` capability). The path follows the
same export rule as the CSV (a `.pdf` file; `overwrite=true` to replace
one), and on the agent channel it must lie in the board's project folder
(#2470).

Not yet: footprint designator and comment texts on the layer set pages, a
raster preview of the pages, a system printer, and a page size other than A4
landscape in the dialog (the options carry one).

## Assembly drawings

One builder, `signex_output::assembly_drawing(board, side)`, makes the top or
the bottom assembly drawing as a list of marks in board mm; the board PDF
draws it as a page and `signex_output::assembly_svg` writes it as SVG, so the
two never differ.

- **Content**, in drawing order: the Dimensions layer (board drawings,
  texts and linear dimensions), the side's Fab, Assembly and Fiducial layers
  (footprint and board drawings and texts), the side's Designator layer, the
  designator of each part on that side, then the board outline and the Edge
  Cuts drawings (the board's and the footprints', such as a slot) on top.
  The designator is the part's own designator text when
  it sits on the side's Designator layer (left out when hidden), else the
  designator centred on the part's origin, turned with the part and kept
  upright, 1 mm high. Silkscreen, copper, courtyard and the other side are
  left out.
- **Inks**: outline black, fab grey, assembly blue, fiducial green,
  designators red, dimensions purple; black in monochrome.
- **Extent**: every mark, the outline and Edge Cuts drawings included, else
  the default board area; a text counts with its estimated box, not only its
  centre. An assembly page is framed on it, so a dimension or a part body
  past the board edge stays on the page and a board drawn only with Edge
  Cuts lines still fills it.
- **PDF**: the sets Assembly Drawing, Top (`assembly_top`) and Assembly
  Drawing, Bottom (`assembly_bottom`) of Board Print / PDF, with the page's
  scale, ink, mirror and title block options.
- **SVG**: one file per side, `<board>-assembly-top.svg` and
  `<board>-assembly-bottom.svg`. One view-box unit is one board mm with a
  2 mm margin, so the file prints 1:1; numbers to the micrometre; texts are
  centred `<text>` elements in Roboto (a viewer falls back to sans-serif).
  The bottom file is mirrored when Mirror the Bottom Side is on.

Surfaces: Board Print / PDF's Export Assembly SVG, Tools ▸ Reports ▸ Assembly Drawings
as SVG... and the palette's
Assembly Drawings as SVG (`export_assembly_svg`) ask for a folder and write
the drawings of the chosen assembly sets, both sides when none is chosen,
off the UI thread and crash-safe; a file already in the folder is replaced,
and its Messages line says "Replaced" instead of "Wrote". Headless and CLI:
`export_assembly_svg document=<board> path=<folder>` with the optional
`sides` (`top`, `bottom`; both when left out), `mirror_bottom` (on when left
out) and `monochrome`; the answer lists each file's side, path and mirror.
A `path` inside a `.git` folder is refused.
So is a folder named with one of Signex's document extensions (any letter
case: `.snxsch`, `.snxpcb`, `.snxprj`, `.snxlib` and the rest of
`project_vcs_files::is_document_extension`; `out.snx_backup` is not one),
before any folder is made; the document is left as it is. Since #4287 so is a folder below such a name
(`board.snxpcb/out`, `parts.snxlib/out`; a `..` is taken out first, so
`board.snxpcb/../out` is `out`), and a place of a library the app knows (an
open one, one an open project lists, a global or installed one, the stock
library): its own folder (`<Name>/` holding `<Name>.snxlib`), unless that
folder is an open project's (as a library delete takes it, #4313), or a
folder inside the folders a library delete takes (`classes/`, `symbols/`,
`footprints/`, `sims/`, `3dmodels/`, `assets/datasheets/`) or the library
writer's `step/`; any other folder beside the `.snxlib` is written. The
Assembly drawings folder picker refuses the same folders, `.git` included,
before anything is written. A library the app does not know is not caught yet, and a link into a library is not
followed (#4306).
CLI only (`export` capability). Agents: `board_assembly_drawing
document=<board> side=<top|bottom>` with the same switches answers
`{document, side, mirrored, extent_mm, svg}` and writes nothing; in a window
it opens Board Print / PDF.

Golden tests: `signex_output::svg::board::tests` and
`signex_output::pdf::board::assembly_tests` draw the corpus board
`mixed-tht-smd` and compare with `crates/signex-output/testdata/assembly/`
(regenerate with `UPDATE_GOLDEN=1 cargo test -p signex-output assembly` when
the drawing is meant to change). The PDF goldens are the pages' content
streams with numbers rounded to 0.01 pt.

Not yet: free arcs and free pads on the drawing's layers.

## Not-fitted parts

Board Print / PDF, the assembly drawings (PDF pages, SVG files and the
agent's `board_assembly_drawing` text) and Generate's assembly PDF and SVG
files mark the footprints the board view crosses out (#3376): the parts the
project's active variant leaves out, a part marked DNP in Base included,
while "Cross out not-fitted parts" is on (`docs/RENDERING_RULES.md`,
"pcb-not-fitted"). The footprints are decided on the stored board.

- **Layer pages**: on a page that prints the footprint's side (Top Side,
  Bottom Side), its pads and drawings are drawn faint, each ink moved 60 %
  of the way to the paper as a sheet greys a not-fitted part, and a cross
  runs corner to corner over the box around its pads, widened by 0.25 mm,
  strokes 0.2 mm wide, over the copper and drill holes and under the
  outline. Its designator and comment keep their ink. Inner Layers and
  Mechanical pages draw no cross. In monochrome nothing is faint and the
  cross is black.
- **Assembly drawings**: the same cross over each such footprint on the
  drawing's side, after the designators and under the outline, in its own
  ink (`AssemblyInk::NotFitted`, #A8301F, the Graphite Light DRC error
  colour); the part body is not faint.
- **Output jobs and Generate**: an assembly PDF job marks them only while
  it writes the project's active variant. Documents made from the whole
  panel mark the first copy of the board only: the other copies carry new
  ids and are not marked yet.

`signex_output::board_pdf` and `assembly_drawing` stay unmarked;
`board_pdf_marked` and `assembly_drawing_marked` take the footprints by
uuid. Checks: `signex_output::pdf::board::not_fitted_tests`,
`app::board_output::tests_not_fitted`.

## STEP export

On a board, File ▸ Export ▸ STEP 3D Model... and `export_board_step` write
the board and its parts as a STEP model (#2488) for MCAD tools. It reads the
board as it is in memory and changes nothing.

- **Board body**: the outline (or, with none, the box round the copper, as
  the 3D view frames it) extruded from z = 0 to the board thickness, which
  the board engine keeps equal to the layer stack's total. The cutouts,
  mounting holes, pad drills and via drills inside the outline are cut
  through; a pocket (a cutout not through the board, #2595) is cut blind
  from its side to its depth, leaving a floor face named `Pocket <n>
  floor`, and a drill in its floor is cut through the floor. A pocket with
  no depth, or with a depth not less than the board thickness, is not cut
  and the export warns how many. A hole that meets one cut
  before it, and a through cutout that crosses the board outline (#3320),
  is left out, as in the 3D view, and the export warns how many. The body is built on the MCAD kernel
  (`signex_mcad::board_body`) and written exactly: flat faces on a `PLANE`,
  hole walls on a `CYLINDRICAL_SURFACE`, straight edges on a `LINE`, hole
  rims on a `CIRCLE`. Each face is named after its persistent name (`Top`,
  `Bottom`, `Outline side 3`, `Hole 12 wall`, `Cut-out 0 wall`). A board
  that falls apart into pieces is one solid per piece.
- **Vias left out by default** (#2498): the model has no via drills unless
  `vias=true` is given or the "Include vias" box under the STEP row of
  Fabrication Outputs is ticked. Pad drills and mounting holes are always
  cut, and keep their numbers since the vias come last in the hole list.
  File ▸ Export ▸ STEP 3D Model, which has no options, and the output job
  leave the vias out too.
- **Speed** (#2498): a round hole that keeps at least 1 µm of board to the
  outline and to every other hole, and lies outside the box of every cutout
  and pocket, is drilled in the profile: its circle joins the outline in
  the one sweep that makes the body, so a body with thousands of vias costs
  one kernel sweep, not a boolean per via (a boolean costs time in
  proportion to the faces already cut, so cutting vias one by one grows
  with the square of their number). Every other hole, cutout and pocket is
  still cut one by one. If the kernel cannot build the drilled profile,
  every hole is cut one by one instead, as before. Turning the faces
  outward for the file casts its rays through a box tree over the
  triangles. The target is 2000 vias on a 100 x 80 mm board built and
  written in under ten seconds in a release build. With the solidcore fork
  (alplabai/solidcore, pinned by rev until upstream takes the change), the
  latest run takes about 17 s (12.5 s for the body, 4.5 s for the file),
  with a byte-identical STEP file, so the `signex-mcad` test
  `dense_board_timing::two_thousand_vias_export_in_under_ten_seconds`
  stays ignored until the target is met.
- **Progress and cancel** (#2498): while the model is made the status bar
  shows "STEP export N%", the board body the first half and the file's
  faces the second; a click there cancels the export at the next hole or
  face, and nothing is written. One STEP export runs at a time; another is
  refused until it ends.
- **Parts**: each footprint's body is the one the 3D view draws (its
  attached model, placed by the attachment's offset and turn, else its 3D
  Body, else a box over its pads), placed as the footprint is and stood on
  its face. A model is a triangle mesh, so a part is a faceted surface body
  (one `ADVANCED_FACE` per triangle), named by its designator. A model that
  cannot be read is replaced by the plain body, with a warning.
- **File**: ISO 10303-21, schema AP214 (`AUTOMOTIVE_DESIGN`, the default,
  read by nearly every MCAD tool) or AP242 (`schema=ap242`). One product,
  named after the board file, in millimetres; x right, y up (the board
  seen from above), z up out of the top face, the bottom face at z = 0. No
  colours and no copper.
- **Where it is written**: `signex-mcad` turns solids and meshes into bytes
  (`write_step`, no IO); `signex_renderer::board3d::board_step` gathers the
  board body and the parts; the app reads the parts' models and runs the
  kernel off the UI thread, then writes the file through the export write
  path (atomic, off the UI thread).

Headless and CLI: `export_board_step document=<board> path=<file.step>` with the
optional `schema` (`ap214`, `ap242`) and `vias` (`false`, the
default, leaves the vias out; `true` cuts them). It is answered once the file
is written; the answer names the board, the file, the schema and `vias`. It
takes a path, so it is CLI only (`export` capability). It is refused while
another STEP export runs, when `path` is not a `.step` or `.stp` file
([CLI.md](CLI.md), "Board 3D models"), and with the reason when the model
cannot be made, the export is cancelled or the write fails.

Not yet: colours, copper and silkscreen on the faces, each part as its own
product in an assembly, and a part's exact STEP geometry when its model was
a STEP file (it is written from the 3D view's mesh).

## GLB export

`export_board_glb` writes the board and its parts as one binary glTF 2.0
file (`.glb`) for a 3D viewer. It reads the board as it is in memory and
changes nothing. It has no menu item yet.

- **Contents**: the scene the board 3D view builds
  (`signex_renderer::board3d::build_board_scene`), with every layer shown:
  laminate, copper, solder mask, surface finish and silkscreen on each side,
  inner copper, and each part as the 3D view draws it: its library
  footprint's model, else its library 3D Body, else a box over its
  courtyard, else its pads, extruded to its component height. The models
  are read from the open libraries. A confined run, such as a headless one,
  reads each library's footprint and model files only inside that
  library's folder, links followed, so a file that leads out of it is not
  read. A model that cannot be read, or is not read, is named in the
  answer's `warnings` and its part is the box. The file and the 3D view
  come from the same scene, so they agree on what is on the board. A board
  with no outline has a body made up from its copper: a box 1 mm round the
  copper, as the 3D view draws it; `warnings` says so.
- **Copper left out**: the scene holds no copper of a pour whose fill could
  not be computed (its outline, clearance or hatch is beyond what the
  geometry holds, #4012), of a pour not filled until the next Repour
  (#2506), of a solid zone whose outline has a corner beyond 1 km
  (#4211), or of a solid zone whose outline encloses no area (for example,
  every corner on one line, #4272). The file is still written; `warnings`
  names each such zone by its id and its layer's stack name (`L1 (Top)`,
  #2569), with the pour's reason, as the fabrication outputs name the first
  three; a zone that encloses no area is named by the glTF export only, as
  the fabrication outputs and the design rule check drop it without a word.
  A shelved pour
  holds no copper on purpose and is not named, nor is a zone on a copper
  layer the board's stack does not hold, since the scene draws no such
  layer. Each solid zone is copper as the Gerber writes it (#4155): a
  self-crossing outline is all it encloses, normalised before the layer's
  copper is joined, so the scene and the file hold the copper the images
  hold.
- **Old mirrored stock lands**: a part still on one of the stock lands
  drawn mirrored before 0.0.2 (#4244) is drawn on those pads and warned of
  in `warnings` and in the file, in the fabrication outputs' own words
  (#4272).
- **Nodes**: one root node named by the board file's stem. Its children are
  a node `PCB` and one node per part. `PCB` has one child node per board
  layer, each with its own mesh and material(s), in drawing order:
  `PCB/Core` (the laminate with its edge and hole walls), `PCB/Inner/<name>`
  for each inner copper layer, then on each side (`Top`, then `Bottom`)
  `PCB/<side>/Copper`, `PCB/<side>/Finish`, `PCB/<side>/Mask`,
  `PCB/<side>/MaskOverCopper` and `PCB/<side>/Silk`. An inner copper
  layer's `<name>` is its stack row's own name when the row has one, else
  its copper order name (`L2`, `L3`, ...; see `docs/PCB_LAYER_STACK.md`,
  "Copper layer names"). A layer with nothing on it keeps its node, with no
  mesh. Each footprint whose part the scene holds is its own node, named by
  its designator (`Part <n>` when it has none), with `extras.footprint` set
  to the footprint's uuid, `extras.fitted` to whether the active variant
  fits it, and `extras.shape` to what its body is: `model` (its library
  model), `body` (its library 3D Body) or `placeholder` (the box over its
  courtyard, else its pads, no model or 3D Body read). A footprint whose
  placement cannot be read (a position or rotation that is not a number)
  or whose model holds no triangles has no part and no node; the answer's
  `warnings` names it. A part node has no transform: its triangles are in
  board coordinates, already turned, mirrored and stood on its face. A
  viewer's hit test on a node therefore tells a part from the bare board
  and names the footprint.
- **Not-fitted parts**: the file follows the project's active variant,
  decided from the project's sheets in the same order the board view uses
  (see "Not-fitted parts" above): the part on the open sheets, else the
  project's variant settings, else its sheet as read from disk, else fitted.
  The export reads the project's closed sheets itself, on its worker, so the
  file does not depend on which sheets are open or on an earlier read. The
  fit does not follow the "Cross out not-fitted parts" preference, which is
  a display choice. A part that is not fitted keeps its node, with
  `extras.fitted = false` and no body; the 3D view still draws every body.
  When a sheet of the project cannot be taken, the export is refused and
  nothing is written, since that sheet's parts would read as fitted: a
  sheet that is there but cannot be read, one the project or a parent sheet
  names that is not there (the root sheet too), and a child sheet outside
  its parent's folder. The reason names the sheet. In a headless run a
  sheet that is not open is read only inside the project folder, and an
  open sheet outside it is not taken. In a
  project with no root sheet the fit is decided from the open
  sheets and the project's settings alone; a board in no project has no
  variant, so every part is fitted.
- **Units and axes**: metres, Y up, as glTF defines them. A scene point
  `(x, y, z)` in mm (x right, y up on the board seen from above, z up out of
  the top face) is written as `0.001 * (x, z, -y)`, so the top face points
  up and the winding is kept. Accessor bounds are those of the written
  positions.
- **Colours**: the vertex colours of the 3D view's scene, one material per
  colour, its `baseColorFactor` the colour converted from sRGB to linear, as
  glTF expects; alpha is unchanged. The board's colours are the 3D view's
  fixed materials (`board_3d_colors`), a part's are its model's or 3D
  Body's own colours, else the plain body colour, scaled in alpha by the
  part's body opacity. No vertex colours, textures or lighting are written:
  every material is matte (metallic 0, roughness 1) and double-sided, and a
  see-through colour (the solder mask) is `alphaMode: BLEND`, so a viewer's
  own lights shade the file. The 3D view's layer visibility does not reach
  the file: every layer is written.
- **Numbers**: a coordinate or colour that is not a finite number in the
  file's single precision (a NaN, or a value the board holds finite that is
  too large for single precision, such as a body height of 1e300 mm)
  refuses the export, naming the node it is on; no NaN or infinity is
  written.
- **Vias**: left out unless `vias=true`; with `vias=true` the
  via drills and their walls are cut through the board, as the 3D view
  cuts them.
- **Warnings**: the answer's `warnings`: a board body made up from the
  copper (no outline), the holes left out of the board body (each meets a
  hole cut before it, or is a cutout crossing the outline), the board
  sketch pockets not cut, the copper zones left out, the models that could
  not be read or were not read, and the footprints with no part.
- **Limits in the file**: the file records its own limits, so a reader
  holding only the file knows them. `asset.extras` holds `variant` (the
  variant whose fits the parts follow; `null` for a board in no project),
  `vias` (`true` when the via drills are cut, `false` when only the via
  copper is drawn) and `warnings`: the answer's warnings, in the same
  order, worded for the file. The file never holds a local path. Most
  lines are the answer's own; a model that could not be read is named by
  the designators of its parts alone ("the model of R1 could not be read;
  its plain body is used"), with no source and no reason, since those may
  hold a local path. The answer keeps the full reason. Each part node's
  `extras.shape` says whether it is a placeholder or a model (see
  "Nodes").
- **Not yet**: an output job or Fabrication Outputs row for the file.
- **Where it is written**: `signex_renderer::board3d::board_glb` turns the
  scene into bytes (no IO); the app builds the scene and the file off the UI
  thread and writes it through the export write path (atomic, off the UI
  thread). One glTF export runs at a time.

Headless and CLI: `export_board_glb document=<board> path=<file>` with the
optional `overwrite` and `vias` (`false`, the default, leaves the via drills
out; `true` cuts them). `path` follows the one export rule of the board
report and PDF exports (`.glb`, never a Signex document, never inside a
`.git` folder), and a file already there is kept unless `overwrite=true`.
The command is answered once the file is written, with `document`, `path`,
`vias`, `parts` and `warnings`; a write that fails, a sheet that cannot be
taken or a number the file cannot hold refuses it instead, nothing written,
and the export-failure notice says why. It takes a path, so it is CLI only
(`export` capability). It is refused while another glTF export runs.
Checks: `app::board_output::tests_glb`, `app::board_output::tests_glb_limits`,
`signex_renderer::board3d::tests::glb`,
`signex_renderer::board3d::tests::zones_left_out`.
