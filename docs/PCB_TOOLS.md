# Board placement tools

How the PCB editor's placement tools behave (#2373). The table of tools is
`crates/signex-app/src/app/pcb_tools.rs` (`BoardPlaceTool::command`); the
Place menu on a board and the PCB Active Bar are both built from it (see
`MENU_BAR.md`, "Place on a board"). Every tool runs on a board: Component,
the last one greyed "not available on boards yet", runs since #2505.

## Common behaviour

- **Arming.** Each tool has a catalog command (`place_board_*`). Its
  Place row, its PCB Active Bar button, a key bound to it and the command
  palette all run that command, which arms the tool on the board in view of
  the window it ran in. Arming ends a Move, a paste or a part on the cursor
  and a Properties net pick; starting any of those ends the tool. Component
  arms no click tool: it opens the part picker (see "Component").
- **Points.** A clicked point lands on an object point within the snap
  distance (the Snap Options), else on the board's grid
  (`PcbSetup::grid_size`, else the PCB default) when grid snapping is on.
- **Preview.** What the next click adds follows the pointer, drawn by the
  board renderer in its layer's colour and dimmed, like a part on the
  cursor. Nothing reaches the board until a click. A tool of several
  corners or points (Solid Region, Polygon Pour, Keepout, Fill, Pour
  Cutout, Slice Pour, Arc) shows its outline from the first click: while
  the points placed and the pointer enclose no area yet, thin lines join
  them to the pointer (`pcb_tool/outline_preview.rs`), then the closing
  area as before (Caner, 2026-11-21).
- **Undo.** Each click that adds something is one board undo step
  (`BoardCommand::AddItems`, built by `signex_engine::pcb::draw`).
- **Ending.** Esc or a right-click drops the shape being drawn; with no
  shape in progress it ends the tool. A right-click that ends a tool does
  not open the board menu. A tab switch leaves the tool behind on its board.
- **Nets.** A via or track takes the net of the copper it starts on
  (`pcb_geom::net_at`, integer nm), or no net over bare board.

## Board coordinate limit {#coordinate-limit}

