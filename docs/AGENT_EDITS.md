# Agent edits (#2178)

A person and an agent work on the same project at the same time. The agent
names its document, uses the engine channel only, and never changes what the
person is doing: the active tab, focus, panels, selection, tool, a drag or a
move in flight, a text edit, the wire being drawn, the command line, the
palette. The person's undo stack is the person's.

Two commands, both with capability `edit` in `signex-cli`:

```
{"id": "apply_edits", "args": {"document": "main.snxsch", "expect_revision": 41,
  "summary": "tie off the spare pin",
  "edits": [{"id": "place_junction", "args": {"at": [5.08, 0]}},
            {"id": "color_net", "args": {"at": [5, 0], "color": "#336699"}}]}}
{"id": "revert", "args": {"document": "main.snxsch", "group": 7}}
{"id": "revert", "args": {"document": "main.snxsch", "group": 8,
  "documents": ["main.snxsch", "power.snxsch"]}}
{"id": "apply_edits", "args": {"document": "main.snxsch", "expect_revision": 41,
  "expect_revisions": {"power.snxsch": 12},
  "edits": [{"id": "place_net_label", "args": {"at": [5.08, 0], "text": "VIN"}},
            {"id": "place_net_label", "args": {"at": [5.08, 0], "text": "VIN",
                                                "document": "power.snxsch"}}]}}
```

On the agent socket both are edits for the person's permission mode, which may ask them first (#2274, [AGENT_SOCKET.md](AGENT_SOCKET.md), "Permission modes").

## apply_edits

- `edits` is a list of existing catalog commands with their operands, the same
  commands `signex-cli` already runs one by one. No engine type is a wire
  format. At most `MAX_EDITS` (256) per call: the app runs them before it
  handles the person's next key.
- `expect_revision` is the `revision` `read_document` reported. If the sheet
  changed since, nothing is applied and the reason says so; the agent reads
  again and retries.
