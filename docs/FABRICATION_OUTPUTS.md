# Fabrication outputs

File ▸ Fabrication Outputs (#2388) and the palette row both run
`fabrication_outputs`. It opens one
dialog on the board in view: which files to write, the file-name stem, and
the output folder (default: a `fabrication` folder beside the board). Nothing
is written until Generate. Generate copies the board as it is in memory
(unsaved edits included), builds the files on a worker with
`signex_output::fab::generate`, and writes each file with the crash-safe
atomic write. A file of the same name in the folder is replaced. A
symbolic link inside the folder on a file's way, a folder link or a link
left in place of one output file, refuses the whole set before anything is
written (#2983); a link swapped in between that check and the write is not
caught. The dialog
stays open with what was written, or why nothing was, and the same line goes
to Messages. When the set leaves something out (see "Not drawn yet") the
Messages line carries every note and is a warning, not an info line, so a
set without its zone copper is never logged as a clean one.

The dialog has a tick box per kind of file (#2489): Gerber, drill, pick and
place, the test netlist, IPC-2581, ODB++ (with a second box under it to
write the job as its folder tree instead of one archive), the assembly
drawing as a PDF, the assembly drawings as SVG, and the board's STEP model.
By default every kind is ticked but the SVG drawings and the STEP model,
and ODB++ is the archive.

The dialog (720 x 640, mockup row 115) lists the kinds in four groups over two
columns: Fabrication (Gerber RS-274X, Excellon drill, IPC-D-356 test
netlist) and Single-file job (IPC-2581 revision C, ODB++ job) on the left,
Assembly (pick and place, the assembly drawing PDF, the assembly drawing
SVGs) and 3D (the STEP model) on the right. Each kind is a short title with
a muted description under it where one helps; each group's head counts its
ticks ("2 of 3") and the footer counts them all ("5 kinds of file
selected"), both as you tick. The ODB++ folder box always shows, indented
under ODB++ and greyed and deaf until ODB++ is ticked; unticking ODB++
keeps its value for the next time. Under Destination are the file name, the
output folder with Browse…, and an example of the names ("Files are named
dcdc-…, for example dcdc-assembly.pdf."). Before a run the footer reads
Cancel and Generate. While a run goes it reads Stop and Generate (greyed),
with "Making the STEP model… N%" once the STEP model reports (#2498); Stop
ends the run at the kernel's next hole or face and writes nothing, so the
files an earlier run left in the folder stay as they were ("Generate was
stopped…", in the info tone and as an info line in Messages). Stop asked
for after the files are made and while they are written has no effect.
Closing the dialog does not stop a run; its outcome then only reaches
Messages. After one it reads Generate again and Close, with the
time the outcome arrived ("Generated 14:36", read when the answer comes in,
never while drawing), and the body shows a success banner ("14 files
written to …") with an Open folder button, which shows the folder in the
file manager off the update thread (a failed launch is a Messages
warning), then the notes as a list, each with its glyph: what the files
leave out is a warning, and older files beside the set are an error, since
sent with it they can break a fab order. A run that wrote nothing shows why
in an error banner. The ticks stay the project's, as below; the dialog never
offers to delete the older files, it only lists them.

The ticks of a board its project names are saved in the project: the
`.snxprj` key `fab_outputs`, an object of the ten booleans (`gerber`,
`drill`, `centroid`, `test_netlist`, `ipc2581`, `odb`, `odb_folder`,
`assembly_pdf`, `assembly_svg`, `step`; a missing one takes its default).
The key is absent while the ticks are the defaults, so a project that never
changed them re-saves byte-identical; a value that cannot be read opens as
the defaults, is named in Messages and is written back unchanged until a
tick changes (#4210, `docs/PROJECT_SETUP.md`). A tick change is a project
edit like the Project tab's: one undo step in the project's General
history, the project marked dirty, and nothing written until Save. The
dialog always shows the project's ticks, so an undo shows at once. A board
no project names keeps its ticks in the open dialog only. The name and the
folder are the board's own each time.

Generate makes every ticked file first and only then writes them, so a file
that cannot be made (no outline, a bad name, a drawing or a model that
fails) writes nothing, and the dialog says why. The name and outline checks
hold for every kind, the drawings and the model included.

Generate never deletes. Files in the folder that start with `<name>-`, end
in `.gbr`, `.drl`, `.csv`, `.ipc`, `.gbrjob`, `.xml`, `.tar`, `.pdf`, `.svg`
or `.step`, and were not written by this run (an inner layer removed since,
a kind unticked, a span no longer drilled) are listed in the dialog and in
the Messages warning as older files to remove before the folder goes to a
board house. The job file lists only the fabrication files of this run, and
is written only when one of them is ticked.

The writers live in `crates/signex-output/src/fab/` (no UI); the dialog in
`crates/signex-app/src/app/fab_outputs/`.

## From the command line

`fabrication_outputs` named a board (`document`) and a folder (`path`) runs
Generate with no dialog (#2470): `signex-cli run` with `--allow export`. It
builds the same job as the dialog (the board as it is in memory, the
project's designator standard, the assembly PDF's page and words) and writes
it on the same worker, every file made before any is written. `kinds` picks
the files by the `.snxprj` keys above (`odb_folder` is the ODB++ job as a
folder); without it, the project's ticks. `name` is the stem, the board's
file name by default; a board with a panel writes the panel unless
`whole_panel=false`. The command never changes the ticks, so it makes no
undo step. Its answer, once the files are written, lists each file with its
kind, size and SHA-256, the notes and the older files; the same line as
Generate's goes to Messages. The operands and the answer:
`docs/CLI.md`, "Fabrication outputs".

## Files

| File | Holds |
|---|---|
| `<name>-copper-l1-top.gbr`, `<name>-copper-l<n>.gbr`, `<name>-copper-l<n>-bottom.gbr` | one per copper layer of the stack, named by its stack name (#3331) |
| `<name>-legend-<top\|bottom>.gbr` | silkscreen graphics |
| `<name>-soldermask-<top\|bottom>.gbr` | mask openings (negative polarity) |
| `<name>-paste-<top\|bottom>.gbr` | paste apertures |
| `<name>-profile.gbr` | board outline and through cutouts |
| `<name>-depthrout-<top\|bottom>.gbr` | pockets cut from that side to a depth, when there are any (#2595) |
| `<name>-vscore.gbr` | V-score lines, when there are any (#2410) |
| `<name>-pth.drl`, `<name>-npth.drl` | plated and non-plated holes and slots through the whole stack |
| `<name>-blind-l<i>-l<j>.drl`, `<name>-buried-l<i>-l<j>.drl` | plated holes of a blind or buried via span, one file per span |
| `<name>-drill-table.csv` | per file and tool: diameter, hole and slot counts, and the IPC-4761 type when a via has one ("Via protection") |
| `<name>-centroid.csv` | pick and place |
| `<name>-netlist.ipc` | IPC-D-356 bare-board test netlist |
| `<name>-ipc2581.xml` | IPC-2581 revision C: the whole job in one file (#2484) |
| `<name>-odb.tar`, or the folder `<name>-odb/` | the ODB++ job (#2485), as one archive or as its folder tree |
| `<name>-job.gbrjob` | every fabrication file written, with its X2 file function |
| `<name>-assembly.pdf` | the assembly drawings, top then bottom, a page each (#2489) |
| `<name>-assembly-top.svg`, `<name>-assembly-bottom.svg` | the same drawings as SVG at 1:1 in mm, the bottom read from below (#2489) |
| `<name>-board.step` | the board and its parts as a STEP model (#2489) |

The copper stack is top and bottom always, every inner layer the board's
layer table lists, and any inner layer an item is drawn on. Each side's
legend, mask and paste image is always written, and the job file lists it
(#4420): one that holds nothing is a valid image with its header and end
and no drawing, so a board house gets the full set. An Export Job's layer
list still writes only the images it names.

## Frame

All files share one frame: x to the right and y up, from the board origin
(#2384, `BoardOptions::origin`), as seen from the top: the coordinates the
board shows. Gerber, drill, pick-and-place, IPC-D-356, IPC-2581 and ODB++ all read it. The
board model's y grows down the screen, so every file mirrors y about the
origin, and an angle that is counter-clockwise in the model is clockwise in
the files (`FabFrame` in `fab/frame.rs` is the one place this lives). A part
at model (10, 70) on a board whose origin is at model (0, 80) is written at
(10, 10). A board saved without an origin counts from the model's zero.

Output is deterministic: no date, no version, no hash-map order. The
IPC-2581 schema requires history dates, so that file carries the epoch
(`1970-01-01T00:00:00Z`) to mean "not recorded", and the ODB++ `misc/info`
file carries `19700101.000000` the same way. The same board gives the
same bytes, so a diff of two generations shows only real changes.

## Gerber

RS-274X with X2 attributes. Millimetres, `%FSLAX46Y46*%`: six decimals, so a
coordinate is the board's integer nanometre value itself, with no rounding.
That is the writer's own form, and the dialog always writes it; an Export
Job's Gerber output may choose inches, another number format, other zeros,
some layers, macro apertures or a legend cut at the mask openings
(`docs/OUTPUT_JOBS.md`, "Gerber settings").
Header attributes: `.GenerationSoftware`, `.FileFunction` (`Copper,L1,Top`,
`Soldermask,Bot`, `Profile,NP`, ...) and `.FilePolarity`. Each aperture
carries `.AperFunction`; on copper each pad, track, via, zone fill and
netted footprint drawing (#2912) carries `.N` (net), and each pad `.P` and
`.C` (designator and pad number). The X2
pad functions (`SMDPad,CuDef`, `ComponentPad`, ...) are for copper images;
a pad's flash on a mask or paste image is `Other,PadOpening`.

- Pads are flashed: a circle, an axis-aligned rectangle or stadium as a
  standard aperture, a turned rectangle or stadium and every round-rect as a
  macro (primitives 21 and 1, turned about the aperture origin), and a
  trapezoid or custom pad (#2242) as an outline macro (primitive 4) holding
  the corners `pcb_geom::pad_shape` places, already turned. The shape,
  centre and turn come from `pcb_geom` (`pad_world_center`,
  `pad_world_rotation_deg`), the same transform the canvas and DRC read. A
  pad with per-layer sizes (#2401) is flashed at its size on each copper
  image.
- Mask and paste: the mask and paste layers a pad lists; a pad that lists
  none opens the mask (and takes paste, for a surface pad) on its
  footprint's side, a hole on both faces. An opening takes the pad's size on
  the outer copper layer of its face, grown by the pad's resolved
  expansion (#3228); a custom pad's opening is its outline offset by it,
  each piece flashed when it shrinks apart, none when it vanishes (#4311,
  `pcb_geom::pad_openings_on`; rules in `docs/PCB_TOOLS.md`, "Pad mask
  and paste expansion"). A panel fiducial lists the top mask, so it opens
  the mask and takes no paste.
- Via mask openings (#4469): a via is covered on both sides unless a side
  is marked open, so a via with no mask settings opens nothing and its
  mask images are what they always were. A side marked open, on an outer
  copper layer the via reaches (a blind or buried via does not reach both),
  flashes a round opening (`Other,ViaOpening`) of the via's diameter on that
  layer, or of its drill with From Hole Edge or where its ring was removed
  (#3499), grown on every edge by the side's expansion: its own, else the
  board's mask rule, as a pad's (`PcbBoard::via_mask_value`). An expansion
  that shrinks it to nothing opens nothing. The test netlist marks the via
  uncovered on exactly the faces the mask images open. The design rule
  check, its mask sliver fix and the 3D view read the same opening
  (`pcb_geom::via_mask_opening`).
- Tracks are drawn with a round aperture of their width; vias flashed on
  every copper layer they span, at their diameter there (#2401).
- Board and footprint graphics on a fabrication layer are drawn: lines,
  rectangles, circles, arcs (`G75` multi-quadrant, with direction) and
  polygons; a filled one as a region.
- Zone copper is regions with their holes cleared (`%LPC*%`), largest first
  so a fill inside another's hole is drawn after the clear. The regions of
  one net on one layer are merged first, so a hole of one that a same-net
  region covers is copper, not cleared. A lone region, and each region of
  no net on its own, is normalised the same way (#4155): a self-crossing
  outline is written as the outline of all it encloses, the copper the
  design rule check sees, a region that encloses nothing is not written,
  and a plain region is written as drawn, unless it has repeated or
  collinear corners. A lone region whose rings are plain, cross or touch
  nowhere and hold every hole directly in the outer ring is known to be
  its own copper and is written as drawn without its area being worked
  out (#4267), which keeps a large hatched pour quick to write; the bytes
  are the same either way. Each region's own area is taken first, its
  outline and each hole alone, so a lobe of a self-crossing outline wound
  against the rest neither fills a hole nor cancels another region.
  Generate builds
  it with `FabExtras::of_board`: each pour's fill as `pcb_geom::zone_fills`
  computes it (#2216), the fill the canvas, the board PDF and the ratsnest
  read, and every other copper zone (Fill, Solid Region) solid. A zone's
  outline is never written in place of its fill: it would short every net it
  crosses. When no zone has any copper to write (a pour that fills nothing),
  the dialog and Messages note how many zones were left out. A keepout (a
  zone with `fill_type` `keepout`, #2373) has no copper and is not counted.
- Text on a fabrication layer is written in the board stroke font
  (`pcb_geom::text_strokes`, `docs/RENDERING_RULES.md`, "pcb-stroke-font")
  as strokes with a round aperture of `TEXT_STROKE_EM` of the text height
  (#2368): each footprint's shown designator and comment, placed and
  justified as the canvas places it (mirrored on the bottom side), a
  footprint's text drawings, board strings and text frame lines. A dot is a
  stroke of no length. A text the geometry cannot hold is counted with the
  skipped items.
- A board drawing or string on a copper layer is conductor of no net
  (#2883). The copper images write exactly the items the design rule check
  reads as copper: `pcb_geom::board_graphic_copper` and `board_text_copper`
  decide, all or nothing per item. A `poly` or `polygon` drawing is its
  closed outline at its width, as the Gerber always drew it. An item they
  refuse (an unknown kind, missing points such as a polygon of fewer than
  two, or a value the geometry cannot hold) is left out whole and gets its
  own note naming its kind, id, layer and why, in the dialog and in
  Messages.
- A footprint's own drawing or text drawing on a copper layer is conductor
  (#2912; it was non-conductor), with `.N` the net of the first of its own
  footprint's pads it touches, and no net when it touches none:
  `pcb_geom::footprint_copper_drawings` decides, the derivation the design
  rule check reads (`docs/architecture/pcb-drc.md`, "Footprint copper
  drawings"). A drawing it refuses is left out whole and gets its own note
  (`fab-outputs-note-footprint-copper`) naming the footprint's designator,
  the drawing's place among its drawings and its `<footprint>/graphic/<n>`
  id, its layer and why, in the dialog, in Messages and in an Export Job's
  warnings; the design rule check names it too. Its copper layer joins the
  copper stack. A footprint's
  designator and comment stay non-conductor on copper.

## V-score lines and panels (#2410)

The board sketch's V-score lines are written on their own image,
`<name>-vscore.gbr` (`.FileFunction` `Vcut`), one stroke per line with the
profile's pen and `.AperFunction` `Other,VScore`. A board without one writes
no such file. When the board has a panel (`docs/PANELISATION.md`) the dialog
heads its body with an info banner holding the "Whole panel" box, ticked by
default: Generate then writes the panel
as one board (every copy, the frame as the profile, the routed edges, the
fiducials, the tooling and bite holes in the non-plated drill file, and the
panel's V-scores). Unticked, the board alone is written. A panel that does
not lay out on the board's outline is refused with the reason.

## Pockets (#2595)

A board sketch cutout that is not through the board is a pocket: it is
cut from one side (Top unless set to Bottom) to a depth in mm. A pocket is
not on the profile. Each side with pockets has its own image,
`<name>-depthrout-<top|bottom>.gbr` (`.FileFunction` `Depthrout,Top` or
`Depthrout,Bot`), one filled region per pocket with the user object
attribute `PocketDepth` holding the depth in mm (X2 has no standard one).
IPC-2581 declares a `ROUT` layer per side (`DepthRout_Top`,
`DepthRout_Bottom`) whose contours carry a `NonstandardAttribute`
`POCKET_DEPTH`; ODB++ adds a `ROUT` matrix layer per side
(`depth_rout_top`, `depth_rout_bot`) that starts and ends on that side's
outer copper, its surfaces carrying the `pocket_depth` attribute, which
the job declares in `misc/userattr` (a `FLOAT` on `FEATURE`, from 0 to
the board thickness) whenever it has pockets.

A pocket is written only with a depth above zero and less than the board
thickness (`PcbCutout::pocket_cut_depth`; a board with no thickness is
checked at the default 1.6 mm). A pocket with no depth, or a depth at or
past the thickness (a parameter-driven depth, or a board made thinner
after), is left off the depth-routing image, and the result names it by
its cutout id with the reason (`FabNote::PocketSkipped`). The 3D view and
the STEP model make the same check and do not cut it either. They also
leave out a pocket that crosses the board outline (an edge rebate) or
meets a cutout or pocket before it (a top and a bottom pocket over the
same area), and count it with the pockets left out, never with the holes
(#3301). Footprint pockets do not reach a board yet: a footprint with
cutouts is refused on placement, a pocket whose depth failed to bake
included, since its sketch still marks it a pocket (#3301).

An Export Job's Gerber layer list names the images it writes. A list
saved before the `depthrout-top` / `depthrout-bottom` ids existed names
neither, and the list does not record when it was saved, so a pocket
image the list leaves out is not added back: the result says so instead,
per side that has pockets (`FabNote::PocketImageNotListed`, #3301).

## Drill

Excellon, metric, absolute, explicit decimal point with three decimals
(micrometres), `FMAT,2`. One file per drilled span and plating, each with
X2 comments (`; #@! TF.FileFunction,Plated,1,2,PTH`): plated holes through
the whole stack, then one file per blind or buried via span top first
(`Plated,1,2,Blind` from an outer layer, `Plated,2,3,Buried` between inner
layers), then the non-plated holes. A blind or micro via is drilled only
between the outermost stack layers it names; one that names fewer than two
stack layers is not drilled and is counted as a skipped item. Tools are the distinct
diameters, smallest first. Holes come from pads (plated unless the pad is
non-plated), vias (plated) and the board sketch's mounting holes (as set).

A pad's oval drill (`drill.shape = "oval"`) is a slot (`G85`) along the pad's
longer side, keeping the ring the pad has across it: its length is the drill
width plus the pad's length minus its width. A pad with an exact slot (a
placed library slot, #3128, the `drill_slot` pad cell) is routed between its
own ends instead: as long as stored, turned by its own rotation in the pad's
frame, then with the pad and the part (`pcb_geom::pad_drill_slot`); one as
long as its drill is a round hole. The IPC-2581 and ODB++ holes read the same
list. A slot on a non-plated pad goes to the non-plated file.

### Via protection {#via-protection}

A via with a fill, plug side or cap whose settings make a numbered
IPC-4761 type (#2576, `ViaProtection::class`; I-a to VII, not II, which the
board cannot make) carries it in each output that has a place for it. Open
vias, vias that are only tented (I-a, I-b from tenting alone) and Custom
settings carry nothing, and a board with only those writes what it wrote
before, byte for byte (Caner, 2026-11-29).

A via with no tenting cells is covered on both sides (#4469), so the drill
file, the drill table, IPC-2581 and ODB++ change for an existing filled,
plugged or capped via (Caner, 2026-12-31, "Accept all"; pinned by
`fab::tests::via_protection_covered`):

| Before #4469 | Now | Drill file X2 word |
|---|---|---|
| V (filled) | VI-b | `V` to `VI` |
| III-a, III-b (plugged) | IV-b | `IIIa`, `IIIb` to `IVb` |
| IV-a (plugged, tented on top) | IV-b | `IVa` to `IVb` |
| VI-a (filled, tented on top) | VI-b | `VI` stays; the table, IPC-2581 and ODB++ name VI-b |
| I-a (tented on top) | I-b | none: tenting alone writes no type |
| Custom (plugged from the bottom, tented on top) | IV-b | none to `IVb` |

VII (filled and capped) stays VII. A via with no settings and no fill,
plug or cap writes these files as before, byte for byte.

- **Drill file.** Vias of one drill but different types take different
  tools. A protected tool is preceded by `; #@! TA.AperFunction,ViaDrill,<type>`
  in the X2 drill words (`Ia`, `Ib`, `IIIa`, `IIIb`, `IVa`, `IVb`, `V`,
  `VI`, `VII`) and followed by `; #@! TD`. The Gerber specification names
  type VI without a side, so VI-a and VI-b both write `VI`; they keep a
  tool each, and the drill table tells them apart. At one size, the
  unprotected tool comes first, then the types in the standard's order.
- **Drill table.** A board with a protected via adds an `IPC-4761` column:
  the type of each tool's vias (`IV-a`), empty for the other tools.
- **IPC-2581.** A drill layer's protected holes go in a `Set` of their own
  per type, named by `<NonstandardAttribute name="IPC-4761" value="IV-a"
  type="STRING"/>`; every other hole keeps the first set, and holes keep
  their board-order numbers.
- **ODB++.** A protected hole carries the `ipc_4761` feature attribute, an
  `OPTION` declared in `misc/userattr` whose options are the numbered types
  in the standard's order (`I-a;I-b;II;III-a;…;VII`) and whose `DEF` is the
  first option's name (`I-a`); the value is the option's index.

Checked against the published specifications (#3333): the drill words
against the Gerber layer format (revision 2026.05, the drill and rout
`.AperFunction` values: `ViaDrill[,<IPC-4761>]` with `Ia`, `Ib`, `IIa`,
`IIb`, `IIIa`, `IIIb`, `IVa`, `IVb`, `V`, `VI`, `VII`, `None`) and the XNC
format (revision 2021.11, which writes tool attributes as
`; #@! TA.AperFunction,ViaDrill` comments before the tool); the IPC-2581
`Set` against the revision C schema, where `NonstandardAttribute` (name,
type `STRING`, value) is one of a `Set`'s children; `misc/userattr` against
ODB++ 8.1, which requires the file's `UNITS` directive (written once, first,
for the pocket depth and the via type alike) and gives an `OPTION`'s `DEF`
as an option name. The names `IPC-4761`, `ipc_4761`, `POCKET_DEPTH` and
`pocket_depth` are this build's own: neither format has a standard one.

## Pick and place

CSV with a header: `Designator,Value,Footprint,X (mm),Y (mm),Rotation,Side`.
A cell a spreadsheet would run as a formula is written as text behind a
`'`, by the BOM export's rule (`signex_types::csv_cell`, #3250). One row
per footprint with a designator whose component type is listed in the BOM,
sorted by designator. A part the BOM lists with no designator has
no row; the dialog and Messages note how many. X and Y are the footprint origin in the
frame above, in mm to three decimals; the rotation is counter-clockwise in
that frame, the turn its pads are flashed with, so a bottom-side part's row
and its Gerber flash agree.

## Test netlist

IPC-D-356, fixed 80-column records, `UNITS CUST 1` (millimetres, coordinates
and sizes in micrometres). Record 317 for a hole (pad or via, `VIA` for a
via), 327 for a surface pad; access `A00` for a hole, `A01` top, `A<n>`
bottom; `S0`–`S3` from the mask openings: a pad is open on a face exactly
when the soldermask image of that face flashes it, the same openings sized
by the pad's expansion, so a pad whose expansion shrinks its opening to
nothing is covered there (#4298). A net name longer than 14
characters gets an `NNAME<k>` alias header. An unconnected pad is `N/C`. A
record's size is the pad's or via's size on the probed layer (#2401): the
top copper for a hole (`A00`) or a top pad, the bottom copper for a bottom
pad.

## Job file

The Gerber job JSON shape: generation software, board size from the outline,
copper layer count, thickness, and `FilesAttributes` (path, file function,
polarity) for every image and drill file; the table, centroid and test
netlist, the IPC-2581 file and the ODB++ archive or folder (listed once, by
its name) under `OtherFiles`. One top-level key says what the files were
checked against:

| Key | Holds |
|---|---|
| `DesignRuleCheck` | `Status` (`Clean`, `Failing` or `NotChecked`); for a check that ran, `Errors`, `Warnings`, `NotChecked` (items the check could not cover), `Waived` (findings of error or warning severity a waiver of the board hides, always written), `Rules` (`Project`, `MachineProfile` or `BuiltIn`) and `RulesDigest` (the first 12 hex digits of the SHA-256 of the rule set) |

### Design rule check status (#4259)

Generate runs no check of its own. The files state the board's last design
rule check while the board, its net classes and the rules that check
applied are as it saw them (the same test that marks the DRC panel stale);
otherwise they state `NotChecked`. An Export Job that validates states the
DRC of its own Validate instead, and `NotChecked` when that DRC could not
run; `signex-cli outjob` does the same.

`Clean` means no errors in the rules this version evaluated, and every item
checked. It does not mean every constraint the project stores was checked:
a constraint key this version does not know is kept and not reported
(#2207, not decided yet). Warnings may remain, and their count is stated. A
waived finding is not an error, so a board whose only errors are waived is
`Clean`; `Waived` always states how many findings the board's waivers hide,
so the two can be told apart (`docs/DECISIONS.md`, 2027-01-01).

The rules are the project's stored rules, else this machine's rule profile
(a board no project names, or a project that stores none), else, in a
headless run, the built-in rules. A board checked outside a project has no
net classes, which the check says and counts as an item not checked, as
Validate does. A project that stores rules this build cannot read is
checked with this machine's rules (the built-in ones in a headless run);
the check says so and counts it as an item not checked, in the app and in
`signex-batch` alike, so such a set is never `Clean`.

The check is the board's own, also when the files are of its panel. After
Generate the banner says a clean check under the file count; a failing or
missing one is a warning note and makes the Messages line a warning. The
`fabrication_outputs` answer carries the same object as
`design_rule_check`. A set of assembly documents only writes no job file,
so nothing is said of the check then and the answer's `design_rule_check`
is null.

## Layer roles

The whole-job exports (IPC-2581 #2484, ODB++ #2485) read one table,
`fab/roles.rs`, keyed by the typed layer id, never by a display name, so
renaming a layer row changes no output. Copper is a plane when the board's
stack (stored, or derived from the layer table's `plane` type) pours it as
one.

| Typed layer | IPC-2581 `layerFunction` | ODB++ matrix type |
|---|---|---|
| Copper | `SIGNAL`, or `PLANE` | `SIGNAL`, or `POWER_GROUND` |
| Silkscreen top / bottom | `LEGEND` | `SILK_SCREEN` |
| Solder mask top / bottom | `SOLDERMASK` | `SOLDER_MASK` |
| Paste top / bottom | `SOLDERPASTE` | `SOLDER_PASTE` |
| Adhesive top / bottom | `GLUE` | `DOCUMENT` |
| Board outline (`EdgeCuts`) | `BOARD_OUTLINE` | `ROUT`; the outline is also the step profile |
| Assembly top / bottom | `ASSEMBLY` | `DOCUMENT` |
| Courtyard top / bottom | `COURTYARD` | `DOCUMENT` |
| Mechanical 1–32, and every other layer | `DOCUMENT` | `DOCUMENT` |
| A drilled span (not a board layer) | `DRILL` | `DRILL` |

A layer's side comes from the typed id too: top, bottom, inner copper
(`INTERNAL`), or board-wide (`ALL`). A copper layer is named by its stack
name, `L1` the top to `Ln` the bottom, as the app names it (#3331); a
drill span and a part's side name their copper the same way. Every other
layer is named by its file token (`TopSolderMask`, `EdgeCuts`); a
mechanical layer keeps the name its layer table gives it, or `Mechanical<n>`
when it has none (and when that name is another layer's).

## IPC-2581

Revision C, millimetres, one XML file, one step named after the file stem.
It holds:

- **Layers and stackup.** Every stack row top to bottom (overlay, paste,
  mask, copper, dielectric as `Dielectric<k>`, `DIELCORE`), then any other
  layer that carries a drawing or that the layer table lists, the V-score
  layer (`V_CUT`) when there are V-scores, and one drill layer per drilled
  span (`Drill_PTH`, `Drill_NPTH`, `Drill_BLIND_L1_L2`, ...) with its span.
  The stackup lists each stack row with its thickness.
- **Features.** Every image's marks, on the same frame as the Gerber
  images: pads as `Pad` with their pin (`padUsage` `TERMINATION`, `VIA`,
  `MASK` for a mask or paste opening), tracks and drawings as round-pen
  polylines, zone fills as contours with cutouts. Flashed shapes are written
  once in the standard dictionary, unturned, with the turn on the feature;
  a polygon pad (trapezoid or custom) is a `Contour` entry `CONTOUR_<n>`.
  Drawings on layers no Gerber image carries (fab, assembly, courtyard,
  documentation, mechanical) are written on their document layers.
- **Holes.** Each drill layer's holes and slots (`SlotCavity`, an oval from
  end to end) with their plating.
- **Profile.** The board outline and the board sketch's through cutouts.
- **Parts.** One package per footprint kind with its pins in the
  footprint's own frame, a component per part with a designator (rotation as
  in the pick-and-place file, mirrored on the bottom), a BOM item per value
  and footprint, and a logical net per net with the pins its pads carry.
  Names are qualified names (a `:` becomes `_`); a net or designator whose
  name another one already has takes `_2`, `_3`, ..., so a panel's copies of
  one part are each a component and a BOM row under their own designator.

No person, company or date is recorded. The dialog writes it while its
IPC-2581 box is ticked (#2489).

## ODB++

Version 7.0, millimetres, one step `pcb`. `FabOptions::odb` picks the form:
`OdbForm::Archive` writes one uncompressed POSIX tar, `<name>-odb.tar`, whose
root folder is the job name; `OdbForm::Directory` writes the same tree under
`<name>-odb/`, so the job folder is `<name>-odb/<job name>/`. The dialog
writes the archive, or the folder while the box under its ODB++ row is
ticked (#2489); Generate makes every folder of that tree before it writes a
file, and refuses a name that would step out of the output folder. Entity
names (job, layers) are lowercase ASCII letters,
digits and `_ + - .`, at most 64 characters: a layer is named by its export
name from the table above, lowercased (`l1`, `l2`, `topsoldermask`, a
mechanical layer's own name such as `fold_lines`), and a name another layer
already has falls back to the layer's token, then takes `_2`, `_3`, ...
Record words (nets, designators, parts, pins) turn spaces, `;` and
non-ASCII characters into `_`; a net whose word another net already has
takes `_2`, `_3`, ..., since net names are unique; a repeated designator
(a panel's copies) does the same. The job holds:

- **Matrix.** The layers in physical order: `comp_+_top` when parts sit on
  the top, top legend, paste and mask, the stack's copper and dielectric
  rows (`dielectric<k>`, type `DIELECTRIC`) with any copper the stack does
  not list put in copper order, the bottom's mask, paste and legend,
  `comp_+_bot`, then one drill layer per drilled span (`drill_pth`,
  `drill_npth`, `drill_blind_l1_l2`, ...) from its first to its last copper
  layer, then the V-score layer and every drawing layer as `MISC`
  `DOCUMENT` layers. The outline layer is a `BOARD` `ROUT` layer from the
  top copper to the bottom, holding everything the profile image holds:
  the outline, the through cutouts and every cut drawn on `EdgeCuts` (a
  slot in a footprint), which the step profile cannot carry.
  The matrix gives the stack order; layer thicknesses are not written.
- **Features.** Each layer's marks in the same frame as the Gerber images,
  every feature positive (a mask layer holds its openings): pads with their
  standard symbol (`r`, `rect`, `oval`, `rect…xr…`, sizes in micrometres)
  unturned with the clockwise turn on the record, SMD copper pads with the
  `.smd` attribute, tracks and drawings as lines and arcs, zone fills as
  surfaces (island clockwise, holes counter-clockwise). A full circle is two
  half arcs. A polygon pad (trapezoid or custom) has no standard symbol:
  its copper is a surface of its corners with the pad's attribute, and its
  package pin outline a `CT` contour.
- **Drills.** Each drill layer's holes as pads and slots as lines, with a
  `tools` file listing each size, plated or not, hole or slot.
- **Profile.** The outline as one surface with the through cutouts as
  holes.
- **Components and nets.** `eda/data` holds one package per footprint kind
  with its pins in the footprint's own frame, and one net per net name.
  Each net's subnets point at the copper features it is made of: one
  toeprint subnet per pin, then traces, vias, and one plane subnet per
  filled area. A pin whose pad carries no net is listed under `$NONE$`.
  Each toeprint takes the copper of its own pad, so two pads numbered
  alike and a panel's copies of one designator each keep their net.
  Each side's `components` file places every designated part that has pads
  (rotation clockwise, `M` on the bottom) with a toeprint per pin naming
  its net and subnet. A toeprint is its package pin mirrored about the y
  axis when `M`, then turned clockwise by the rotation, then moved to the
  part's position. A part with no pads has no package and is left out.

No date or user is recorded. The dialog writes the job while its ODB++ box
is ticked.

## Assembly drawings and STEP (#2489)

The assembly PDF is Board Print / PDF's two assembly page sets, one page
each, top then bottom, on the page size and orientation Board Print / PDF
was last used with; the SVG files are Export Assembly SVG's drawings, the
bottom read from below, in colour. Both draw what `docs/BOARD_OUTPUT.md`,
"Assembly drawings", describes. The STEP model is File ▸ Export ▸ STEP 3D
Model's (AP214), its parts' models read from the open libraries. The
"Include vias" box under the STEP row (#2498), unticked by default and
greyed until STEP is ticked, cuts the via drills into the board body; the
dialog holds it, the project does not store it. With "Whole panel" ticked, the
drawings and the model are of the panel too.

What they leave out shows under the result and in the Messages warning:
holes the STEP board body leaves out, part models that could not be read
(their plain body is used), and characters of the PDF no bundled font
covers.

## Refusals

Generate writes nothing, and says why, when no kind of file is chosen, the
name is empty or holds `/ \ : * ? " < > |`, the board has no outline, the
assembly PDF cannot be drawn, or the STEP model cannot be made.

It also refuses a set that would write the copper of a pour whose fill
could not be computed (#4012, `FabError::PourFillsFailed`): its outline,
clearance or hatch is beyond what the geometry holds (the reasons are in
`docs/architecture/pcb-drc.md`, "Zones"). The set would leave the pour's
copper out, and a board house would make the board without it. IPC-2581
and ODB++ write every copper layer, so either is refused for any failed
pour; the Gerber images are refused when their layer list writes the failed
pour's copper layer (every copper layer when no list is given). A failed
pour clears no other copper, so a Gerber set of other layers (silkscreen,
mask, other copper) and a set of only drill, pick and place or test netlist
files are still written. The refusal names every such pour by id, a whole
panel's copies by the pour of the board they copy, each once, with its
reason in the words Properties uses, in the dialog, in Messages and in a
`signex-batch outjob` run, and nothing of the set is written. The Gerber
Viewer's Compare with board refuses such a board the same way
(`docs/GERBER_VIEWER.md`, "Compare with board"). There is no option
to export anyway: fix the pour, or shelve it or unfill it (#2523, #2506),
the deliberate ways to hold no copper, which export as before (a shelved
pour is left out, an unfilled one is noted as not filled). A pour whose fill
computed but holds no copper is no failure and is not refused.

A solid copper zone (one that is not a pour) whose outline has a corner
beyond 1 km, which the geometry cannot hold, is refused by the same rule
(#4211, `FabError::ZoneOutlinesFailed`): the same outputs, the same layer
test, the zone named by id and layer (its stack name, #2569), a panel's
copies once. The canvas does not index such a zone, so it cannot be picked
there: delete it by its id with `signex-cli` (`delete_selection`, operands `document`
and `ids`), or correct its corners in the board file. A board that also has failed pours reports the pours first.

An item on a layer name this build does not know (#4216; a board edited by
hand or written by another tool, `Top Copper` or `Inner01Copper`) is in no
image. An item whose copper the name could carry is refused: a track, arc
or copper zone, a blind or micro via (its span is read from known names
only), a non-plated hole's pad, a surface pad with no known copper
name (it falls back to its footprint's side), and a footprint whose own
layer is such a name (#4385: it is placed on the top, which may be the
wrong side for its copper). A set that asks for Gerber
(when its list names any copper layer of the stack, inner layers the
board's items use included), IPC-2581 or ODB++ writes nothing, drill files
included, and names each item by kind, id and layer name
(`FabError::UnknownLayers`, after the failed pours and zones, a panel's
copies once, by the board's own ids); a set that asks for none of them is
written. A through via or plated through pad (copper on every layer
whatever its list holds), a surface pad with a known copper name, and a
board drawing, string or footprint drawing are named in a note
(`FabNote::UnknownLayer`): nothing is written on that name, at most a mask
or paste opening, or the drawing, is lost. A refusing item in a set that
writes no copper (images without copper, or only drill, placement or
test-netlist files) is named in a note too; a footprint's note says it is
placed on the top side. The Gerber Viewer's
Compare with board refuses such a board the same way. An item on a layer this
build knows that has no image (a mechanical layer) is no such item and
gets no note, and an empty layer name is no layer. A footprint's
property texts are not checked. The design rule check reads
no copper layer from such a name and checks nothing of the item.

A pad whose shape cannot be built (#4288, `FabError::PadsUnbuildable`): a
trapezoid or custom pad whose parameters make no copper, as
`pcb_pad_shape::pad_shape_fault` judges it (a custom pad with fewer than
three corners, say). The board reader refuses such a pad (#2242), so only a
board made in memory holds one. The Gerber images, the test netlist,
IPC-2581 and ODB++ would leave the pad out, so a set with any of them
writes nothing and names each pad: its number and its footprint's
designator (a free pad by its id) and what is wrong with its shape, a
whole panel's copies once. The drill files and the pick and place file
read no pad shape and are written. A board that also has failed pours or
zones reports those first. A part with no designator is named by its id, a
panel copy by the board's own part. The Gerber Viewer's Compare with board
refuses such a board the same way and names each pad.

A mask or paste opening that cannot be built (#4328,
`FabError::OpeningsUnbuildable`): a trapezoid whose expansion shrinks it
past what its edge delta allows (a 1.0 x 1.2 mm trapezoid with a 0.1 mm
narrow edge at -0.05 mm paste, say), from values a board file can hold. A
set with an output that draws or places pads writes nothing and names each
opening: paste or solder mask, its face, its pad's number and designator
(a free pad by its id) and what is wrong with the opening's shape, asking
for less shrink. The openings checked are the ones the images flash, each
at its size on its own face; the check is the design rule check's
(`signex_drc::unbuildable_openings`, #4335), so a run names the same
openings and is not clean. The pad's copper is never left out of an
image for its opening. A board whose copper also cannot be built reports
the pads first. The Gerber Viewer's Compare with board refuses such a
board the same way and names each opening.
