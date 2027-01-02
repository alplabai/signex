# Update PCB from schematic

The Update PCB dialog brings a project's board in line with its schematic
(#1312). The change list itself (which rows exist, which start ticked, what
blocks a row) is `signex_engine::pcb::eco`; this page is the dialog, its
entry points and New PCB. Code: `crates/signex-app/src/app/update_pcb/` and
`crates/signex-app/src/app/view/dialogs/update_pcb/`.

## Entry points

All of them run the one command `update_pcb_from_schematic` (mutating,
undoable):

- Design ▸ Update PCB Document `<board>` on a schematic, Design ▸ Import
  Changes From `<project>` on a board ([MENU_BAR.md](MENU_BAR.md)), in the
  main window and in an undocked window's own menu bar;
- the command palette and any key a profile binds to it (none by default);
- the Projects tree's project row, Update PCB Document, for the clicked
  project;
- headless, CLI and the agent channel (#2470):
  `update_pcb_from_schematic [document=<project, sheet or board>] apply=true`
  executes the rows ticked by default without a dialog, and `dry_run=true`
  lists them and changes nothing; both answer with the change list as JSON
  ([CLI.md](CLI.md), "Update PCB from schematic"). Without either, or while
  the dialog is open, it is refused; the dialog does not open over a run
  that waits for its list.

From the menus and the palette the project is the one that owns the
document in view; from the Projects tree, the clicked one; from operands,
the one `document` names, else the active project (the one opened last,
not the tab in view; with one project open and none active, that one).
When the active project has no board, or several projects are open and
none is active, the run is refused and lists the boards to name; another
project's board is never updated in its place (Caner, 2026-11-25). The
agent channel always
needs `document`: its gate acts only on a named document. When the board
is not open, it is opened first and the list is read once it is.

## The dialog

The dialog's header and footer stay put; the table scrolls between them, so
it works in a short window (#2371).

- **Header**: the title, with the project and the board on a second line.
- **Summary chips**: `Add n`, `Change n`, `Remove n` and `Problems n` (in the
  warning look when there is one). Clicking a chip lists only that kind;
  clicking it again lists every row. A pad that gets its first net is an Add
  and one that loses its net a Remove, so a new board lists only Adds. Next
  to the chips, **Show problems only**. An empty list says "Nothing to
  change".
- **Banner**, when something stands in the way:
  - no board in the project: **Create PCB** (New PCB, below), after which the
    list is read for the new board;
  - the list is stale (the board moved past the list's revision, or a sheet
    it read was edited): **Refresh**;
  - a branch was switched, or a document of the project was read again from
    disk, after the list was read: Execute is off, and the reason names the
    document (#4445). The list is not made again by itself, because the ticks
    are the user's choice; **Refresh** reads again and keeps them;
  - the board's tab closed with unsaved edits (parked): Execute is off,
    **Reopen** gives the board its tab back;
  - the board opened read-only (a newer format): Execute is off, with the
    reason.
- **Table**, one line per row: tick, Action (an icon and Add, Change or
  Remove), Object (a designator, a net, or a pad as `R1.2`), Detail (the
  footprint, with the value unless it is the `*` placeholder, or old → new)
  and Status. Hovering the Object shows the whole change as a sentence.
- **Status** is blank until Validate passes, then a green check on every
  row that applies. A ticked row that needs an unticked one reads Skipped.
- **Groups**: Components (every footprint row: add, remove, change,
  designator, value, link), Nets, Pad nets and Net Blanket pours (the pours
  the schematic's Net Blankets ask for, #2664;
  [SCHEMATIC_DIRECTIVES.md](SCHEMATIC_DIRECTIVES.md), "Board pours"). Each folds behind a chevron,
  and has a box: solid accent with a white tick when every row that can be
  ticked is, solid accent with a white dash when some are; a click ticks them
  all, or unticks them all when all are ticked. Its
  `n of m` counts the ticked rows of those that can be ticked. A group with a
  problem starts open; a clean group with more than ten rows starts folded.
- **Problems**: a row that cannot be ticked is greyed, unticked, and shows
  the problem in short in its Status (the full reason as the tooltip) with
  what fixes it: **Choose footprint...** for a part with no footprint,
  **Annotate...** for a part that is not annotated or shares its designator,
  and the Cross Probe icon to show an unplaced part on its sheet. Annotate
  and Cross Probe close the dialog.
- **Notes** under the rows (an unreadable sheet, a pad that loses its net or
  lock, a kept unlinked footprint).
- **Footer**: the last Validate's verdict ("Validated: every ticked change
  applies to the board." with a green check, or what blocks it), Close, Report... (the list as text,
  written where the user saves it), Validate (runs the ticked rows on a copy
  of the board) and Execute, which names how many changes it applies and is
  off when none is ticked.

Keys: Space ticks or unticks the row last clicked, Enter executes, Esc
closes. The footprint picker over the dialog keeps Space and Enter.

### Choose footprint

Choose footprint... opens the footprint picker (every open library's
footprints). The pick is set on the part's sheet, on every placed unit, as one
undo step; the sheet comes forward and the list is read again, so the row
re-checks. A part whose library row offers the footprint (its default or an
alternate) is built with that binding, as Properties does. Any other part,
one with no row or whose row offers no footprint, names the footprint itself:
its footprint text becomes `<library uuid>:<footprint uuid>`, and the read
resolves that library footprint (the latest version, pin n on pad n) whenever
the part's row gives none. The sheet must be open; a closed one is reported
in Messages.

## Off the update thread

The design read runs on a worker: the project's sheets are assembled (open
sheets with their unsaved edits, the rest from disk), the netlist is stitched,
each part's footprint is resolved from its library row (the alternate it was
placed with, else the row's default, through `resolve_part_footprint`) and the
board is diffed. Ticking a footprint row recomputes the net rows on the worker
too. Refresh reads again and keeps the user's ticks
(`EcoChangeList::keep_choices_from`).

The read is of one state of the project (#4445). While a branch switch or a
reload of an open document runs, the dialog stays on reading, at most 30
seconds, and then gives the reason and the document. A read that a switch
passed over is dropped and starts again. Compare Board with Schematic and Back
Annotate read the same way.

## Execute

The ticked rows are lowered to board commands and run as one labelled step at
the list's revision (`execute_board_commands` with a `CheckedStep`): all or
nothing, one undo step, refused once the board moved on. On success the dialog
closes, the Messages panel says how many changes were applied and the board
comes forward. The rules the schematic asks for are checked first: when they
cannot be stored (a rule set from a newer Signex, text that does not merge),
Validate and Execute say why, the dialog stays open and nothing is applied.

## Decisions

- A part whose footprint cannot be resolved (no library row, a library that is
  not open, a footprint the board cannot hold) is a blocked row; the rest
  still runs.
- DNP parts are placed; parts marked not on the board are removed.
- Another library version of the same footprint is listed, unticked. When
  its pads move, the row says so (below).
- Remove and change rows of a locked footprint start unticked; pads whose net
  is locked are left alone.
- A pad its symbol has no pin for keeps its net and is locked, with no row of
  its own: Execute locks it along with the rows it applies (#3060), and
  Messages says how many pads it locked. A board that matches its schematic
  leaves such a pad unlocked. The command's answer lists these pads as
  `pad_locks` ([CLI.md](CLI.md), "Update PCB from schematic").
- A footprint with a 3D body or a STEP model converts; the board reaches the
  model through `library_ref`.
- A net-tie part (#1277; Caner, 2026-11-25) is added, or replaced, as a
  net-tie footprint: Net Tie (in BOM) when the part is in the BOM, else Net
  Tie, unless its library footprint is a tie already. DRC then allows the
  copper bridge between its pads. A footprint already on the board keeps its
  type until a change row replaces it (`docs/NET_TIES.md`).

### Another library version whose pads move

A Change row that takes another library version of the board's footprint
compares the board's pads with the new version's, by pad number and place
in the footprint's own frame, to the micrometre (`PadPlaces::moved_numbers`
in `signex-types` `pcb_pad_places.rs`, the comparison DRC's old mirrored
stock lands read too). A number at another place, or one added or removed,
counts as a moved pad; pad size, shape and turn do not. The count is of the
board's pads against the new version's pads, not of the old library version
against the new one: a pad moved by hand on the board also counts, since
taking the new version puts it back where the library draws it. When any
pad moves, the row carries a caption under its detail, in the warning ink:
"8 pads move with this version: the copper changes, so a routed board needs
rerouting and a new DRC run." (singular for one pad). The rotation and side
of the part on the board do not matter, since the board stores pads in the
footprint's frame. A version that keeps every pad's place has no caption,
and a change to another footprint is not counted: its pads are expected to
differ.

The Report... text adds the same words after the row (`; 8 pads move with
this version: ...`), and the command's answer gives the count as
`pads_move` on the row ([CLI.md](CLI.md), "Update PCB from schematic").
The row stays unticked as before: the caption is there so that the change
is not missed on a routed board, for example the stock SOIC-8 going from
0.0.1 to 0.0.2, which moves all eight pads (#4244,
[STOCK_LIBRARY.md](STOCK_LIBRARY.md), "Multi-pad lands are drawn as seen
from the top (0.0.2)").

### A footprint change that drops free text looks

A replaced footprint's free texts keep the look the board gave them (face,
own mirror) only where the new footprint has a text of the same words on
the same layer (#4582). A Change row counts the texts with a look of their
own that have no such text, with the same rule a footprint swap uses
(`lost_free_text_looks` in `signex-engine` `pcb/footprint_content.rs`), and
says so in a caption under its detail, in the warning ink: "1 free text
look is lost: the new footprint has no text of the same words on the same
layer." A row whose pads move as well shows both captions. The Report...
text adds the same words after the row, and the command's answer gives the
count as `text_looks_lost` on the row (absent when every look is kept).
Undo brings the looks back.

## New PCB

`new_pcb_document` (File ▸ New ▸ PCB, Projects ▸ Add New ▸ PCB, Create PCB in
the dialog) gives a project its one board. In the app, a project that saved a
setup gets the board from it with no dialog and a toast naming the setup
(#3475, `MENU_BAR.md#design-update-pcb`); otherwise it first opens the New
PCB setup dialog (#2232, `PROJECT_SETUP.md`), whose Create PCB runs the steps
below with the values shown, and Cancel or Esc makes nothing. A headless run
makes the board directly, from `profile=` or else the project's own setup.

- refused when the project's board is already open (before the dialog
  opens), also under another letter case on a volume that ignores case and
  when its tab was closed with unsaved edits (#1149), or when a file of the
  new board's name (`<project name>.snxpcb`, next to the `.snxprj`) exists
  (checked on a worker after Create);
- the board starts from the dialog's values (copper layers, thickness, board
  setup rules); headless, from the named profile or the project defaults,
  else from the Standard profile;
- it opens as an unsaved tab and the project names it, so both are unsaved:
  nothing is written until the user saves.

## Compare Board with Schematic

Compare Board with Schematic (#2462, `compare_board_with_schematic`) lists
every difference between the project's schematic and its board, both ways,
and lets each row choose its direction. It reads the Update PCB change list
and the Back Annotate change list (`signex_engine::pcb::eco::compare`) in
one worker task at one board revision. Code:
`crates/signex-app/src/app/compare_board/` and
`crates/signex-app/src/app/view/dialogs/compare_board/`.

Entry points: Project ▸ Compare Board with Schematic…, the board right-click
menu's Compare with Schematic (on an object or a selection; the empty-area
menu stays short), and the command palette. It is gated like
Update PCB: an open project with a schematic or a board in view. A project
with no board or no root sheet is refused with a notice.

### Rows

| Kind | From | Update PCB does | Update schematic does |
|---|---|---|---|
| Missing on board | Add footprints, Links | Add to board, Link to its part | Remove from schematic (a part with no footprint), opt-in per row; none on a link row |
| Extra on board | Remove footprints, and the footprints Update PCB keeps unlinked | Remove from board; blocked on a footprint kept unlinked | Add to schematic (root sheet, right edge) |
| Net differences | Nets, Pad nets | Add, remove or rename a net; move, connect or disconnect a pin | a pin row: the pin goes on the board's net; none on a net-table row |
| Footprint mismatches | Change footprints (+ Back Annotate's footprint row) | Swap footprint | opens Assign Footprints with the part ticked (not a staged choice) |
| Value changes | Values, Designators (+ Back Annotate's rows) | Set value, Set designator | Take board value, Take board designator |

An Update PCB row and the Back Annotate row that change the same field of
the same footprint are one row with two possible directions. A side that is
blocked keeps its reason, shown as the tooltip of its greyed choice, and is
never chosen. The notes of both lists are listed under the rows.

A row marked "none" above (a link row, a net-table row) has no Update
schematic choice at all, only Update PCB and Skip, so the dialog shows no
choice that can never be taken (#3240); the pin rows carry a net-table
row's change. Blank room of the missing segment's width keeps every row's
Action caption at one x. The command-line answer still lists Update
schematic under `blocked` for those rows, with its reason, and Export
report keeps the "Update schematic blocked" line of a footprint row, so an
agent or a reader sees why the direction is refused. A value row keeps the choice; when
Back Annotate has no row for it (the footprint is not linked, or its part
is gone or unread), its greyed choice says so and the notes say which.

No row reads "not built yet" any more (#3509); each names why it cannot
take Update schematic: a link row, that the link is kept on the board and
Update PCB sets it; a net-table row, that a net's name comes from the labels
on the sheets (rename or place them there, or take each pin row); a part or
pin row whose take the design read could not make (its part or pin map
unread), that the read found no schematic change and the notes say why; a
removal not opted in, that removal is opt-in per row (below).

A Links row is a footprint on the board with the part's designator but no
link to the part (or a link to another one). Its Board cell reads "not
linked" in italic, as an absent side does, rather than the designator again,
and the board jump still finds the footprint (mockup row 162, #3059).

A footprint placed on the board without a part (no schematic link and no
part of its designator, as Place ▸ Component on a board leaves it, #2505)
is an Extra on board row too (#3394), though Update PCB lists no removal
for it, only its "kept unlinked" note. The row starts skipped, as every
Extra on board row does. Its Update schematic is Add to schematic (below),
on the root sheet. Its Update PCB, Remove from board, is blocked with the
reason "Placed on the board without a part. Update PCB keeps it.", since
Update PCB keeps such a footprint on purpose; a command-line Apply that
names it refuses the same way. The row is keyed as that removal would be,
so its id is stable across reads. Update PCB's own dialog is unchanged: it
lists the footprint as a kept-unlinked note, not as a row, and the note
stays under Compare's rows as well.

A pad that keeps its net and only gains its lock is not a difference, so
the report leaves it out and its Apply does not set that lock. Update PCB
does not list it either (#3060): Execute locks it along with the rows it
applies, and a board that matches its schematic lists nothing. A pad row
whose two sides read the same net name and that other rows need, or that
needs other rows, is not drawn either (mockup row 162): it is applied while
a ticked row needs it, or while every row it needs is ticked. A blocked one
stays drawn with its reason, so the row that needs it shows why it waits. A
pad moving between two net numbers of one name with no row tied to it is a
real move and stays listed.

### Update schematic on parts and pins

Update schematic on a Missing on board, Extra on board or pin row (#2691)
is a "take" (`signex_engine::pcb::eco::take`), read with Back Annotate's
design read and paired with the row by its Update PCB key:

- **Add to schematic** (Extra on board): a generated box part, one pin per
  pad number, with the board's designator and value, its pins on no net. It
  binds what Update PCB reads as the board footprint, so it never asks for
  a footprint swap: the `<library uuid>:<footprint uuid>` key of the
  library footprint the board footprint was built from, else the board
  footprint's name. It always goes on the project's
  root sheet (Caner, 2026-12-03, #3509), by the page's right edge
  (`take/place.rs`): the frame is the page inset by 12.7 mm (five grid
  steps), less 30.48 mm at the bottom for the title block when the sheet
  shows one. The part, with 5.08 mm above and below for its designator and
  value, takes the first 2.54 mm grid spot down the rightmost column inside
  the frame that keeps 2.54 mm clear of every symbol (its body, with 5.08 mm
  round it for pins and fields), wire, bus, label, note, junction,
  no-connect mark and sheet symbol on the sheet, and of the parts added
  before it; then the next column a part width to the left, as far as the
  page's middle. When the right half has no room it goes in a column right
  of the page, below anything there. Drawings, images and tables are not
  read. It takes the uuid of the unit the footprint's link names when the
  link names the root sheet and no page of it holds that id, so the link
  holds again; otherwise a uuid made from the footprint's (the same on every
  read, so a choice survives Compare again; when a root page already holds
  that id, the next one made from the footprint's that none holds), and the
  same Apply links the footprint to it on the board (a Link row on the PCB
  side), so Compare again finds the pair. The uuid is decided once, when
  the takes are read: the part is placed under it and the link names it. A
  sheet that gained it since refuses the whole schematic side.
- **Remove from schematic** (a part with no footprint): every unit of the
  part is deleted at its placement. It is opt-in per row (Caner,
  2026-12-03, #3509): the row carries a "Remove from schematic" tick, off
  at first, and its Update schematic is greyed ("Tick Remove from schematic
  first") until the tick is on. No default, "Set shown rows" or Compare
  again removes a part on its own; unticking a row set to Update schematic
  skips it. The opt-in is kept over Compare again with the direction. On
  the command line, naming the row in `to_schematic` is its opt-in. The
  confirmation before Apply lists it ("Removes C6 from the schematic").
- **A pin row**: what ties the pin alone comes off (`signex_net::pin_detach`:
  a label or no-connect on the bare tip, or its own wire run up to the first
  point where anything else connects, or to a loose end with the labels
  there); then a copy of a label of the board's net from the same sheet
  goes on the tip. A net the schematic does not have gets a new net label on
  the root sheet, a global label below it. A pad on no net on the board just
  disconnects the pin.

A take that cannot be made keeps its choice greyed with the reason: an empty
or `?` board designator, a designator a schematic part already has, an
unread part or root sheet, a sheet placed more than once or reached by
another open project, a locked part, wire or label it would delete, a pad no
pin or several pins land on, a hidden pin, a pin whose wire or label also
connects other pins (rewire it on its sheet), or a board net the schematic
has with no label on the pin's sheet (a net named only by a power port
included). Decisions: `DECISIONS.md`, 2026-11-29, #2691, and 2026-12-03,
#3509.

A row set to Update schematic shows what it stages on a tinted line under
it (mockup row 228, `CompareReport::staged`): "Staged: R4 value 10k → 12k",
"Staged: designator R9 → R1", "Staged: TP3, TestPoint, TP_1mm goes on the
root sheet by the page's right edge, its pins unconnected", "Staged: C6 is
deleted from its sheet", "Staged: C2 pin 1 goes on net VIN" or "… is
disconnected". A footprint mismatch stages nothing; it goes to Assign
Footprints.

### Directions

Each row has a three-way choice: Update PCB (the schematic wins), Update
schematic (the board wins) or Skip. The defaults:

- Extra on board and Footprint mismatches start skipped: they are likely
  intended board edits, and one is a deletion.
- A row Update PCB starts unticked (a locked footprint, another library
  version) starts skipped.
- Any other row takes Update PCB when it can, else Update schematic, else
  Skip; an Update schematic of a part or pin row (a take) is never a
  default.

"Set shown rows" sets every row the kind chip shows; a row that does not
allow the direction keeps its own, so it never removes a part whose row is
not opted in. A footprint row's direction changes the
board the net rows are computed for, so the net rows are recomputed on the
worker, keeping every direction that still means the same change. Compare
again reads both lists anew and keeps the directions the same way. While
either job runs the direction controls and "Set shown rows" are greyed and
take no pick, so a landing job cannot overwrite one or supersede a read.

### Apply

When a chosen row deletes from the board (a footprint or a net) or a part
from the schematic, a confirmation lists every deletion first ("Removes TP3
from the board", "Removes C6 from the schematic"); Cancel applies nothing.
Apply then runs:

1. the PCB side: the Update PCB rows of the rows set to Update PCB,
   through Update PCB's Execute path, as one labelled board undo step at the
   read's revision. A board that moved since the read refuses it, and
   nothing is applied;
2. the schematic side: the Back Annotate rows and the takes of the rows set
   to Update schematic, as one undo group across the changed sheets. A
   closed sheet is stated again off the update thread first; one that
   changed on disk refuses Apply before anything is applied. The written
   sheets are left unsaved, as any edit leaves them;
3. the board links: the link of each part the schematic side added under a
   new uuid (#3509), as a labelled board step of its own. It runs only once
   the schematic side has landed, so a schematic side that is refused
   (after step 1 changed the board) leaves every footprint's link as it
   was.

All three steps share one undo group (#4146): one Undo, on the board or on
a sheet, takes the whole Apply back. A schematic side or links step refused
after the board changed takes the board change back; when a lease on the
board refuses that too, the message says the board keeps the change. A
board-only Apply's group is named Compare Board with Schematic, one with a
schematic side Back annotate. On success the dialog closes and Messages says how many changes went each
way. Export report… writes the report, directions included, as plain text
through the file port.

### From the command line

`check_board_against_schematic` answers the same report as JSON, with an
id for every row, and changes nothing; `apply_board_schematic_differences`
takes rows by id to the board or to the schematic and runs this Apply (the
board step, the schematic entries and the board links step when a part is
added under a new uuid, all in one undo group, #4146). `board_status`
counts the same differences. Operands, answers and limits:
[CLI.md](CLI.md), "Board against schematic" and "Board status".

### Footprint mismatches

Update schematic on a footprint
mismatch opens Assign Footprints with that part ticked and closes the
dialog; the person picks and applies the footprint there. It is not a staged
choice, so Apply and "Set shown rows" never carry it; the command line
refuses it, naming Assign Footprints and the `assign_footprint` command.