Each project sets how far from the board file's zero point, on each axis,
an edit of its boards may leave a stored point (#4227). The limit is the
`.snxprj` key `board_coordinate_limit_mm`; without it, and on a board in no
open project, it is 1000 mm. The largest limit is 5000 mm. The file format's
own range (`MAX_ABS_NM`) is far wider and does not change.

- **What counts.** Only stored points, in the board file's coordinates,
  and exactly these:
  - a footprint's position, and its pads, drawings, cutouts and property
    text positions (such as the designator's) placed by its position and
    rotation, mirrored for a part on the bottom;
  - track ends, via positions, free pad positions and string anchors;
  - the start, middle and end of a free arc;
  - dimension ends and text position;
  - a board drawing's start, end, centre and points;
  - zone outline and hole corners, and room corners;
  - the board outline and the board origin;
  - the board sketch's points, and the keepouts, cutouts, holes and
    V-scores it baked to.

  Guides, grids and the panel set-up do not count, and nor does what is
  drawn around a point: a track's width, a pad's size, a string's ink, an
  arc's bulge.
- **Edits.** An edit that would leave a point of an item past the limit is
  refused whole, with nothing changed and no undo step, and the refusal
  names the item and the limit: a footprint by its designator, a room by
  its name, a zone by its net, anything else by the first eight characters
  of its id. The check is on each point of an item: an edit is refused
  only when it gives an item a point past the limit that the item did not
  have before. An item already past it may stay, be deleted, be edited
  where it is, or be brought back inside, also one point at a time: a too
  large board outline can have one corner pulled inside while another
  corner is still past the limit, and a corner inside can move. Moving a
  point past the limit to another place past it is refused, and so is
  moving the whole item while it is still past the limit.
  Undo and redo are never refused, and nor is a whole board put back from
  History, alone in its edit. A dry run is held to the same limit.
- **Open and reload.** A board read from a file is never refused. When
  stored points lie past the limit, Messages names the items once per open
  or reload.
- **Setting it.** `project_set_board_coordinate_limit document=<project>
  coordinate_limit=<mm>` sets the limit, one step of the project's General
  history; without `coordinate_limit` it clears it, so the default is in use. A limit at or
  below zero, or past 5000 mm, is refused. A limit below items already
  past it is not refused: Messages names them, as on open, and the answer
  lists them per board in `outside`, each item as `{ id, label }`: its full
  id, to address it in a command (`null` for the board outline and the
  board origin), and its label, as a refusal names it. Two zones on one net
  share a label; the id tells them apart. A stored value this
  version cannot use (not a number, not above zero, or past 5000 mm) opens
  with the default, is named once in Messages and is saved back as it is
  until the limit is set.

## Component {#component}

`place_board_component` (#2505; no key in the shipped profiles) is Place ▸
Component... on a board, the Component... row of the board canvas menu's
Place flyout (both read "Component..." as on a sheet, since the row opens a
picker) and the first row of the PCB Active Bar's Components group, which
reads "Component". It is greyed on a read-only board (`Needs::EditablePcb`).
Decided by Caner on 2026-11-25 (`docs/DECISIONS.md`).

- **Pick.** It opens the part picker, the one Place ▸ Component... opens on
  a sheet (`LibraryMessage::OpenPicker`). Its Place button reads the row and
  its default footprint off the update thread (`resolve_board_part`) and
  puts the footprint on the cursor of the board the pick was made for, the
  same Place carry as a part placed from the Components panel (#2364,
  `handlers/pcb_part_place.rs`). A row with no footprint, or one the board
  cannot hold, is refused with why in Messages and nothing goes on the
  cursor.
- **Placing.** The footprint follows the pointer on the components grid,
  drawn by the board renderer and dimmed. Space turns it a quarter
  counter-clockwise, Shift+Space clockwise; L (Flip Selection) moves it to
  the other side, pads and graphics with it, and so do `mirror_x` and
  `mirror_y` (the latter with a half turn). A graphic on a paired
  mechanical layer moves to the other layer of the pair, an unpaired one
  stays (#4331; see "Mechanical layer pairs" in
  [PCB_BOARD_OPTIONS.md](PCB_BOARD_OPTIONS.md)). Every side change (this
  flip, the Component view's side, `set_footprint_side`, a reuse block, a
  library update of a bottom part) goes through `pcb_geom::flip_footprint`
  with the board's pairs. Each click places a copy as one board undo step
  (`BoardCommand::AddItems`) with the next designator of its prefix on the
  board, and the part stays on the cursor for the next copy. Esc, a
  right-click, a tab switch or a newer pick ends it.
- **Rotation.** A placed footprint's Rotation row in the Component view
  takes any angle and stores it in 0..360. While the board's Angle step is
  on (Board Properties ▸ Grid Manager, Off, 1°, 5°, 15°, 30°, 45° or 90°,
  #3672), a typed angle lands on the nearest multiple of it; after the angle
  is taken into 0..360, a tie goes to the larger multiple (37° on a 15° step
  is 30°, 359° is 0°); with the step
  Off it is exact. `set_footprint_rotation` rounds the same way only with
  `snap=true`. Space / Shift+Space, the Active Bar's Rotate and the part on
  the cursor stay quarter turns, which every step divides. See
  `docs/PCB_BOARD_OPTIONS.md`, "Which grid snaps what".
- **Schematic link.** The placed footprint has no schematic part
  (`Footprint::schematic_link` is none) and keeps its library link
  (`library_ref`). The next Update PCB lists it as kept unlinked
  (`EcoNote::KeptUnlinked`) and never ticks its removal; Compare Board
  with Schematic lists it as Extra on board, its removal blocked and its
  Update schematic adding the part (#3394); a part later
  given the same designator on the sheet is linked to it by that
  designator, as for any unlinked footprint (`docs/UPDATE_PCB.md`).
- **Bar group.** The Components group's button shows Component until
  Change Footprint is run from its dropdown; the group remembers the row
  its dropdown ran last. Place ▸ Component... itself does not change it,
  since it arms no tool.

## Via

`place_board_via` (default profile: `P V` on a board). Each click places a
through via (top to bottom copper) with the board's via size
(`PcbSetup::via_diameter` and `via_drill`, else 0.6 mm and 0.3 mm).

A selected via's Properties panel picks a via type (mockup row 96): the type
sets the span, drill pair, stack and sizes, and its tenting, in one undo
step. The types are derived from the board's vias until the Layer Stack
Manager stores them (`docs/PCB_LAYER_STACK.md#via-types`). The stack tiles,
Diameter and Drill are greyed with a "from type" tag until Override is on.
A via whose diameter or drill already differs from its type shows Override
on, its own values in bold with a reset arrow each; a reset arrow puts one
back, and Override off puts both back in one undo step. A small
illustration shows the via on the chosen layer, headed by its drill pair
and protection type, and the side view below it draws L1 (Top) to Ln
(Bottom) (see "Placed via and pad side view"); Protection names its
IPC-4761 type on a chip in its header and keeps Tented Top and Bottom
editable per via. The closed Via
Type field shows the type's span glyph (the copper layers, with a bar over
the ones it spans), its name and diameter / drill; Position, Diameter,
Drill and Finished Hole read in mm. A microvia type lists Stacked / Staggered
greyed under "Not stored yet". The form of the via about to be placed keeps
Diameter and Drill editable.

### Placed via and pad side view {#side-view}

Via Stack, and a plated through-hole pad's Pad Stack, draw the side view on
the board's stack (#3618, mockup row 96b): the copper rows named by their
place, L1 to Ln (#2569), the dielectric between them as the stack sets it,
and the drilled span. It is the routing page's side view
(`kit::via_section`, #3497), fed by a placed item: a ring that Tools ▸
Remove Unused Pad Shapes took off (#3499) is a bare row, with no pad, the
plated barrel running through, the row name kept and a muted "ring
removed" caption. Only the effective rings count (`Via::effective_rings`,
`Pad::effective_rings`): a stale token, for a layer the via does not span
or the stack does not have, or an outer layer of a pad, draws no bare row.
A blind or buried via draws the rows of its span only. Each outer face
carries the via's protection as the panel's earlier cross-section drew it
(`kit::SectionProtection`): the solder mask, closed over a tented face and
opened round the ring (or the hole's edge) by the face's expansion, or by a
nominal opening while the rule decides; a faint closed mask on a face the
via does not reach; the fill through the hole (a conductive fill in the
copper colour), a plug on its side, and a copper cap on each reached face
of a filled, capped via. A through-hole pad's mask opens on both faces by
the expansion it is made with: a length, or a percentage of the pad's size
across (#3635); a via's expansion is a length or the rule. Each face's mask
is drawn in its own layer's colour, Solder Mask Top or Solder Mask Bottom
(#3635). A via or a through-hole pad sized per layer draws each copper row
at that layer's size; in Top-Middle-Bottom every inner row takes the Middle
size (#3635). The routing page's side view draws the via style's protection
the same way. Under the drawing
a caption counts and names the removed rings ("1 ring removed (L2).
Restore it with Tools ▸ Restore Pad Shapes.") or, for a via that does not
drill every row, names the rows outside its span ("L3 and L4 are outside
the span."). The view is read-only (Caner, 2026-12-06): Tools ▸ Restore
Pad Shapes puts a ring back. A selection of several vias or pads shows it
only when they agree on everything it draws: kind, span, removed rings,
protection and each face's mask expansion (a via's opening from the hole
edge too; a pad's solder mask expansion). Otherwise it is left out
entirely and the fields show their mixed values (mockup row 96b). A pad's top view then stands
alone, as the side view is drawn by the kit; a surface pad keeps its own
small side view. The facts are built in
`app/handlers/pcb_primitive/side_view.rs`, the view in
`panels/pcb_primitive_properties/side_view.rs`.

## Track

`place_board_track` (default profile: `P T` on a board). A run is drawn on
the active copper layer. A copper tool (Track, the routing tools, Fill, Solid
Region and the pour tools) started while a non-copper layer is active makes
the copper layer Properties shows active, Top unless it is hidden, and the
status bar names it (#3981, Caner 2026-12-16). Choosing a non-copper layer
while the tool runs is refused: the tool says so and draws nothing.

Board tools draw on the active layer (maintainer 2026-11-18). While one is
armed the status bar says how to use it, that Tab paused it, that it needs
another kind of layer, or why the last click added nothing; Messages keeps
the same lines. Arming a tool with a form brings Properties to the front on
what the next click places; the canvas keeps the keyboard, so a Properties
window of its own is left where it is.

Tab pauses every board tool with a form the way it pauses a sheet placement
(Caner, 2026-11-21). While paused, what the next click adds (the route or
run on the pointer, the via, pad, area, drawing, string or dimension) stays
where it was: pointer moves and canvas clicks do nothing
(`board_tool_followed` and `board_tool_clicked` skip a paused session), and
the sheet's Placement Paused banner shows over the board
(`view/overlays/placement_paused.rs`, `board_tool_paused_in_window`). Tab,
Enter or the banner's Resume goes on with the edited values; Esc puts back
the values, the active layer and the width and net of a run being drawn as
they were when Tab was pressed, and goes on placing.

- A run started on netted copper that does not reach the active copper
  layer (a surface pad on Top with an inner layer active) takes that
  copper's net and starts with a via there (the via of a layer change, in
  the same undo step as the first legs). A pad that reaches the active
  layer (through-hole) starts directly. A leg ending on such a pad ends
  with a via there, in the same step.
- The first click starts the run on the net of the copper under it. A run
  started over bare board takes the net of the copper its next point lands
  on.
- Each later click adds the legs from the run's end to the point, bent by
  the board's corner rule, drawn as the wire corner rule is (#2372): Space
  flips the bend, Shift+Space steps the corner mode (90°, 45° start, 45°
  end, any angle). The board's rule is its own (Caner, 2026-12-03, #3495):
  45° by default, a straight leg then a 45° leg to the point (45° end); a
  corner picked during a board run is kept for every later run and drag on
  a board and saved in `prefs.json` (`board_corner_mode`) for the next
  launch. Wires keep their own rule, 90° until picked and never saved.
- Width: the track width of the net's class (the first class of the
  project's table that holds the net, #2400) when it sets one, else
  `PcbSetup::trace_width`, else 0.25 mm. Written rule widths
  are not read yet.
- Making another copper layer active mid-run (a layer tab, `+`, `-`, `*`)
  puts a via at the run's end in the same undo step as the next legs, and
  the run goes on on the new layer.
- A click on the run's end, Esc or a right-click ends the run; the next Esc
  or right-click ends the tool.
- Track goes where the clicks are, through anything; Interactive Routing
  (below) keeps the clearance. Track never removes a loop (#3498, Caner
  2026-12-04; see Loop removal under [Interactive Routing](#interactive-routing)).

The Track panel (#2523) opens with the shared primitive header: the kind,
a count pill ("3 Tracks", "Next to place" while placing), the lock icon
(filled while the tracks are locked, a dash with "1 of 2 locked" for a
selection partly locked; a press locks or unlocks them as one step), then
the search, or while placing the placing callout. A locked track shows a
warn callout with Unlock under the search. A small line-art illustration
follows: the track with its Width callout, its net and a "layer · round
ends" note (an inner copper layer is named by its place, L2 and on);
hovering a row lights its callout and the other way round. Net Information
is open: the net (with the layer's colour) and class as links, a Selected /
Total table of Length and Delay (greyed: the board records no dielectric),
and Show More, which adds the net's track, via and pad counts on one line.
Properties holds Net (with the pick button), Layer, Width, Ends (Round,
Square or Flat, stored on the track: see [End caps](#end-caps)), Position (the selection's
corner as one X / Y row: typing it moves every selected track), Start and
End as one X / Y row each, Length (read-only) and Tune Net To (read-only
"select one track to tune" while several are selected). The paste and
solder mask sections follow. Lock is the header icon. While placing, Net
Information and the
geometry rows are left out. A value the selected tracks do not share reads
"Mixed".

## End caps {#end-caps}

A track, an arc (copper or drawing) and a board line end in one of three
caps (#2575), set by the Ends row of their Properties panel; each pick is
one undo step, and a locked track refuses it:

- **Round**: a half circle of the width past each end point. Every item
  ends Round unless set.
- **Square**: cut square, half the width past each end point.
- **Flat**: cut square at the end points.

While a tool is armed, the row is the cap the tool places with (#3332): the
Track, Interactive Routing and Quick Route tools (and the Graphics Line on
copper) share one, the Arc tool (and the Graphics Arc on copper) has its
own, and the Graphics Line has its own. Each starts Round, stays the
tool's for the session, and a pick mid-run applies from the next leg; Esc
in a pause puts the previous cap back. The router plans a leg's clearance
with round ends whatever the cap; the design rule check measures the
placed track's true shape. Differential Pair, Multi-Route and the
operand forms of the tools place Round.

A selection whose caps differ shows no cap chosen, and the illustration
note says "mixed ends". A drawn arc, circle, rectangle or text frame has no
Ends row and always draws Round.

One geometry, `signex_types::pcb_end_cap::stroke_pieces`, gives what every
reader draws: a Round stroke is its round pieces as before; any other cap
is a square-ended piece per straight part (the first moved back and the
last carried on by the reach) with a round dot at each inner bend of an
arc, so a bend stays filled.

- **Canvas**: a square-ended piece is a line cut at its points (the
  `STYLE_FLAT_ENDS` line bit, read by the GPU shader and the CPU path); the
  3D view cuts it square too.
- **Design rule check**: a Square or Flat track is a turned rectangle
  (`Shape::Rect`), an arc its pieces, a line drawn on copper or silkscreen
  its rectangle; clearances, the mask expansion and the pour fill measure
  that shape. Teardrops read the track's centre line whatever its cap.
- **Fabrication**: a square-ended piece is a filled rectangle of the item's
  net (a Gerber region, an ODB++ surface, an IPC-2581 contour); a bend dot
  and every Round stroke keep the round pen. The board outline keeps its
  router pen whatever the line's cap.
- **PDF**: a Square stroke prints with PDF's projecting cap, a Flat one with
  the butt cap, for that stroke alone; the board print also draws free arcs.

The router does not push a Square or Flat track; it routes around it as
copper of its true shape. A line's pick area and the 3D view's mask
openings stay round-ended. Saved in `snxpcb/1.15` (see
`docs/FORMAT_VERSIONS.md`).

## Interactive Routing

`place_board_route` (no default key; Place, the PCB Active Bar). A route is
drawn on the active copper layer like a Track run, but each leg keeps the
clearance the design rules ask from other nets' copper (#2389).

The routing tools and Via also run from operands on a named board, from
the command line (#2470): the start, the corners and the end are given as
points or pads, each one a click, and the whole route is one undo step. The
same rules below apply; the board's defaults take the place of the tool's
form, corner rule and mode. Operands and answer: `docs/CLI.md`, "Routing a
board".

- **Start.** The first click starts the route on the net of the copper under
  it (a pad or a track end). Anywhere else, on a pad of no net or over bare
  board, it starts a route of no net; the first leg that lands on copper of
  a net gives the route that net, its earlier legs included. A route of no
  net lands as tracks of no net, and the pad of no net it starts or ends on
  is no obstacle to it (Caner, 2026-12-16, #3848; was: such a click started
  nothing). Copper that does not reach the active layer
  (a surface pad on Top with an inner layer active) gives the route its net
  and a via there with the first leg, as for a Track run
  (`signex_engine::pcb::route::copper_under`). Quick Route starts the same
  way.
- **Ratsnest.** While a route or Track run of a net is drawn, that net's
  ratsnest line leaves from the route's end, not from the pad it started
  on, and points to the nearest pad of the net the start's copper does not
  reach; other nets keep their lines. When the route lands or is dropped
  the ratsnest is the board's again (Caner, 2026-11-21;
  `docs/architecture/pcb-ratsnest.md`, "While a route is drawn").
- **Ends.** A leg aimed at a pad of another net is refused; the status bar
  and Messages name the pad and both nets ("U1.1 is on net B, the route is
  on net A"). A route that ends on a pad of no net connects: when it lands
  the pad joins the route's net, locked as a connection made on the board,
  in the same undo step; the status bar says "U1.1 joined net A", and
  Update PCB lists the pad as keeping a net set on the board
  (`signex_engine::pcb::route::pad_end`, `join_pads`). A leg ending on a
  pad that does not reach its layer (a Top pad while routing on an inner
  layer) ends with a via there, checked like a layer change's via. Track
  runs end on such a pad with a via too. Where a via of the route's net
  already joins its layer to the pad there, the leg ends on that via and
  adds none; a via of another net, or one that stops short of the layer
  or of the pad, does not count (#4240). A route of a given net (`net=`,
  or the tool's form) started on copper of that net off the active layer
  (a pad or a track) starts with a via there, as one of no net does
  (#4240).
- **Rules.** The route reads the rules the Design Rule Check of this board
  reads (`DrcRules`, the same project layers and net classes, compiled once
  when the route starts): the clearance between each pair of items
  (`DrcRules::clearance_between`) and the width, the net class's track
  width, else `PcbSetup::trace_width`, held within the written rules'
  minimum and maximum width on the layer. The search for copper near a
  leg looks as far as the widest clearance any rule asks
  (`DrcRules::widest_clearance`), so a written rule between two object
  kinds (tracks and pads, say) is found as the check finds it.
- **Legs.** Each later click routes a leg from the route's end to the point
  with `signex_engine::pcb::route::route_leg`. The corner rule of #2372
  draws it when it is clear (Space and Shift+Space bend it); else the leg
  with the bend flipped; else an A* search on a lattice of the board's grid
  (coarser for a long leg) finds a way round in the corner mode's directions
  (90°: axis-aligned; 45°: axis and diagonal, each corner turning 45° at
  most; any angle: pulled taut) and joins the point with the rule's legs.
  With no way within the search budget the click adds nothing and the
  Messages panel says so. The route's own net is no obstacle, so a leg can
  run along a track of its net on its layer (one already on the board, or
  an earlier leg doubling back): the leg lays only the stretches that track
  does not cover, ending on its ends, never a second track over it. Only a
  track at least as wide as the leg covers it; the route keeps the board
  tracks it was trimmed against, and one gone or changed when the route
  ends refuses it rather than land a gap (#2492,
  `route/cover.rs`).
- **Preview.** The leg on the pointer is routed once per change of what it
  depends on (the pointer's grid point, a leg, the board revision, the
  corner rule, the mode, the layer), not per repaint, with a smaller search
  budget than a click (`PREVIEW_BUDGET`); a leg the preview gives up on
  still routes on the click. A leg with no way, or aimed at a pad it may
  not end on, is drawn straight to the pointer in the DRC error colour
  instead of vanishing, and the status bar says why. The route on the cursor is drawn at the full
  colour of its layer, never dimmed.
- **Conflict modes (#3497).** `cycle_route_mode` (`Shift+W` in both
  profiles) steps Ignore obstacles, Walk around (the default), Push and Stop
  at first obstacle, from Walk around to Push first; the routing page lists
  them in that order. Ignore obstacles lays the corner rule's legs as they
  are, through other nets' copper and their vias' clearance; the route lands
  (it is not checked for clearance when it lands, `RouteDraft::
  through_obstacles`) and the design rule check reports the crossings. Stop
  at first obstacle lays the rule's legs up to the last point on the search
  lattice that keeps the clearance and ends the leg there: the route goes on
  from that point, no end via and no pad joined. A start inside another
  net's clearance is refused as Blocked. The engine's modes:
  `signex_engine::pcb::route::{RouteMode, stop}`.
- **The Interactive Routing page (#3497, mockup row 223).** While
  Interactive Routing or Differential Pair Routing is armed, Properties
  shows the routing page in place of the Track form: the net and layer,
  Route as pair for one half of a pair (the diff-pair tool from the route's
  start point; the single route's legs not landed are dropped), the
  Preview's top and side views, the fields a route can override (Width,
  Gap, Via Diameter, Via Hole Size: the current route only, cleared when the
  route lands or is dropped or the tool changes, never saved; Width within
  the written width limits, Gap never under the pair's clearance), the Via
  Style (a board via type, applied to a layer-change via only where its
  span joins the two layers; a pad's end via keeps the rule size), the
  conflict mode and corner style, the Behaviour switches and the rules
  list. Automatically terminate routing ends and lands the route when a leg
  reaches a pad of its net (or a pad of no net it joins); it is on by
  default (the approved mockup) and a saved choice wins. The Phase B modes
  are greyed entries of the Conflict Resolution list, each with its reason.
  Display clearance boundaries draws each route track grown by
  the clearance its net keeps from every other net (the leg on the pointer
  only with Reduce clearance display area); Show length gauge writes the
  net's routed length with the route and the leg beside the pointer. The
  conflict mode, the switches and Hide are saved per user in `prefs.json`
  (`interactive_routing`); the corner is the board's own key (#3495).
- **Push and shove.** `cycle_route_mode` (`Shift+W`, #3497) steps to Push
  from walking around (the default). In push mode
  the rule's legs go straight to the point and other nets' tracks in the
  way move square to themselves just far enough, carrying the tracks
  joined at their ends (whose far ends stay), and what they crowd is pushed
  in turn, a few rounds deep (`pcb_geom::route::shove`). A track that ends
  on a pad or via, one with same-net copper joined other than at a shared
  end (a branch ending on its side, an overlap: moving it would break that
  link), one the leg crosses, a pad or via in the way, or a move that would
  break a clearance (the leg's via included) or enter a keepout is not
  pushed: the leg walks around instead.
  A track of no net is never pushed; the leg walks around it (Caner, 2026-11-25, #2515).
- **Options (#2719, step 1).** `route_options document=<board>` reads the
  options the router uses and sets any it is given: the conflict mode
  (`ignore_obstacles`, `walkaround`, `push_and_shove`, `stop_at_obstacle`),
  the corner mode (`90`, `45_start`,
  `45_end`, `any_angle`: the board's corner, the one Shift+Space steps on a
  board run, `45_end` until picked and saved once set, #3495), the
  track width and the via diameter and hole of the next leg; while a route
  is drawn it also names the route's net, class, layer and lengths. The
  command and the keys set one state, and a width set mid-route is the
  width the route goes on with. Answer: [CLI.md](CLI.md), "Routing
  options". The Properties panel's rows for these wait for their mockup row.
- **Vias.** Making another copper layer active mid-route puts a through via
  (the via size set in the tool's form or with `route_options`, else the
  board's, grown to the written rules' minimum diameter and
  drill for the net) at the route's end with the next leg; a via that would
  not keep the clearance is refused with the leg.
- **Keepouts.** A leg stays out of a keepout that forbids tracks, a via out
  of one that forbids vias or drilling, as the Design Rule Check reads them.
- **One step.** The legs and the pushed tracks stay off the board, drawn on
  the cursor, until the route ends: a click on its end, Esc, a right-click,
  arming another tool (on any board or window), a Move, paste or part on
  the cursor, or ending this one. It then lands as one undo step
  (`RouteDraft::commands`: the vias and tracks added, the pushed tracks
  replaced), checked against the board revision it was routed on. The
  next Esc or right-click ends the tool.
- **A board that changed under the route.** An undo, or an edit from
  another window or panel, moves the board past the revision the route
  was routed on. The route is then checked again before its next leg and
  before it lands (`signex_engine::pcb::route::draft_fits`): every track
  it pushed must still be on the board as it was, and its tracks, vias and
  pushed tracks must keep the clearance from the board as it is now. A
  route that still fits goes on against the new revision. One that does
  not adds no leg and does not land: the Messages panel says why, the
  route stays drawn (undo or redo back to place it) and the next Esc
  discards it. When the tool ends with such a route (another tool, a Move,
  paste or part), the route is discarded with a Messages line; it is never
  dropped silently.
- **Loop removal** (#3498, Caner 2026-12-04). When a route
  lands (any of the ends above, Esc and arming another tool included) and
  it joins two pads or vias of its net that an old run of copper already
  joins, the old run is taken off in the route's undo step: one undo puts
  it back and takes the route away. Messages says "<board>: Removed N
  segments of the old path · Undo", N counting the tracks, arcs and vias
  taken off. Interactive Routing, Quick Route, Differential Pair Routing
  and Multi-Route do it; Track never does. The routing page's Behaviour
  switches set it, read when the route lands: **Remove loops** (on by
  default), **Also with vias** (off: an old run through a via stays) and
  **Remove net antennas** (on: dead-ended stubs on the old run go with
  it); a saved choice wins. The operand forms read only their own
  operands, off unless given (`docs/CLI.md`). The engine
  (`signex_engine::pcb::route::loop_removal`, on `pcb_geom::net_graph`)
  keeps the old copper whenever anything is unclear:
  - Each end of the route must touch exactly one pad or via of its net,
    by the copper that pad or via has on the layer they share; a route
    ending on a track (closing a guard ring, say) or on two pads
    duplicates nothing.
  - The old run is a chain of tracks and arcs (and vias, with Also with
    vias) between those two, each touching only the one before and the one
    after; only its first and last may touch the route, and only inside
    the copper of their end pad or via, parting from it at 30° or more. A
    branch, a pad or a zone on the way, the route crossing it, or the
    route leaving the pad beside it at a shallow angle, keeps it.
  - Kept too: anything locked; anything on a zone of its net (a pour, a
    teardrop, a solid region) or over copper of no net or copper drawn on
    the board; a via into a plane layer; another net's copper, always.
    The pads and vias the route ends on are never taken off.
  - The route alone must join its two ends, and taking the old run off
    must leave every other item of the net in the island it was in: by
    the items' own contacts, and only if those show a split, with the
    net's pours joining by their fill (only those pours are filled). A
    net with any copper the geometry cannot read gets no removal. A pair
    or bus removes only if every member's old run qualifies.
  - The work stays near linear in the net's copper (an R-tree finds the
    touching items; the route's two ends are read before the whole net;
    copper of no net is laid out only near the old run), so it runs as
    the route lands.
  - It acts only when a route lands; nothing on the board changes when it
    is opened.
- **Gloss while routing** (#3498, Caner 2026-12-04). As a route lands its
  own tracks, and the other nets' tracks it pushed, have their free
  corners cut (as [Gloss](#gloss) does), each at an effort set on the
  routing page's Behaviour section: **Gloss route** (Weak by default) and
  **Gloss pushed tracks** (Off by default), each Off, Weak or Strong; a
  saved choice wins. Weak cuts only where the straight track keeps the
  corner rule (90°: an axis; 45°: an axis or a diagonal, exactly), the
  stricter of the rule the route started with and the one each merged
  track was laid with, and never makes a turn sharper than 90° on a track
  or copper arc ending where the joined track ends (an arc is read by the
  chord to its middle point, not its tangent there; a pad, free pad or via
  there joins on copper and is no bend; the route's own start or end in
  free space is a bend like any other); a pushed track's own rule is read
  from its run before the push: the loosest direction any track of that
  run took (an axis: 90°; an exact diagonal: 45°; else any angle), 90°
  when the run cannot be read (#3547). Strong cuts at any angle (the page
  warns that it ignores the corner rule). Interactive Routing and Quick
  Route gloss; Track never does; Differential Pair Routing not yet (its
  rows are greyed with the reason; Multi-Route has no routing page and
  does not gloss either), and a route of one net of a differential pair
  is not glossed either, even by Interactive Routing: neither its own
  tracks nor those it pushes, and both rows are greyed with the reason
  (#3547). The engine keeps the pair and length-group limits itself
  (`route::gloss_limits`), whoever asks.
  - The route drawn and extended stays unglossed: after each click, and
    when an effort is picked mid-route, a glossed copy is checked and
    drawn, kept with the board revision it was made on, dropped only by
    the next click, an effort picked or the end of the route, so the gloss
    drawn is the one that lands (#3547). When
    the route lands its gloss is made again and checked in full, and the
    glossed route lands in the route's undo step, with loop removal judged
    on it and the merged tracks and old runs taken off in one removal.
    When the board changed under a drawn gloss, the route lands unglossed
    and Messages says so; an effort picked after that change does not
    lift it, only the next click does. Messages says so only when a
    glossed copy was drawn or the effort is now Off: when the gloss cut
    nothing, the route lands as drawn and no line is written. Quick Route
    and the operand forms have no drawn copy: they are glossed as they
    land.
  - A gloss lands only when: the glossed route fits the rules as a leg
    must; every item of the route's net, the pushed nets and the nets of
    the pours near a moved track keeps its island, both ways (no item
    comes loose, no two islands join; pours joined by their fill made
    again, and no fill piece left touching nothing, judged piece by
    piece: a lone piece after must overlap only pieces that were lone
    before, of its net and layer, so a lone piece split in two passes:
    it is no new floating copper); no joined track
    touches copper of its net that neither merged track touched; each
    joined track keeps the board-edge clearance its own net and layer ask,
    as the design rule check measures it (the widest any rule sets when its
    layer cannot be read), from the outline and through cutouts (touching
    counts with no rule written); an unplated hole listing no copper layer
    blocks every layer, a footprint's or a free pad (a mounting hole
    placed on its own); and no pushed net, nor any pushed chain of it, ends
    shorter than before the route (a tuned net keeps its length; a length
    that cannot be read fails). Else the route lands unglossed. Solid
    regions and fills of another net are held only to the gap between the
    two nets, not to a rule per object kind, as a routed leg is.
  - Never moved: anything locked, the route's start and current end, the
    pads it joins, pads, free pads, vias and copper arc ends at a corner,
    tracks the route did not lay or push, and pushed tracks of a
    differential pair's net or a length group's member (to confirm,
    Caner). A draft with a leg laid through obstacles is not glossed (to
    confirm, Caner).
- **Not yet.** Arcs, blind and buried vias, board-edge clearance, routing
  several layers in one search, and a route kept when its board's tab
  closes mid-route.

### Router soak and bench

`signex-engine`'s `tests/routing/` measures the router against its quality
bar (#2482, #2483) on a synthetic board, the realistic corpus boards
(`signex-types/tests/corpus/pcb/real/`) and the routing corpus
(`testdata/routing-corpus/*.snxpcb`, net classes from the `.snxprj` beside
each board). The routing corpus (#2481) is 50 third-party boards under
their own licences, listed in `testdata/routing-corpus/MANIFEST.tsv` and
checked by `scripts/check_routing_corpus.sh`; its README says what the
licences allow. The boards are stored in Git LFS: in a clone without the
LFS objects each board is a pointer file, and the tests skip it with a
message (`git lfs pull` fetches them). With
`SIGNEX_REQUIRE_ROUTING_CORPUS=1` the load check and the long runs fail on
a pointer or an empty corpus instead.

- **Soak.** A seeded driver applies random actions through `BoardEngine`:
  routes and shoves (one or two legs from a ratsnest line or a pad, landed
  as one step as the tool lands them), track and footprint moves, track
  drags (the tracks joined to its ends stretched after it, as a drop builds
  them), vias placed on a track end (as the Via tool places them) and vias
  moved with their tracks, deletes, undo and redo (#2967). After every action: nothing panicked, the engine's history
  matches the steps taken, undo and redo give back the board exactly as it
  was, ids are unique, tracks are finite, on copper and on known nets, no
  zero-length track appeared, a refused route changed nothing, and a
  just-routed draft fits the board it was routed on. The board states the
  history is compared against are digests of the board's JSON, so 100 steps
  of history on a large corpus board hold no copies of it. Every so often,
  two costlier checks: the DRC delta of a route (as in the bench below; by
  default every 25th route of the long soak) and the file round trip (by
  default every 1 000 actions and after the last; per PR after the last):
  the board written as `.snxpcb` and read back keeps every track and via and
  writes the same file again. A board that does not round-trip as loaded is
  reported and not round-trip checked. A failure prints its
  seed, action index and the command that replays it. A routed track laid
  over a same-net track already there and at least as wide (same layer, on
  one line, sharing a
  stretch) fails the soak (#2492). Connectivity (#2967): every net the
  action did not touch keeps exactly its ratsnest lines, and a landed route
  never leaves its own net with more open links. An edit only changes its
  own nets' links, so this tells an edit's effect from a defect. Two kinds of
  action are left out: a footprint move, undo and redo may change any net,
  and a net with a zone may change after any edit, since a pour's fill is cut
  back from other nets' copper. A route's own net is also left out when the
  route pushed a track of that net. Shorts (#2967): a route's new track or via
  that overlaps copper of another net on a shared layer fails the soak when
  the design rule check reports that short; the overlap test only decides
  whether to run the check. Not checked yet: dangling track ends, which the
  soak's own stubs make on purpose. The soak also times every action that
  changed the board and records the rounds of every shove; the stress report
  below has the numbers.
- **Bench.** One-leg routes, half of them shoves: the rounds each shove
  took (`pcb_geom::route::shove_run`). A shove converged when it settled
  within 8 rounds: it cleared the way, or found a push that cannot be made
  (a pad in the way, a crossing track), after which the router walks
  around. One that ran out of rounds did not; the report also counts the
  shoves that cleared the way. Then the time from click to
  landed step, and the DRC delta: every design rule check finding a route
  adds, other than an unrouted link, names the route's own tracks or vias.
- **Runs.** `cargo test -p signex-engine --test routing` runs a short soak
  and bench with every test run (DRC delta and convergence asserted) on the
  fixed boards only: routing a corpus board in the debug test profile takes
  too long for per-PR CI. Per PR the routing corpus is checked by loading
  alone (`tests/routing/corpus_check.rs`): every board parses, names only
  layers this build knows (copper items on copper), and no track end lands
  on another net's pad once the pads are placed. The `routing-soak`
  workflow runs weekly and on demand (`workflow_dispatch`, with seed,
  length and board inputs), never on a PR, and is not a required check. In
  release it runs the ignored `soak_long` (10 000 actions on every board,
  the boards side by side, one per core) and then, alone on the runner,
  `bench_thresholds` (shoves converged within 8 rounds on 95% of actions;
  median latency at most 16 ms and p95 at most 33 ms on the median board by
  copper count). Every board fails or passes on its own and gets a report
  line; the lines go to the run summary and the uploaded artifact
  `routing-report-<run number>` (format: `docs/PERFORMANCE.md`, "Router
  soak and bench"). Latency is asserted only where
  `SIGNEX_ROUTING_ASSERT_LATENCY=1`, which only the scheduled job sets;
  elsewhere it is measured and reported. A failed scheduled run opens or
  comments on the issue "Scheduled routing soak is failing".
  `SIGNEX_SOAK_SEED`, `SIGNEX_SOAK_ACTIONS` and `SIGNEX_SOAK_BOARD` pick the
  seed, the length and one board (looked up in the whole corpus, also by
  the short runs); the rest are listed in `docs/PERFORMANCE.md`.
  `routing-soak` checks out the LFS objects and sets
  `SIGNEX_REQUIRE_ROUTING_CORPUS=1`, so a board left as a pointer fails the
  long runs too. `test · workspace` fetches
  them from a `.git/lfs` cache keyed on the boards' object ids, and sets
  `SIGNEX_REQUIRE_ROUTING_CORPUS=1`, on pushes and on a PR
  that changes the corpus, `signex-types`, `pcb-geom` or the routing tests.

## Differential Pair Routing and Multi-Route

`place_board_diff_pair` and `place_board_multi_route` (no default key;
Place, the PCB Active Bar's Route group). Several nets run side by side on
the active copper layer as one route (#2389).

- **Which nets.** Differential Pair Routing takes the pair of the net under
  the first click (`signex_engine::pcb::route::diff_pair_of`): the net
  named with the other ending of `_P`/`_N`, `_p`/`_n` or `+`/`-`, else,
  when the net's class sets a differential-pair gap and holds exactly two
  of the board's nets, the other one (the first by name is the positive).
  Multi-Route takes the nets of the selected tracks, pads and vias, two or
  more. A net in no pair, no selection or a net with no copper on any
  layer starts nothing, and the Messages panel says why.
- **Start.** Each net starts at its own copper nearest the first click (a
  pad centre, a track end or a via); the route's centre line starts in the
  middle of those points. A net with no copper on the active layer starts
  from its copper on the topmost layer that has some, with a via there
  (maintainer 2026-11-18); the vias land with the tracks.
- **Width and gap.** The width is the first net's route width (as
  Interactive Routing's). A pair takes its class's differential-pair width
  and gap where they are set; the gap between neighbours is never under the
  clearance the rules ask between any two of the nets, which is also a
  bus's gap. The pitch carries 4 nm more, so corners rounded to whole nm
  never bring two members under that clearance.
- **Legs.** Each later click routes the centre line to the point around
  other nets' copper (`route_bus_leg`): the search sees the whole bus as one
  wide track, half a pitch wider on each side so a right-angle bend's outer
  corner fits, and the route's own nets are no obstacle to it
  (`RouteWorld::with_kin`). Every member then follows the centre line at
  its offset (`pcb_geom::route::parallel_paths`, corners mitred), the
  member whose start lies leftmost of the first leg on the left, joined
  straight from its start. A member lays only the stretches a track of its
  net on its layer does not already cover, as a single route's leg does
  (#2492). The member tracks are checked one by one against
  the board, their gaps to each other included (`draft_fits`); a leg that
  breaks a clearance, or a corner too sharp to follow side by side, adds
  nothing and Messages says why.
- **One step.** As for Interactive Routing: nothing lands until the route
  ends, then all members' tracks land as one undo step, checked against
  the board revision. The tracks stay on the layer the route started on; a
  via mid-route, push and shove, and joining the far ends to pads are not
  done yet.

## Quick Route

`place_board_quick_route` (no default key; Place, the Route group). The
first click starts on the net of the copper under it, at Interactive
Routing's width; the second click routes straight to the point, bent only
by the corner rule, and lands at once as one undo step. Other nets are not
avoided: the Design Rule Check reports what the track crosses. A copper
layer change between the clicks adds a via, as for a Track run.

## Length tuning

The track panel's **Tune Net To** field (#2389). Enter a length with one
track selected: the track becomes an accordion of square bumps in its
middle that brings its net's routed length to the target
(`signex_engine::pcb::route::tune_length`), one undo step. The bumps are
the fewest no taller than four pitches, a pitch being twice the track width
plus the board clearance, and never lower than half a pitch (a lower bump
would lay its copper over itself and add no real length); they go left of
the track when that side keeps the clearance from other nets, else right.
The panel's net length readout shows the result after Enter; a live
length readout while routing is not done yet. A net already as long, a
shortfall smaller than one lowest bump adds, a track too short for the
bumps, or no side clear is refused and the Messages panel says why.

The PCB Active Bar's **Tune** group runs the same accordion on nets:

- **Length Tuning** (`tune_net_length`) lengthens the nets of the selected
  tracks to the longest of them (`tune_nets`), each on its longest straight
  track that takes the bumps with a clear side, each tuned on the board as
  the ones before it left it. A net already at the length, or short by
  less than one bump adds, is left.
- **Differential Pair Length Tuning** (`tune_diff_pair`) lengthens the
  shorter net of the selected track's pair to the longer one's routed
  length (`tune_pair`).

Each is one undo step, and Messages says what was tuned or why nothing
was. An agent or the CLI names the board (`document`), the net (`net`) or
its tracks by uuid (`ids`; every one must be on a net, and for a pair all
of them of that pair), and for Length Tuning the target in mm (`value`).
With neither `net` nor `ids` the selection is used, on the board in view
only. The answer lists each tuned net and its length, and in `skipped`
each net left as it was with the reason; `long_enough` marks one that has
the target length already.
Coupled (both nets at once) pair meanders are not done yet.

What a set of nets must reach is a length-matching group
([PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md)): a target with its
tolerance, a skew (how far apart its longest and shortest member may be),
or both (#4365). A skew-only group gives tuning no target: lengthen its
shortest members toward the longest, as Length Tuning does.

### A differential pair in Properties

Selecting a track of a differential pair (the pair the router finds:
`_P` / `_N` or `+` / `-` names, or a net class with a pair gap that holds
two nets) adds three read-only rows under Net in the Track panel (#2585,
mockup row 95): **Pair** (what the two names share, `USB` for `USB_P` /
`USB_N`), **Paired Net** (the other net; both when tracks of both nets are
selected) and **Pair Gap** (the copper gap, edge to edge, to the coupled
track: the nearest parallel track of the other net on the same layer that
overlaps it along its length; empty when one track has none or the gaps
differ). **Width** typed on a pair's tracks reaches the coupled tracks too,
as one undo step. An agent or the CLI runs the same with
`set_diff_pair_width document=<board> [net=<name> | ids=<uuids>]
width=<mm>`: with `net`, every track of both nets of the pair; with `ids`,
the tracks named, all of one pair, and their coupled tracks. `net` and `ids`
together are refused. With neither, the tracks selected on that board are
used. Editing the gap itself moves routed copper and is not done; the router
keeps the class's pair gap on new routes.

## Fill and Solid Region

`place_board_fill` (`P F`) and `place_board_region` (`P R`). Both add solid
copper on the active copper layer, stored as a zone (`fill_type = "solid"`)
on the net set in Properties (Tab), else the net of the copper under its
first corner on copper, or no net. Started on a non-copper layer, the tool
makes copper active first, as Track does (#3981); a non-copper layer chosen
while it runs is refused.

- **Fill:** the first click is one corner, the second the opposite corner of
  the rectangle.
- **Solid Region:** each click adds a corner. A click on the first corner
  (or within half a grid step of it), a double-click, or a right-click once
  there are three, closes it; Esc drops it. Polygon Pour and Keepout close
  the same way.
- A shape whose corners are on one line has no area (checked in integer nm)
  and is not added; the Messages panel says so.
- **Without a window** (#2470): Fill, Solid Region, Polygon Pour, Keepout
  and Pour Cutout take the board (`document`), the `layer`, the outline
  (`start` and `end` for a Fill, `corners` for the others, from the board
  origin with Y up) and, for copper, the `net`. The click and the operand
  form build the zone in one place (`signex_engine::pcb::area`); the
  operand form reads no Properties form. One undo step each, answered with
  the area as JSON: [CLI.md](CLI.md), "Board areas".

## Keepout

`place_board_keepout` (`P K` in the default profile, `K` in Classic, on a
board). Drawn like a Solid Region, on the
active layer when it is a copper layer or a keep-out layer (Top or Bottom
Keep-Out Layer); on any other layer the tool says so and draws nothing.

It is stored as a zone with `fill_type = "keepout"` and no net, on the layer
it was drawn on, and drawn as a rule area. It keeps copper off one copper
layer: the layer itself for a copper layer, the side's outer copper for a
keep-out layer (`zone_keepout::keepout_copper`). By default it keeps all
copper out (tracks, vias, pads, pours). Its Keeps Out boxes in Properties,
or `forbids` on `place_board_keepout`, narrow it to some kinds (#4355):
tracks (`routing`), vias, all copper (`copper`), pours, SMD pads, through-hole
pads, drilling and component bodies; a keepout must keep at least one kind
out. The set is stored as `keepout_forbids` only when it is not all copper,
and needs `snxpcb/1.28` ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)). The
design rule check reads it through `Zone::as_keepout` as it reads a
board-sketch keepout with the same set, so a violation names the keepout
zone's id; the router and stitching honour the same set, and the zone cuts a
pour only when it forbids pours or copper.

A placed footprint may own keepouts (#4355, from an import; a library
footprint holds none yet). They move, turn and flip with the part, keep out
what their set names, including the part's own pads, and stay with the part
through an update from the library. The canvas draws them as board keepouts
are drawn, where the part puts them (the View Options Keepouts row hides
them too); a click inside one picks its part, while a box select still takes
the part by its body; and the part's Properties lists each one, read only,
with its layers and what it keeps out (#4357). A layer stack edit renames
their copper with the part's pads, and refuses to remove a copper layer one
of them is on, naming the part ([PCB_LAYER_STACK.md](PCB_LAYER_STACK.md)).

With several keepouts selected, each Keeps Out box shows its own kind:
ticked when every one keeps it out, cleared when none or only some do (a
click then sets it on all). While every one keeps all copper out, the
tracks, vias, pours and both pad boxes show ticked and take no click.

## Room

`place_board_room` (#2457), the row after Keepout; no key in the shipped
profiles. The first click is a corner, the room follows the pointer, and the
second click places it as one undo step, named `Room N` in the next palette
colour. Two corners on one line place nothing. The tool then ends and the new
room is selected, so Properties shows it. Esc drops the first corner, then
ends the tool. Rooms: [PCB_ROOMS.md](PCB_ROOMS.md).

## Polygon Pour

`place_board_polygon_pour` (`P G`, #2216). Drawn like a Solid Region, on the
active copper layer, on the net set in Properties (Tab), else the net of the
copper under its first corner on copper, or no net; a pour placed with no
net says so in the status bar and Messages. A pour with no fill (on no
copper layer, an outline or clearance the geometry cannot hold) says why in
Messages when placed and in the Copper card of its Properties
(`pcb_geom::Unfilled`; a shelved pour is not one of these, an unfilled one
is). Started on a
non-copper layer, the tool makes copper active first, as Track does (#3981);
a non-copper layer chosen while it runs is refused. It is
stored as a zone with `fill_type = "pour"` and `clearance = 0`, which follows
the board's clearance (`Zone::pour_clearance_mm`: the zone's own clearance
when above 0, else `PcbSetup::clearance`, else 0.2 mm).

A pour's outline only bounds its copper. The copper, its fill, is computed by
`pcb_geom::zone_fills`, in integer nm:

- the outline less the pour's own holes, its convex corners shaped by its
  Corners (#2578, below);
- less every pad (free pads #2373 included), track, free copper arc and via
  on the pour's layer whose net is not the pour's, at its size on that layer
  (#2401), grown by the clearance (copper of no net counts as another net,
  and a pour of no net clears all copper);
- less every solid copper zone (Fill, Solid Region) of another net on the
  layer, grown by the clearance;
- less every keepout zone on the layer and every board-sketch keepout that
  forbids copper or pours on it, grown by the clearance (#4419, Caner's
  decision of 2026-12-30: pours keep their clearance from keepouts; a hole
  in a keepout is filled, the same clearance short of its edge). A
  board-sketch keepout that forbids neither copper nor pours keeps nothing
  out; one drawn crossing itself keeps out all it encloses, both lobes of a
  figure-eight;
- less the fills of the other nets' pours on the layer that filled before it,
  grown by its clearance (pour-to-pour clearance);
- less every pocket (a cutout that is not through the board, the board
  sketch's and the placed parts') that cuts into the layer, grown by the
  clearance (#3206, `pcb_geom::pocket_copper`). A pocket is cut from its face
  to `PcbCutout::pocket_cut_depth`, and cuts into a copper layer when its
  floor lies below the layer's face-side surface; the depths are the stored
  layer stack's, or the derived stack's when none is stored (overlay and
  paste rows take no room). A copper or dielectric row with no thickness, or
  a copper row naming no copper layer, leaves the pocket unplaced: it is cut
  from every layer and Messages names it once per board. A pour on a layer
  the stack does not list is cut too. A pocket no output cuts (no depth, or
  one not inside the board) takes no copper. Via stitching keeps out of every
  cutout and pocket, since a via passes through the pocket floor;
- less the drill of every unplated hole, grown by the clearance, on every
  copper layer and for every net, the pour's own included (#4416): every
  unplated pad, whatever copper layers it lists, and every unplated
  mounting hole of the board sketch (a circle with Mounting hole ticked).
  A pad's drill, or its slot, is cut as the drill file cuts it, so a drill
  wider than its pad is cleared by the drill. The copper an unplated pad
  lists is cleared on those layers as other copper is, as before; a plated
  sketch hole is unchanged;
- less the drill of a plated pad, grown by the clearance, on each layer
  where the pad has no land, for every net, the pour's own included
  (#4518): a pad of no size there, or one whose ring Remove Unused Pad
  Shapes took off there. The pour neither joins nor relieves the pad on
  that layer; where the pad has a land nothing changes;
- inside the board outline less its through cutouts, when the board has an
  outline. With a board outline clearance for the pour's net (the `on edge
  require clearance` rule, #4299), the fill keeps that gap inside the
  outline, and keeps each through cutout clear by the larger of that gap and
  the pour's clearance, so a fresh fill never breaks the rule. Any rule
  above 0 does this, so even a tiny edge rule pulls the copper back from a
  cutout by the full pour clearance. The area is
  cut before the thin parts and islands go, so a sliver the gap leaves is
  removed with them, and spokes and hatch strokes stop at the gap. With no
  such rule the fill reaches the outline and the cutouts, as before. The
  fill reads the gap from its caller (`pcb_geom::EdgeGaps`), built from the
  rules a check of the board applies (`DrcRules::pour_edge_gaps`) by the
  canvas, Repour, the design rule check, the fabrication outputs, the board
  PDF, Compare with board and `signex-batch outjob`, and (#4382) by the 3D
  view, the glTF export, Via Stitching and route gloss's island check,
  which reads the pours as the board fills them: pour copper the gap
  takes away no longer makes it refuse a gloss the filled board allows.
  Loop removal's island check passes the gaps too,
  for consistency; the old run it takes off touches only itself and its
  two ends, so taking it off never splits copper and the gaps change no
  outcome there. The STEP file holds no copper. On a whole panel each
  copy's pour keeps the gap from its own copy's outline, not the panel
  frame (`pcb_geom::panel::panel_edge_gaps`). With no edge rule the panel
  is as before: a copy's pour drawn past the board outline fills up to the
  panel frame (#4382). A rule changed with no edit to the board
  shows on the canvas at the next edit or Repour; the check fills again with
  the new rule at once;
- with every part narrower than the zone's `min_thickness` removed, when it
  is set;
- with every neck narrower than the zone's `neck_width` (mm) cut away, when
  it is above 0 (#4371): the same opening as `min_thickness`, the pieces
  shrunk by half the width and grown back, so copper wider than the width
  keeps its shape up to the rounding of its convex corners. A pour with both
  set opens by the wider of them. The order is: necks cut, thermal spokes
  joined, islands removed, dead copper removed. A piece a neck cut leaves
  small is removed by `min_island_area`. That area is measured on each
  piece as it was before the spokes joined it (#4558): a spoke never makes
  an island big enough to stay, and a small island a spoke cross joins to a
  larger piece is removed with the spoke into it, the larger piece keeping
  its own spokes. Dead copper is read after the spokes join, so an island
  whose only contact with its net is a spoke stays;
- hatched, when its Fill Mode is Hatched (#2579, below);
- with every island (separate piece) smaller than `min_island_area` (mm²)
  removed, when it is above 0; and, with `remove_dead_islands`, every island
  that touches no pad, free pad, track, free copper arc, via or solid copper
  zone of the pour's net removed (a
  pour of no net keeps them). The fill counts the islands it removed. An
  island is measured by the area inside its outline, its holes not subtracted
  (#4322), so an island with clearance cut-outs counts its full area, and a
  piece of a hatched pour counts its whole mesh outline.

Pours fill in priority order (#2216): a higher `priority` first, equal
priorities in board order. A pour of the same net may overlap an earlier one;
one of another net keeps its clearance from it. So of two overlapping pours
of different nets, the higher priority keeps the overlap.

Copper of the pour's own net is filled over. A pad of the pour's net joins it
solidly while the pour's Thermal Relief is off, and through spokes while it is
on (see "Thermal relief" below). Not modelled yet: copper text and footprint
copper graphics are not cleared.

#### Corners and hatched fill

**Corners** (#2578, `Zone::corners`, `Zone::corner_size`): Sharp, Rounded
or Chamfer, with a Corner Size in mm. A Rounded corner is an arc of that
radius tangent to both edges, drawn with the offset's 64 points per turn,
each on the true circle; a Chamfer cuts the corner back by the size along
each edge. A corner takes at most half of each of its edges, so two corners
never cross; a Rounded corner that would need more gets the radius that
fits. Only the convex corners of the outline are shaped: a concave corner,
the pour's own holes and every cut-out around other copper keep the shape
the outline and the clearance give them, so the fill never reaches past the
drawn outline nor nearer other copper than the clearance (open question
for the maintainer; this is the conservative default). Sharp, or a size of
0, fills the outline as drawn. A footprint sketch pour bakes its outline
with the same rule (#2598, `pcb_geom::shaped_outline_mm`;
`docs/FOOTPRINT_SKETCH.md`, "Role sub-forms").

**Fill Mode** (#2579, `Zone::fill_mode`): Solid or Hatched; there is no
None, since the outline-only state is Shelve. A hatched fill is the solid
fill (after the minimum width) cut to a square grid of lines `hatch_width`
wide with `hatch_gap` between them, aligned to the board origin so moved
pours keep the grid, joined by a border of the same width inside every edge
of the fill, around the clearance cut-outs too. A width or gap of 0 uses
the default, 0.25 mm and 0.5 mm. Islands are dropped after the hatch, so a
hatch fragment that touches nothing of the pour's net is dead copper like
any other. A hatch of more than 2000 lines across, or a width or gap the
geometry cannot hold, is not drawn: the pour is listed as not filled
(`Unfilled::Hatch`) and Properties says why.

Every reader of the fill (the canvas, Gerber and the fabrication outputs,
the PDF, the 3D view, the ratsnest, via stitching, the Copper card and the
design rule check) takes the copper from `pcb_geom::zone_fills`, so each
shows the same corners and hatch. The design rule check measures the fill
against other nets' copper and other pours at the pour's clearance (#3616,
`docs/architecture/pcb-drc.md`, "Zones").

The keys (`corners`, `corner_size`, `fill_mode`, `hatch_width`,
`hatch_gap`) are written only when they differ from Sharp, 0, Solid, 0 and
0. A board with a pour whose corners are not Sharp or whose fill is Hatched
writes `snxpcb/1.12`, so a build that knows only 1.11 opens it read-only
instead of filling the pour solid with sharp corners. An unknown corner or
fill token is a load error, as an unknown pad shape is.

`set_pour_corners document=.. ids=.. corners=sharp|rounded|chamfer
[corner_size=<mm>]` and `set_pour_fill document=.. ids=.. fill=solid|hatched
[width=<mm>] [gap=<mm>]` set them for an agent or the CLI on the board
`document` names: one undo step each, refused for an id that is no pour of
the board, an unknown token or a negative length. Each answers with the
pours as `repour_all` reports them (`zone`, `filled`, `pieces`, `area_mm2`,
...) plus `corners`, `corner_size`, `fill`, `hatch_width` and `hatch_gap`.

#### Thermal relief

A pour with `thermal_relief` on (#2580) keeps every pad of its net on its
layer clear by an air gap (unless the pad's connect style says otherwise,
below) and bridges the gap with spokes
(`pcb_geom` `zone_fill::relief`):

- the air gap is the pad's copper on that layer grown by the gap, a
  rectangle's corners kept square as the pour's clearance keeps them
  (#4578; a rounded rectangle's corners stay round, the pad's radius plus
  the gap); a through-hole pad gets one on every layer the pour is on
  where it has a land (#4518), a non-plated hole none;
- each spoke runs from the pad's centre across the gap and one spoke width
  into the fill, along the pad's own axes (the footprint's and the pad's turn
  composed): four spokes at 0°, 90°, 180° and 270°, two at 0° and 180°, one
  at 0°, three 120° apart;
- the spokes are cut to the copper the pour may hold, so they keep every
  clearance to other nets, keepouts, cutouts and the board outline; they are
  added after `min_thickness` removes the thin parts, so a spoke narrower than
  it stays, and after a hatch, so a spoke stays solid; a spoke that meets no
  fill is left out;
- the gap and width are the pour's `thermal_gap` and `thermal_width`; a pour
  switched on with neither stored (0) uses 0.508 mm and 0.254 mm
  (`PCB_THERMAL_GAP_MM`, `PCB_THERMAL_BRIDGE_MM`), and so does the switch in
  the panel, which writes them.

A pad may set its own air gap, spoke width and spoke count (#2593,
`Pad::thermal`, each Manual or Rule): its own value wins over the pour's, a
Rule value follows the pour, and a pad on the Rule gets four spokes. A gap or
width is a length above 0 mm, a count 1 to 4; anything else is refused on edit,
on save and on load. The values come from the footprint (the pad Properties'
Thermal relief rows in the footprint editor, saved as the `thermal_air_gap`,
`thermal_spoke_width` and `thermal_spokes` pad columns of the `.snxfpt`, which
write `snxfpt/1.4`), are carried to the board pad when the footprint is
placed, and are saved in the board's optional `thermal` pad cell,
`<gap nm>;<width nm>;<spokes>` with a Rule part left empty. A free pad takes
no values yet: its own values are refused on save. Vias of the pour's net
stay joined solidly.

A board pad also has a connect style (#4559, `PadThermal::connect`) that says
how it joins a pour of its net:

- Inherit, the default: the pour's `thermal_relief` switch decides;
- Relief: an air gap and spokes, even when the pour's switch is off, with the
  gap, width and spoke count resolved as above;
- Direct: joined solidly, no gap and no spokes, even when the switch is on.

The style is saved as a 4th part of the `thermal` cell, `relief` or `direct`,
and a board with one writes `snxpcb/1.31`; an Inherit pad writes no 4th part.
It is set on board pads only. A footprint pad always inherits, and a footprint
save refuses a pad that does not (a decision on footprint pads is pending,
#4560).

`set_pour_thermal_relief document= ids= [on=] [spoke_width=] [air_gap=]` sets
the pours' switch, width and gap in one undo step;
`set_pad_thermal_relief document= ids= [air_gap=rule|mm]
[spoke_width=rule|mm] [spokes=rule|n]` sets footprint pads' own values in one
undo step (`docs/CLI.md`, "Thermal relief").

A shelved pour (`Zone::shelved`, #2523) keeps its outline and every setting
but holds no copper: `pcb_geom::zone_fills` gives it no fill, so it clears no
other pour, and the canvas, the fabrication and PDF outputs, the ratsnest
and via stitching read no copper for it, since each takes a pour's copper
from the fills; the design rule check checks no copper for it either. The
canvas draws a shelved pour's outline dashed. The flag is the zone key
`shelved = true`, written only when on, so a board with no shelved pour
saves as before. A board with one writes `snxpcb/1.9` (#2738, DECISIONS
2026-11-23), so a build that does not know the key opens it read-only
instead of flooding the pour. Fabrication Outputs does not count a shelved
pour as a zone left unfilled.

An unfilled pour (`Zone::unfilled`, #2506, DECISIONS 2026-11-25) also keeps
its outline and settings and holds no copper, until the next Repour.
`pcb_geom::zone_fills` gives it no fill, so it clears no other pour and the
canvas, fabrication and PDF outputs, ratsnest and stitching see no copper
for it, as for a shelved pour. Unlike a shelved pour it counts as not
filled: `ZoneFills::unfilled` lists it as `Unfilled::UntilRepour`, the
Copper card says "not filled: it was unfilled; Repour fills it again", the
Polygon Manager shows it Not filled, and Fabrication Outputs counts it as a
zone left unfilled even when the other pours' fills are supplied. The
canvas keeps its outline solid. `unfill_selected` (Unfill Selected: Tools,
the Copper Areas group of the Active Bar, a pour's right-click, the
palette; no default key) and the Copper card's Unfill set it on the
selected pours, one undo step (`ZoneEdit::Unfilled`); on a shelved pour it
changes nothing. The flag is the zone key `unfilled = true`, written only
when on; a board with one writes `snxpcb/1.11`, so a build that knows only
1.10 opens it read-only.

### Picking and editing a pour

A placed pour is picked inside its outline (`PickKind::Polygons`, the
Polygons chip of the selection filter) and opens the area panel (#2523): its
illustration, Net Information, then Net, Layer and the Pour section: Fill
Mode (Solid or Hatched, #2579; with Hatch Width and Hatch Gap in mm while
the pours are hatched, showing the default for a stored 0), Clearance,
Minimum Width, Thermal Relief (the switch over Spoke / Gap in mm, live,
#2580; the illustration draws the gap and spokes while on), Corners (Sharp, Rounded or
Chamfer, #2578) and Corner Size in mm (greyed at 0 while Sharp), Priority (a
whole number from 0), Remove Islands (below an area in mm²), Remove Necks
(below a width in mm, #4371), Remove Dead Copper, and the Copper card. Each edit is one undo step; on a board that
cannot be edited the Fill Mode and Corners segments send nothing. The same
rows set the values the Polygon Pour tool places with while it is armed.
`min_island_area`, `neck_width` and `remove_dead_islands` are written to the
file only when set; a pour with a `neck_width` makes the board `snxpcb/1.25`. Fill Mode's None is the outline-only state, Shelve (#3380): it
is on while the pours are shelved (Solid and Hatched are then off),
picking it shelves them, and picking Solid or Hatched on shelved pours
unshelves them and sets the mode in one undo step. None is not a stored
fill mode, so the board file has no None token; it is greyed for the
pour the tool is about to place. The illustration still draws a sharp,
solid corner.

The Copper card shows the copper the fill holds (area and pieces, read from
the fills the app holds), or "shelved · no copper". Its buttons:

- **Repour** fills the board again and reports the pours the panel shows,
  as Repour Selected does; greyed while the pour is shelved. The fill runs
  as the board job (#3971), so the report is said in Messages when the job
  lands; while it runs the status bar says the pours are updating.
- **Unfill** (#2506) sets `unfilled` on the selected pours, one undo step;
  greyed while the pour is shelved, once it is unfilled and on a board that
  cannot be edited.
- **Shelve** / **Unshelve** sets `shelved` on the selected pours, one undo
  step (`ZoneEdit::Shelved`). The fields stay editable while shelved.
- **⋯** opens Repour all, Shelve all and Unshelve all, which act on every
  pour of the board; Shelve all and Unshelve all are one undo step each
  (`pour_edit::shelve_all_pours`). A pick closes the menu.

Every button acts on the board the panel shows, which need not be the tab
in view: the message carries that board.

A fill, region or keepout has no Copper card. The area lock is not a row:
the panel header shows it greyed, with the reason as its tooltip.

### Pour Cutout and Slice Pour

Both work on the active copper layer and are one undo step each.

- **Pour Cutout** (`place_board_pour_cutout`) is drawn like a Solid Region.
  Closed, it places a pour cutout (#2871, DECISIONS 2026-11-24): a region
  of its own on the layer (`draw::new_pour_cutout`, a zone with the
  `pour_cutout` fill type and no net, `signex_types::zone_cutout`). It
  edits no pour. Every polygon pour on the layer leaves the region empty
  when it fills (`pcb_geom` zone fill obstacles), exactly as drawn, with no
  clearance round it. It is placed whether or not it overlaps a pour.
  The region is picked by a click inside it, over the pour under it, and
  shows in the selection filter as a Region. It moves by dragging or Move,
  is deleted like any object, and its layer is set in Properties, each one
  undo step; the pour's fill follows. Its Properties panel shows the layer,
  its vertices and its area; the board has no area vertex editing yet, so
  its corners are changed by drawing it again. It holds no copper, so DRC, the copper list,
  Gerber, PDF and the 3D view read only the pours' fills around it. In the
  board file it is an entry of `[[pour_cutouts]]` (below).
- **Slice Pour** (`place_board_slice_pour`) takes two clicks; every pour the
  segment between them meets is cut in two along the line through them
  (`signex_engine::pcb::pour_edit::slice_pours`, geometry in
  `pcb_geom::slice_area`). The largest piece keeps the pour (its uuid and
  settings); every other piece becomes a new pour with the same settings.
  When nothing is cut, Messages says so and the board is unchanged.
  `slice_board_pours` makes the same cut on a named board and layer
  ([The click tools as commands](#click-tool-commands)).

#### Pour cutouts in the board file

A `.snxpcb` keeps its pour cutouts in a `[[pour_cutouts]]` array of zone
tables, after `[[zones]]` (`format::pour_cutouts`). Each entry is read as a
cutout whatever its `fill_type` says, and the cutouts are loaded after the
zones. The array is written only when the board has a cutout, so a board
without one saves byte for byte as before. A build that does not know the
array keeps it as an unknown key and writes it back, and never reads a
cutout as copper.

### Repour

`repour_selected` and `repour_all` (Tools, the Copper Areas group of the
Active Bar, the palette) fill the board in view again at once and say in
Messages how many pours, pieces of copper and removed islands they came to;
Repour Selected reports the selected pours. Fills depend on each other, so
the whole board is filled either way. Nothing in the document changes, so
there is no undo step, unless a pour it acts on is unfilled (#2506): Repour
first clears `unfilled` on those pours as one undo step
(`pour_edit::refill_pours`), which marks the board changed; Repour All does
so for every unfilled pour, from an agent or the CLI too, so `repour_all`
is an edit (the CLI's `edit` capability, and the agent journal records
it) and runs as its own command, not in an edit list. `repour_all
document=<board>` answers an agent or the CLI with each pour's `zone`,
`net`, `net_name`, `layer`, `priority`, `shelved`, `unfilled`, `filled`,
`pieces`, `area_mm2` and `islands_removed`; a shelved pour is not filled.
The area panel's Copper card has the same Repour, and Repour all in its ⋯
menu.

A round part of a grown obstacle is cut as a polygon whose chords lie on or
outside the true arc, so the fill never comes closer than the clearance. The
pieces are separate areas of copper: the ratsnest (`docs/architecture/pcb-ratsnest.md`)
joins pads through the piece they touch, so pads on two pieces of one pour get
a ratsnest line.

The fill is not saved: the file keeps the outline and the settings, and the
fill is recomputed from them (an imported pour's source fill is the one
exception, see "Fill from the source file" below). The app recomputes a board's fills with its
ratsnest, once per board revision (`PcbRatsnest::refresh`), and the canvas
draws each piece as copper and strokes the outline, on the GPU and the CPU
paths alike. A pour shown before its fill is computed (a preview on the
cursor) is drawn as its outline alone.

#### Refill after a move

A drag step, a drop and an undo fill again only the pours the change can
reach (#3957): `pcb_geom::zone_fills_after` takes the fills of the board
before and keeps every other pour's fill. The result is the same as
`zone_fills` of the new board. `crates/signex-engine/tests/routing/zone_refill_corpus.rs`
pins it per PR on every footprint of the fixed routing boards and on three
parts of `tokay-lite-rev3-2` (skipped, with a note, when that file is a Git
LFS pointer); its `#[ignore]`d release test samples eight seeded parts of
every routing corpus board, each moved as a drop and as a drag.

What one pour's fill reads: its own zone and the board's clearance rule;
the pads, free pads, tracks, free arcs, vias, and drawings and strings on
copper near it; the other zones (keepouts, cutouts, solid copper); the
board sketch's keepouts; the pockets and through cutouts (the board
sketch's and the placed parts'), the stack and the thickness; the board
outline; the pads of its net, for thermal relief; and the fills of the
pours before it in the fill order.

`changes` compares the two boards item by item (footprints, free pads,
tracks, free arcs, vias, drawings, strings, by id). Anything else that
differs fills every pour: the outline, any zone, the sketch, the stack,
the rules, a changed part with a cutout or pocket, a repeated id, or
unchanged items in another order. What the fill does not read changes no
pour (#4575): the dimensions, the rooms and the board options (DRC
waivers, guides, grids, layer colours and the rest). Otherwise
`zones_affected_by` takes:

- (a) every pour whose outline box, grown by its clearance, meets the box
  of the changed copper, at its old or its new place, grown by the same
  clearance, on a layer they share;
- (b) every pour of a net a changed pad has: its relief ring reaches out by
  the air gap, which may be wider than the clearance;
- (c) every pour after one already taken, in fill order, that clears its
  fill: another net, a shared layer, and the earlier outline box grown by
  the later pour's clearance meets the later one's reach. One pass in fill
  order closes the set.

A pour the geometry cannot place is always taken. Unchanged items keep
their board order, so a kept pour's inputs are the same, in the same order.

#### Fill from the source file

A board imported from another tool can keep each pour's fill as the
source file stored it (#4540; maintainer decisions 2027-01-01). The
importer writes the stored copper into the pour's `source_fill` key
(`Zone::source_fill`, `zone_source_fill::SourceFillPiece`: pieces, each an
outline and its holes, board mm, in the pour's `[[zones]]` table, written
only while set; a board with one writes `snxpcb/1.29`). Signex only reads
and keeps it:

- While a pour holds it (`Zone::has_source_fill`) and fills (neither
  shelved nor unfilled), `pcb_geom::zone_fills` takes the stored copper as
  the pour's fill as it is: not cut by other copper, no island dropped, no
  hatch or corners applied. A piece with fewer than three corners holds
  nothing; a self-crossing ring reads as all it encloses; each ring is
  wound as a computed fill is. The canvas, Gerber, IPC-2581, ODB++, PDF,
  3D and the copper checks all read those fills, and the stored copper
  clears the pours filled after it as any fill does. A stored point the
  geometry cannot hold fails the fill (`Unfilled::Outline`).
  `ZoneFills::source_fills` lists the pours filled this way.
- Nothing pours them at open. The open or reload says in Messages how
  many pours hold their source file's fill and that Repour replaces it;
  Run DRC names each one as a caution (`DrcReport::source_fills`, the run
  stays clean), and Fabrication Outputs notes how many pours it wrote with
  the stored fill, after the zones not filled.
- Repour (Selected or All) drops the stored copper of the pours it acts
  on, with `unfilled`, as one undo step (`pour_edit::refill_pours`), a
  locked pour too; a shelved pour keeps it.
- An edit that reaches a marked pour drops its stored copper in the
  edit's own undo step (`BoardEngine::execute_batch`, then
  `pcb_geom::source_fills_touched`), so the pour fills as usual. Reaches:
  copper that changed near the pour or a pad of its net (rules (a) to (c)
  above), a change to the pour itself or to a zone whose outline meets
  it, and any change the fill reads across the board (the outline, a
  rule, the stack, the sketch), which reaches every marked pour. A lock,
  the stored copper itself, the Net Blanket link, keys this build does
  not know, and what the fill does not read (a DRC waiver, a room, a
  dimension, a guide, a grid, a layer colour or any other board option,
  #4575) reach nothing. Every other marked pour keeps its stored copper.
  One Undo puts the edit and the stored copper back together.
- A copy of a marked pour does not carry the stored copper (#4575): the
  pasted pour fills here, on the same board or another one, so its copper
  is always inside its outline.

## String

`place_board_string` (no default key). Each click places a string
(`PcbBoard::texts`) on the active layer at the PCB default text size
(`PCB_DEFAULT_TEXT_SIZE_MM`) and unturned, reading the catalog's new-string
text (`pcb-tool-string-text`, "String"), or the text, height and turn set in
its placement form; the string carries no net. A layer takes a string when
`PcbLayer::takes_text` holds: the copper layers, the two overlay layers, the
mechanical layers and the documentation layers (Dimensions among them). On
any other layer a click places nothing and the Messages panel and the
status bar name the layers that do. A string on copper is real copper text
with no net (Caner, 2026-11-24, #2883): see "Copper of no net" under
[Graphics](#graphics). The canvas draws it (#2387); a click or box picks it
(`pcb_geom::ItemRef::Text`, the selection filter's Texts kind).

The String panel (#2523) shows the illustration (the text box with its
Text Height and its Position X/Y origin; the rotation is not drawn), then
the text across the full width, Layer, Position (X and Y on one row), Text
Height, Rotation, and the quick rotation steps 0°, 90°, 180° and 270°. A
step is on while the rotation equals it; a pick sets the rotation as one
undo step, like a typed one. A string on a bottom-side layer reads mirrored
on the board, and a read-only "Mirrored (bottom side)" row under Layer says
so (Caner, 2026-11-24, mockup row 100; `TextFacts::is_mirrored_by_side`,
the same side rule the board renderer mirrors by).

### A string's own mirror

A board string can carry a mirror of its own, whatever its layer's side
(#4503, Caner 2027-01-02; `BoardText::mirrored`, saved from
`snxpcb/1.33`, see `docs/FORMAT_VERSIONS.md`): an unmirrored string on a
bottom layer, such as a logo that reads correctly from the top, or a
mirrored string on a top layer. The binary layout format stores such a
mirror on each string. Unset, the string follows its side as above.
`pcb_geom::board_text_placement` is the one rule: the canvas, the 3D view,
the design rule check, the pour fill and the Gerber, ODB++ and PDF output
all read the mirror there, so none of them decides it again.

The String panel of a placed string has a Mirror row under Layer with
three choices: By side (the default; it removes the string's own mirror),
Mirrored and Not mirrored. A pick is one undo step; strings whose mirrors
differ show none on. The "Mirrored (bottom side)" fact shows only while
the string follows its side. A string is placed following its side.
`set_board_string ... field=mirrored value=<true|false|side>` sets it
from an agent or the CLI, and its answer carries `mirrored` (`null` while
the string follows its side).

### Fonts and inverted strings

A placed string can be drawn in a TrueType font family and can be
inverted (#4383; `BoardText::face`, saved from `snxpcb/1.27`, see
`docs/FORMAT_VERSIONS.md`). The String panel of a placed string has a
Font field (a family name; empty is the stroke font), Bold and Italic
(greyed while no family is set, and refused without one; clearing the
family clears both), Inverted and, while inverted, Margin in mm (an
empty field returns to the default, 0.2 of the text height, which the
empty field shows greyed; a negative, non-numeric or over 100 mm value is
refused). Each edit is one undo step; a selection whose strings differ
reads as mixed. The placement form keeps its own fields: a string is
placed in the stroke font and its face is set once it is placed.
`set_board_string document=<board> id=<uuid> field=<field> value=<v>`
sets the same fields from an agent or the CLI: `font` (a family, or
`stroke` for the stroke font), `bold`, `italic`, `inverted` (`true` or
`false`) and `inverted_margin` (mm, at most 100, or `default`).

Fonts come only from the project's fonts (`assets/fonts`, as the
schematic's do), read through the project's own font read: a family that
is only installed on the machine is not used (maintainer decision of
2026-12-28, project fonts now, port later). A board string draws from
the project's own file even when the same family is installed, bundled
or held by another open project, where the fonts tab refuses the file
for schematic text. A file is used when it is named by its content hash,
as Add font file names it; each face of a collection is read at its
own index, and a face is picked only for a family the project lists for
that file and the face itself registers. A face registers the names the
project fonts tab lists for it (#4473): its typographic family names, or
its family names when it has none, a Mac Roman one only without a US
English one; a face the tab lists no name for, or refuses for names past
the bounds, gives board strings none. The app and `signex-batch`
apply this one rule. Each project's own copy of a file is checked once
in a run, even when another open project already loaded a file under
that name; a project whose copy fails the check, or whose copy it never
read, draws its strings in the stroke font. Of the family's faces, one of
the string's slant is picked (else an upright one), with the OS/2 weight
nearest 400, or 700 for bold; between two as near, the lighter for plain
and the heavier for bold; between faces of one weight, a TrueType one
before a CFF one, then the first by file and index. So a family of
TrueType and CFF faces draws as before CFF outlines were drawn unless a
CFF face is nearer in slant or weight: a bold string then takes
`Bold.otf` over `Regular.ttf`. A face with outlines board strings are drawn from (TrueType
or CFF ones, as in an `.otf` file, #4497) comes before any without. A
variable font is drawn in its default instance; its other weights and
slants are not used. The characters of a line are laid out left to right
in the order they are stored, one glyph per character: there is no
right-to-left ordering and no joined or shaped letters, so a script that
needs them does not print as it reads (#4408). The
glyphs are filled outlines worked out in `pcb_geom` from the
font bytes (a character is found through the face's Unicode character
map; a symbol font, which has none, keeps a character below U+0100 at
U+F000 plus its code in its Windows symbol map, and is read there,
#4535) when the board opens, a font file is read again, or the
string's text, family, weight, slant or size changes; they are derived
and never saved. They record the face file they came from and are
checked again on each pass, so a font that leaves the project, a
replaced file or a pasted string in a project without the font draws in
the stroke font. A change of the project's font list, an undo or redo of
one included, and a rename of the project folder keep the board strings
in step with the list, a restored recovery copy of the project with
another font list included. From a change of the list until the read of
the new list lands, the project's board strings read as "fonts still
being read", not as missing, so a check in that moment is not complete
(#4408). Each open project's list is measured against its own last
read, so a second project open in the same folder does not hold the
first one's strings; while either project's read of a changed list is
out, the folder's strings wait, since its projects share its faces.
Glyphs moving a board's revision is no change to
it: an agent's `if_revision` and `expect_revisions` still hold, and so
does the revision `apply_board_schematic_differences` is given in
`expect_revision` (#4408). The
canvas, the 3D legend, the Gerber files (dark filled regions cut into
hole-free pieces: a hole is clear polarity and would erase ink drawn under
the text), the PDF (filled paths, no embedded font), the assembly
drawings and the design rule check all read the same outlines, and
`signex-batch` works them out the same way before it builds.

A board that is not open (a closed board's `check_drc`, the requirements
check, the output job's validation, the notebook, Compare with board)
gets its glyphs right after it is read from disk, from the fonts the
app already holds for its project; no font file is read again. A DRC
run over a copper, silkscreen or solder mask string whose glyphs are not
worked out (the project's fonts are not read yet, or the outlines are
not drawn yet) says so and is not complete. Compare with board compares
nothing while a string of the board is in that state. A board in no open
project has no project fonts, so Compare with board refuses one with a
string in a TrueType font, in the bar and in Messages, and asks for its
project to be opened (#4408); a loose board whose strings are all in the
stroke font compares as before. A string on a solder mask layer is not
read by the mask checks, so a DRC run names it as not checked (#4408,
[DRC_RULES.md](DRC_RULES.md)).

A string whose family is not in the project's fonts is drawn and written
in the stroke font, as before. Messages says so once per family ("Board
texts in <family> are drawn in the stroke font ... Add it to the
project's fonts"), and the fab outputs note each such text with its
cause: not in the project's fonts, could not be read (with the reason),
too complex to draw, the characters the font lacks, or the fonts still
being read. A bold or italic string whose family has no such face is
drawn in the nearest face it has, as the pick above gives; Messages says
so once per board, family and style ("Bold board strings in <family> are
drawn in its nearest face ..."), and the fab outputs give no note for it,
since the string is drawn (#4408). A font whose glyphs cannot be drawn
(not a font, no TrueType or CFF outlines, CFF2 outlines, which are not
drawn yet, or past the bounds below) is said in Messages for the string,
which is drawn in the stroke font. A string with a character its face
has no glyph for is drawn whole in the stroke font, never with the font's
missing-glyph box or a gap; Messages and the note name up to 8 such
characters (a character the stroke font lacks too is its box). Strings
past one pass's point budget are drawn by the next pass (the app asks for
another update; `signex-batch` runs passes until none is owed), with no
note. The work is bounded: a string draws at most 512
characters and 50 000 outline points, a glyph at most 64 parts, and a
board at most 400 000 points per pass; each glyph is charged its parts
and declared points before it is drawn.

A CFF glyph has no parts or declared points: it is a program whose
subroutines may call others, ten levels deep, with no bound on how many
calls each makes, so one glyph of a few bytes could take the reader
billions of steps. Before the reader walks a CFF glyph, for its outline
or its box, `pcb_geom` (`cff_cost.rs`, over the tables `cff_tables.rs`
finds) walks it once without drawing and counts each operator and
operand, subroutine bodies each time they are called. A glyph over
20 000 is too complex to draw, and the count is what the glyph is
charged against the string's and the board's budgets. The count reads
the same bytes the reader does (the last table record of a tag wins)
and follows the stack rules of the reader's version, ttf-parser 0.25.1
(`tables/cff/cff1.rs`):

- numbers: 28 (two bytes), 32 to 246 (one), 247 to 254 (two), 255
  (four, a 16.16 fixed value); at most 48 on the stack, and a 49th ends
  the walk;
- stem hints (1, 3, 18, 23) and masks (19, 20): an odd operand count
  means a leading width; each pair is a stem, and a mask skips one byte
  per eight stems;
- moves (4, 21, 22) read a width when they have one operand more than
  they take; lines and curves (5 to 8, 24 to 27, 30, 31) and the flex
  operators (12 34 to 12 37) clear the stack; any other two-byte
  operator, a reserved operator (0, 2, 9, 13, 15 to 17) or a cut-off
  number ends the walk, as it does the reader's;
- calls (10 local, 29 global) take the last operand plus the bias for
  the subroutine count (107 below 1240, 1131 below 33 900, else 32 768);
  a call past ten levels, with an empty stack or to a subroutine that is
  not there ends the walk; a CID-keyed font's local subroutines are
  those of the glyph's font dictionary;
- 11 returns to the caller, and 14 ends the glyph; a 14 with four
  operands, or five before a width, builds the glyph from two others
  (`seac`, an accented letter), and such a glyph is refused, not drawn,
  with its own reason: "the font builds an accented glyph from two
  others, which is not drawn yet".

Where the reader stops with an error, the count stops there too or goes
on, so it never counts less than the reader walks. The string is then
refused ("a glyph's outline in the font does not read to its end"), so
the part of an outline drawn before the error never reaches copper; an
empty glyph, such as a space, is no error. A face whose CFF table the
count cannot read is refused as having no outlines. ttf-parser is pinned
to 0.25.1 in the workspace `Cargo.toml`; bumping it means checking these
rules against its new version. A face with CFF2 outlines (variable
`.otf` fonts) is refused, with its own reason, until the same count
covers them.

The reader parses a face's tables each time the face is read: once when
the project's font read keeps it, and once per glyph pass for all the
strings that pass draws in it (#4545), never once per string. A board
read from disk is given its glyphs in up to 64 passes, which share one
parse of each face. For a CFF face that parse also scans its charset, at
most one range per glyph and so at most 65 534 ranges (a face has at
most 65 535 glyphs); it is not charged to a string, as it is paid once
per face and pass, or once per face for a board read from disk.

The reader also reads a CFF table's dictionaries (DICTs), outside any
glyph: the Top DICT and a name-keyed face's Private DICT each time the
face is read (once per face and pass, or once per face for a board read
from disk), and, for a CID-keyed face, the glyph's
FDSelect entry and its Font and Private DICT each time a glyph calls its
first local subroutine. So these are bounded, and what is read per glyph
is charged:

- a Top, Font or Private DICT is at most 1024 bytes (real ones are a few
  hundred), and a format 3 FDSelect at most 4096 ranges; a face past
  either is refused, "the font's CFF tables are larger than board text
  reads";
- where each Font DICT's local subroutines are (at most 256 Font DICTs,
  the ones FDSelect can name) is read once, when the face is read, with
  every DICT; the count reads no DICT for a string or a glyph;
- a CID-keyed glyph's count adds, at its first local call, the FDSelect
  entries the reader reads for it (1 for format 0, the ranges read for
  format 3) and the bytes of its Font and Private DICT, so the string's
  and the board's budgets pay for the reader's look-up.

The cap height of a face that states none is the top of its "H", worked
out once when the face is read, with the "H" walked only when the count
says it may be; a string then walks only its own glyphs, so a string
refused before its glyphs are walked (a character the font lacks) has
cost nothing to charge. A face refused when it is read is not read again
for its strings.

A blank string draws nothing, inverted or not, in every output and on
copper. A string whose shape cannot be worked out (an inverted margin out
of bounds, read from a file, or a line that reaches past the coordinate
range, 1 km from the origin) draws nothing either, and Messages says why
once per string. The check is cheap and runs before any outline is
built; it counts the whole line width, twice the text height and the
margin around the anchor, so a string that close to the edge is refused
even where its ink would just fit.

An inverted string is a filled box around the text with the text cut
out of it, the stroke text's own strokes or the glyph outlines. For a
TrueType string the box is the ink's own bounds, widened along the line
over a leading space to the pen's start and over a trailing space to its
end, then grown by the margin; its height is the ink's alone, so it does
not reach the rest of the line's advance (#4541). For stroke text the box
covers the line and the ink, grown by the margin. A string that saves a
box size (`inverted_box`, #4585, as an imported board's inverted labels
do) draws that box instead, whatever its text's length: its width along
the line and its height across it, centred on the ink's bounds and
turned and mirrored with the string. The margin is then not used. A
saved box smaller than the ink is drawn as given, as the source draws
it: the ink outside the box is not drawn. The String panel shows the
saved size read-only as Box size; it is not edited. Stroke and TrueType
strings, footprint designators, comments and free texts all take it,
and the pick box is the saved box too. On a copper layer the
whole box is copper of no net, so the design rule check measures the
box, not only the text (Behaviour changes, #4383). On a silkscreen layer
the silkscreen checks and their fix measure the same printed ink: the
filled outlines of a TrueType or inverted string, and the pen strokes of
a plain stroke string, the pen's width included (#4409), as the Gerber
writes them. A TrueType string drawn in the stroke font is measured by its
strokes. A string that draws nothing is not measured.

A footprint's designator and comment take the same face (#4383;
`PcbProperty::face`, saved in the footprint's property table from
`snxpcb/1.32`, a token of its own: an older build would drop the keys).
`set_footprint_text document=<board> designator=<ref>
text=designator|comment|text<N> field=<field> value=<v>` sets it with the
same fields and values as `set_board_string`, one undo step each
(`text<N>` is a free text, the N-th drawing of the footprint counted from
1, and takes the face fields and `mirrored` only); the
Component panel has no face rows yet. The glyphs are worked out, read
and drawn as a board string's: the same filled outlines reach the canvas,
the 3D legend, the Gerber files and the PDF, placed by the text's own
justification. A family the project does not carry is drawn in the
stroke font, said once per family in Messages, and the fab outputs note
each such designator or comment. A designator or comment whose shape
cannot be worked out (a margin out of bounds, or a line past the
coordinate range) draws nothing, by the same cheap check a string takes,
and Messages names it by the footprint's designator once. A hidden text
owes no glyphs. A library
update keeps a text's face with its placement. On a copper layer a
designator or comment is copper of no net, as a string on copper is: the
design rule check measures it against every net's copper, the pour fill and
the router keep clear of it, and a pour refills when it moves or its glyphs
land. In the Gerber a stroke text is drawn with the conductor function; a
filled one (glyphs or an inverted box) is dark regions, which carry no
function in these files, as a pour fill's do not. One that gives no copper
is left out and named in a fab note. Not yet:
the assembly drawing's designators keep the drawing font, and a designator
shown under another designator standard draws its stored text in the family.

## Arc

`place_board_arc` (no default key) draws an arc on the active layer, as one
undo step per arc. `cycle_arc_mode` (palette, no default key) steps how the
clicks make it (`signex_engine::pcb::draw::ArcMode`); the Messages panel and
the placement form name the mode:

- **By centre** (the default): the centre, then the start, which sets the
  radius, then a point whose direction from the centre ends the arc. The arc
  runs counter-clockwise on screen from start to end, any angle up to a full
  turn.
- **By edge**: the two ends of a quarter circle.
- **Any angle**: the start, the end, then any point the arc bends through.

Points that make no arc (a zero radius, three points on one line) add
nothing and say so. The model is `signex_types::pcb_arc::TrackArc` (start,
a point on the arc, end, width, layer, net), kept in `PcbBoard::free.arcs`.
On a copper layer an arc is copper of the net under its start (or the net
set in the form): the copper list, the ratsnest, the design rule check (as a
track: clearance, width rules and keepouts) and fabrication outputs read it
along its chords (`pcb_geom::ARC_CHORD_ERROR_MM`, 5 µm). Its chords are one
copper: the ratsnest joins them, and DRC reports one finding per pair of
items, the worst of their chords'. On any other layer it is a drawing
with no net. Width follows `PcbSetup::trace_width` unless the form sets it.

The Arc panel (#2523) opens with the shared header (its lock live, as a
track's: see "Locks" below) and an illustration of the arc with its
Radius and Width callouts and its Start and End rays, no rotation arrow.
Net Information (copper only) is closed, its header naming the net and its
class. Properties holds Net (copper only), Layer (any board layer; moving
off copper drops the net), Width, Ends (Round, Square or Flat, as for
tracks: [End caps](#end-caps)), Centre as one X / Y row, Radius, Angles as one Start / End row
(read from the board origin with Y up, counter-clockwise from start to end)
and the length; each edit is one undo step (`primitive_edit::ArcEdit`,
`BoardCommand::ReplaceItems`). While the Arc tool is armed, a Placement row
picks Centre, Edge or Any angle, the same setting `cycle_arc_mode` steps,
and the shape rows and Net Information are left out.

## Dimension

`place_board_dimension` (no default key) places an aligned dimension: two
clicks for the points it measures, a third for where its line stands (the
offset is how far the third point stands off the measured line). The other
kinds are in [Dimension kinds](#dimension-kinds). It goes on
the active layer, whichever layer it is, copper included (Caner,
2026-11-21; this replaced "the active layer when that takes text, else the
Dimensions layer"). A dimension on copper is a drawing only: the copper
list, ratsnest, design rule check and the Gerber, drill and IPC-356 outputs
do not read dimensions on any layer, so it is drawn by the board renderer
but never fabricated. The model is `signex_types::pcb_dimension::BoardDimension`, kept in
`PcbBoard::free.dimensions`: two extension lines, the dimension line, an
arrow at each end and the value (`value_text`, to `precision` decimals, at
most 6), drawn by the board renderer and picked by its strokes and the box
of its value. Two equal points add nothing and say so.

The Dimension panel (#2523) shows the measured Value on a headline card
under the header, above the search (mockup row 101), then the illustration
(the two points, the extension lines, the Offset and the value), then Start
and End (X and Y on one row each), Offset, and under a Style subhead:
Line Width, Text Height, Precision and Layer (every board layer,
copper included; a caption under the row says a dimension on copper is a
drawing only).
Precision is a 0 to 6 segmented control, so a precision outside that range
cannot be entered from the panel. Each edit is one undo step. A read-only
Type row above Start names the kind (Mixed for kinds that differ): a
dimension keeps the kind it was placed with (#2906). A placed leader shows
its Note, a text field that commits on Enter as a string's Text does (an
empty note clears it); a placed datum shows its Axis, an X or Y segmented
control. The illustration draws a diameter, leader or centre mark as the
radial leader and an angular, baseline or datum dimension as the aligned
one. Angular, diameter, leader, datum, baseline and centre-mark dimensions
(#2906) have their model, their `snxpcb/1.20` keys, their drawing and their
tools (below).

### Dimension kinds {#dimension-kinds}

A dimension has a kind (`signex_types::pcb_dimension_kind::DimensionKind`,
#2507). Place ▸ Dimension on a board and the PCB Active Bar's Dimensions
dropdown list them, Aligned first; the bar's button runs the kind used
last. Each kind takes the dimension look settings below.

- **Aligned** (`place_board_dimension`): the distance along the two
  points, its line parallel to them. Every dimension from before the kinds
  is aligned.
- **Linear Horizontal** (`place_board_dimension_horizontal`) and **Linear
  Vertical** (`place_board_dimension_vertical`): the same three clicks; the
  value is the distance across (or up or down) between the points, the
  line horizontal (or vertical) through the third click, and the second
  point's extension line runs from it to that line. Two points level with
  each other add nothing and say so.
- **Radial** (`place_board_dimension_radial`): one click on or within 1 mm
  of the edge of an arc or circle (`draw::RADIAL_PICK_REACH_MM`): a free
  arc, copper or not, a board drawing that is an arc or a full circle, or
  a round pad or round drill hole (#3611, see "Dimensions on pads and
  holes" below); the nearest edge wins. The dimension is a leader from the
  centre toward the click with one arrow on the circle and no extension
  lines; the value
  reads `R` before the radius (after any prefix). A click on no arc or
  circle adds nothing and says so. Start is the centre and End the leader's
  point on the circle. The Dimension panel's illustration draws it as the
  leader, with no extension lines and no Offset callout.

The #2906 kinds follow in the menu order Diameter, Angular, Baseline,
Datum, Leader, Center Mark (`DimensionKind::ALL`), each its own command
(`place_board_dimension_diameter`, `_angular`, `_baseline`, `_datum`,
`_leader`, `_center_mark`, no default keys). Their file keys are
`snxpcb/1.20` ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)) and they draw
through `signex_types::pcb_dimension_drawing*`. What each measures
(`signex_types::pcb_dimension_value`, `BoardDimension::value`) and draws:

- **Diameter**: twice the distance from Start (the centre) to End (a point
  on the circle); the value reads `⌀` before the number (after any prefix).
  It draws a line across the circle through the centre with an arrow on
  each rim point, the value placed as an aligned one's (Inline breaks the
  line).
- **Angular**: the angle in degrees, 0 to 180, at `vertex` between the
  directions to Start and End; `measures` and `measures_2` name the two
  edges. The value reads the number and `°`, with no length unit. It draws
  an arc about the vertex, the shorter way round, of radius Offset (the
  placing click's distance from the vertex; the nearer of Start and End
  while Offset is 0), an arrow at each end, an extension line along each
  direction from its point to past the arc, and the value on the arc's
  middle: Above outside the arc, Inline on it (the arc does not break),
  Manual at the Text Point from it.
- **Baseline**: one distance per point from the base at Start, measured
  along Start to End: End's first, then each of `points`. It draws one
  dimension line per point, the first Offset off the base line and each
  further one two text heights further out, one extension line up the base
  and one from each point (drawn at the extension width), and each value
  over its line.
- **Datum**: the signed X or Y offset (`axis`, X when unset) of each of
  `points` from `origin` (Start when unset). It draws a tick one text
  height long across the axis at the origin and at each point, on the
  side Offset says, each with its offset running past the tick's end; the
  origin reads 0. The text position does not move these values.
- **Leader**: no value; it shows its `text`, its leader through the
  `points` elbows. It draws an arrow at Start, the line through the elbows
  to End and the text level beside End, on the side the last piece runs
  toward (Manual: the Text Point from End, in board axes); no text while
  it has none.
- **Center Mark**: no value; a cross on the centre, `mark_size` long (a
  fifth of the radius when unset), never past the rim, with no text.

An arc is drawn as straight strokes of at most 5°
(`pcb_dimension_drawing::ARC_STEP_DEG`), so the canvas, the assembly
drawing and the PDF plot it as they plot every other stroke. A baseline or
datum draws one text per value (`DimensionDrawing::labels`), and each is
picked by its own box.

In mils the Value card reads the length each kind measures (across, up or
down, or the radius after `R`); a selection of different kinds shows the
drawn text. These choices are Caner's (2026-11-25).

The values stay live: a dimension's value is measured from its points
whenever it is drawn, so editing Start or End changes it, and a radial
dimension names the arc or circle it measures (`measures`). After every
board edit the board engine puts each radial dimension that is off its
circle back on it, keeping its leader's direction, in the same undo step
(`signex_engine::pcb` `dimension_refit`), so moving, resizing or editing
the arc or circle moves the dimension and its value with it, and undo takes
both back. While the arc or circle is dragged, the drag preview draws the
dimension following it. A radial dimension moved on its own goes back onto
its circle; one whose arc or circle is deleted stays where it is.

#### Dimensions on pads and holes {#dimension-pads}

Radial, Diameter and Center Mark also measure a pad (#3611), on a part or
a free pad (`dimension_refit::board_circles`):

- **What offers a circle.** A pad's rim when its copper is drawn as a disc
  (`pcb_geom::pad_shape`: a round pad, or an oval as wide as it is long),
  radius half its size; its drill hole when the hole is round
  (`pcb_geom::pad_hole_shape`), radius half the drill. A rectangle, a
  round-rect, a trapezoid, a custom pad and an oval longer than it is wide
  offer no rim; a slot (an exact slotted drill, or an older `oval` drill in
  an oval pad) offers no hole. A click there adds nothing, and the note
  names arcs, circles, round pads and round holes. Vias are not measured.
- **Which wins.** Inside a round through pad the rim and the hole compete:
  the nearer edge wins, and on a tie the drill hole wins, the finished hole
  (#2587). The tie rule holds between any hole and any other circle
  (`dimension_refit::circle_near`). To confirm by Caner (DECISIONS
  2026-12-06).
- **What `measures` names.** The rim by the pad's uuid; the hole by an id
  derived from the pad's uuid (`dimension_refit::pad_hole_id`), never
  stored on the pad. Pad uuids are unique on a board (one id space with
  every board item, checked on every add and repaired on load), so the
  pair needs no footprint id and the `.snxpcb` row is the one it was: no
  format change. To confirm by Caner (DECISIONS 2026-12-06).
- **Following.** The refit above finds the pad wherever it now is: a part
  moved, turned or flipped, a free pad moved or resized, each in the
  edit's own undo step; a locked dimension stays. A part swapped for
  another footprint, or given another library footprint by Update PCB,
  gets new pad ids (`eco::remint_pads_and_cutouts`), so its dimensions
  stay where they are, as for a deleted circle. Pasted
  with its part or free pad, a dimension measures the pasted pad's rim or
  hole.

#### Placing the #2906 kinds {#dimension-kinds-placing}

Each placement is one undo step and starts from the dimension settings
(#2868: the project's, else Preferences ▸ PCB Defaults), then the values
set in the tool's form. The clicks
(`app/handlers/pcb_tool/free_dimension_*.rs`, built by
`signex_engine::pcb::draw_dimension_kinds`):

- **Diameter** and **Center Mark**: one click on or within 1 mm of an arc
  or circle (a round pad or round hole included), as Radial. Start is the centre, End the point on the circle
  toward the click. A click on none adds nothing and says so.
- **Angular**: a click on the first straight edge, one on the second, then
  one for the arc. An edge is a track or a drawn line (a board-edge line is
  a drawn line on the board-edge layer) within 1 mm of the click
  (`draw::EDGE_PICK_REACH_MM`); the nearest wins. A click on nothing
  straight (an arc, a pad, bare board), or a second edge that is the first
  or parallel to it, is not kept and says why. The vertex is where the
  edges' lines cross; the arc's click sets the radius (its distance from
  the vertex, kept in `offset`) and which of the four angles is measured
  (the one holding the click). Start and End lie on the edges at that
  radius.
- **Baseline**: the base, then each measured point; Esc, a right-click or
  a double-click places it once it has the base and one point. With the
  base alone Esc drops it.
- **Datum**: the origin, then each feature; Esc, a right-click or a
  double-click places it once it has one feature not on the origin. The
  axis is X; Tab pauses placing for the form (#2393), so there is no key
  to switch it while placing: Y is set in Properties afterwards. End is
  the feature farthest from the origin.
- **Leader**: the tip, then each elbow, then where the text goes, finished
  by a double-click there (or Esc or a right-click after it). The tip
  points at the object under it, within 0.5 mm
  (`draw::LEADER_PICK_REACH_MM`): a track, via, part (through its pad or
  body), string, free arc or pad, drawing or area; on bare board it points
  at nothing. The note starts empty and is written in Properties. There is
  no Enter key for it: Enter is not routed to the board tools.

What follows what, in the edit's own undo step (`dimension_refit`,
`dimension_edges`, `dimension_follow`); a locked dimension follows nothing,
and so does a kind this build does not know:

- **Diameter** and **Center Mark** follow their circle as Radial does.
- **Angular** follows its two edges (`measures`, `measures_2`): the vertex
  goes back where they cross, each arm keeping its length and its side of
  the vertex; edges that turn parallel leave it where it is.
- **Leader**: its tip moves by as much as its object's anchor moved (a
  track's start, a part's or pad's position, a drawing's start), so a turn
  of the object is not followed. The elbows and the text stay. A leader
  moved by the same edit is left where the edit put it.
- **Baseline** and **Datum**: their points are free points and follow
  nothing; there is no per-point attachment in this batch. One that names
  an object in `measures` (no tool sets it) moves whole with that object.

The drag preview draws each of them following, as the drop leaves them.

The lengths (Start, End, Offset, Line Width, Text Height) and the Value
card follow the board's Units, mm or mils (Caner, 2026-11-24, mockup row
101); in mils the Value is the measured length to the dimension's
precision, and the illustration's value and text height match. A bare
number typed in mils is read as mils; a number ending in mm, mil or mils
keeps its unit. The model and the file stay in mm and the value drawn on
the board stays mm text, so there is no new file column. A Units switch
drops lengths typed and not yet entered.

### Dimension settings {#dimension-settings}

Each dimension carries its own look (`signex_types::pcb_dimension_style::DimensionStyle`,
#2868, Caner 2026-11-24), shown in four more sections of the Dimension
panel, each pick or Enter one undo step:

- **Arrows**: Arrow Style (Filled, a closed triangle; Open, two strokes;
  None), Arrow Length (from the tip back along the line) and Arrow Width
  (across the line at the open end).
- **Text**: Font (Mono, the board's monospace face; Sans, the interface
  face), Bold, Italic, Text Width (the width of one character; the canvas
  stretches the glyphs to it), Text Position (Above: beside the line on
  the side it stands off, Text Gap from it; Inline: on the line, which
  breaks Text Gap before and after the value, and is left out when the
  value does not fit between the arrows; Manual: at Text Point) and Text
  Gap. Text Point shows only for Manual: Along is mm from the middle of
  the line along it, Across mm from the line on the side the Offset is
  measured on, so the value moves and turns with the dimension. Picking
  Manual starts the point where the value was drawn.
- **Extension Lines**: Extension Offset (the gap between a measured point
  and the start of its extension line), Overshoot (how far it runs past
  the dimension line) and Extension Width.
- **Units and Format**: Unit (mm, mil, in), Show unit, Prefix and Suffix
  (written before and after the number) and Trailing zeros (off: `10.50`
  reads `10.5`, `10.00` reads `10`).

Lengths are mm and not below zero; Text Width is above zero. The canvas,
the pick index (the value's box is Text Width per character) and the PDF
and SVG assembly drawings draw the arrows, widths and positions. The
assembly drawings print the value in their one face: Font, Bold, Italic
and Text Width are drawn on the canvas only.

A new dimension starts from its project's dimension defaults (line
width, text height, precision and every setting above, stored in the
`.snxprj` as `project_defaults.dimension`; Caner 2026-11-24). A new
project is seeded with Preferences ▸ PCB ▸ PCB Defaults (`prefs.json`,
`pcb_dimension_defaults`) and keeps its own copy from then on; a project
from before, which stores none, and a board in no project follow
Preferences. The Dimension tool's form changes them for the next
dimensions of the session; a placed dimension's Properties change it
alone. With no saved defaults a new dimension has the look dimensions had
before these settings: open arrows one text height long and 0.6 wide, the
value Above, half a text height off the line, extension lines from the
measured points half a text height past the line at the line width, mm
with the unit and trailing zeros. Those lengths no longer follow a later
Text Height edit.

## Graphics {#graphics}

Place ▸ Graphics on a board and the PCB Active Bar's Graphics group (#2424):
`place_board_line`, `place_board_graphic_arc`, `place_board_circle`,
`place_board_rectangle` and `place_board_text_frame` (no default keys). Each
draws a board drawing (`PcbBoard::graphics`, kinds in
`signex_types::pcb_graphic`) on the active layer, built by
`signex_engine::pcb::graphic`, one undo step each.

- **Layer.** Any layer but the two keep-out layers, whose areas the design
  rule check reads as rules: copper, overlay, solder mask, paste, fab,
  assembly, courtyard, mechanical, documentation, the board outline. On a
  keep-out a click adds nothing and the Messages panel and the status bar
  say so. On copper (Caner, 2026-11-24, #2869) Line and Arc place copper:
  Line a run of straight tracks, any angle, on the net of the pad, via or
  track under its first click; Arc a track arc on the net under its start.
  They are tracks for the copper list, DRC and Gerber, and take the Track
  and Arc tools' width and net, which Properties shows while copper is
  active. Full Circle, Rectangle and Text Frame on copper (Caner,
  2026-11-24, #2883) place a drawing whose stroked outline is copper with
  no net (a text frame's text too); Properties shows the drawing.
- **Filled (#4324).** A placed rectangle, circle or polygon on a layer that
  is not copper, the board outline or its margin has a Filled box in
  Properties (after Width; one undo step). Filled, it covers its area: the
  canvas and the PDF draw it so, and the Gerber writes a region (G36/G37)
  on its layer, so a solder mask or paste opening or a silkscreen block
  can be drawn as one shape; ODB++ and IPC-2581 write it as a surface. Its
  outline is still drawn at its width. A filled drawing moved to copper or
  the board outline is no longer filled (the Layer edit clears it): on
  copper a drawing is copper along its stroke only. A sketch-owned drawing
  keeps Filled across a re-bake. A board with a filled drawing is saved
  as `snxpcb/1.23` (`docs/FORMAT_VERSIONS.md`). A filled drawing is
  measured by its area (#4326): the silkscreen checks measure the area the
  Gerber fills as well as its stroke, and the solder mask sliver check
  reads a filled drawing on a mask layer as an opening over that area
  (`docs/DRC_RULES.md`). A click inside a filled rectangle or circle picks
  it.
- **Copper of no net (#2883, #2515).** A drawing on copper (along its
  stroke, a text frame's lines included) and a string on copper (along its
  glyph strokes, in the board stroke font) are copper of no net, listed by
  `pcb_geom::drawn_copper` (curves within `ARC_CHORD_ERROR_MM`). With the
  pads, free pads, tracks, copper arcs and vias of net 0 they make
  `pcb_geom::no_net_copper` (an unplated pad of no net only on the copper
  layers it lists, as the Gerber flashes it). The design rule check
  measures that list against every net's copper (a short or a clearance
  finding naming the item, net 0) and against the board edge; two pieces
  of no net are never a pair. A pour keeps its clearance from them, unless
  the pour has no net, as for any other net. The interactive router keeps
  clear of all of it, and a push never moves a track of no net (the route
  walks round it); via stitching, teardrops and gloss keep clear of it too.
  The one exception is a pad of no net a leg ends on or starts from: it
  joins the route's net (Caner, 2026-11-18), so the router routes onto it
  as that net's copper (`route::ends::with_joined_ends`). A route of no net
  joins it the same way under a number of its own, in the routing world
  only (`route::ends::world_net`, #3848).
  The Gerber writes drawings and strings on the copper image as `Conductor`
  with no net (was `NonConductor`). Copper of no net joins no net: the
  ratsnest, the unrouted check and a new track's net (`net_at`) do not read
  it, so a track of no net across two pads of one net is a short to each
  and leaves them unrouted. A footprint's own drawings on a copper layer
  are copper too (#2912): of the net of the first of its pads each touches,
  else of no net; the check, the pour fill, the router and the Gerber
  (`Conductor`) read them (`docs/architecture/pcb-drc.md`, "Footprint
  copper drawings").
- **Line.** The first click starts a run; each later click adds a line from
  the run's end, any angle. A click on the run's end, Esc or a right-click
  ends the run.
- **Arc.** The centre, then the start (its distance from the centre is the
  radius), then the end, moved onto the circle along its angle. The arc runs
  from the start the way of increasing angle in the model's axes, clockwise
  on screen; an end on the start's angle is a full turn. Until the end the
  pointer draws the full circle.
- **Full Circle.** The centre, then a point on the circle.
- **Rectangle, Text Frame.** Two opposite corners; a box with no area adds
  nothing and the Messages panel says so. A text frame reads the text and
  height set in its form, else the catalog's new-frame text ("Text") and the
  PCB default height; its text wraps inside the box (`docs/RENDERING_RULES.md`,
  "pcb-text-frame").
- **Form.** Properties shows the drawing placed next (#2393): Layer (the
  active layer), Width (`PCB_DEFAULT_GRAPHIC_WIDTH_MM` until set), and for a
  text frame its text and text height. Tab pauses placing to edit them.
- **Placed drawings.** A drawing is picked on its stroke (a text frame also
  inside its box; a filled rectangle or circle inside its area, under any
  part body on it, #4326) under the selection filter's Other kind (Texts
  for a text frame); Properties edits its layer, width, corners (line, rectangle, text
  frame) or centre and radius (arc, circle), and a text frame's text and
  text height, one undo step per field
  (`signex_engine::pcb::primitive_edit::GraphicEdit`). Delete removes it.
  The Text box takes several lines (#2586): Enter breaks the line,
  Ctrl+Enter (⌘Enter on macOS) applies the text, as does a press outside
  the box on a placed frame; while placing, the text waits for Ctrl+Enter
  or for placing to go on. It grows to six lines, then scrolls. A typed
  `\n` still reads as a line break. The frame keeps its line breaks, and
  the canvas, Board Print and the fabrication outputs break the lines there
  (`pcb_geom::text_frame_lines`).
- **Panel (#2523).** The header names the kind (Line, Arc, Full Circle,
  Rectangle, Text Frame; "Drawings" for a mix) with a "1 Drawing" pill and a
  greyed lock (the board stores none). An illustration follows for one
  kind: a line with its Width and ends, a circle or arc with its Radius and
  Width, a rectangle or text frame with its Width and Height (and a frame's
  Text Height); hovering a row lights its callout. Properties holds Layer,
  Width and, for a line, Ends (Round, Square or Flat: [End
  caps](#end-caps)). Location holds Start and End (lines,
  rectangles, text frames) or Centre and Radius (arcs, circles), each point
  one X / Y row. A text frame's Text section has the text across the row,
  the hint and Text Height.
- **Output.** Saved in `.snxpcb` (`[[extras.board.graphics]]`, each with its
  `uuid`; a text frame's `text` and `font_size`), drawn by the board
  renderer, printed by Board Print (#2402), and drawn into the fabrication
  layer's Gerber (#2388) when the layer is one (copper, overlay, mask,
  paste, the board outline), with its text frame's text in the stroke font.
- **Agents.** `add_board_graphic` (`document`, `kind`: `line`, `arc`,
  `circle`, `rectangle` or `text_frame`; `start` and `end`, an arc's or
  circle's centre `at`; optional `layer` and `text`) and `set_board_graphic`
  (`document`, `id`, `field`, `value`) take points and X/Y from the board
  origin with Y up, are one undo step each and answer with the drawing as
  JSON. `set_board_graphic`'s fields are the drawing's Properties rows:
  `layer`, `width`, `start_x`, `start_y`, `end_x`, `end_y`, `center_x`,
  `center_y`, `radius`, `text`, `text_height`, and (#4342) `filled`
  (`true` or `false`) and `end_cap` (`round`, `square` or `flat`), through
  the same edit as Properties. `filled` is refused on a drawing that is not
  a rectangle, circle or polygon, and on copper or the board outline, where
  Properties shows no Filled row; `end_cap` is refused on anything but a
  line, which alone has an Ends row. Each refusal names the drawing. An
  added drawing's line width and a text frame's text height are the
  project's board drawing defaults (`project_defaults.pcb.drawing`,
  [PROJECT_SETUP.md](PROJECT_SETUP.md)), not the tool form (#2876).

## Pad

`place_board_pad` (no default key) places a free pad, one per click: a pad
with no footprint, kept in `PcbBoard::free.pads` at its board position. It
goes on the active layer (Caner, 2026-11-21): with Top Layer or Bottom Layer
active it is a round surface pad 1.5 mm across on that copper, with that
side's solder mask and paste and no hole, on the net of that layer's copper
under it (`signex_engine::pcb::draw::new_free_pad_on`). With any other layer
active (a mid-layer, or a layer that is not copper, the Multi-Layer case) it
is the round through-hole pad 1.5 mm across with a 0.8 mm hole on the top and
bottom copper, on the net of the copper under it. It is numbered `1`. The
pad form has no pad type or layer row: the active layer is its starting
value, and making another layer active while Tab pauses the tool changes it
(Esc puts the layer back).
Code that reads footprint pads reads a free pad in the board's own frame
(`signex_types::pcb_free::free_pad_frame`: a footprint at the origin, not
turned), so the copper list, ratsnest, design rule check, pick index,
renderer, drill file and netlist test points treat it as any pad. A click
selects it and the pad panel edits it, each edit one undo step.

The pad panel (mockup row 97) shows the copper as a Layer × (X-Size, Y-Size,
Shape) table typed in place. A surface pad has one row, its own layer: no stack
tiles, no Middle or Bottom rows and no hole. A through-hole pad keeps the
Simple / Top-Middle-Bottom / Full Stack tiles and shows "All layers", Top /
Middle / Bottom or a row per copper layer, then its Hole and Plated (read
from the pad type). The board stores one shape per pad, so a shape picked
in any row sets every layer. Paste and Solder mask are headed by their
switch and stay greyed until the board stores pad masks.

## Placement form (Tab) {#placement-form}

While a tool is armed, Properties shows the object it places next (#2393),
with the rows of the placed object's panel: Via (Diameter, Hole Size, Net),
Track and Interactive Routing (Width, Net), the areas, Pad (Designator,
Shape, X/Y Size, Hole Size, Rotation, Net), Arc (Placement mode, Net, Layer,
Width), String (Text, Height, Rotation, Layer) and Dimension (Line Width,
Text Height, Precision, Layer). The location and an arc's shape come from
the clicks, so the form leaves them out. Tab (`placement_properties`) pauses
placing and focuses the form's main field (a via's Diameter, a track's or
arc's Width, a pour's Clearance, a pad's X-Size, a string's Text, a
dimension's Line Width); Enter or Tab again goes on with
the values; Esc puts back the values from before the pause and keeps the
tool armed. A value is checked as an edit of a placed object is (a size not
above zero, a hole wider than the pad, a precision that is not a whole number
from 0 to 6 are refused and say why). A Layer pick moves the active layer.
The values stay the tool's for the session (`BoardToolDefaults`).

## The click tools as commands {#click-tool-commands}

The edit of each click tool has a command that takes a named board and a
named layer (#4418; [CLI.md](CLI.md), "Pads, strings, arcs and dimensions of
a board"). The tool's own id only arms the tool in a window.

| Tool | Command | What both build with |
| --- | --- | --- |
| Pad | `add_board_pad` | `state/commands/board_free.rs`, `new_pad` |
| String | `add_board_string` | `state/commands/board_free.rs`, `new_string` |
| Arc | `add_board_arc` | `state/commands/board_free.rs`, `new_arc` |
| Slice Pour | `slice_board_pours` | `signex_engine::pcb::pour_edit::slice_pours` |
| Dimension, every kind | `add_board_dimension` | `signex_engine::pcb::draw` and `state/commands/board_dimensions.rs`, `styled` |
| Edit ▸ Origin ▸ Set and Snap | `move_board_origin` | they run the command |

A click keeps what the window gives it: the active layer, the grid, the
placement form and the person's dimension defaults. Its messages and its undo
step, which has no name, are as before; a command's step has the tool's name.
`handlers/pcb_tool/click_command_tests.rs` holds each click to its command.

## Saving free primitives

Free arcs, pads and dimensions are saved in the optional `[free]` section of
the `.snxpcb` (`signex_types::format::board_free`), lengths in integer nm.
A board without any has no section and re-saves byte-identical. Each item
has its own uuid in the board's one id space; a duplicate is repaired on
load like any other board object.

A `[[free.dimensions]]` row writes its look keys (#2868,
`signex_types::format::board_dimension`) only where they differ from the
look of its own text height and line width (`DimensionStyle::for_text_height`):
`arrow_style` (`filled`, `open`, `none`), `arrow_length`, `arrow_width`,
`font` (`mono`, `sans`), `bold`, `italic`, `text_width`, `text_position`
(`above`, `inline`, `manual`), `text_gap`, `text_along`, `text_across`
(the Text Point, written only for a Manual value; any other value reads
its point where Above puts it, as the Dimension tool places it),
`extension_offset`, `extension_overshoot`, `extension_width`, `unit`
(`mm`, `mil`, `in`), `show_unit`, `prefix`, `suffix`, `trailing_zeros`;
lengths in integer nm. A dimension of that look writes none of them, so an
older board reads and re-saves byte-identical; an older reader skips the
keys (and drops them if it saves).
The kind (#2507) follows the same rule: `kind` (`horizontal`, `vertical`,
`radial`) is written only for a kind other than aligned, and a radial row
also writes `measures`, the uuid of its arc or circle (of a pad, or the
id derived for its drill hole, #3611, see "Dimensions on pads and
holes"); a row without
`kind` reads as aligned.
`signex_types::format::board_uses_dimension_style` says whether a save
writes any of these keys; only such a board (or one with a pour cutout or
drawn copper) writes `snxpcb/1.11` (`docs/FORMAT_VERSIONS.md`).

## Selection Filter

The PCB Active Bar's first button. A click (or right-click) opens a
dropdown with `All - On` and a row per object kind, checked when on. A row
toggles its kind and the dropdown stays open; a click outside closes it. It
edits the same filter as the board Properties panel's chips (#2353),
through the same `PcbBoardMsg` messages, so the two always show the same
state. Kinds the board editor cannot pick yet are greyed with why, as their
chips are. Since #2373 Arcs picks free arcs, Texts strings, Pads free pads
as well as footprint pads, and Other dimensions (`PickKind::of`).

While any kind is off, the button carries a small accent badge at its
top-right corner with the number of kinds that are off (mockup row 108); there is no
badge while every kind is on. Only kinds the board editor can pick count, so
turning off a greyed kind (3D Bodies) does not change it; Rooms are picked
since #2457 and count. The badge is
a layer over the bar that takes no clicks
(`app/view/pcb_active_bar/badge.rs`).

## Align

The PCB Active Bar's Align button opens a dropdown of the Align rows (Align
Left, Right, Horizontal Centers, Distribute Horizontally, Top, Bottom,
Vertical Centers, Distribute Vertically, Align To Grid). They run the same
commands as on a sheet; on a board they line the selected footprints up by
their origins, as a sheet lines symbols up by their anchors
(`signex_engine::pcb::align`), as one undo step. A selected pad stands for
its footprint. Two footprints are needed (three to distribute; one for Align
To Grid, which snaps each origin to the board's grid). A locked footprint
refuses the whole run and the Messages panel says which.

## Active Bar tool groups {#bar-groups}

Between Align and Board Sketch the PCB Active Bar has one button per tool
group (#2392), from the table in `crates/signex-app/src/app/pcb_bar_groups.rs`:

| Group | Rows |
|---|---|
| Components | Component, Change Footprint |
| Route | Interactive Routing, Differential Pair Routing, Quick Route, Multi-Route |
| Tune | Length Tuning, Differential Pair Length Tuning |
| Via / Pad | Via, Pad |
| Copper areas | Polygon Pour, Pour Cutout, Slice Pour, Solid Region, Fill, Keepout, Repour Selected, Repour All, Unfill Selected |
| Copper drawing | Track, Arc |
| Dimensions | Aligned, Linear Horizontal, Linear Vertical, Radial (#2507), Diameter, Angular, Baseline, Datum, Leader, Center Mark (#2906) |
| Text | String |
| Graphics | Line, Arc, Full Circle, Rectangle, Text Frame |

Every board placement tool is a row of exactly one group, so the bar and
Place on a board (its Dimension submenu for the Dimensions group, its
Graphics submenu for the Graphics group) list the same
tools; Change Footprint is the Edit and board canvas menu row of #2366, and
the Tune rows are the length tuning commands of #2389 (palette, no menu row).

- **Button.** It shows and runs the row its group ran last; until then, the
  first row (Component for Components since #2505). A click runs it as its
  menu row does. It is drawn
  selected while one of its group's tools is armed on the board in the main
  window, as a schematic bar button is, and while its dropdown is open.
- **Dropdown.** A right-click on a group with more than one row, or a
  click on the corner triangle, opens its rows under a heading with the group's name in capitals (mockup row 108). The tools
  come first; a group's commands (Repour Selected, Repour All and Unfill
  Selected, Change
  Footprint) sit below a separator after them. The row the button shows is
  drawn current, with the accent-soft fill. A row runs its command and is
  greyed by the same gate as its menu row. A button with a dropdown has the
  corner triangle; a group of one row (Text) has neither. A
  click on the triangle opens the dropdown and a click elsewhere on the
  button still runs the row it shows (Caner, 2026-11-24, mockup row 108);
  Move and View work the same way. The triangle is its own button inside
  the bar button (`ActiveBarButton::on_chevron_press`); a greyed button
  ignores a click on it.
- **Glyphs.** Every button is an SVG glyph drawn in the bar's ink: Via, Pad,
  Dimension and Keepout use the board tool glyphs of their dropdown rows
  (`assets/icons/pcb/`), the via a ring around its drill hole and the pad a
  rounded SMD pad with its centre (mockup row 108). In Copper Areas, Polygon
  Pour, Pour Cutout, Slice Pour, Solid Region and Fill share one hatched-area
  glyph (`pcb/copper_area.svg`), on their rows and on the group button while
  it shows one of them; Keepout keeps `pcb/keepout.svg` and Room
  keeps its own glyphs (mockup row 108). The View button and the
  View dropdown draw each turn with an arrow that turns the same way; the
  half turn uses the clockwise arrow and Reset View Rotation has no icon.
  The clockwise arrow's direction comes from the #2503 icon fix.
- **Separators.** Components stands alone; Route, Tune, Via / Pad and
  Copper Areas form one run; Dimensions, Text and Graphics the next (mockup
  row 108). There is no Copper Drawing group (#2869): the Graphics Line and
  Arc draw a track and a track arc on copper, and Track and the copper Arc
  tool stay in Place on a board.
- **Last used.** A tool armed from the group's dropdown, Place, a key or the
  palette becomes the group's button; Component, which arms no tool, does
  so only from the dropdown. Each group's last row is kept in
  `prefs.json` under `pcb_bar_last_tools` (group key to command id), written
  off the update thread, so it outlives the session. A stored command that is
  not a row of its group reads as never used.

## Moving a component with its tracks

A drag or Edit ▸ Move of footprints takes the tracks connected to their pads
along (#2379). A track end follows when it lies on a moved pad's copper, on a
copper layer the pad reaches, and the track is on the pad's net: the contact
the ratsnest counts as connected (`pcb_geom::tracks_on_pads`). Only that end
moves; the other end stays, so the track stays joined to whatever it meets
there, and the track bends at one 45° corner when it has to (#2513, "Dragging
a track or via" below). The drop runs the footprint moves and the track edits as one batch
(`signex_engine::pcb::placement::move_commands`), one undo step. During the
drag the preview draws the carried footprints with those tracks at the
offset, and the ratsnest is read off the board as the drop would leave it,
so its lines stay on the carried pads. The tracks that follow are found once,
when the carry starts, and kept with the preview; each grid step only moves
them.

Only the drag and Edit ▸ Move take tracks along so far. Align, Distribute and
Align To Grid, the X and Y fields in Properties, and Turn and Mirror still
move the footprint alone and leave its tracks where they were. Turn and Mirror
need the track ends turned about the footprint, not shifted, so they need more
than the shift a move applies.

## Dragging a track or via

With no tool armed, a press on a track or via and a drag move it in one
gesture, selected or not (#2513); there is no click to select it first. A
press on a selected one carries the whole selection (#2870).

The tracks joined to a dragged track stretch: a track whose end lies exactly
on an end of the dragged track, to the nanometre, on its layer and net, moves
that end by the offset (`pcb_geom::tracks_on_tracks`). Its other end stays,
on a pad, a via or wherever it is, so it stays joined there. A joined end
that also lies on a pad or via that does not move stays: that track keeps
the pad or via and only the dragged track leaves it. A dragged via
takes the track and copper arc ends on it along the same way
(`pcb_geom::tracks_on_vias`, `arcs_on_vias`). A track carried whole, because
it is in the dragged selection, moves whole and is not stretched by an end. A
locked track is not stretched and stays where it is. With Ctrl held the
dragged track or via moves alone and nothing stretches.

The preview draws the dragged track with the stretched tracks where the drop
puts them, and the drop moves them all as one undo step
(`handlers::pcb_item_move`). A locked track, via, arc, string, dimension,
drawing or copper area does not move: the press carries nothing and
Messages says it is locked (`Move: track <id> is locked; nothing changed`).

### Locks

Tracks and vias (#2407), arcs, strings, dimensions, board drawings and
copper areas (fills, solid regions, polygon pours, keepouts and pour
cutouts, #2582) each store a lock. The header lock of their Properties
panel is live (filled while locked, a dash with "1 of 2 locked" for a
selection partly locked); a press locks or unlocks the selection as one
undo step, as do the board menu's Lock and Unlock rows and
`lock_board_items` / `unlock_board_items`. A pad's lock is its
footprint's; a free pad has none. A locked item refuses every edit but its
unlock (`lock::check_unlock_only`), a move or drag and a delete
(`lock::locked_names`), and its panel shows a warn callout with Unlock.
A locked pour still fills: Repour and Unfill reach it, while Shelve all
and Slice Pour leave it as it is. A locked radial dimension stays where it
is when its arc or circle moves. A board sketch re-bake keeps the lock of
the pours and drawings it bakes again. Stored as `locked = true` (only when
on), which writes `snxpcb/1.15` (docs/FORMAT_VERSIONS.md).

A stretched track stays at 0°, 45° or 90°, as a routed one does (Caner,
2026-11-25). When its moved end is still on one of those lines from its
fixed end, it stays one track. Otherwise it bends at one 45° corner: the
track keeps the leg at its fixed end and a new track, with its width, layer
and net, runs from the corner to the moved end (`TrackEnds::stretch`). The
corner follows the board's corner rule (45° end by default, the one a board
run picks and `prefs.json` keeps, #3495) when that bends at 45° (45° start or
45° end, with its flip). With the 90° or any-angle rule, the track leaves its
fixed end straight and turns 45° into the moved end
(`pcb_geom::stretch_rule`). The wires' rule is never read. The rule is read
when the drag or Edit ▸ Move starts. The dragged track's own ends move with it, so an end of it on a pad
or via leaves that pad or via.

The same corner applies to every track a move takes along by one end: the
tracks on a dragged or moved part's pads and on a dragged via bend as a
track stretched by a dragged track does (Caner, 2026-11-25). The drop builds
them with `signex_engine::pcb::placement::stretch_commands`
(`move_commands`, `move_vias`): a `ReplaceItems` of the tracks and an
`AddItems` of the new legs, one undo step. A track with both ends on what
moves moves whole, with no corner. The Command Log keeps the offset and the
corner rule of every drop (part, via, track, object or mixed selection), so
a Replay rebuilds it with the drop's own builder
(`handlers::pcb_item_move::drag_commands`) and bends the tracks as the drop
did, whatever the router's rule is by then (`docs/COMMAND_LOG.md`).

## Moving a designator or comment on its own

A press on a component's designator or comment drags that text alone
(#2368); the component and its tracks stay. The text follows the pointer
without snapping and the release is one undo step. A locked component, or
one that locks its strings, keeps its text where it is and Messages says
why. A click selects the text; a box or Select All takes the component, not
its text. The text keeps its place relative to the component, so it still
follows a later move, turn or flip. Agents use `set_footprint_text
document=<board> designator=<ref> text=designator|comment field=<field>
value=<v>` with `field` one of `x`, `y` (from the board origin, Y up),
`rotation`, `height` and `justify` (`left`, `center`, `right`). Rules:
`docs/RENDERING_RULES.md`, "pcb-footprint-text".

## Copy, cut and paste {#copy-paste}

Copy, Cut, Paste, Paste Special and Duplicate (#2361) carry every board
object a selection holds: components with their pads, tracks, vias, fills,
solid regions, pours, keepouts and pour cutouts, strings, drawings, free
arcs, free pads and dimensions (#3508). The rows, keys and menus are in
`docs/MENU_BAR.md`, "Edit clipboard on a board". The engine side is
`signex_engine::pcb::BoardClipboard`.

- **Where it lands.** The copy is held about the centre of its points
  (component origins, track ends, via centres, area corners, the points of
  the other objects) put on the grid. Paste puts that centre on the pointer,
  on the grid, and a click places it; Paste Special and Duplicate place it at
  once beside where it was copied. Every pasted object takes a new id and
  keeps its layer.
- **Nets.** A track, via, area, arc or pad keeps its net when the board has a
  net of that name, and has none otherwise.
- **Pours.** A pasted pour keeps its net, layer and settings. Its copper is
  not copied: the fill is worked out from the board after every edit
  (`pcb_geom::zone_fills`), so the pasted pour is filled where it lands,
  as a moved pour is. A pour that follows a Net Blanket is not carried:
  Update PCB keeps one pour per blanket (#2664). Neither is a pour whose
  blanket link only a later build reads (it is kept as a foreign key), as
  that build would see two pours following one blanket (#3549). Cut leaves
  a pour it did not carry on the board: it deletes what it copied, and the
  Messages panel says how many Net Blanket pours stayed and why
  (`pcb-cut-kept-blanket-pours`, #3575).
- **Missing layers.** A paste or duplicate is refused whole when the copy
  holds an item (an area, string, drawing, free arc, free pad, dimension,
  track or via) on a copper layer the board does not have; the Messages
  panel names the command and the layer (`pcb-paste-layer-missing`). Only
  copper is checked, as the Layer Stack adds and removes copper only.
  Footprints are checked too: a footprint's own layer, each copper layer
  its pads name and its copper drawings' layers (#3549). A pad is checked
  on the layers it names, so a through-hole part on the top and bottom
  copper (or the library's all-copper form) pastes onto a two-layer board.
- **Free pads** keep their number, as the Pad tool gives every pad the same
  number until it is changed.
- **Radial dimensions** follow the arc or circle they measure. Pasted with
  it, a radial dimension measures the pasted copy (a pad's rim or hole
  with the pasted part or free pad, #3611); pasted without it, it
  measures nothing and stays where it was pasted.
- **One undo step.** A paste is one `AddItems`; Cut is a copy and one
  delete, so a cut and a paste move the objects in two steps.
- The copy is held in memory only; it is never written to a file or to the
  system clipboard.

## Layer tabs

The strip under the board has a tab for every layer the Layers panel shows
that is not hidden, in the panel's order: the copper top to bottom, each
component pair's top then bottom layer, Board Outline, Margin, Dimensions,
Notes, ECO 1 and 2, Drill Drawing, the board's mechanical layers, then
Multi-Layer while it is shown (2026-11-18). Hiding a layer, by its eye in the
panel or its tab's Hide row, takes its tab away; Show layers ▸ or the eye
brings it back. The strip scrolls sideways when the tabs do not fit. A tab's
swatch is the layer's colour on this board.

## Layer tab menu

A right-click on a layer tab under the board opens its menu (#2379, #2394,
mockup row 104). Every row has one 16 px icon column, so the labels line up
whether or not a row has an icon:

- Hide <layer> (eye crossed out) and Highlight <layer> (every other layer is
  drawn dimmed; picking it again ends the highlight).
- Layer color..., Reset layer color and Reset all layer colors
  (2026-11-18), with the net colour menu's glyphs. Layer color... opens the
  Layers panel on Layers & Colors with that layer's colour card open under
  its row; it is greyed for the keep-out and mechanical layers, which have no
  colour row yet. A colour is saved with the board
  (`[board_options.layer_colors]`, `docs/PCB_BOARD_OPTIONS.md`), one undo
  step; the resets are greyed while there is nothing to reset.
- Show only this layer (eye) and Show all layers (no icon). Show only this
  layer makes the layer active and hides every other layer the Layers panel
  lists; the board outline and the Multi-Layer row keep their state, as in
  single-layer mode.
- Hide layers ▸ and Show layers ▸, no icon; the launcher of the open flyout
  keeps the current-row look, and pointing at the other one switches the
  flyout. A flyout has a HIDE or SHOW header, then All layers; then per kind
  (signal, plane, silkscreen, mask (solder mask and adhesive), paste,
  mechanical (board outline, documentation and mechanical layers)), after a
  line, a row for the whole kind and the layers of that kind the row would
  change, one by one: the shown ones under Hide, the hidden ones under Show.
- Layer stack... (layers icon) runs `board_layer_stack` (#2401) from the
  window the menu was opened in and is greyed exactly when that command is.
  Drill symbols... and Layer drawing order... are greyed with the reason as
  their hover text: neither editor exists yet.
- A TAB NAMES header over one switch, Short | Medium | Long, lined up with
  the labels; a click on a cell sets the style and closes the menu. Copper
  is named by its place in the stack (#2569): Long `L1 (Top)`, `L2`, ...,
  `Ln (Bottom)`, Short and Medium `L1` ... `Ln`. Other Short names are
  `TO` (Top Silkscreen), `TS` (Top Solder) and so on; a Medium mechanical
  layer is `Mech n`, and a technical layer keeps its long name.
- Show layer numbers, a checkbox in the icon column; a click anywhere on the
  row turns the numbers on or off and closes the menu. A number goes in
  front: a copper layer's place in the stack (1 is the top), a mechanical
  layer's index; technical layers have none.
- Flip board view (mirror icon), straight after Show layer numbers with no
  line between them: the board seen from below. The view is mirrored left to
  right (the turn of the view, #2316, still applies on top), board text
  reads mirrored, a box selection keeps its left-to-right and right-to-left
  meaning on screen, and within one emphasis the copper nearer the bottom is
  drawn over the copper nearer the top. The active or highlighted layer still
  draws last.

The rows change the view of the board in the window the menu was opened in;
only the colour rows change the board file. The tab names are per user
(`prefs.json`, `pcb_layer_strip`); the flip is the board view's, for the
session.

## Board canvas menu

A right-click on the board opens a menu that follows what is under the
pointer (2026-11-18). On an empty area with nothing selected: Find, Place ▸,
Undo, Redo, Paste, Paste Special, Select All, Board Sketch, the reuse block
Place rows and Toggle Ratsnest. On an object, or with a selection, Find
Similar Objects and the rows that act on it follow: with a selection Align ▸,
Cut, Copy, Duplicate, Move Selection, the turns and mirrors, Save as Reuse
Block, Delete, Board Shape and Keepout from Selection; Change Footprint, Swap
Pins, Swap Gates and Arrange in Box only with a footprint selected; Lock,
Unlock, Gloss Selected Routes and Add Teardrops only with a track or via
selected; Select Net and Highlight Net only when the selection or the object
under the pointer has a net; Cross Probe and Properties. Each row runs its
catalog command and is live by that command's own rule.

## Layer sets

The strip under the board is 28 px tall and lists the tabs of "Layer tabs"
above. The active layer's tab is filled with the soft accent and has the
accent bar along its top. When the tabs are wider than the window the strip
scrolls sideways with the thin scrollbar instead of widening the window
(mockup row 104). A layer token this build does not know has no tab, as it
has no row in the Layers panel (Caner, 2026-11-20).

The button at the left end of the layer tabs names the set the tabs list and
opens the set menu (#2394); it is drawn pressed while its menu is open. The
menu has a LAYER SETS header, then All Layers, Signal Layers, Plane Layers,
Non-signal Layers (every layer but copper), Mechanical Layers, then the sets
the user saved, each with a muted "saved" at the right, then Save current as
set... (plus icon) and Manage sets.... The set the view shows has its check
in the icon column. Picking a set shows its layers and hides every other
listed layer (the board outline keeps its state), and the tabs list only the
set's layers. An active layer the set hides moves into the set. All Layers
and Show all layers list and show every layer again.

Save current as set... turns the card into a name field; Enter or Save saves
the layers the view shows under that name (a set of the same name is
replaced) and shows it. Manage sets... lists the saved sets with Delete; it is
greyed while there are none. Saved sets are per user, in `prefs.json` under
`pcb_layer_strip`, and are offered on every board; a layer a board does not
have is left out when the set is shown there.

Every row is also a catalog command with typed operands: `show_layer_set`,
`save_layer_set`, `hide_layer`, `highlight_layer`, `hide_layer_group` and
`show_layer_group` name their board with `document` and are on the agent
channel; `delete_layer_set` and `set_layer_tab_names` change per-user
settings and name no board, so they are the person's own: never on the agent
channel, and a CLI run with no window needs `save` for them (#3686); `toggle_layer_numbers` and `flip_board_view` are
View menu rows; `edit_layer_color` opens the colour picker of the active
layer and `reset_layer_colors` gives every layer the palette colour again
(`set_layer_color` sets one, saved with the board). See `docs/COMMANDS.md`.

## Board view configuration

The Layers panel configures the board view (#2363, #2480, mockup row 103). The dock's title
bar names it; its body starts with two tabs.

**Layers & Colors**, top to bottom:

- The search row: the search field, which keeps the rows whose name holds
  the text; Used On, a toggle chip that lists only the layers the board has
  objects on; and the more button. When the search lists no row, the panel
  says "No layers match" with the text, and Clear empties the field.
- The more menu, opened in place under the more button; a click outside it
  closes it. Layer Sets: Save current as set... (a name row with Save and a
  close button opens under the search row; Enter saves too) and Delete
  current set... (live while the view shows a saved set; greyed, its
  tooltip says to show one first). Import... and
  Export... are greyed until a view can be saved to a file. View From
  Bottom Side, ticked while the board is seen from below, is the flip of
  the layer tab menu; a click flips the view and closes the menu, as the
  menu's other live rows do. Layer Stack... runs the Layer Stack command and opens
  the Layer Stack panel; it is greyed when that command cannot run, with
  the command's reason in its tooltip.
- The Active | Set row: the active layer's dot and name, a dropdown with
  the same choice as the layer tabs; and the set the view shows ("Set:
  All"), a dropdown of the built-in sets, then the saved ones. This is the
  one place a set is picked in the panel.
- All Layers: its eye hides every layer, or shows them all while one is
  hidden.
- The sections. Each header has a chevron that opens or closes it and a
  count of the rows it lists. The four layer sections also have an eye
  over the layers of the rows they list (a row the search or Used On
  leaves out is left alone): it is shut while every one is hidden, and a
  click shows them all while one is hidden, else hides them all.
- Signal and Plane Layers: the copper layers, each with its number in the
  stack and its type. The active layer's row has an accent bar, a soft
  accent fill and an Active pill.
- Component Layer Pairs: Top | Layer | Bottom, an eye and a colour dot per
  side, the bottom side mirrored. The rows map onto the named technical
  layers: 3D Body, Assembly, Component Outline (the fabrication layers),
  Courtyard, Designator, Silkscreen, Paste, Solder (solder mask), Adhesive,
  Fiducial and Keep-Out. Coating, Component Center, Tenting and Value have
  no layer yet and are not listed; they show once the board has a layer for
  them.
- Other Technical Layers: Board Outline, Margin, Dimensions, Notes, ECO 1
  and ECO 2. Other Layers: Drill Drawing and Multi-Layer (vias and
  through-hole pads); the section eye covers Drill Drawing, and the
  Multi-Layer row keeps its own eye.
  Drill Guide has no layer yet and is not listed.
- System Colors, closed until opened: the eyes of Connection Lines (the
  ratsnest) and the Origin Marker work; the other rows and the system
  colours are greyed.

A click on a layer's name makes it the active layer. A click on a colour
dot opens the colour card under the row, and the open dot gets an accent
ring: the 24 colours of the board palette (the open layer's colour is
ringed), a hex field (`#RRGGBB`) that recolours the layer as soon as it reads
as a colour, and, while the layer has its own colour, Palette color, which
gives it the palette's again. A swatch or Palette color closes the card, as
does the card's close button, a second click on the dot or a switch to
another board. An undo, a redo or a reset while the card is open puts the
layer's colour back in the hex field; a half-typed colour stays. The colour is an
override on top of the one board palette, saved with the board
(`[board_options.layer_colors]`), one undo step; the canvas (the Board
Outline colour draws the board edge too), the dot, the layer tab and the
board texts draw it. The Keep-Out dots are greyed: the board's keepout
regions keep the palette colour.

**View Options**: above the sections, Configuration is one labelled field
reading Default, greyed until presets exist. General Settings holds 3D
Off/On, Single Layer Off/On (Mono is greyed; the tooltip gives the full
name, Single Layer Mode), the Show Grid switch (a click on its caption
toggles the grid too) and the Orientation eye, which hides or shows the
orientation tile over the canvas (see "Orientation tile and Home View"
below). Object Visibility is a
grid of four columns under a header: eye, Object, Draft and Transparency (a
slider and its percent). All Objects comes first, in medium weight; while
the rows differ its eye is faded and Transparency reads Mixed. Then one row
per kind of object, each with an eye, Draft (greyed) and a Transparency
slider. Pads, Vias, Arcs, Tracks, Polygons, Regions, Fills, Texts, Rooms,
Dimensions and Keepouts can be hidden; a hidden kind is neither drawn nor
picked. Texts covers footprint texts, board strings and text frames, box and
all. A hidden room is not grabbed either (a press inside it starts a box)
and shows no corner handles (#2693, `docs/PCB_ROOMS.md`). Pads, Vias, Arcs (copper arcs; Tracks never fades them), Tracks,
Polygons, Regions and Fills can be drawn transparent; the other kinds show a
greyed slider. Mask and Dim Settings uses the same columns, so its percents
line up with the object rows; its sliders show what the view draws today
and are greyed. Additional Options is closed by default and its header
counts the options that are on; its eleven checkboxes are greyed until the
view can draw them.

Apart from the layer colours, all of this is the board view's state; nothing
else touches the board file. The view is kept per board, by its path, in the
user's `prefs.json` (`pcb_board_views`, #2480): the hidden layers, the active
layer, the Connection Lines, Multi-Layer, Origin Marker and Orientation Tile
eyes (#2508), Single Layer, View From Bottom Side, Used On, the layer set the
strip lists, the hidden kinds of object and their transparencies. A change is written after a
short quiet period and at quit; a board that opens again takes its kept
view. The layer highlight and Show only unrouted end with the board and are
not kept. Every greyed control, in the panel and in the more menu, says why
in its tooltip; the not-yet ones and presets are tracked in #2480. Every control has a catalog command that names its board with
`document`: `set_layer_visible`, `set_active_layer`, `set_layer_color`
(without `color`, the palette colour again), `show_used_layers_only`,
`set_object_visible` (`kind=all` for All Objects) and
`set_object_transparency` (`value` in percent), next to the layer strip's
commands above. `set_active_layer` takes only a layer the board has; any
other name is refused with the board's layers, in its own order (#4120).
A CLI run with no window is refused the ones that only change what a window
shows: `highlight_layer`, `set_object_transparency` and
`show_used_layers_only`. It runs the ones that show or hide, because
`select_all` leaves out what they hide.

## Orientation tile and Home View

Mockup row 194 (#2508), decided by Caner on 2026-11-25; the tile moved to
the bottom-left corner on 2026-12-02 (#3474). The bottom corners of the main
window's canvas hold a small cluster:

- The zoom pill (`- 100% + | Fit`) where it always sits, one body line in
  from the canvas edges. On a board the pill's percentage is a plain
  read-out: the zoom presets act on a sheet.
- Home, a one-button pill with the house glyph, a small gap (`Spacing::s`)
  left of the zoom pill and as tall as it. Its hover hint reads "Home View ·
  rotation 0°, Flip off, fit" ("Home View · rotation 0°, fit" on a sheet).
  While the board view is turned or flipped it carries an accent dot in its
  top-right corner.
- The orientation tile, in the bottom-left corner with the zoom pill's
  inset (one body line from the left edge, its bottom on the pill's), where
  a board view's axes start, in the pill's shell (raised fill, hairline
  border, button radius). The card is sized to what it draws: the arrows,
  the origin dot and the labels, with the pill's shell inset (3 px padding
  and the 1 px border) on all four sides, and the caption row under them
  when there is one (Caner, 2026-12-03). Two arrows start at an origin dot: +X
  in the theme's error tone, +Y in its ok tone, each labelled, so colour is
  not the only cue. The arrows turn with View Rotation and Flip Board View
  mirrors +X; the labels stay upright. The tile reads the same transform the
  board canvas draws with (`signex_gfx::view_rotation::ViewRotation`), and
  +Y points up at 0° because the board counts Y up from its origin.
- Under the arrows, a caption row names a view away from home: "90°" when
  turned, "Bottom" when flipped, "Bottom · 90°" with both. The angle reads as
  the status bar's View readout does (tenths of a degree, a whole number
  without its fraction). At rotation 0° with Flip off there is no caption
  row.

Home (the button, View ▸ Home View, or the `home_view` command, which has no
default key) sets View Rotation to 0°, turns Flip Board View off and runs Fit
All, in one step. Fit alone keeps the turn and the flip; Home always returns
to the top view. Like the turn, it is view state: no undo step and no dirty
mark. It acts on the main window's canvas.

A click on the tile does nothing; Home is the only way back. The View
Options tab's Orientation eye (General Settings) hides the tile and leaves
Home and the pill; the choice is kept with the board view, like the origin
marker, for the session.

The schematic canvas shows Home by its zoom pill and no tile: a sheet has a
fixed origin, no Flip and does not turn (Caner, 2026-12-02, #3474). Home
fits the sheet.

The footprint editor's canvas shows the tile in its bottom-left corner at its
own zoom pill's inset, with no caption row: it never turns. Its +Y points
down, as its cursor and pad positions read. In Sketch mode the mode bar
holds that corner and the tile is not shown.

The cluster is laid out against the canvas rectangle of the size the window
is drawn at (`Signex::canvas_bounds_sized`), so it stays inside the canvas
beside an open right dock at any dock width (#2911). On a board that shows
its layer strip the cluster sits above the strip, so no overlay covers a
layer tab (#3474). The tile and Home show in the main window only, not on a
board shown in 3D or in Board Sketch.

A board fits to its outline when its tab first shows: a new board, a board
opened in front, and a board opened behind another tab the first time its
tab is picked (#3474). It uses the Fit All path; a board with no outline and
nothing on it yet fits the empty board area the canvas draws.

## Reading a board

Measure, Find and Replace, Find Similar Objects and the nets work on a board
as on a sheet (#2403). The numbers and matches come from the domain crates
(`pcb_geom::edge_gap`, `pcb_geom::net_reports`,
`signex_engine::pcb::{find, similar}`); the app keeps the view in step.

- **Measure Distance** (`measure_distance`, `Ctrl+M`): the first click marks a
  point, snapped like a placement tool's, and the object under it; the ruler
  follows the pointer to the second click. The Messages panel reads the
  distance with dx and dy in the display unit (X right, Y up, as the
  coordinate readouts count; measuring upward gives a positive dy) and, when
  both clicks landed on
  an object, the gap between them edge to edge (copper, footprint body or
  area outline). The ruler stays until the next first click; Esc drops the
  first point, then ends Measure.
- **Find and Replace** (`find`, `find_and_replace`): with a board in view the
  dialog searches its designators, values, footprint names and net names,
  without case. A result selects what it names (a footprint, or the net's
  tracks, vias and pads) and frames it. Replace writes designators and values
  as one undo step; net and footprint results are left as they are, and the
  Messages panel says how many.
- **Find Similar Objects** (`find_similar_objects`): the seed is the object
  under the cursor, else the one selected; the dialog lists its properties
  (kind, value, footprint, designator prefix, layer, width, size, drill, pad
  shape, net) and Select N selects every object of the board that matches
  the ones set to Same; the button counts them.
- **Select Net** and **Highlight Net** (`select_board_net`,
  `highlight_board_net`): the net `net=<name>` names, else the net of the
  selection or of what is under the cursor. Select puts its tracks, vias,
  pads and areas in the selection; Highlight draws its copper bright until
  it is run again for that net or Esc is pressed. Neither changes the
  board. A name the board does not have is refused. Highlight Net only works
  in a window: a headless run refuses it (#2326).
- **Ratsnest width** (#3983, DECISIONS 2026-12-16): the ratsnest is drawn a
  fixed width on screen, the same at every zoom: Preferences ▸ PCB ▸
  Display ▸ Ratsnest width, 0.5 to 3 px in tenths, default 1 px
  (`pcb_ratsnest_tenth_px` in `prefs.json`). The width is in logical pixels,
  so a display scale above 100 % widens it in device pixels. The board shows
  a new width as the slider moves; Save keeps it and a discard puts the
  saved one back. Its lines carry `LineSegment::STYLE_SCREEN_WIDTH`, which
  the canvas, the scene replay and `line.wgsl` honour; a picture of the
  board (`render_view`) draws them 0.12 mm per pixel, as wide as before.
- **Dim other nets** (#2514, DECISIONS 2026-11-25): the board keeps some
  nets bright and draws the tracks, arcs, vias, pads and zones of every
  other net, net-less copper included, dimmer by Preferences ▸ PCB ▸
  Display ▸ Dim other nets (0–100 %, default 50 %, `pcb_dim_others_percent`
  in `prefs.json`). The nets in focus (`Signex::board_focus_nets`), first
  that applies: the highlighted net; the net of a track run or route being
  drawn (every member of a pair or bus route); the nets of what a drag,
  Move, paste or part carries (`pcb_geom::nets_of`; a footprint brings its
  pads' nets); the net set in the form of an armed Via, Pad, Arc, Track,
  Fill, Solid Region or Polygon Pour tool. No net (0) is never in focus.
  `refresh_pcb_highlight` draws the board scene again whenever that set or
  the amount differs from the drawn one, so a tool or carry starting or
  ending, Esc included, and Save of a new amount repaint it; the board
  under a drag preview keeps the focus, the ghost on the cursor is never
  dimmed. A highlight is board-wide; a tool or carry counts only in the
  window it runs in (`board_focus_nets(path, window)`), so the same board
  shown in the main window and an undocked window dims each for its own
  tool. Copper is dimmed by its net (`BoardPaint::net_opacity`), on top
  of the View Options transparency of its kind.
- **Net Inspector**: lists the board's nets (see `MENU_BAR.md`, "Tools ▸ Net
  Inspector").

Agents and the CLI read the same answers with `measure_board`,
`query_board_nets` and `find_similar_items` (`CLI.md`, "Board queries").

## Board Tools

Nine Tools rows edit the board in view (#2408, #2409, #3499); the menu side is in
`MENU_BAR.md`, "Tools: board edits". Each builds its edit in
`signex_engine::pcb::board_tools` from geometry in `pcb_geom` (integer nm)
and runs it as one board undo step. The same command with operands acts on
the board an agent or the CLI names by `document`, on items named by uuid
(`id`, `ids`) or by point (`start`, `end`), and answers with what it did:
the uuids added, removed and changed, and how many places it left out.
Copper keeps the clearance the board's setup, its project's net classes and
the written DRC rules ask for between two nets: the rules a check of the
board applies (`board_design_rules`), read per net pair
(`DrcRules::net_pair_clearance`, a class-pair rule included; a rule for one
object pair takes no part, since the tool knows only the nets), measured
between pads (free pads #2373 included), tracks, free copper arcs and vias,
each at its size on the layer (#2401), as the design rule check measures it,
so the result adds
no clearance or short finding. Fills, Solid Regions and teardrops of other
nets are kept clear too; pours are
not obstacles, since a pour's fill clears new copper of other nets. Two
items on no net count as different nets here, the safe side. A board setup
clearance the geometry cannot hold refuses the copper tools (stitching,
teardrops, gloss) instead of guessing a value. The work runs on the update thread,
like Align. A refusal says why in Messages and changes nothing.

### Via Stitching

`stitch_vias` fills an area with vias of one net on a square grid. From the
menu the area is each selected Fill or Solid Region, or, with nothing
selected, every polygon pour that has a net, and the net is the area's; a
selection with no area in it is refused; the grid step is the smallest
multiple of the board's snap grid that is at least 2 mm. With operands the
area is a zone (`id`) or a rectangle (`start`, `end`), `net` names the net by
name (needed for a rectangle or a zone with no net) and `pitch` the step in
mm. A pour is stitched over its computed fill, any other zone over its
outline less its holes.

A via goes on a grid point (a multiple of the step, so a second run lands on
the same points) when its whole disc lies inside the area, inside the board
outline and clear of the board sketch's cutouts and mounting holes by the
board clearance, clear of copper of every other net on any layer (no net
counts as another) by the clearance, clear of pads and vias of its own net,
and outside every keepout that forbids vias. Vias take the board's via size
(`PcbSetup` diameter and drill). A step smaller than the via is refused, and
so is an area where no via fits. Stitching an area again adds nothing.

### Teardrops

`add_teardrops` adds a teardrop where a track enters a pad or via of its own
net on the track's layer: a straight-sided taper along the track's line,
from a base across the track at the point nearest the pad's centre out to
the track's width, one radius past where the track leaves the pad or at the
track's far end when the track is shorter. The base reaches 0.9 of the way
to the pad's (or via's) inscribed edge on the nearer side, so a track that
enters off centre or at an angle keeps both sides on it. Those are the
defaults of the board's teardrop rule (below), which can change both and
leave pads or vias out. It is
a zone with `fill_type = "teardrop"` on the track's net and layer, solid
copper like a Solid Region. A track as wide as the pad gets none. A teardrop
that would come closer than the clearance to another net's copper, or meet a
keepout that forbids routing, or pours or copper (as the design rule check
reads a solid copper zone, #4357), is left out and counted in Messages. Adding
removes the old teardrops of the same nets first, so running it twice leaves
the same board. `remove_teardrops` removes them. From the menu both act on
the nets of the selection, or every net with nothing selected; with operands
on the net `net` names, or every net.

Teardrops are not tied to their track: moving or deleting the track leaves
the teardrop where it was until Teardrops runs again.

### Teardrop rule

The board carries one teardrop rule (`BoardOptions::teardrops`,
`signex_types::pcb_teardrop_rule`) that Add Teardrops reads:

| Field | Default | Meaning |
|---|---|---|
| `pads` | on | pads of the track's net take teardrops |
| `vias` | on | vias of the track's net take teardrops |
| `width_share` | 0.9 | how far the base reaches across, as a share of the pad's inscribed radius on the track's nearer side; above 0, at most 1 |
| `length_share` | 1.0 | how far the tip runs past the pad's edge, in pad radii; above 0, at most 4 |
| pad overrides | none | a pad set `on` always takes a teardrop, `off` never, whatever `pads` says |

A track end that sits in both a via and a pad takes the via's teardrop
when vias take them, else the pad's. A pad or via the rule leaves out is
not counted as skipped. The default rule is what Add Teardrops did before
the rule existed. A rule other than the default is saved as
`[board_options.teardrops]` and the board writes `snxpcb/1.12`
(`docs/FORMAT_VERSIONS.md`); pad overrides are keyed by pad uuid.
Changing the rule does not move teardrops already on the board: run Add
Teardrops again.

`set_teardrop_rule document=.. [pads=..] [vias=..] [width_share=..]
[length_share=..]` sets the fields given and keeps the others; a share out
of range is refused. `set_pad_teardrop document=.. ids=.. teardrop=on|off|rule`
sets the pads' own setting, `rule` going back to the rule; an id that is
not a pad of the board refuses the whole edit. Each is one undo step and
answers with the rule (`teardrop_rule`: `pads`, `vias`, `width_share`,
`length_share`, `pad_overrides`) or the pads (`pads`: `id`, `teardrop`,
`takes_teardrop`). No panel shows the rule yet; there is no mockup row for
it or for a pad's Teardrop row.

### Pad mask and paste expansion

A pad's solder mask opening and paste stencil opening are its copper grown
by an expansion (#3228, `signex_types::pcb_pad_mask`). An expansion is a
length every edge moves out by (negative shrinks the opening) or a
percentage of the pad's size on each axis: -40 % makes an opening 60 % of
the pad's width and height. A percentage is from -100 % to 100 %; an
opening shrunk to nothing opens nothing.

The board's value rule (`BoardOptions::mask_expansion`) gives every pad its
solder and paste expansion; a board without one has none, as before the
rule existed. A placed pad may set its own (`Pad::mask`); placing a library
footprint sets it from the footprint pad's margins (#4263).
`PcbBoard::pad_mask_value` is the one resolver: the pad's own value, then
the rule's, then none. Gerber, ODB++ and IPC-2581 openings, the 3D view's
mask, the DRC mask sliver check and the Pad panel all read it, so the panel
shows what is fabricated. The DRC expansion range check measures a pad's
own value as its opening's edges move: a box pad by its smaller per-edge
growth (it opens per axis); a custom pad by the edge movement its outline
is offset by (`MaskValue::edge_mm`, #4327: a length itself, a percentage
its per-axis movement nearest zero over the pad's size on each outer face
it has copper on, #4335: a pad with no copper token on its footprint's
side, a drilled pad on both). A pad that follows the rule has no value of
its own to check. A grown pad keeps
its shape. A rounded rectangle's corner radius grows by the same edge
movement (#4429): the copper radius plus the expansion (`edge_mm`, so a
percentage its movement nearest zero), as the outline offset by it would
be, clamped to 0 (a shrink past the radius opens sharp corners) and to
half the opening's short edge. The radius is set from the pad's size on
the face the opening is drawn on. Before #4429 the corner ratio was kept,
so the radius scaled with the grown box (0.4008 mm in place of 0.4516 mm
for a 1.4 x 2.6 mm pad at ratio 0.25 grown by 0.1016 mm).

A custom pad's opening is its outline offset by the expansion, on each
face (#4311): a positive value grows it outward, a negative one shrinks
it, every piece of an outline that shrinks apart opens, and an outline
that shrinks to nothing opens nothing (the face is covered in the mask
image, the test netlist and the 3D view alike). Zero leaves the outline
as drawn. The offset is the one pours use (`pcb_geom::offset`): grown
corners are rounded, 64 points to a full turn. A percentage moves the
outline by the per-edge movement nearest zero over the pad's size on
that face (the smaller growth, or the smaller shrink), so a percentage
never moves the outline further than the box's shorter-moving edge; a
thin outline can still vanish while its box stays open. Per-layer sizes
do not reshape the outline: they decide whether a face opens and, for a
percentage, the size it is taken of. A piece that is not a simple
outline (two lobes meeting at a corner) is left out. A grown outline that
closes round a gap opens over the gap as well, since a pad holds one
ring. The mask sliver check measures the web between two pieces of one
pad too, as one finding naming that pad.
`PcbBoard::pad_box_opening_on` sizes only the pad's box and keeps a
custom outline. `pcb_geom::pad_openings_on` is the one
rule: the mask and paste images, the test netlist, the 3D view and the
mask and silkscreen checks all read it. Open question: which join an
imported board's source design uses for a grown custom opening (rounded,
as here, or mitred) is not known. A trapezoid pad's opening is its
corners rebuilt from its grown width and height with the same edge
difference, not an offset.

In the Pad panel (mockup row 97), Source Rule shows the value the rule
gives the pad, read-only; Manual starts at that value and Expansion edits
the pad's own one. A bare number is read in the unit shown; `%` or `mm`
after it picks the unit. Each change is one undo step; Rule drops the
pad's value. A free pad follows the rule: its Source is inert. The rule is
board data saved in `[board_options.mask_expansion]` and a pad's value in
the `mask_expansion` pad cell, both under `snxpcb/1.17`
(`docs/FORMAT_VERSIONS.md`). No panel or command edits the rule yet; it is
set in the file.

### Pour properties

A polygon pour's fill priority and island removal are set in its
Properties (Priority, Remove Islands, Remove Dead Copper) and in the
Polygon Manager. A higher priority fills first and keeps its copper where
pours of other nets overlap; Remove Islands drops copper pieces smaller
than the area given (mm², 0 keeps every piece); Remove Dead Copper drops
pieces that touch no copper of the pour's net (`pcb_geom::zone_fill`).
`set_pour_properties document=.. ids=.. [priority=..] [islands_below=..]
[neck_width=..] [dead_copper=..] [edge_clearance=..]` sets the same fields
from operands as one undo step; priority is a whole number from 0, the area
and the neck width (mm) are not negative or infinite, and every id must be a
polygon pour. `edge_clearance` is the pour's own board-edge clearance in mm,
from 0, or `rule` to clear it (#4380, below). It answers with `pours`: `id`,
`priority`, `islands_below_mm2`, `neck_width_mm`, `dead_copper`,
`edge_clearance_mm` (`null` when the pour follows the edge rule).

A pour's own Edge Clearance (#4380), the row under Clearance in its
Properties, is the gap it keeps from the board outline when it fills, in
place of the gap the board's edge rule sets for it: larger or smaller, and
0 fills up to the outline. Empty follows the rule again. Every fill that
keeps the edge gap reads it (`pcb_geom::EdgeGaps::of_zone`): the canvas,
Repour, the fabrication outputs, the board PDF, Compare with board, the 3D
view and the glTF export, Via Stitching and route gloss's island check; on
a panel each copy's pour keeps it from its own copy's outline. The design
rule check holds the pour to the same value (maintainer decision of
2026-12-28): smaller or larger than the rule, and with no edge rule on the
board too, so the fill and the check agree; 0 checks nothing for that
pour. Tracks, pads and the rest of the board's copper keep the rule. A
value past 1 km, which the geometry cannot hold, is refused. A board using
it is saved as `snxpcb/1.26`; one with no pour setting it saves as before.

### Gloss

`gloss_selected_routes` shortens the selected tracks. Where exactly two
selected tracks of one net, layer, width and attributes (mask, tenting,
end caps, kept columns; #3498) meet at a corner that no other track or
copper arc end, pad, free pad or via shares, the two become one straight
track between
their far ends, when that track keeps the clearance to other nets' copper
and stays out of keepouts that forbid routing, and still touches every
copper of its net that touched either track (a branch ending mid-track, a
via, a pad, an area); otherwise the corner stays. It repeats until no corner
can go, trying corners in position order. The first track keeps its uuid
and takes the new end; the second is removed. Route ends never move, so
nothing a route connects comes loose. Nothing to cut is refused. It does not
read the interactive router and makes no 45° bends; it only removes corners.

### Board Shape from Selection

`board_shape_from_selection` makes the selected lines the board outline when
they close one loop end to end (ends join at the same nm point, in any order
and direction). The lines stay. Open lines, a branch and several loops are
refused, saying where the path opens. While the board sketch owns the outline
the row is refused: the outline is changed in Board Sketch, whose backdrop
shows the outline set here. Only tracks are lines on a board today; board
arcs and graphics lines cannot be selected yet. To set the outline from
numbers, with nothing drawn, use `set_board_outline` ([CLI.md](CLI.md),
"Board outline").

### Keepout from Selection

`keepout_from_selection` turns a selected Fill, Solid Region or pour into a
keepout over its outline on its layer, keeping its uuid (its holes and net
go). With no area selected, selected lines on no net that close one loop on
one layer are replaced by a keepout over that loop; lines that carry a net
are routed copper and are refused. The layer rule is the Keepout
tool's: a copper layer keeps that copper clear, a keep-out layer its side's
outer copper; other layers are refused, and so is an area that already is a
keepout.

### Arrange in Box

`arrange_in_box` arms a box for the selected unlocked components; two clicks
on the board (on the non-components grid) set its opposite corners. The
components are packed inside it in rows from its top-left corner, tallest
first, each origin on the components grid counted from that grid's origin,
0.5 mm apart and from the box
edge, by their bounds as placed (turned and mirrored). Components that are
not selected are not avoided, even inside the box. A box too small is refused
and nothing moves. Esc drops the box. With operands `ids` names the
components and `start` and `end` the box.

### Remove Unused Pad Shapes and Restore Pad Shapes

A via or a plated through-hole pad has a ring on every copper layer it
spans (#3499). `remove_unused_pad_shapes` takes the ring off the inner
layers where nothing of its net connects: no track, arc, pad or via of the
net touches it there, and no zone of the net covers it (its outline, filled
or not). The plated barrel and its clearance stay. Include outer layers
(vias) also takes a via's top and bottom rings; a pad keeps its outer rings.
Locked vias and the pads of locked footprints are left and counted.
`restore_pad_shapes` puts removed rings back, on every layer or on the
layers picked (`layers`, copper layers of the board; another name is
refused with the board's copper layers, #4120). The removed layers are
stored per via or pad, so nothing is lost, and a later connection of the
net on a removed layer brings that ring back in the same undo step.

From Tools (or the palette, or the board's right-click menu) each opens a
dialog on the board in view (`app/board_pad_shapes/`): the scope (the whole
board, the vias, pads and footprints selected when it opened, or the nets
ticked in its list, the selection's nets ticked first), the items (vias,
through-hole pads or both), Include outer layers (vias) for Remove or the
layer pick for Restore, and a preview table of the via and pad rings per
copper layer the run would change
(`board_tools::unused_pad_shapes_preview`; Restore's from the edit it would
build). Nothing changes until OK, which runs the whole run as one undo step
and says per layer in Messages how many rings it changed. A board edited
while the dialog is open gets a new preview before OK runs. With operands
`ids`, `nets` (names, comma separated) and `kinds` (`vias`, `pads`, `both`)
set the scope, `include_outer` the outer layers and `layers` (copper layer
tokens) Restore's layers.

## Pin and gate swap

Swap Pins and Swap Gates (#2410) trade connections inside one component. On
the board menu they are live with two pads of one unlocked component
selected: Swap Pins trades the nets of those two pads, Swap Gates trades the
gates they belong to. As commands with operands, `swap_pins document=<board>
ids=<uuid> pins=<a>,<b>` and `swap_gates document=<board> ids=<uuid>
units=<a>,<b>` do the same, are on the agent channel, and answer with the
pads whose nets changed (`pads`: pad, from, to) and the sheet that followed.

The component is named by `ids`, its uuid, or by `designator=<ref>`, exactly
one of the two (#2326). Both, or neither, is refused; so is an `ids` naming
more than one item, or a uuid that is no component of the board
(`board-target-unknown`). A blank `designator` counts as not given. The board
menu names the clicked component by uuid, so it acts on that component even
where another one shares its designator.

Which pins and gates may trade is the part's own rule, read from two
parameters of its placed units: `Pin Swap Groups` lists groups of pin
numbers and `Gate Swap Groups` groups of unit numbers, groups split by `;`
and members by `,` (`1,2;5,6,7`: pins 1 and 2 trade, and any two of 5, 6 and
7). A part without the parameter allows no swap. The component's own Pin
Swapping (pins) or Part Swapping (gates) switch in its Component view must
be on as well.

The board and the schematic change as one undo step, the board step and the
sheet step sharing one undo group, as a footprint swap does (#2366):

- A pin swap trades the nets of every pad of each number
  (`signex_engine::pcb::pad_swap`) and moves what ends on one pin's tip on the
  sheet (wire ends, labels, junctions, no-connect marks) to the other pin's
  tip, and back (`signex_engine::part_swap::rewire_pins`).
- A gate swap pairs each pin of one gate with the pin of the other drawn at
  the same place, trades those pad nets, and trades the two placed units'
  unit numbers, so every wire stays where it is and each net moves to the
  other gate's pin.

It is refused, with nothing changed and the reason in Messages, for pins or
gates outside one swap group, a locked component, a pad whose net is locked,
a part with no schematic link or whose sheet is closed or read-only, a pin
tip that meets the middle of a wire or another pin, a rewired wire that would
then cross a pin or a wire end and join nets, gates that do not draw the same
pins in the same places, a part whose gates are on more than one sheet, and
for Swap Gates on two pads of one gate. Pads that already share their nets
change nothing and say so.

### Started on the schematic

The same swaps can start on the sheet (#1261), by the part's same swap groups
and the same sheet rewiring (`signex_engine::part_swap::swap_on_sheet`).
Only the sheet changes, as one undo step of that sheet; the board is left as
it is until Update PCB, whose change list then gives each pad the net its pin
now has (Pad nets rows), like any other schematic edit. The footprint's Pin
Swapping and Part Swapping switches are not read: they hold back swaps made
on the board.

- **Swap Pins** (`swap_schematic_pins`): on the sheet right-click menu, Part
  Actions ▸ Swap Pins swaps the clicked pin of the selected part with the one
  other pin of its pin swap group. A group of three or more asks which pin,
  and the row stays greyed; name both with operands.
- **Swap Gates** (`swap_schematic_gates`): Part Actions ▸ Swap Gates swaps
  two selected units of one part, or one selected unit with the one other
  gate of its gate swap group placed on the sheet.
- With operands, `swap_schematic_pins document=<sheet> pins=<a>,<b>` and
  `swap_schematic_gates document=<sheet> units=<a>,<b>` name the part by
  `ids` (one placed unit's uuid) or `designator`, exactly one, and answer
  `{document, designator, kind, swapped, pairs, changed}`: `pairs` lists each
  pin with the pin it traded with, `changed` is `false` when nothing ends on
  either pin. Both are on the agent channel; an edit list does not carry
  them yet.

Refused, with nothing changed and the reason in Messages: pins or gates
outside one swap group, a locked unit of the part, a read-only sheet, a gate
not placed on the sheet, gates not drawn alike, and anything the rewiring
refuses (a pin tip in the middle of a wire or on another pin, a locked wire,
a rewired wire that would join nets).

## Design reuse blocks

A reuse block (#2410) is a placed and routed group saved once and placed
again on another channel of the same circuit, with its tracks and vias.

- **Save**: Save as Reuse Block on the board menu (live with board objects
  selected) saves the selection's footprints, tracks and vias as a block named
  after its designators (`R1-U1`). `save_board_reuse_block document=<board>
  name=<name> ids=<list>` names the block and lists designators or footprint,
  track and via ids. Zones, drawings and texts are not carried, and every
  footprint must be linked to a schematic part. The block is re-based so its
  first designator sits at the origin.
- **Storage**: per project, one file per block,
  `<project folder>/reuse-blocks/<name>.snxpcb`, a board file holding the block
  alone, written off the update thread. A name is letters, digits, spaces,
  `-`, `_` and `.` inside, at most 64 characters, and not a name the system
  keeps for a device (`CON`, `NUL`, `COM1`, ... with or without a dot after
  it). Saving a name again replaces that block. A block file that could not
  be read (a merge conflict, no access) is never replaced: a save under its
  name, in any case of its letters, is refused with the file and the reason,
  and another name can be used. The file is read again right before it is
  written. One that turned unreadable meanwhile is left as it is, and so is
  one that appeared since the blocks were read; the next save reads the
  folder first and then replaces a file it could read. With operands the
  command answers when the file is written or is not, with the block or the
  reason; a save from the menu is reported in Messages. A save that waits for
  an earlier write of its file also gets its answer when a later save takes
  its place, its project closes or the project folder is renamed. An agent or
  the CLI reads the cause of an unreadable file; the reader's own text is
  said in Messages. A block whose file was not written can still be placed
  until Signex closes. The file is written through the document store, so the
  project's folder must be bound. A name that differs
  from a block's only in case is refused, since a case-blind file system
  would overwrite that block's file. The case check needs the project's blocks
  on disk, so a save before they are read reads them first (the menu saves
  once they land; with operands it answers once they land), and a save is
  refused when the folder cannot be listed. A folder that could not be
  listed is listed again on the next save or place, and when a board menu
  next opens. A save is refused while the project folder is being renamed,
  and a project folder rename waits while a block file is being written.
  One block file is written one save at a time: a save while its file is
  being written waits for that write to land, and a later save replaces a
  waiting one, so the file holds the last save. A waiting save whose project
  folder is being renamed, or was renamed, when its turn comes is not
  written, and Messages says so.
  If the file cannot be written the block can still be placed until Signex
  closes, and Messages says so.
- **Place**: the board menu lists one Place Reuse Block "<name>" row per
  block of the project, live with one unlocked component selected: the
  anchor. The project's blocks are read once, when a board menu first opens.
  The row closes the menu and acts on the board of the window it was in,
  around the clicked anchor by its uuid. It reads no blocks: the block kept
  in memory is placed at once, and a missing one, a failed read, or blocks
  not read yet, are refused at once, each with its own reason.
  `place_board_reuse_block document=<board> name=<name> ids=<uuid>
  [degrees=<turn>]` does the same; the anchor is named by `ids` or by
  `designator=<ref>`, exactly one, as for a pin swap. While the project's
  blocks are not read yet it reads them first and answers when they land.
  A block whose file could not be read is refused with the file and why, not
  as a missing block; once the file is repaired the next command reads it
  again. So is every block while the block folder cannot be listed.
  Without operands from the palette or a key it does nothing and says what
  it needs.

Placing finds each block footprint's counterpart through the schematic: a
part of a sheet placed more than once keeps its unit ids in every placement,
so the counterpart is the footprint linked to the same units on the anchor's
sheet placement. The anchor keeps its place; the other counterparts are moved,
turned and put on the block's side around it, the whole turned by `degrees`,
and the block's tracks and vias are added with new ids on the nets their pads
reach (`signex_engine::pcb::reuse_block`). It is one undo step. It is refused
for an anchor that is not part of the block's circuit, a block footprint
with no counterpart on the anchor's channel, a locked counterpart, and a
block net whose pads reach two different board nets. Updating placed copies
when a block changes is not built yet.
