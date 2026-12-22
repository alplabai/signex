# PCB sketch: board geometry from the parametric sketch (#2234)

A board can carry a sketch, the same parametric sketch the footprint editor
uses (`signex_types::sketch::SketchData`, solved by `signex-sketch`). Entity
attributes say what each part of it becomes on the board. The sketch is the
source of truth; the bake turns it into board geometry, and one board
command stores both.

This page covers the domain half (storage, bake, engine command, DRC) and
the sketch-mode UI ([Sketch mode](#sketch-mode)).

## What a board sketch defines

| Entity attribute | Entity | Bakes to |
|---|---|---|
| `board_outline = true` | a loop of lines and arcs, or one circle | the board outline (`PcbBoard::outline`) |
| `keepout` (`KeepoutAttr`: layer, forbidden kinds) | a loop or a circle | a `PcbKeepout` |
| `board_cutout` (`BoardCutoutAttr`: edge radius, through, and for a pocket its depth and side, #2595) | a loop or a circle | a `PcbCutout`: an opening in the board, or a pocket cut to its depth from one face |
| `mounting_hole` (`MountingHoleAttr`: drill, plated, net name) | a circle | a `PcbHole` at the circle's centre |
| `v_score` (`VScoreHintAttr`) | a line | a `PcbVScore` |

A loop needs only one tagged edge: the bake walks the closed profile through
it (`trace_closed_profile`), and edges tagged alike in one loop bake it once.
Arcs and circles are tessellated by one rule (`arc_segments`): enough
segments that no chord strays more than `CHORD_TOLERANCE_MM` (0.025 mm) from
the curve, and at least `ARC_SAMPLES` segments per arc and `4 * ARC_SAMPLES`
corners per circle. Construction and centerline entities never bake
(`Entity::bake_skipped`), as in footprints.

A mounting hole's drill is its `drill_expr` (a length expression over the
sketch parameters), or the circle's diameter when unset. Its net is a net
**name**, turned into the board's net number at bake time, so renumbering the
net table does not detach it. A V-score keeps its depth as a fraction of the
board thickness, not in mm, so a thickness change needs no re-bake.

## The bake

`signex_bake::bake_board(&SketchData, &[NetDef]) -> Result<BakedBoard,
BoardBakeError>` is pure: it resolves the parameters, solves the sketch and
reads the solved positions. Every baked item takes the uuid of the entity it
came from (the first tagged edge of its loop, or the circle), or for a pattern
instance one derived from it, so baking an unchanged sketch again gives an
equal result.

Unlike the footprint bake, which skips a broken feature with a warning, the
board bake refuses: a keepout or hole dropped without a word would pass DRC
unseen. `BoardBakeError` names the problem:

| Error | When |
|---|---|
| `Parameters` | the parameter table does not resolve (a cycle, a bad expression) |
| `Solve` | the sketch does not solve (`SolveError`: over-constrained, dangling reference, ...) |
| `OpenProfile` / `BranchingProfile` / `UntraceableProfile` | a tagged loop is not closed, branches, or cannot be walked; names the feature and the edge |
| `NotAnEdge` | a point carries an outline, keepout or cutout attribute |
| `MissingPoint` | a profile point has no solved position |
| `OutlineCount` | the outline tags more than one closed profile |
| `HoleNotACircle`, `HoleDrill`, `UnknownNet` | a hole on a non-circle, a drill not above 0, a net name the board lacks |
| `VScoreNotALine` | a V-score on an arc or circle |
| `NotPatternable` | a pattern repeats the board outline or a component anchor, which cannot be instanced |
| `TooManyInstances` | the sketch's patterns together write more than `MAX_ARRAY_INSTANCES` items |
| `Expression` | a cutout radius, drill or V-score depth that does not evaluate to a finite number, a pocket depth that is not above zero, or a board item's pattern that does not expand |

**The outline is owned like a footprint's baked fields.** With an edge
tagged `board_outline`, the bake returns the profile. With none tagged, it
returns `None` (the board keeps its own outline), unless an earlier bake of
this sketch produced one (`baked_kinds` holds `board_outline`): then it
returns an empty outline, which clears the board's. `BoardSketch::from_bake`
records that token.

## The board command

`BoardCommand::SetBoardSketch { sketch, outline }` is the only way the sketch,
its keepouts, cutouts, holes and V-scores, or a sketch-owned outline change.
Build it with `BoardCommand::set_board_sketch(sketch, baked)`;
`BoardCommand::remove_board_sketch()` takes the sketch off and leaves the
outline as the last bake drew it, the board's own again. While the sketch
owns the outline, `set_board_outline` (#4092) and Board Shape from
Selection are refused.

- One undo step. Values move by `mem::replace`, so undo and redo restore the
  board bit for bit. Its inverse is another `SetBoardSketch`.
- Checked like every command (`check_batch`, all-or-nothing batches). A NaN
  or infinity anywhere in the sketch or its geometry is refused
  (`NonFiniteSketch`), as is a non-finite outline point.
- `SetBoardOutline` is refused (`OutlineOwnedBySketch`) while the sketch owns
  the outline.

The baked outline is written to `PcbBoard::outline`, so every reader of the
board area (the renderer, Update PCB staging, export) uses it with no change.

## In the `.snxpcb`

A new optional section, written only for a board that has a sketch. A board
without one writes no byte of it and re-saves byte-identical; a file written
before it loads unchanged. The section did not change the format token (`snxpcb/1.3` then): a build that
predates the section keeps it as a foreign top-level key and writes it back.

```toml
[board_sketch.sketch]
# SketchData in the serde form `.snxfpt` uses: planes, entities,
# constraints, arrays, parameters, baked_kinds. Lengths in f64 mm.

[[board_sketch.keepouts]]
uuid = "..."
boundary = [{ x = 10.0, y = 10.0 }, ...]   # f64 mm, closing vertex not repeated
layers = ["TopCopper"]                     # board-layer tokens

[board_sketch.keepouts.forbids]
no_routing = true
...

[[board_sketch.cutouts]]                    # uuid, boundary, edge_radius (mm), through, depth (mm, a pocket), side
[[board_sketch.v_scores]]                   # uuid, from, to, depth_fraction, min_web (mm), side

[board_sketch.holes]
content = """
uuid  pos_x  pos_y  drill  plated  net
...   4000000  4000000  3200000  true  7
"""
```

- `keepouts`, `cutouts`, `v_scores` and `holes` are left out when empty.
- The holes are a TSV block like `[vias]`: positions and drill in integer nm,
  `plated` is `true` or `false`, `net` is a net number or empty. Unknown
  columns are kept per row.
- Polygons are TOML tables in f64 mm, like `[[zones]]` and the outline in
  `[extras.board]`. The baked outline stays in `[extras.board] outline`.
- Foreign keys inside `[board_sketch]` are kept (`BoardUnknown::board_sketch`).
- A non-finite number fails the save, naming its key path.

## DRC

`run_drc` reports a `Keepout` violation for each item inside a keepout that
forbids it; see `docs/architecture/pcb-drc.md`, "Keepouts".

## Sketch mode {#sketch-mode}

One command, `board_sketch` (Design ▸ Board Sketch, the PCB Active Bar's
Board Sketch button, the board canvas menu, the palette; `1` on a board in
both built-in profiles),
enters sketch mode on the board in view, or leaves it when it is on (as
Bake does). Only the main window's board can be in sketch mode, one board
at a time; entering on another board leaves the first one (committing it)
first.

**The editor is the footprint editor's sketch tool.** The mode hosts a
`FootprintDocument` that exists only in `BoardSketchSession`
(`app/state/board_sketch.rs`): its one footprint holds a working copy of
the board's sketch, keyed by the board's path. The footprint canvas, the
sketch Active Bar, the DOF chip and Properties row, the snap glyphs, the
solver and its off-thread solve all run unchanged on it.

### Hosts {#hosts}

One sketch editor serves two hosts, `SketchHost::Footprint` and
`SketchHost::Board` (`signex-types/src/sketch/host.rs`, #2518). The editor
asks `FootprintEditorState::sketch_host()` (a board sketch carries the
board backdrop) and nothing else. The host decides:

- **the role picker** (`SketchHost::roles`): a footprint keeps its fifteen
  roles; a board offers Board outline, Cutout, Keepout, V-score and
  Mounting hole, the targets `bake_board` writes today
  (`SketchHost::bake_targets`). A board role needs its shape: an outline
  an edge, a hole a circle, a V-score a line (`SketchRole::fits`); a pick
  on the wrong shape changes nothing;
- **the actions** (`SketchHost::offers`): Make Pad from Profile is greyed
  on a board, "footprint only";
- **the bake**: a footprint bakes on every solve; a board bakes only when
  Bake commits it.

Both hosts show the same Active Bar: Select | Create ▾ | Modify ▾ |
constraint strip | dimension input | Linetype (Normal / Construction /
Centerline segments) | Snap ▾. The strip always shows all 19 buttons, greying
what the selection cannot take, and scrolls sideways on a canvas too narrow
for the bar ([Leaving sketch mode](FOOTPRINT_SKETCH.md#leaving-sketch-mode)).
Create holds Point. The canvas draws the
board (outline, tracks, vias) faint under the sketch, on the dark board
ground. Properties adds a Board section: Board outline for an edge,
Mounting hole for a circle, and the hole's Drill (empty: the circle's
diameter), Plated and Net.

**Board sketch Properties order** (mockup row 179). With nothing selected
the body reads: the header, Sketch DOF, Parameters, Bake as (one role
picker per closed profile, the same rows as the Bake panel), then the
board summary, the pad stack check, Snap Options, Grid Manager and Units,
with Solve warnings last. Under a selection, the selection's section
comes first, then Parameters and Bake as, then the Board and Snap Options
sections. Each section shows once. A footprint sketch keeps its own order.

**Nothing touches the board or the disk while editing.** Undo and Redo
step the working copy while the mode is on. There is no auto-save.

### The way out {#way-out}

The mode bar is the same on both hosts: **Bake preview · Discard changes ·
Bake**.

- **Bake** (tooltip "Apply to board") commits a changed copy and ends the
  mode. A commit runs `bake_board` on the copy and, if it bakes, executes
  `BoardCommand::set_board_sketch` as one board step: undo, dirty and save
  are those of any board edit. If the bake (or the board command) refuses,
  the board is unchanged and the mode stays on, and the reason is told in
  Messages and in an error toast just above the mode bar (mockup row 110,
  `handlers/board_sketch_refusal.rs`), until its close button or the next
  commit. A profile that is not closed is named by where it is open, the
  same place Outline checks gives, never by an edge id; the toast's "Gap at
  (x, y) mm" is a link that frames the gap on the canvas
  (`SketchOverlay::frame_mm`, the field Show conflicts also sets, taken by
  the canvas's pending fit). A refusal for a board not in view goes on the notice card instead.
- **Discard changes** ends the mode without committing. When the copy
  differs from what the board last took it asks first ("Keep editing" or
  "Discard changes"). It never writes.
- **Bake preview** opens the Bake panel in Properties (Caner, 2026-11-24).
  It lists what Bake writes, baked at the current solve without solving
  again: outline size, each hole's drill and plating, each keepout's
  layers, each slot's size, each anchor's component, and counts for the
  rest. Targets that get nothing are not listed. Under this Bake result
  come Outline checks (every [outline check](#outline-checks), each
  failure selecting its place, with Add fillets on a failing corner; they
  warn only) and DOF (the solve state and the DOF card), then a Bake as
  role picker for each closed profile (one undo step per pick)
  (DECISIONS 2026-11-23, mockup row 179). When the sketch does not bake,
  Bake result says why, with Close gap. A click on the canvas only
  highlights; the panel stays. The mode bar's Bake preview button closes
  it. It writes nothing. While it is open the canvas draws the result
  (Graphite mockup row 190): a veil in the ground colour, then the baked
  outline rimmed in `BoardEdge` with a faint fill of the same colour (not
  the opaque `BoardArea`, which would hide the sketch), cutouts and
  mounting holes as openings, keepouts outlined and faintly filled,
  V-scores dashed, all in the theme slots of
  [Drawing the board](#drawing-the-board), with the sketch faint on top.
  The bake runs in `BoardSketchSession::refresh_preview` and the canvas
  reads it from `SketchExit::board_result`; a refused bake draws nothing.
  A click on the refusal selects the entity it names
  (`BoardBakeError::place`).

A save, close, quit or undock still commits the copy and keeps the mode on
(`settle_board_sketch_of`), so a save never drops sketch work; the working
copy continues from what the board stored (with its `baked_kinds`).

**Esc** answers an open discard question with Keep editing, then drops an
armed sketch tool, a gesture in flight or an open menu (the footprint
editor's `ToolEscape`), then acts as Discard changes. Esc never applies the
sketch to the board.

**The mode ends with its board.** Closing the board's tab (parked or not),
a History restore or recovery copy read into it, or a failed reload ends
the mode (`Signex::end_board_sketch_of`). Uncommitted changes are dropped
and Messages names the board; the close prompt is not used, because it is
about saving the file, which never holds an uncommitted sketch. A reopened
board starts with a fresh copy. A session whose board is no longer open
(Save As renamed it) is dropped the same way when sketch mode next starts.

The DOF chip's second pill names the board (its file stem), with no pad
count.

The board sketch has the footprint sketch's info bar ("Board shape · plane
Top · grid …") and its Parameters button and table
([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#parameters)); on a board, Esc
with only the table open still acts as Discard changes, so close the
table with its Close button.

## Outline checks {#outline-checks}

With nothing selected, Properties shows an **Outline checks** section under
the Board summary (Graphite mockup row 179d); while a check fails, the
section and its Fab profile group move right under the Board Sketch header,
so the failure and Add fillets show without scrolling. The checks run on the solve the editor already
has (no second solve) and walk the outline with the bake's own profile walk
(`signex_bake::board::outline_checks`), so they see what Bake would write.
They are read each time the panel is built, so every edit, Properties edit,
undo or solve shows them at once.

| Check | Fails with |
|---|---|
| Closed: one loop | each pair of open ends (the two edges and the gap between their ends, in mm), a fork, or the number of loops |
| No self-intersection | the two crossing edges and the point |
| Holes, cutouts and keepouts inside the outline | each opening that is not inside (a mounting hole by its drill; touching the edge counts as inside) |
| Inside corners: the router can cut them | each corner tighter than the router tool: a concave corner of the outline and every corner of a cutout or slot opening (radius 0 for a sharp corner, the cutout's edge radius when it names one, an arc's radius for a fillet), read `Inside corner R 0.00 < R 1.00 at (x, y)`; drilled mounting holes are skipped |
| Slots: none narrower than the min slot | each Slot opening narrower across than the project's min slot, read `Slot 0.60 mm wide < min slot 0.80 mm`; checked whatever the outline is, a plain cutout is no slot |

A check that cannot run says why: no outline drawn (the board keeps its
own), the outline not one closed loop yet, the sketch not solved, or the
project's fab profile names no router tool (inside corners) or no min slot
(min slot). A failing line names its place, and a click selects that entity
(the first one, for a pair).

The min slot is the project's (`rules.min_slot` in the `.snxprj`, which
writes the `rules` section at schema 2), set with the rules when a fab tier
(Standard 0.80 mm, Advanced 0.60 mm, HDI 0.50 mm) or a fab profile naming
one is applied; the Fab profile group lists it under the router tool (`Min
slot Ø 0.80 · from profile`).

The router tool diameter is the project's (`router_tool_diameter` in the
`.snxprj`), set when a fab tier or a fab profile naming one is applied
(`DRC_RULES.md`, "Fab profiles"). The board sketch session copies it from
the board's project on entry and after every edit; Properties shows it in a
**Fab profile** group (`Router tool Ø 2.00 · from profile`). When the
project's rules name the profile they were seeded from, the group's Profile
row names it and the Inside corners and Min slot lines say which profile they
ran against (`Inside corner R 0.00 < R 1.00 of the Standard router at
(x, y)`); with none named, the Profile row says none is set and where to set
one (#2903).

**Every outline check warns only; Bake still applies the sketch**
(`DECISIONS.md`, Caner 2026-11-20, decision 3).

A failing inside corner is ringed on the canvas with a callout such as
`R 0.00 < R 1.00`, and stays visible over the bake preview. **Add fillets**
under the checks rounds each sharp corner between two lines to the router's
radius, as one undo step (mockup row 179d). Each arc has a construction
radius to each tangent point, held Perpendicular to its line, and a radius
dimension, so it stays tangent through later dimension edits and adds no
degree of freedom over the corner it replaces. The old corner Point goes in the
same step unless it carries an attribute or a pad names it, so a fully
constrained sketch stays fully constrained. A corner that is already an arc,
whose lines are too short for the radius, or that something depends on is
left alone and said in Messages. A corner is depended on when a constraint,
pattern, pad or other entity names its Point, or when an equal-length or
midpoint constraint measures one of its lines; a constraint on a line's
direction still holds after the trim and does not stop the fillet.

## Close gap {#close-gap}

An open profile whose two nearest open ends are at most **0.05 mm** apart
(`signex_sketch::heal::HEAL_TOLERANCE_MM`, the one heal tolerance shared with
the DXF import, Caner 2026-11-20, decision 4) offers **Close gap**: on the open-outline
line of the Outline checks, and in the bake preview card when the bake
refuses an open profile. The line names the gap and the tolerance (`Gap 0.03
mm, closes under the 0.05 mm heal tolerance`); a wider gap says `Gap 0.12 mm
is wider than the 0.05 mm heal tolerance` and offers no button. Close gap
joins the two end points into one (every edge, constraint, pattern and pad
ledger that named the removed end names the kept one; an end carrying an
attribute such as a pad or silk is kept, then a fixed end, and two ends that
both carry one are refused), re-solves,
and is one undo step. The open ends are found by one helper on both hosts,
`signex_bake::open_ends`. An end pairs only with an end on the same plane and
of the same role, and Close gap refuses two ends of different roles, so it
never welds a courtyard to a keepout.

## Drawing the board {#drawing-the-board}

Outside sketch mode the PCB canvas draws the board's outline (the board
edge colour), its cutouts and mounting holes as openings (filled with the
canvas background, rimmed in the edge colour) and its keepouts as outlines
with a fainter 45° hatch (`signex-renderer` `pcb::board_features`, in the
overlay pass of both the CPU and the GPU path). The colours are the theme
slots `BoardEdge` (the canvas cursor ink), `BoardOpening` (the canvas
background) and `Keepout` (the DRC warning colour), so both Graphite themes
draw them in their own palette. V-scores are not drawn yet.

Copper (tracks, pads, vias, copper zones) is drawn in its layer's colour,
the one the Layers panel lists it with: the slots `TopCopper`,
`BottomCopper` and `LayerCycle0`..`LayerCycle5` (Mid-Layer `n` takes entry
`n % 6`), set from the board palette (`CanvasColors::board_layer_colors`).
A blind item takes its topmost layer's colour. Vias and through-hole pads
are drawn in `MultiLayer` (the Layers panel's Multi-Layer row, whose eye
shows or hides them), whatever the active layer. Copper on no layer this
build knows keeps its kind's slot. A through-hole pad's drill and a via's
drill are drawn as openings (`BoardOpening`) over their copper; a via whose
drill is as wide as the via, and a non-plated (NPTH) pad, draw as the
opening alone, with no copper. The board
area inside the outline is filled with `BoardArea` (the board palette's
`board_area`) under every zone and all copper; cutouts and mounting holes
stay open, since the overlay draws them over it. Decision: `DECISIONS.md`,
2026-11-11, #2262.

## Not done yet

- The board targets Slot, Pour, Room, Mechanical layer and Component
  anchor, and the Create rows Slot and Polygon (#2518): none is offered
  until it bakes. Modify offers Chamfer, Extend and Linear Pattern on both
  hosts ([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#modify-tools)); a board
  bake writes every instance
  ([Patterned board items](#patterned-board-items)).
  Since 2026-11-20 the Create rows Slot and Polygon are offered on a board
  as on a footprint, and bake as any closed profile
  ([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#create-tools)).
- Drawing V-scores. (Exporting them is done: through cutouts go to the
  Gerber profile, mounting holes to the drill files and V-scores to their own
  Gerber image; see [FABRICATION_OUTPUTS.md](FABRICATION_OUTPUTS.md).)
- Sketch mode in an undocked board window.
- DRC: `no_pours` keepouts, holes in `no_drilling` keepouts, and
  copper-to-edge and copper-to-cutout clearance (the rules have no edge
  clearance yet).
- The ratsnest does not read plated holes: a hole with a net is not yet
  copper of that net. It reads no board area today, so the outline does not
  affect it.
- A corpus golden for a board with a sketch (`SIGNEX_BLESS_CORPUS=1`).
- Inside corners: the mockup's "Add fillets R 1.00" fix (not part of
  decision 3), and the Project tab's Project setup tier pick setting the
  router tool. Undoing a Presets apply puts the rules back but keeps the
  router tool it set (the rule history holds the rules only).

## Values, menus and patterns on the drawing

The board sketch shares the footprint sketch's values on the drawing, its
constraint and pattern menus, pattern glyphs, instance suppression and
conflict badge, on the same canvas and the same code
([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#values-on-the-drawing)).

## Snapping to the board {#snapping-to-the-board}

On a board sketch the cursor also snaps to the board drawn under the
sketch (#2518, Graphite mockup row 179): the outline's vertices and the
nearest point on an outline edge, placed pads' centres, drilled pads'
centres (plated and not), via centres, both ends of every track and the
corners of component courtyards (`snap_board.rs`). The backdrop carries
them (`BoardBackdrop::from_board`); a courtyard drawn as an arc or a
circle is not carried yet.

- **Point only.** A board-feature snap places the point there and lands
  no constraint. The point does not follow the feature when the board
  changes: references to board features are not decided yet.
- **Priority.** A sketch Point within reach still wins; the board comes
  next, before guides, intersections, the H / V and angle inference and
  the grid. Among board features a point (vertex, centre, track end,
  corner) wins over an outline edge, and a through-hole pad reads as a pad
  rather than its hole.
- **Reach.** The sketch Point snap's 8 px, in board mm at the current
  zoom.
- **Snap ▾.** The board sketch's Snap ▾ adds a Board features group: Snap
  to board features (one switch for all) and one row per kind (Board
  outline, Pad centres, Hole centres, Via centres, Track ends, Courtyard
  corners). All are on by default; the kind rows grey out while the switch
  for all is off. Like the other Snap ▾ rows they are the sketch editor's
  snap options, not board data: they record no undo step, are not saved,
  and start on again with the next sketch mode. The footprint
  sketch has no board and does not show the group.
- **Badge.** The badge names the feature: "Pad · J1-1", "Courtyard · J1",
  "Board outline", under a hollow square glyph (see
  [FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#snap-badges)).

The backdrop also draws placed pads (top, bottom or Multi-Layer copper)
and component courtyards faint, in the board palette's colours, which are
the same in both Graphite themes.

### The board's grids {#board-grids}

The board's extra grids (Board Options ▸ Grid Manager, `BoardOptions::grids`)
are drawn in the board sketch and snapped to, read-only (#2727, Caner
2026-12-16). They are edited in the board options only, never from the
sketch.

- **Drawn.** Each grid counts from its own origin in its saved colour,
  lowest priority first, over the sketch's own grids, through the sketch's
  own grid painting: on the Graphite board look that is dots across the
  canvas, not the board view's lines clipped to the board and faded by zoom.
  View ▸ Toggle Grid hides them with the rest.
- **Snapped to.** The grid snapped to is the one a placement tool on the
  board view takes: the first extra grid for non-components
  (`BoardGrid::first_for`). When one of its nodes is within the board
  feature reach (8 px at the current zoom) the cursor lands on it as a
  Grid snap; otherwise the sketch's own grid takes it. It comes after every
  other snap, just before the sketch grid, behind the same Grids switch.
- **Not in the Grid Manager.** The sketch's Grid Manager lists and edits the
  sketch's own `[[grids]]` only (#3284).
- The backdrop carries the grids (`BoardBackdrop::grids`) when sketch mode
  starts and after a commit; a grid changed in the board options while the
  sketch is open shows on the next of those.

## Pattern links on a board

A board sketch stores pattern sources, pattern mirrors and per-instance
overrides in `[board_sketch.sketch]` as a footprint sketch does
([FOOTPRINT_SKETCH.md](FOOTPRINT_SKETCH.md#pattern-links)), and a board bake
expands them ([Patterned board items](#patterned-board-items)). A board
sketch holding any of them, or a reference dimension, is saved as
`snxpcb/1.7`, so an older build opens it read-only instead of dropping them.
A pattern that repeats a baked target, or a numbering sweep other than row by
row, writes `snxpcb/1.8`: a build before the expansion would lose the
instances on its next bake. A linear pattern with a suppression list writes
`snxpcb/1.13` (#2688): a 1.12 build would bake the suppressed instances and
drop the list on save (`docs/FORMAT_VERSIONS.md`).

## Patterned board items {#patterned-board-items}

A pattern repeats a board item when its innermost source is the item's entity
or a point that defines it. For a closed profile (keepout, cutout, slot, pour)
that is any edge or point of the loop, and the whole loop repeats. For a
mounting hole it is the circle or its centre. A V-score is one edge. Mechanical
edges repeat as a connected shape: patterning any edge or point of it repeats
all of it, whether it is a closed loop, an open chain or a branching figure.
Edges connect where they share an end Point on the same mechanical layer; an
arc's centre connects nothing, and a circle is a shape of its own (Caner,
2026-11-22). Mockup rows 179 and 179e, #2517, #2772.

- **Every instance is written** as its own item with the source's attributes:
  linear, grid and polar patterns, a pattern of a pattern, and live mirrors.
  Spacing and counts read the sketch parameters on each bake.
- **Suppressed instances are not written**, the source's slot included, as a
  footprint pattern leaves out that pad.
- **One item per place.** Instances whose whole shape lands on the same spot
  (a hole on its mirror line, a circle turned about its centre) write once.
  Instances that only share a point (a polar pattern about the item's own
  corner) are all written.
- **A reflection keeps the item valid.** A mirrored boundary keeps the source's
  winding and a mirrored arc still runs counter-clockwise.
- **Uuids.** The item at the source's place keeps the entity's uuid; every other
  takes one derived from the entity, the pattern and the instance
  (`sketch::pattern_instance`), so an unchanged sketch re-bakes equal.
- **Re-baking replaces.** Keepouts, cutouts, holes and V-scores are stored whole
  with the sketch. Zones and drawings live in the board's lists, so
  `SetBoardSketchBake` finds earlier instances by the source their uuid names,
  which also removes the instances of a pattern that shrank or went.
- **The cap covers the whole bake.** One bake writes at most
  `MAX_ARRAY_INSTANCES` pattern instances over all its patterns and targets;
  past it the bake refuses with `TooManyInstances`, whether one pattern or
  several go over.
- **A target that cannot repeat refuses the bake** with `NotPatternable`: the
  board outline (a board has one) and a component anchor (a component is in one
  place).
- **A pattern that does not expand refuses the bake** with `Expression`
  (for example "mounting hole pattern"): a count that is not a positive number
  or is over the cap, a spacing that does not evaluate, a looped source chain.
- **Outline checks** read every instance: a hole, cutout or keepout with one
  instance outside the board is named by its entity.
- **The pattern form** (mockup row 179e). A click on a pattern's glyph opens a
  form titled by its kind (Rectangular, Linear or Circular pattern): Source,
  Count, Spacing X and Y, and what the bake writes ("Bakes into 4 holes").
  A spacing that names parameters (`board_w - 2*hole_inset`) shows the value
  it resolves to beside it. A board item has no pad number, so the footprint
  form's Numbering section is not offered on a board.
- **Bake as counts the instances** (#3243). The row of a profile a pattern
  repeats reads "Profile 1 · 1 edge · pattern of 4": the items the bake
  writes for it, one per instance, counted from the same places the bake
  walks (`signex_bake::board::profile_place_count`). Its one picker sets the
  role of every instance. A profile whose target refuses a pattern (the
  outline, an anchor) shows no count.

## Targets {#targets}

Decision 2 (Caner, 2026-11-20) adds four board targets to the role picker,
in the order of mockup row 179 without Room (rooms are not on the board yet): Board outline,
Cutout, Slot, Keepout, Pour, V-score, Mechanical layer, Component anchor,
Mounting hole (`SketchHost::Board.roles()`). The picker refuses a shape a
role cannot take (`SketchRole::fits`; `SketchRole::misfit` names the shape:
lines only, points only, circles only, edges).

| Role | Entity attribute | Entity | Bakes to |
|---|---|---|---|
| Slot | `board_cutout` + `board_slot` (`BoardSlotAttr`) | a closed loop | a `PcbCutout` with the stadium boundary, `edge_radius` = width / 2 |
| Pour | `pour` (`PourAttr`: copper layer, net name, priority, thermals) | a loop or a circle | a board `Zone`, `fill_type = "pour"` (`BakedKind::BoardPours`) |
| Mechanical layer | `mechanical` (`MechanicalAttr`: `MechanicalLayer`, 1-based) | a line, arc or circle | a `BoardGraphic` on `Mechanical<n>` |
| Component anchor | `component_anchor` (`ComponentAnchorAttr`: footprint uuid) | a point | the footprint's `position` |

A Slot profile is checked by `signex_bake::board::slot`: exactly four edges,
lines and arcs alternating, the lines parallel, of one length and twice the
arc radius apart, the arcs of one radius, tangent to both lines and bulging
outward. Anything else is `BoardBakeError::NotASlot` naming the seed edge. A
plain Cutout on the same loop is not checked.

The board pour is its own `BakedKind::BoardPours` (token `board_pours`), not
the footprint's `Pours`: a board bake answers for exactly
`SketchHost::Board.bake_targets()`, and `Pours` is a footprint field. A
pour's Corners and Corner size (#2598, the footprint Pour form's rows) bake
into the zone's `corners` and `corner_size` as they are (a size that is no
number from 0 bakes as 0), so the board fill shapes the corners by its own
rule (`docs/PCB_TOOLS.md`, "Corners and hatched fill"); a re-bake takes them
from the sketch, never from the old zone. A pour's net is a name the board's
net table must hold (`UnknownNet`), an
anchor's component a footprint the board holds (`UnknownComponent`; no
component picked is `AnchorWithoutComponent`).

Pours, mechanical drawings and anchors are not kept in `[board_sketch]`:
they are the board's own rows, baked by `signex_bake::board::bake_board_items`
(or `bake_board_with_items`, one solve for both). A zone takes the uuid of
its seed edge and a drawing that of its edge. The board command
`SetBoardSketchBake` (`BoardCommand::set_board_sketch_with_items`) does what
`SetBoardSketch` does and, in the same step, replaces every zone and drawing
whose uuid is an entity of the board sketch before or after, or a pattern
instance of one ([Patterned board items](#patterned-board-items)), and moves each
anchored footprint that is not locked (Messages names a locked one). A
pour the sketch re-bakes under the same uuid keeps its board edits: a
shelved pour stays shelved and an unfilled pour, shelved or not, stays
unfilled. A new pour takes what the bake writes (live and filled), and a
pour whose entity is gone is removed as before (#2706). Its
inverse `RestoreBoardSketchBake` puts back the zone and drawing lists and the
old positions bit for bit. The app uses it only when the sketch owns one of
the three kinds now or did before (`SketchData::owns_board_items`), so a
sketch without them commits through `SetBoardSketch` as before.

The `.snxpcb` token is `snxpcb/1.7` while the board sketch carries any of
`board_slot`, `pour`, `mechanical` or `component_anchor`
(`SketchData::carries_board_targets`), `snxpcb/1.8` when a pattern repeats a
target (`SketchData::repeats_baked_target`), else what it was (1.4, or 1.5
with layer colours), byte for byte; `snxpcb/1.13` while a board sketch pour
has corners other than Sharp (`docs/FORMAT_VERSIONS.md`). Still to do: the drill and route output emits a
Slot cutout as a stadium cutout, not a routed slot.