- Which commands may be edits is derived from the catalog (`edit_refusal`): an
  undoable edit (`mutates_doc` and `undoable`) that runs headless through an
  operand handler. Queries, `undo`, `redo`, `revert`, save, open, close and
  `apply_edits` itself are refused with the reason. `assign_net_class` is
  refused too: it writes the project's net classes, which no sheet's undo step
  covers (a decision for a follow-up, see Known limits).
  `update_pcb_from_schematic` is refused as well: it edits the project's
  board, which no sheet's undo step covers; it runs as its own command. So
  are the board net-class edits (`add_net_class`, `rename_net_class`,
  `delete_net_class`, `set_net_class_rules`, `assign_board_net_class`), the
  DRC waivers (`waive_drc_violation`, `unwaive_drc_violation`), #2399 and
  #2400, the DRC fixes (`fix_drc`, `fix_drc_violation`, #2940), the
  length tuning commands `tune_net_length` and
  `tune_diff_pair` (#2389), and the routing tools and Via from operands
  (`place_board_route`, `place_board_track`, `place_board_quick_route`,
  `place_board_diff_pair`, `place_board_multi_route`, `place_board_via`,
  #2470) and `route_net` (#4118), and the rooms commands (`place_board_room`,
  `create_rooms_from_sheets`, `arrange_in_room`, `auto_place`,
  `set_board_room`, #2457, #2941): each is one step on the named board. A command
  that takes a file path (`place_design_block`, `import_graphics`, #1667)
  is refused: an edit list does not read a file it names. The schematic
  swaps (`swap_schematic_pins`, `swap_schematic_gates`, #1261) run as their
  own command; a list does not carry them yet. A test pins the set.
- **Drawing order and Delete in a list (#2877).** A list carries the drawing
  order (`bring_drawings_forward`, `bring_drawings_to_front`,
  `send_drawings_backward`, `send_drawings_to_back`) and `delete_selection`.
  A step names its items by uuid in its `ids` operand, as the command run on
  its own does (#2326 slice 6.P2b); a list step never reads the person's
  selection. Each step runs in list order inside the list's one undo group,
  so it sees what the steps before it did: a reorder after another reorder
  acts on the order that one left, and a step naming an item an earlier
  step deleted is refused. A uuid that names nothing on the sheet refuses
  the whole list with the step's position (`edit N (`<id>`)`), and nothing
  is applied. The ids must name items that exist when the list is sent: a
  step cannot name an item an earlier step of the same list creates, whose
  uuid the agent learns only from the answer, so such a change runs in two
  calls (current behaviour; whether a list may name an item it creates is
  still open on #2877). `delete_selection` whose `document` names a board,
  loaded or only referenced by the project, is refused in a list with the board edit's reason (it edits a board, which no sheet's
  undo step covers); on its own it deletes board items as one board step.
- An edit acts on the call's `document`, or on the sheet its own `document`
  names (an id or a path). Where a command takes a `document` operand
  (`color_net`, the placements), the call's is filled in when the edit names
  none. Every edit is parsed before any runs, so a typo in the last one
  changes nothing.
- **Several sheets in one call.** An edit may name another sheet of the same
  project as the call's `document`: it must be loaded, and in that project (a
  loose sheet has none, so two loose sheets never share a call). The call is
  then one group on every sheet it touches. `expect_revisions`, a JSON object
  of document to revision (`{"b.snxsch": 12}`), holds the revision each such
  sheet must be at, exactly as `expect_revision` does for the call's own.
  Every touched sheet but the call's own needs an entry, and an entry that
  names the call's own document or a sheet no edit touches is refused, so a
  typo does not pass unnoticed. A call that names one sheet needs none and
  answers as it always did.
- Each edit runs through its own command handler, so it has its own
  validation, read-only refusal and (through the engine) dirty tracking. The
  handlers that read "the active sheet" read the target sheet while the list
  runs (`DocumentState::edit_path`), and the refresh they would do is owed
  until the list ends (`AgentEdits::owed`).
- **One step, all or nothing.** The engine keeps one transaction
  (`Engine::begin_transaction`) for the whole list: commands and batches run
  with history suppressed, as inside `execute_batch`, and the engine writes one
  history entry stamped with an `UndoGroupId` at the end. A refused or failing
  edit rolls the sheet, its history and its revisions back, so the dirty flag
  is what it was.
- **Across sheets** (`agent_edits/group_run.rs`) the app begins a transaction on
  every touched engine, runs the edits with `DocumentState::edit_path` set to
  each edit's own sheet, and commits every engine under one `UndoGroupId`. Any
  refusal rolls every sheet back. Before the first commit each engine is asked
  whether it can still commit (`Engine::transaction_ready`), because an engine
  cannot take a commit back once it landed. A commit that fails anyway after
  others landed does not happen past that check; if it ever did, the landed
  entries would be taken back with `discard_undo_group_top` and the rest rolled
  back, but not exactly: those sheets' redo branch and any history the cap
  trimmed are lost and their revision moves, so it is logged as an error (and
  asserts in a debug build). A call on one sheet skips the check: its own
  commit refuses, with the engine's words, and nothing has landed. A read-only sheet refuses the whole
  call before anything begins. The repaint each sheet owes waits until the
  group has landed. While the list runs, the project read the name checks share
  is refreshed with the current document of every touched sheet, so an edit
  sees what an earlier edit did on another sheet.
- The answer is `{changed, revision, group, label, edits, results,
  edit_steps}`, plus `nets` and `warnings` when they hold something (below).
  `edits` is the number of edits; `edit_steps` lists each edit with its step
  id and the objects it touched ("Edits within a call" below); `results`
  holds each edit's own answer by index (a wire or bus run answers its report,
  see [CLI.md](CLI.md) "Wire intent"; its `ends` field holds each end's `ref`
  and resolved `at`, and `joins_ports` the power ports on a named pin's tip
  that the wire joins), `null` for an edit that only ran. No result of a
  list carries a DRC check: the route commands and `set_footprint_position`,
  whose answers do (`drc`, `drc_summary`, `dragged`), are refused in a list
  (above) and answer on their own once their check lands off the UI thread
  (#4114; CLI.md, "Routing a board" and "Placing footprints on a board").
  Should a list carry them, the ruling of 2026-12-20 holds
  (docs/DECISIONS.md): the list runs one check, once its edits ran, over
  the copper they placed, pushed or dragged, and each result lists the
  findings that name its own copper. A wire edit sees the edits before it
  and is judged against the sheet as it stands, except for its ends: both
  are judged once every edit has run, on the sheet the list leaves, so a
  later edit of the list (a power port, a label, a wire) may connect an end,
  and a route sent as chained `place_wire` edits (A to B, then B to C)
  needs no `allow_open`. An end with nothing to connect to then refuses
  the list, naming the edit and the end: one left open, one whose label or
  port a later edit deleted, and one a later edit moved off what joined it.
  For an end that met something when its wire landed, or was joined later
  in the list, the refusal also names the later edit that cut it off
  ("edit 4 (`delete_selection`) cut it off from what it ended on"); `allow_open=true`
  on the wire accepts it. A wire a later edit of the list deleted leaves no
  end to judge. A dry run's ends are judged on their own. A wire edit's `net` is the net
  its run is on after the whole list (`null` once the run is gone), the name
  `find_items` reports after the commit; names are judged across
  the project, not only the sheet (the project's closed sheets are read once
  per list, before it runs: "Edits that read the disk"). `changed: false`
  comes only from an empty list or a list of dry runs: it records no step and keeps the person's
  redo. An edit that changes nothing (a junction already there, a net already
  that colour) is refused by its handler like any other, so it refuses the
  whole list; a refusal is `Disabled`, never a bare `Ran`. A call whose touched
  sheets are not exactly its own `document` (several sheets, or every edit
  naming another one) adds `sheets`, `[{document, path, revision, changed}]`,
  in order of first use; `revision` stays the call's own sheet's, so a step
  that landed elsewhere shows its revision in `sheets`. It is taken back with
  `revert` naming the sheet(s) that changed (their `changed: true` entries),
  not the call's own sheet, which has no step.
- The nets of the other edits are read from the document the list leaves
  too, with the same per-sheet netlist as a wire edit's `net`
  (`agent_edits/item_nets.rs`):
  - A label or power port edit, which only ran, answers
    `{"net": {"name": "GND"}}`: the net at the label's anchor or the port's
    pin tip, by `signex_net::build_netlist_at`. It stays `null` when the item
    is on no net (no pin lands on its net), a later edit removed it, or the
    port's library symbol or pin does not resolve (no tip to look up). An
    edit that renames a label or a port (`set_object_text`) adds the same
    `net` to its own answer object; an answer that already has a `net` (a
    wire edit's `{name, pins}`) keeps it. Other edits answer as before.
  - The list adds `nets`, an object of each net any edit touched (a wire, a
    label or port placed or renamed, a junction placed) by name to
    `{"pins": ["R1.2", ...]}`, each net once. A net is one sheet's: when the
    list touched a name on more than one sheet (a sheet-local `N$1` on two
    sheets, or a port name on each), each sheet's net is its own entry, keyed
    `<sheet file>:<name>` (`"child.snxsch:N$1"`), so two nets never merge
    into one. And `warnings`, a list of
    lines for each power port the list placed whose pin sits on a part's pin
    with no wire, junction, label or no-connect there ("The GND power port
    sits on pin C1.2 without a wire, so it does not connect; draw a wire to
    the pin."), by the ERC rule `PinsTouchNotConnected`'s own test
    (`signex_erc::power_ports_on_pins`). Such a port is neither refused nor
    connected for the caller; the warning only says so. Each field is there
    only when it holds something, so a list that touched no net answers as
    it always did.
- Engine notices an edit raises (`Engine::take_warnings`) are held while the
  transaction is open and shown after the commit; a rollback drops them, so
  Messages never reports a pin or a net of an edit that did not happen. An
  edit whose answer names them (`set_object_position`'s `fallbacks`, #2552)
  reads the held ones without draining them (`Engine::notices_since`).
- After the list: dirtiness is re-derived from history for that path, every
  slot that shows the sheet (the active canvas, undocked windows) is redrawn,
  and selected wires the list removed leave the selection. The person's
  selection is otherwise untouched.

## Sheets an edit brings in (#2501)

An edit may write a sheet the call does not name: `sync_sheet_entries
direction=to_sheet` writes the child of the sheet symbol it syncs. Inside an
`apply_edits` list or an agent's one-step run, that sheet joins the running
step (`Signex::join_agent_step`, `command/agent_edits/joined.rs`):

- It gets the checks of a grouped sheet write: a sheet no engine holds is
  refused while it is being saved or moved, and is loaded into a tabless
  engine from the copy the edit read (the read and its staleness refusal are
  the ones the command makes on its own, "Edits that read the disk"); a
  read-only sheet is refused. A sheet the step already holds (its target, a
  sheet the list names, one joined before) is used as it is.
- It opens a transaction of its own, committed under the step's undo group
  with the named sheets (every engine is checked ready first), or rolled back
  with them when any edit is refused; a tabless engine loaded for the step is
  then dropped, as is one the step left unchanged.
- A step that changed a joined sheet is recorded as an `AgentEdit` group over
  every sheet it changed, a loaded one parked (clean again after an undo), so
  the person's Ctrl+Z or a `revert` naming those sheets takes back the parent
  and the child in one step. The answer's `sheets` lists a joined sheet the
  step changed, and the child is left unsaved.

## Undo

- The step is labelled "Command client: <summary>" (the `summary` argument, else the
  edit ids) in an app-side `UndoGroupId -> label` map
  (`AgentEdits::labels`); `HistoryEntry` has no new field. There is no
  per-step label in the Undo menu today, so the label is what Messages says
  when the step is applied, undone, redone or reverted.
- A person's Ctrl+Z on that sheet undoes the whole step (a one-sheet group, as
  a project-wide run is a many-sheet one), and Ctrl+Y redoes it.
- A step that spans sheets is recorded as an `UndoGroupKind::AgentEdit` group
  (`DocumentState::undo_groups`): Ctrl+Z or Ctrl+Y on any of its sheets moves
  every open sheet of the group, by the rule a project-wide annotate follows
  (`DocumentState::step_undo_group`). If a sheet has a later step on top of the group, the
  whole undo is refused with a Messages line naming it, and nothing moves: the
  person undoes the newer edit first. A sheet closed since, or whose history no
  longer holds the group, refuses the whole step the same way (#2760).
- The agent has no `undo` or `redo` inside `apply_edits`. `revert group=N`
  takes back step N only while it is the newest entry of that document
  (`Engine::discard_undo_group_top`); for a step that spans sheets, the call
  must name every sheet of the group (`document` and the list `documents`) and
  none other, and the step comes back on all of them, or on none: every sheet
  is judged first, and a sheet that is closed, reopened or trimmed past the
  group refuses the revert. A revert that names too few or too many sheets is
  refused with only the count of each, never the names, since a caller must not
  learn of a sheet it did not name (`signex-cli` confines each named sheet like
  a `document` operand, and drops from the answer's `sheets` any entry it did
  not name). It is refused, and nothing changes, when
  - a later step sits on top. A net-class pick is a `HistoryStep::Pick`
    marker with no group, so it counts as a later step;
  - the person undid a step and can redo it: that redo would restore a
    snapshot that still holds the agent's edits;
  - the person is in the middle of something on the sheet, in the main window
    or an undocked one (`Signex::person_busy_on`): drawing (any slot showing
    the sheet has a drawing mode, wire preview, arc, polyline or shape
    anchor), typing into an item of the sheet, or a move armed (`move_pick`
    on any slot showing the sheet: a move armed from an undocked window is
    armed on that window's slot, the app-wide flag is not read);
  - the group is not one an agent made in this session.
  A reverted step does not land on the redo stack. A drawing value the
  person is still typing lands after the take-back as the person's own
  step; when the sheet the take-back leaves refuses it (the step had
  unlocked the drawing, for one), the value is dropped, Messages says so
  and the revert still answers (#4176; the client's notice kind is
  `typed_drawing_edit_dropped`, as when the step had made the drawing).
  A sheet holding several steps of the group takes them all back in one
  discard (`Engine::discard_undo_group`), and the typed value lands only
  after the last of them, so it never sits between two of them (#4176).
  Every sheet whose revision a take-back moved reads unsaved and repaints,
  on an error too. A sheet counts as taken back only once no step of the
  group is left in its history. Should a take-back still stop part-way
  (no product path is known to lead there; a test plants one with
  `Engine::fail_next_discard`), it answers "<file>: part of this group
  was taken back. A later step on this file now sits above the rest, so
  the rest stays.", never "nothing was changed"; with other documents
  already gone it adds how many. Those stay taken back, and the group's
  record and label stay without them while another history still holds
  the group, so a
  later revert or Undo reaches the rest, its net-class and rules steps
  included (`DocumentState::settle_taken_group`). With `allow_older=true`
  an older step is taken back as described in "Reverting an older step".
  With `edits`, chosen edits of an `apply_edits` call are taken back and the
  rest of the call stays ("Edits within a call").
- **Every edit names its group, and boards revert too (#4075).** On the
  command channel, the reply of any command that landed in an undo group names
  it as `group` (`RequestOutcome::into_channel_verdict`), a command that
  waited for its reads included, and the request path records that group as
  the client's step with the label "Command client: <command> on <document>"
  (`command-log-client-step`, in en-US) and its origin
  (`record_client_step`, `command/request/undo_group.rs`). A step the
  person made from a menu, a key or the canvas is never recorded this way.
  `revert` takes a board as `document` and in `documents`; the group's
  documents are the sheets and boards its record holds, judged all before
  any moves, with the board checks matching the sheet ones (the newest step,
  nothing to redo, `Signex::board_busy_refusal`, the lease asked). A call
  that left several steps on one document takes them all back, or is
  refused when a later step sits between them. The answer's `sheets` lists
  every document taken back, boards included. `allow_older=true`, a list of groups and `edits` stay
  sheets only and are refused with the reason on a board.
- **The answer names the documents of its group (#4167).** A reply that
  names `group` also names `group_documents`: the path of every sheet and
  board of that group, the list `revert` must name (`document` and
  `documents`), whether or not a document was unsaved before the edit
  (`changed` and the `sheets` count of a Compare Board apply keep their
  meaning, and a board already unsaved is not in `changed`). They are the
  documents of the group's record, else the open sheets and boards whose
  undo side holds it (`DocumentState::group_documents`), read when the reply
  is sent (`Signex::channel_verdict`, and for a route waiting for its DRC
  check when the check lands). A joined command (#4166) names the
  documents of the whole group. A reply with no group, or with a group of
  another step (a revert names the group it took back), names none.
- **Net classes and design rules (#4078).** A project's net classes and
  design rules live in their own histories, apart from its sheets and
  boards. A command client's run gives the steps it made there its group:
  an `update_pcb_from_schematic` apply, and the net-class and rules
  commands (`add_net_class`, `set_net_class_rules`, `assign_net_class`,
  the `rules_*` commands and the rest), which before answered no group.
  A run that stepped only those histories gets a group of its own. Such a
  group's documents name the project file (`P.snxprj`) after its sheets
  and boards, in `group_documents` and in the list `revert` must name; a
  net-class command's group names the project file alone, and `revert`
  takes it as `document`. `revert` takes back the class and rules steps
  with the sheets and boards, all or nothing, and the net-class pick
  marker of a sheet with them. Checked before anything moves: the group is
  the newest step of the project's net-class and rules histories, neither
  has a step the person undid to redo, the person is not typing into the
  project's net classes (a Net Classes panel draft, a board Net Classes
  cell) or its design rules (a Rules tab cell, matrix cell, pour row or
  rules text not applied), a pick marker of the group is the newest step
  of its sheet, the person is not busy on a sheet holding such a marker
  (`Signex::person_busy_on`, as on a member sheet), and the leases of the
  project file and of those sheets grant it. A revert that
  leaves out a member of such a group is refused as any other, and its
  reason names the missing documents by path ("not named: `…/P.snxprj`");
  a group with no net-class or rules step is refused exactly as before,
  with counts only. `allow_older=true`, a list of groups and `edits` take
  steps back as a new step, which these histories do not have: they refuse
  such a group with the reason and change nothing. A pick marker that
  names a class step folded into the group's one step (an older step of
  the same run) names no step any more: it is dead, the sheet's Ctrl+Z
  passes it and it never moves another step.
- **A net-class edit waits for the person's typed draft (#4180).** A
  command client's net-class command (`assign_net_class`, `add_net_class`,
  `rename_net_class`, `delete_net_class`, `set_net_class_rules`,
  `assign_board_net_class`) and an `update_pcb_from_schematic` apply that
  writes net classes are refused while the person has typed into that
  project's net classes and not committed it: a field of the class the Net
  Classes panel shows for the project, or a board Net Classes cell of one
  of its boards. The reason is the one `revert` gives for the same draft,
  e.g. "the person is typing into a net class of P.snxprj; try again when
  done; nothing was changed"; the table, its history and the draft stay as
  they were. Both ask one check (`Signex::person_busy_on_project` and its
  net-class part, `app/project_busy.rs`); a net-class edit does not ask the
  Rules tab. The sheet a pick lands on does not hold it, even with the
  person drawing or typing there: the pick changes nothing of the sheet's
  content. The person's own panel edits and their own Update PCB are not
  held. A script the person replays (Command Log Replay, which runs as the
  person, `Origin::Person`) goes through the same operand path as a command
  client and is held too while a draft is typed. A dry run of
  `update_pcb_from_schematic` that would write net classes reports the
  same reason in `execute_blocked` (when no board or list reason, which
  the apply checks first, comes before it) and changes nothing. A panel
  draft is compared with the stored class, so a draft the table moved
  under (a pick marker's Ctrl+Z reloads no draft) also counts as typed
  until the person selects a class again.
- **What a revert leaves in place: `left_in_place` (#4078).** An edit's
  answer, and the answer of the `revert` of its group, name what the
  command changed that the revert does not take back, as a list of
  `{"kind", "what"}`; the key is absent when there is nothing. The one
  kind is `document_opened`: `what` is the path of a document the run
  opened behind the person's tab, in the form `revert` takes. Only
  `update_pcb_from_schematic` names it, for the project's closed board it
  opened to apply to. The tab stays open after a revert; the client may
  close it (`close_active_document`). Window state the run did not change
  on a document (the person's tab, focus, selection and tool) is not
  named.
- **The person's Undo and Redo move the whole group (#4078).** From every
  place that reaches a command's group (a sheet, a board, the Net Classes
  panels, the Rules and Project tabs, the ERC dialog's rules and a sheet's
  pick marker), one Undo or Redo moves its sheets, boards, net classes and
  design rules together, or nothing when a member has a later step, and
  Messages names what moved, e.g. "Undone: the command: demo.snxpcb, net
  classes, design rules". The person's own Update PCB (the dialog's
  Execute, or `update_pcb_from_schematic apply=true` from their command
  bar) that writes net classes or design rules gets a group of its own
  (#4175), named "Update PCB" in Messages; it is not a command client's
  step, so `revert` refuses it. One that writes neither stays a plain
  board step. Its board reaches the group even when the Execute made no
  board step: the board's Undo takes the newer of the group and the
  board's own next step first, and Redo the older. A board edit made after
  the group's Undo ends that reach: the board's Redo no longer offers the
  group, which the Net Classes panel and the Rules tab still redo. The
  grouped Undo and Redo also wait while a net class is typed and not
  committed (the check above), and their refusal names the later
  net-class or design-rules edit and where to undo it, e.g. "Cannot undo
  the Update PCB: demo.snxprj has a later net-class edit. Undo it in the
  Net Classes panel first."
- The headless `undo document=..` of #2172 still exists; on an agent's step it
  now says to use `revert`. It and `redo document=..` wait on the same
  `Signex::person_busy_on` check as `revert` (#2548); the person's own Ctrl+Z
  does not.
- **Undo and redo by document wait for the person (#4182).** A command
  client's `undo` / `redo document=..` of a board or a project is refused,
  and nothing moves, while the person's work under way would be cut under
  by the step (`app/step_busy.rs`). The person's
  own Undo and Redo are not asked and behave as before.
  - A board asks the one decision `revert` and `restore_revisions` ask
    (`Signex::board_busy_refusal`, `app/busy_refusal.rs`): the board's
    sketch open on it, a shape or route being drawn or a placement paused,
    text typed into Properties or the Polygons panel and not entered, or a
    move armed. The reason names the board file, e.g. "demo.snxpcb: the
    person is drawing on this board; try again when the shape is done" or
    "demo.snxpcb has its board sketch open; nothing was changed. Ask the
    person to close it". When the board's next step is an undo group's
    (a command group, or the person's Update PCB that wrote net classes or
    rules), every member the group moves is asked too: its boards and
    sheets (the busy checks above), the net classes of its projects (a
    Net Classes panel draft or a board Net Classes cell, "the person is
    typing into a net class of demo.snxprj; try again when done; nothing
    was changed") and their Rules tab. A redo asks only the members its
    undo moved.
  - A project asks only what the step it is about to move can disturb.
    A Project tab step waits for text typed in the Project tab that the
    step would clear: a box `ProjectTabState::clear_drafts` empties
    holding what the project does not (a schematic default, a variant or
    variable rename, a journal line cap, a font licence, a Project setup
    value that does not parse or is refused, a profile edit or profile
    name open), a Design Checklist draft, waiver reason or template name,
    or a typed field of a Requirements entry the step changes, adds or
    removes (`project_tab/typed.rs`). The reason is "the person is typing
    into the Project tab", "… into the Design Checklist" or "… into a
    requirement", each "of P.snxprj; try again when done; nothing was
    changed". A fab tier step, which puts the design rules back too, also
    waits for the Rules tab. A design-rules step waits for the Rules tab:
    rules text not applied keeps its words ("P.snxprj: the text view holds
    typed text that is not applied: Apply or Discard it first"); a cell,
    matrix cell or pour row being edited says "the person is editing the
    design rules of P.snxprj; try again when done; nothing was changed".
    A design-rules step that is a group's asks the group's members as a
    board does, its net classes included (`Signex::net_class_typing`).
    A Requirements draft of an entry the step leaves alone does not hold
    it and stays, as for the person's own Undo.
- **A busy refusal names the file (#4078).** When the
  person's work under way on a document refuses a command client's `undo`,
  `redo`, `revert` or `restore_revisions`, the reason names that
  document's file as the lease refusal names it: the file name first, then
  the words of the busy check, unchanged, e.g. "child.snxsch: the person is
  drawing on this sheet; try again when the wire is done" or "board.snxpcb:
  the person is drawing on this board; try again when the shape is done"
  (`app/busy_refusal.rs`). This holds for a member sheet or board of the
  group, a sheet holding a pick marker of the group, a sheet or board put
  back by `restore_revisions`, and rules text not applied that refuses
  `undo` or `redo` of a project file ("demo.snxprj: the text view holds
  typed text that is not applied: Apply or Discard it first"). The
  project's net-class and rules drafts already named the `.snxprj` ("… of
  P.snxprj; try again when done; nothing was changed") and keep that form.
  The words the person sees on the document's own tab (the Rules tab's
  refusal of their own Undo) are not named. A part swap a command client
  asks for (`swap_schematic_pins`, `swap_schematic_gates`) is no undo or
  restore and keeps the busy words alone.

## Reverting an older step (#3895)

```
{"id": "revert", "args": {"document": "main.snxsch", "group": 7, "allow_older": true}}
```

- Without `allow_older` nothing changes: `revert` takes back only the newest
  step and refuses an older one, as above. With it, and the group still the
  newest step on every sheet it spans, the revert is the same as without it.
- When the group has a later step on top on any of its sheets, it is taken
  back on its own (`Engine::sheet_without_step`): the objects it added go,
  the objects it changed or removed come back as it found them, and every
  later step is kept. A removed object comes back between its neighbours
  as in "Edits within a call". The take-back is one new step under a new
  group on every sheet of the group (`agent_edits/land.rs`), recorded as
  an agent step labelled "Command client: revert of <label>": one Ctrl+Z
  undoes it everywhere, and `revert` with the new group, the answer's
  `step`, takes it back. The answer says `reverted`, the old `group`, the
  new `step`, the call's sheet's `revision` as it is now, taken back on or
  not, and, across sheets, `sheets` as above.
- A later step depends on the group when it touches an object the group
  touched, an object being a sheet object by uuid as `query_provenance` lists
  them. Then the revert is refused, nothing changes, and the reason says
  "a later step sits on top" and names the blocking step: its revision, its
  command and group, and the first objects both touch. Two steps on different
  objects are independent even when one is electrically joined to the other
  (a junction placed on a wire the group drew).
- It is refused, too, when the group changed the sheet's settings (paper,
  title block, net colours, drawing places), which are not objects to take
  back one by one; when it is more than one step on a sheet; when the person
  can redo a step (the new step would drop it); when the person is busy on
  the sheet; and when a lease refuses the undo. Embedded library symbols the
  group dropped come back with the symbols that use them.
- A net-class pick on top does not block it: a pick changes no sheet object.

## Reverting several steps together (#3918)

```
{"id": "revert", "args": {"document": "main.snxsch", "group": [7, 8], "allow_older": true}}
```

- `group` takes a JSON list of groups as well as one: a change and the
  later steps that depend on it. A list of one is the same as that group.
  A list needs `allow_older=true` (without it, nothing changes and the
  reason says so); a group named twice or an empty list is refused.
- The groups are taken back together as one new step under a new group on
  every sheet of the groups (`Engine::sheet_without_steps`), labelled
  "Command client: revert of <label>; <label>": one Ctrl+Z undoes it everywhere.
  Each sheet takes back the groups on it, newest first. A group made on one
  sheet is on `document`; the call names every sheet of the groups in
  `document` and `documents`, and none other, as for one group.
- Each group is judged as an older step is above, but only against the
  later steps not in the list. A list that leaves out a dependent is
  refused, nothing changes, and the reason names the blocking step as
  above ("cannot be taken back with the groups listed").
- The answer says `reverted`, the `groups` taken back, the new `step`, the
  call's sheet's `revision` as it is now (a list whose take-back leaves
  the sheet as it is lands nothing on it), and, across sheets, `sheets`.

## Joining an undo group (#4166)

```
{"id": "place_board_track", "args": {"document": "board.snxpcb", "start": "0,0", "end": "10,0", "join_group": 7}}
```

- A board edit of a command client takes `join_group`, the whole number an
  earlier board command of the same client answered as `group`. Its steps
  join that group instead of making their own, so a job done in several
  board commands is one step: the person's Ctrl+Z takes all of it back,
  Ctrl+Y brings all of it back, and `revert group=N` takes back all of it
  or nothing. The answer's `group` is N. Without the operand nothing
  changes. No group is ever open between commands: each command adds
  finished steps to a finished group, so a client that stops halfway
  leaves an ordinary, complete undo step.
- The commands that take it are `signex_commands::catalog::JOINS_UNDO_GROUP`:
  the route, track, via, differential pair, quick route and multi route
  commands and `route_net`; the room, arrange and automatic placement
  commands; the pour, fill, region, keep-out and cutout commands with
  `repour_all` and `set_pour_properties`; `lock_board_items`, `unlock_board_items`,
  `set_board_outline`, `set_footprint_position` and
  `set_footprint_rotation`. Each lands steps on the one board it names and
  in no other history. The net-class commands, which write the net-class
  history, and the commands that also edit sheets do not take it; neither
  does `apply_edits`. `signex-cli commands --json` lists it with their
  operands.
- The join is checked before the command runs, after admission and
  `if_revision`, and again when a command that waited for its reads runs
  (`join_target`, `command/request/join_group.rs`). It is refused, with
  nothing changed, and the reply line carries the `code`:

| `code` | When |
|---|---|
| `join_needs_client` | the request is not a command client's: a menu row, a key, the palette, a headless run |
| `join_bad_group` | `join_group` is not a whole number |
| `join_unknown_group` | the group is not a step a command client made in this session (never made, or reverted) |
| `join_other_client` | another command client made the group |
| `join_not_a_board` | `document` is not an open board |
| `join_board_closed` | the board's tab is closed, its edits kept for saving |
| `join_other_document` | a sheet or another board holds steps of the group |
| `join_group_undone` | the person undid the group |
| `join_group_gone` | the board's history no longer holds the group (trimmed) |
| `join_group_trimmed` | the undo depth took older steps of the group and kept newer ones, so it cannot go back whole |
| `join_not_newest` | a later step sits on the group: the person's edit or another client's step |
| `join_would_drop_redo` | the board has a step the person undid and can redo, which a new step would drop |

  A lease on the board that refuses the edit refuses the join with its own
  reason and no `code`. The person's own Undo and Redo are never the
  client's to move: a join only adds the client's new steps on top.
- A group costs one step of the undo depth, however many commands join it.
  While a joined command runs, the board's history keeps every step
  (`BoardEngine::hold_depth_for_join`), so nothing older is pushed out;
  once the command landed, its steps fold into the group's newest step
  (`BoardEngine::fold_steps_into_group`, `pcb/fold.rs`): one step whose
  undo runs the new command's reverse commands first, then the group's.
  The person's older steps stay however many commands join. The step keeps
  the group's undo label, so the undo list names the group once. A save
  made between two joined commands no longer matches any step: the board
  reads unsaved after the fold and after an undo of the group, until the
  next save. A route, track, via or drag that waits for its DRC check
  landed when it waits, and folds then.
- `query_provenance` keeps one row per joined command, each with its own
  revision, command and operands, and on a board each row names its undo
  `label` and its `group` (docs/PROVENANCE.md). `restore_revisions` to a
  revision between two joined commands is refused: no step holds that
  board.
- A joined command that is refused or fails after it recorded a board step
  takes that step back with nothing left to redo
  (`BoardEngine::discard_plain_steps_after`): the board, its unsaved mark
  and both history stacks are as before, and the group is as it was,
  unless a board could not take its step back (below). It folds only once
  it landed. The client can go on, or revert the group.
- A joined command that waited for its reads and then waits again folds
  what it landed into the group when it waits for its DRC check, and the
  request is answered when the check lands. When it waits for another
  read, what it recorded goes back, so nothing changed, and the join is
  checked again when it runs, unless a board could not take it back
  (below).
- If the session closes while a joined command waits for its reads, the
  command does not run. A route already waiting for its DRC check has
  landed in the group and stays there: the person's Undo takes it back
  with the group, and `revert` follows its usual rules.
- A fold the board refuses (a step to redo, or the group's step not right
  under the command's; the join checks keep a command from reaching it)
  refuses the command with the `code` `join_not_folded`. Every board the
  run touched is checked before any folds: when one refuses, none folds
  and the whole run goes back. After `join_not_folded` the board content,
  its unsaved mark, its undo stack and its redo stack are as before, but
  the revision has moved forward (a revision is never given back, so two
  states never share one number). Read the board again before the next
  edit: an `if_revision` (or `expect_revision`) read before the command is
  stale. The reason names the revision each board is at now ("board.snxpcb
  is at revision 12"); the refusal carries no other field. That holds
  unless a board could not take its step back (below).
- The exception to "as before": a board whose step a joined run cannot
  take back (the board's undo of it failed; Messages logs it) may still
  hold the run's change, and its unsaved mark and history stacks may not
  be as before; it reads unsaved until it is saved (#4170). The reason
  then ends, once per such board, with "the board
  may still hold the command's change on board.snxpcb; read the board
  again", added after the rest of the reason; the refusal keeps its
  `code`. A
  `join_not_folded` refusal then says its steps were taken back only where
  they could be. A joined run that would wait for its reads is refused
  then instead of waiting, with that ending and no `code`
  (`roll_back_joined_run`, `command/request/joined_run.rs`).
- A group of several steps (a run that made more than one, #4146) can lose
  its older steps to the undo depth while newer ones stay. `revert` of such
  a group is refused with the `code` `group_trimmed`, and nothing changes;
  the person's own Undo takes back what is left of it, and Messages says
  its older steps could not be undone. A joined group is one step, so the
  depth takes all of it or none.
- A dry run (`dry_run=true`) with the operand is refused as the real run
  would be; when the join would be accepted, its answer carries
  `join_group`, the group the real run would join.
- A route, track or via that waits for its DRC check (#4114) names its group
  in the answer once the check lands and is the client's step from the
  moment it lands, as an edit answered at once is, so it can be joined and
  reverted. So does a command that waited for its reads and then waits for
  the DRC check of what it landed.

## Edits within a call (#4132)

```
{"id": "revert", "args": {"document": "main.snxsch", "group": 7, "edits": ["7.0", "7.2"]}}
```

- Each edit of an `apply_edits` call is recorded as a sub-step of the
  call's one step. The call still lands as one transaction per sheet, its
  wire ends are judged on the sheet the list leaves, a refusal rolls every
  edit back, and Ctrl+Z takes back the whole call, as above. After each
  edit, every sheet of the call whose revision moved (a sheet an edit
  brought in too) is compared with what the edit before left
  (`agent_edits/sub_steps.rs`); the domain rules are in
  `signex_engine::sub_steps`.
- The answer's `edit_steps` has one entry per edit:
  `{index, step_id, added, changed, removed}`. `index` is the edit's place
  in `results`, `step_id` is `"<group>.<index>"`, and the three lists hold
  the uuids of the objects the edit touched on the call's sheet. An edit
  that touched another sheet adds `sheets`,
  `[{document, path, added, changed, removed}]`. `edits` stays the number
  of edits. A call that changed nothing answers `edit_steps: []`.
  `signex-cli` drops a `sheets` entry of a sheet the call did not name.
- `revert` with `edits`, a JSON list of step ids of the one `group`, takes
  back only those edits, as one new step under a new group on every sheet
  they touched. The call's own step is never popped, even when it is the
  newest, so the rest of the call stays. The take-back is by object,
  newest edit first: an object an edit added goes, one it changed comes
  back in place as that edit found it, and one it removed comes back
  between the objects still on the sheet that stood before and after it
  in its collection before that edit (not at its old index, which a later
  removal may have moved), so the saved file is the one the call would
  have written without the edit. The call names every sheet of the group,
  as a whole-group revert does: the sheets its edits changed, a call on
  one sheet included, never the sheet `document` happens to name. The
  answer says `reverted` (the step ids taken back, in call order), the
  `group`, the new `step`, the call's sheet's `revision` as it is now,
  taken back on or not, and `sheets`, each sheet the take-back landed on
  with its revision, whenever one of them is not the call's sheet. One
  Ctrl+Z undoes the take-back and brings the edits back.
- Where a removed object goes back (`between_neighbours` in
  `signex_engine`'s `provenance/sheet_changes.rs`): right after the last
  object of its collection that stood before it when it was removed, else
  right before the first that stood after it. An object the sheet did not
  hold then is no neighbour, with one exception: an object an earlier edit
  or step removed, which a take-back has brought back since, counts on the
  side the newest older state of the sheet in the history that held both
  puts it. Without it, of [A, B, C, D] with B and C removed one after the
  other, taking back B and then C would land C between A and B. Next to
  the neighbour such an object is stepped over when it stood on the near
  side; when no object the removal knew is left at all, those objects
  alone place it, else it goes at its old index. An object added since is
  in no older state and is never stepped over. So two adjacent objects
  removed by two edits of a call, or by two calls, and taken back by two
  reverts come back in their order whichever goes first, as long as the
  history still holds the sheet before the earlier removal (the undo
  depth can drop it).
- A later edit of the call uses an earlier one when it changes or removes
  an object the earlier edit added or changed; when an object it added or
  changed meets a connection point of such an object (a part's pin tip, a
  wire or bus end or a point on that wire or bus, a bus entry's end, a
  sheet entry, a junction, label or no-connect) by the netlist's point rule
  (`signex_net::pt_key`), or when a connection point of such an object lies
  on a wire or bus it added or changed (a junction placed first and a wire
  laid over it after); or when it holds a typed reference to such an
  object (a union that lists it as a member). A uuid that only appears in
  text, such as a note's prose, is no reference. A part on the same net through another path is not a
  dependent. Taking back an edit that a later edit of the call uses is
  refused, unless `with_dependents=true`, which takes back each such edit
  too, and each edit that uses one of those.
- Later steps outside the call are judged as for an older step: one that
  touches an object a listed edit touched refuses the revert and is named
  ("a later step sits on top"). A whole-group revert after a partial one
  is refused the same way, naming the partial revert's step: revert that
  step first, or list both groups with `allow_older` (#3918).
- A refusal with a name carries it as `code` on the reply line ([CLI.md](CLI.md),
  "JSON Lines"); every other refusal has no `code`:

| `code` | When |
|---|---|
| `edit_has_dependents` | a later edit of the call uses what a listed edit made; the reason reads "Edit {step_id} made or changed objects that later edits in this group use: {list}. Revert those edits too, or pass with_dependents." |
| `unknown_edit` | a step id is not an edit of `group` |
| `edit_listed_twice` | `edits` names one edit twice |
| `edit_already_reverted` | a listed edit was taken back by a partial revert that is still applied |
| `edits_need_a_group` | `edits` with a list of groups |
| `edit_changed_sheet_settings` | a listed edit changed the sheet's settings (net colours, variables, ...), which a partial revert cannot put back; revert the whole group |

A list of edits that changed no sheet at all is refused without a code
("nothing to take back").

- `query_provenance` lists the call's edits under its sheet step
  ([PROVENANCE.md](PROVENANCE.md), "What the query lists"), and the call's
  journal line carries them as `sub_steps`.
- A sheet renamed or saved under a new name keeps its call's edits: a
  partial revert and `query_provenance` find them at the new path, and a
  different sheet opened under the old name has none of them.
- Without `edits`, `revert` is unchanged.

## Restoring revisions (#3894)

```
{"id": "restore_revisions", "args": {"document": "main.snxsch",
  "revisions": {"main.snxsch": 790, "power.snxsch": 412}}}
{"id": "restore_revisions", "args": {"document": "main.snxsch",
  "revisions": {"main.snxsch": 790}, "allow_dirty": true}}
{"id": "restore_revisions", "args": {"document": "main.snxsch",
  "revisions": {"main.snxsch": 790}, "expect_revisions": {"main.snxsch": 905},
  "allow_dirty": true}}
```

For a tool that reviews a set of changes and offers "restore to before these
changes": each document of `revisions` goes back to the state it held at its
revision, a `revision` that `query_provenance` answered for it or for one of
its steps. Which state a revision names is in
[PROVENANCE.md](PROVENANCE.md), "Restoring a revision". `document` is one of
the documents of `revisions`, the one the request is about.

- **One undo step, reversed whole.** The sheets of a call are put back as one
  new step under one group (`agent_edits/land.rs`), recorded as an agent
  step labelled "Command client: restore_revisions on <files>": one Ctrl+Z on any of
  them undoes it on all, and `revert` with the answered `group` takes it
  back. A board, a symbol or footprint file, a block diagram or a component
  row is put back on its own, as one step of its own history that Undo
  reverses. One call puts back sheets only, or one other document: an undo
  step does not span a sheet and a library document. A project file is
  refused; its sheets are named instead.
- **A board** (#3915). Its state at the revision is made by running the
  undo steps of the newer steps, newest first, on a copy
  (`BoardEngine::board_at_revision`), and lands as one board step,
  `BoardCommand::ReplaceBoard`, labelled "Command client: restore_revisions on
  <file>": the whole board is replaced under its own id, and no dimension
  follows and no removed ring comes back in that step, since the board is a
  state its history held. One Undo brings back what it replaced. Every view
  of the board is refreshed as after an undo (canvas, ratsnest, pick index,
  panels and undocked windows), and drafts typed over the old board are
  dropped. The answer's `group` is `null`; the board's `revision` is its
  revision after the step. It is refused, as for the other documents, while
  it has unsaved changes without `allow_dirty`, a step the person can redo,
  a lease or a read-only file, and also while the board's sketch is open on
  it (the sketch would write its copy over the board put back) or the person
  is busy on it (`Signex::person_busy_on_board`): a shape or route being
  drawn or a placement paused, text typed into Properties or the Polygons
  panel and not entered, or a move armed.
- **Unsaved work is never replaced without asking.** A document with unsaved
  changes is refused, nothing changed, and the reason says to ask the person
  and call again with `allow_dirty=true`; the replaced state stays on the
  undo stack, so Undo brings it back. A step the person undid and could redo
  refuses the call even with `allow_dirty` (the new step would drop it), and
  so do the person being busy on a sheet (`Signex::person_busy_on`), text
  typed into a row and not entered, a read-only document and a lease. A
  component row is held by its library's lease, as for the row's own Undo.
- **Work under way in a library editor** (#3933). No undo step holds it,
  so the call is refused, `allow_dirty` or not, with `<document> has
  <what>; nothing was changed`, while an open footprint has text typed into
  a Properties field or a value on the drawing and not entered, a placement
  dialog open, a Move or Align dialog open (both act on the selection, which
  a restore recalls from its step), a pad edit waiting for "This pad / All
  pads" or "Replace outline / Keep outline", a sketch tool step under way (a
  shape's first click placed, a centre pick armed), or a track, arc or
  polygon being placed (`FootprintEditorState::unfinished_work`). The Line
  and Place Track tools keep their last point after every segment, so both
  reasons say to press Esc. It also applies while an open symbol has a drag
  under way, polygon vertices placed and not finished, or a Move dialog open
  (`SymbolDocument::unfinished_work`). The symbol canvas's half-placed
  gesture holds canvas coordinates, or a handle index that is used only once
  the drag's move run starts, so a restore cannot leave it naming anything
  gone. Last, it applies while an open block diagram has
  Properties text typed and not committed, which the restore would drop
  with the selection it was typed for, or a connection half made
  (`BlockDiagramViewState::unfinished_work`). An Undo or a restore that
  does go ahead takes a footprint's pending tool step back to idle when it
  names a sketch entity the restored sketch lacks, so the next click never
  builds a shape on a missing Point (`ToolPending::settle_after_restore`).
- **The state the person confirmed** (#3931). A caller that reads the
  history and asks the person first passes `expect_revisions`, a JSON object
  keyed like `revisions`, of the revision it last saw of each document. A
  document that moved since refuses the whole call before anything changes,
  `allow_dirty` or not, with the reason in the shape of a stale
  `expect_revision`: `<document>: the document changed since revision <seen>
  (it is at <now>); read it again and retry. Nothing was changed`. A sheet
  compares its own revision. A symbol or footprint file, a block diagram or
  a component row has none ([PROVENANCE.md](PROVENANCE.md), "Revisions"):
  the `revision` `query_provenance` answered is the one to pass, and the
  document moved when a step it still holds left a newer revision, or when
  it changed later in a way no step shows: a symbol or footprint draft's own
  revision moved (every change and every opening moves it), a block diagram
  was opened again, or a row's history was opened again, reloaded,
  restarted, had its steps dropped or took a cascade
  (`DocumentState::history_changed_at`). The reason gives the newer of the
  two as `<now>`. The versions a library save bumps in an open symbol or
  footprint file move the draft's revision, so a save after the confirm is
  a move; they also reach every step the draft holds, so neither the restore
  nor Undo puts back a version from before the bump (#3935). A key that is
  not a document of `revisions`, or one named twice, is refused as a usage
  error; a document of `revisions` with no expected revision is put back as
  before. A key is a document id or an absolute path, as in `revisions`: the
  `id` and `path` `query_provenance` answers, and the keys of a restore's
  answered `revisions`, go in unchanged.
  An undo the person makes after the confirm refuses the call too: on a
  sheet, a symbol or a footprint file the undo moves its revision, so the
  call is refused as stale; on a block diagram or a row the undone step is
  one the person can redo, which refuses it.
- Every document is judged first: all of them are put back, or none.
- The answer: `restored` (whether anything changed), `group` (the sheets'
  step; `null` otherwise) and `revisions`, each document's revision now
  under the name the call gave it. A document already at its revision is left
  alone; when all are, `restored` is `false` and nothing is recorded.
- `signex-cli` confines every document of `revisions` and `expect_revisions`
  like a `document` operand. The socket takes both as JSON objects. The
  command has no menu row and no key. It is not an edit of an `apply_edits`
  list: like `revert` it steps the history.

## Origin (#2253)

The app knows, at dispatch, who a command comes from: `Origin::Person` (a
click, key, menu or the palette) or `Origin::Agent { pid, client }`. It is
app-side only: the engine's `HistoryEntry` has no field for it (#2178,
ADR-0001 D4).

- It is held for the length of one command, as `agent.serving` and
  `agent_edits.target` are, by `Signex::with_origin`, which puts the previous
  value back when the closure returns. No handler takes it as an argument.
- The socket sets it for every request it reads, a refused one included, with
  the pid of the client. `client` is the client's own name, when its request
  carries one (`signex-cli` sends its own); otherwise it stays empty rather
  than invented. It is a label: the request's class (`socket` or `cli`)
  comes from its transport, never from it (#3685).
- A headless run (`dispatch_command_headless`) sets it to an agent whose pid is
  the process's own.
- Messages: the "Agent request (pid N): ..." line is as before. An agent step
  keeps its origin next to its label (`AgentEdits::origins`), so the person's
  Ctrl+Z and Ctrl+Y say "Undone: Command client: color_net on main.snxsch
  (command client, pid N)".

Every command the agent runs on the socket that changes a document and lands
on the undo stack (`mutates_doc` and `undoable`: `color_net`,
`clear_all_net_colors`) is one engine transaction on the named sheet, stamped with a new undo group
and labelled "Command client: <command id> on <file>", the same way `apply_edits` makes
its step. The reply is unchanged (`ran`); the Messages line "Command client: color_net
on b.snxsch (undo group 7)" tells the agent the group for `revert`, which
works on these steps by the rules above. A command that makes no undo step
(`save_document`, `close_active_document`), or is refused, gets no group.

## Edits that read the disk (#2199)

An edit never reads a file inside `update` (epic #665; decision
https://github.com/alplabai/signex/issues/2199#issuecomment-6771692137).
What its checks need from disk (`command::edit_reads`): the library row of
`place_component` and `change_component` (#1297), the closed child file of
`sync_sheet_pins` and whether a
`place_sheet_symbol` file leaves the project through a link are planned from
the operands, and an `apply_edits` list plans the union of its edits, each on
the sheet it acts on; an edit
that waits for those reads also reads the project's closed sheets, with each
closed file a `place_sheet_symbol` of the list refers to (as a child-to-be,
not a page of its own), so the later edits of the list are judged against
it; a file that is missing or unreadable leaves the project incomplete. The
project's closed sheets are otherwise asked for by the check that needs them
(the name check of a wire, bus, label, power port or junction whose net
reaches another sheet, the designators and units of `place_component`, the
hierarchy-loop check of `place_sheet_symbol`): the edit is then refused with
nothing applied, the project is read, and the edit runs again on it.

- The command returns `CommandOutcome::Deferred { ticket }` and a `Task` that
  reads all of it on a blocking thread. Its completion
  (`AgentMsg::EditReadsLoaded`) carries the reads and the original request
  (command, operands, origin, whether the socket served it); the edit then runs
  through `run_operands` as it would have, with the reads in memory
  (`AgentEdits::reads`), and nothing is read while it runs. A list still runs
  as one step, one group on every sheet it touches; a refusal rolls them all
  back.
- The outcome is reported at completion: the socket keeps the request's reply
  (`agent.waiting`, by ticket) and answers when the edit has run, with what
  that run changed and logged (not what other requests or the person did
  while the reads ran); a headless run drives the task itself and takes the
  outcome by ticket, so its result line is unchanged. Replies to requests
  sent on the socket without waiting may therefore arrive in another order
  than the requests: match a reply to its request by `id`. The journal line
  (below) of an edit that waited, from the socket or a headless run, is
  written when it runs, once, with that run's outcome; the wait itself
  writes none.
- Staleness: the revision of the target sheet and of every open sheet of its
  project is recorded when the reads start (a list's other sheets are of that
  project, so they are among them). If one differs at completion, or
  a sheet of the project was opened or closed meanwhile, the edit is refused
  ("the document changed while its project and files were read; retry.
  Nothing was applied"); a sheet of another project or of none does not
  count. The open sheets in the read are replaced by their live state before
  a check uses them.
- A reader that fails (panics) is said in Messages and the edit is refused
  with the reason, not a retry.
- A socket request waiting for its reads meets the gate again when they
  land: it is refused, with nothing applied and the reason a new request
  would get, when agent connections were turned off ("agent connections are
  off"), turned off and on again (a new session token: "the session token is
  missing or wrong"), or its document left the agent's reach. Like that
  refusal at request time, it is a `refused` line of the access journal and
  has no edit line. An export whose worker already wrote its files
  (`fabrication_outputs`, `run_output_job`, `export_block_diagram`, a notebook
  PDF, an output-job PNG, `export_board_report`, `export_board_pdf`, and
  `generate_design_notebook` with `save=true`) is never refused this way
  (#3700, #3814): its reply is the real result, and its `reason` adds "the
  agent session ended while this ran:" and the gate's reason. A run that
  wrote nothing (a failed write, a report not saved) only answers and is
  refused as before. The other finishes that write files (the Export Job
  edits and saves, `save_snippet`, the checklist template and CSV,
  `generate_block_diagram` / `regenerate_block_diagram`) are not on the
  channel (`allow.rs`: a file path, no required `document`, or the person's
  config), so no socket request waits on them; a window's or a headless
  run's finish meets no gate.
- No read: a loose sheet, or a project whose sheets are all open, is checked
  from memory and the edit runs at once. A `place_component` that names an
  open library and one row of it reads that row, so it waits; one whose
  library is not open, or whose part matches no row or several, runs at once
  and is refused. A `place_sheet_symbol` always waits for its link check.
- A check that needs a read the plan did not make refuses ("a file this edit's
  check needs was not read first; retry"); it never reads.
- An agent edit never touches the cached designator scan a person's drop may
  wait on: `place_component` numbers from its own read of the project.
- The menu's Sync Sheet Pins, run by a person, still reads the child in
  `update`; moving it is the GUI side of #665.
- `check_drc` is a query, not an edit, and runs off the UI thread the same
  way. Of an open board it also updates the session's DRC run state of that
  board when it lands (#4093): the DRC panel, the status bar and
  `board_status` read it. It changes no document and adds no undo step.

## Previews

`preview_edits document=.. expect_revision=N edits=[..]` shows what an edit
list would do, without doing it; `clear_preview document=..` takes the
preview off.

- The list is parsed by `parse_edit_list` and each edit is prepared and run by
  the code `apply_edits` uses (`prepare`, `run_edits`, the edits' own operand
  handlers), on a throwaway copy of the sheet's engine that stands in the
  engines for the length of the call. The call never commits it: the copy is
  dropped, the sheet's own engine goes back untouched, and the Info lines and
  tasks the handlers raised are dropped with it. A timing Source the person is
  typing stays their draft: the preview runs without it, on the stored text.
- Both commands are reads (capability `read`, no `mutates_doc`): the sheet,
  its history, its revision, its dirty mark and its files never change, and
  neither needs the edit permission. The edits of a preview are not admitted
  as commands of their own; the `apply_edits` that follows is, and asks.
  Both are on the agent socket's allowlist (a required `document`).
- `expect_revision` is checked as for `apply_edits`: a stale one refuses the
  call ("No preview was made") and any preview the sheet showed is left alone.
  A call that is accepted replaces the preview the sheet showed.
- A preview shows one sheet. An edit that names another sheet is refused, as
  is one that writes a sheet the call did not name. The reads an edit list
  waits for ("Edits that read the disk") are planned and waited for as for
  `apply_edits`.
- The answer holds `previewed` (false when the list changes nothing),
  `base_revision`, `edits`, each edit's answer in `results`, and the ids the
  list would `added`, `changed` and `removed`, as the split a move-drag makes
  for its ghost.
- The ghost is the added and changed items, drawn above the sheet's content
  in a pending style: the item as the sheet would draw it, a soft tint over
  it and a dashed outline. It is not selectable, hit-tested or snapped to, and
  the window's focus, tab, selection, tool and drag are left as they were.
- A preview is cleared when its sheet changes (the settle every edit ends in,
  and again by the sheet's revision when it is drawn) and by `clear_preview`,
  which answers `cleared`. It is dropped with the sheet's engine: a close of
  a clean sheet, a delete or exclude, an undo back to the saved file. A dirty
  sheet parks on close with its engine and keeps its preview; a refused close
  keeps it too. A rename or Save As is the same sheet under a new path, so
  the preview moves with it, and a sheet opened later at the old path shows
  none.

## Journal

Every agent command that changes a document (or writes or closes one), and its outcome, is also a line
of the project's `.signex/agent-edits.jsonl`, with the revision before and
after and the undo group named here, so it can be replayed at the same
revision. A call across sheets is one line per sheet that got a step, all with
the same group (a call whose edits all name another sheet has that sheet's line
only). See `docs/AGENT_JOURNALS.md`.

## signex-cli

`apply_edits` needs `edit`; each edit is authorized again as a command of its
own (`gui_only`, capability, every path operand confined, every `document`
resolved and checked, as for a top-level command), then written back with the
checked paths. The documents named as keys of `expect_revisions` are resolved
and confined like a `document` operand. `--save` still gates `save_document`. The result line carries
the answer in `data` and the sheet in `changed`.

## Known limits

- A call may span the sheets of one project, never two projects. Cross-sheet
  groups are agent steps only: a person's own undo of a sheet is blocked while
  a later step sits above the group on another of its sheets (by design, as
  for annotate).
- `assign_net_class`, annotation and other project-wide data are not edits;
  that needs a decision on how project data joins a sheet's undo step. A
  command client's `assign_net_class` on the socket is still a net-class pick
  (`HistoryStep::Pick`) on the sheet, and since #4078 its class step has a
  group, which `revert` takes back by the project file (see "Net classes
  and design rules").
- A headless run has an origin but its commands are not grouped: it has no
  person, and its own `undo` refuses a grouped agent step. Grouping them waits
  for the journals (#2253).
- A click-click move that is already floating is widget-local state the app
  cannot see, so `revert` cannot refuse for it. A revert does not edit the
  selection for items other than wires, so a float over reverted agent items
  survives and, on its drop, finds no such uuids: it cancels or does nothing
  for items that no longer exist. The person's own items and work are not lost,
  as with their own Ctrl+Z during a float.
- What the edits' handlers say in Messages (Info lines, for instance "Cleared
  net-color overrides on ...") is held while the list runs and shown after the
  commit; a refused list shows none of it. Only this thread's Info lines are
  held (`diagnostics::hold_info`); warnings and errors are never.
- A person's redo is ended by an agent edit, as by any edit.
- The grid check on a placement point reads the person's snap settings.
