# Provenance of undo steps

Every undo step the app keeps says which catalog command made it, the
operands it ran with and where it came from (#3067). That covers every undo
history: a sheet, a board and the working copy of its open sketch, a symbol
file, a footprint file, a block diagram (#3174), a component row, and a
project's General, rule and net-class histories. `query_provenance` reads
it; its answer is in [CLI.md](CLI.md), "Who made each step".

The code is `signex_engine::provenance` (the stamp a step carries, the
helpers every stamped history shares and the objects a sheet step touched),
`signex_engine::pcb::provenance` (a board's steps), the `applied_steps_since`
of each history, `app::command::request::provenance` (stamping) and
`app::command::queries::provenance` (the query).

## How a step gets its provenance

- **The stamp travels with the step.** A history step carries a stamp: when
  it was recorded, the revision it left the document at and, once known, its
  command. An undo moves the step to the redo stack with its stamp; a redo
  moves it back with the same command and the revision it now leaves. So
  the listed steps are always the applied ones, each with its own command.
  A board keeps its stamps by timeline position, beside its undo labels,
  because its history holds inverse commands, not board states.
- **One place stamps.** `Signex::run_command_request`, the one request path
  every surface uses (`docs/EXTENSION_API.md`, "One request path"), takes a
  mark before it runs the request and, once the request returns, gives the
  request's provenance to every step recorded after the mark in any of the
  histories above. The second run of a waiting agent request
  (`app/agent/deferred.rs`) stamps the same way.
- **A stamp is never replaced.** A request run inside another (an undocked
  window's Undo, an agent request's own command) stamps first and keeps its
  provenance. An undo or a redo records no step, so it stamps nothing.
- **A step is dated when it began.** A drawing field previewed while it is
  typed lands as a step only when something else lands; that step keeps the
  time the preview opened, so a request that lands the person's preview
  does not take it as its own.
- **A CLI or socket request never shares a typing run.** Before and after
  such a request every open typing run (a sheet cell, a symbol or footprint
  field, a project's General field) is closed, so the request's edit is a
  step of its own and the person's next keystroke starts a new one.
- **A window request may join the person's typing run.** A request from the
  window (the command palette, a keybinding) is the person's own and closes
  no run, so its edit can merge into the step their typing opened before the
  request. That step keeps no command: it answers `"command": null` with the
  origin `window`, so the edit is never credited to a CLI or socket client.
- **Origin.** It comes from the transport, never from what the request says
  (#3685, ADR-0008 D3). A window request is `window`. A headless run is
  `cli`. An agent socket request is `socket`, whatever `client` name it
  gives, `signex-cli` included: the name is a label in the journals. The
  Command Log classes its rows the same way (`Signex::agent_transport`).
- **Client** (#3894). A step a socket request made also names the client:
  the name the connection gave itself (`"client": "review-bot"`), so steps
  of two socket clients, or of a client and the person, can be told apart.
  It is a label, as in the journals; the origin above is what decides. The
  window, a headless run and a client that gave no name answer
  `"client": null`.
- **A step no request made** (a canvas drag, a typed field, a panel edit)
  has no command; the answer gives `"command": null` and the origin
  `window`.
- **The rule that admitted it** (ADR-0008 D7). A step a request made names
  the rule the one request path admitted the request by (`ceiling-holds` on
  the desktop and the CLI). The person's Allow is not journaled, so this is
  where it is kept; a step with no command answers `"rule": null`. A socket
  request's gate, which meets the permission mode, is a line of the
  admission journal (`docs/AGENT_JOURNALS.md`).
- **What a step holds.** The operands are kept as the request gave them, so
  a long `apply_edits` payload is held by the steps it made, up to the undo
  depth; the steps of one request share one copy.

## Revisions

Every history dates its steps from one process-wide revision source, except
a board, whose revisions count per board. `revision` in the answer is the
one to pass as `since` next time:

- a sheet answers its own revision, a board its board revision;
- a symbol file, a footprint file, a block diagram and a component row have
  no revision of their own and answer the newest value of the revision
  source;
- a project answers the newest revision any of its three histories left it
  at.

`restore_revisions`'s `expect_revisions` (#3931) reads a library document as
moved after a revision when a step it holds is newer, or when it changed
later without a step (opened again, a history restarted or reloaded, the
versions a library save bumps, #3935). See AGENT_EDITS.md, "Restoring
revisions".

## Restoring a revision

`restore_revisions` (#3894, [AGENT_EDITS.md](AGENT_EDITS.md), "Restoring
revisions") puts a document back to the state it held at a revision. The
revisions are the ones this query answers, for a sheet and for a symbol file,
a footprint file, a block diagram and a component row alike, since every one
of their steps carries the revision it left (`signex_engine::revision_point`):

- The state at revision R is the one the newest applied step at or below R
  left. When no applied step is newer than R the document is still in it,
  and nothing is put back. When every applied step is newer, it is the state
  before the oldest kept step, so the `revision` read before a set of
  changes puts all of them back.
- When the undo depth has dropped older steps, a revision older than every
  kept step is refused: the state it names is gone. A block diagram keeps no
  count of dropped steps, so there a full undo stack refuses it too.
- A state the history no longer holds cannot be named: a step undone and then
  replaced by a new edit is gone, and a revision taken while it was applied
  names the state the newest step still applied left.
- On a board, a revision between two commands folded into one step (#4166)
  is refused: the fold kept no step that holds that board.
- A board follows the same rule (#3915): the state is made by running the
  undo steps of the newer applied steps, newest first, on a copy
  (`BoardEngine::board_at_revision`), and put back as one
  `BoardCommand::ReplaceBoard` step (AGENT_EDITS.md, "Restoring revisions").

## What the query lists

- The applied steps (the undo stack), oldest first. With `since` only the
  steps whose last application left a revision after `since`. Each step
  names its `history`: `sheet`, `board`, `symbol`, `footprint`,
  `block_diagram`, `component_row`, `general`, `rules` or `net_classes`.
- For a sheet, the objects of its thirteen object collections (symbols,
  wires, junctions, labels, sheet symbols, no-connects, text notes, buses,
  bus entries, drawings, no-ERC directives, directives and unions), by uuid,
  comparing the sheet before the step with the sheet after it. Sheet-level
  settings (paper, title block, net colours) are not listed. A net-class
  pick is listed in the project's `net_classes` history, not the sheet's.
- A sheet step an `apply_edits` call made (#4132) adds its `group` and
  `sub_steps`: each edit of the call as
  `{index, step_id, command, added, changed, removed}`, the object uuids it
  touched on this sheet, and each object of the step names in `step_id` the
  first edit that touched it. The call's journal line carries the same list
  as `sub_steps`; a line written before has none and still reads. See
  [AGENT_EDITS.md](AGENT_EDITS.md), "Edits within a call".
- A sheet step that changed connectivity adds `nets` (#4074); see
  [Net changes](#net-changes).
- For a board, the items its patches named: `footprint`, `track`, `via`,
  `zone`, `text`, `arc`, `free_pad`, `dimension` and `drawing` by uuid, each
  added, changed or removed once; a board setting no item stands for is one
  changed `board` object (`outline`, `sketch`, `grid`, `options`,
  `layer_stack`, `drawings`, `panel`, `nets`, `rooms`, and `contents` for
  a whole board put back by `restore_revisions`, #3915).
- A board step lists one row per command (#4166): commands that joined an
  undo group fold into the group's step, and each keeps its own row with
  its own revision, command and operands, kept beside the step. Each board
  row also names the undo `label` it carries (the label of the command's
  own step; omitted when it has none) and its undo `group` (omitted when it
  has none). A redo of a folded step gives all its rows the revision the
  redo left.
- For a board in sketch mode, `sketch_steps` lists every applied step of
  the sketch's working copy (`since` does not apply: the copy's steps are
  dated from the revision source, not the board's). When the session ends
  the sketch lands on the board as one board step.
- For a symbol or footprint file, each `symbol` or `footprint` by uuid, and
  a renamed file as the `setting` `display_name`.
- For a block diagram, each `group`, `block`, `port` and `connection` by
  id. A port added or removed also lists its block as changed.
- For a component row, each changed top-level field of the row by its
  stored name (`field`).
- For a project, one timeline of three histories, ordered by revision:
  General (each parameter by name as `parameter`, every other setting as one
  `setting`: `description`, `annotation`, `schematic_defaults`,
  `project_defaults`, `agent_journal`, `fab_outputs`, `diff_pair_classes`,
  `sections`, `rules`), rules (each changed section of the rule set by its
  stored name as `rule`; storing or dropping the rule set and the router
  tool as a `setting`) and net classes (each class by name as `net_class`).
- Steps the undo depth dropped are gone from the list, as from Undo.

## Net changes

A command client that shows a person what a step did can tell a junction
that only attaches to a net from one that joins two (VIN and 5V) without
deriving connectivity itself (#4074). Each sheet step whose connectivity
changed carries `nets`, computed by the netlist (`signex_net::netlist_changes`)
from the sheet right before and right after the step:

```json
"nets": {
  "joined":  [{"into": "5V", "from": ["VIN", "5V"]}],
  "split":   [{"from": "GND", "into": ["GND", "N$12"]}],
  "renamed": [{"from": "N$3", "to": "SDA"}]
}
```

- A net is known by its component pins. `joined`: nets whose pins are on
  one net after the step; `split`: a net whose pins are on two or more nets
  after it; `renamed`: a net whose pins stayed together under another name.
  A pin the step added or removed counts on neither side, and so does a pin
  the step left unwired (with no wire end, junction or label at its tip a
  pin is on no net): deleting the only wire on a pin takes the pin off its
  net and does not split the net.
- Names are the netlist's, before and after the step, auto names included.
  An auto name that only moved (`N$3` to `N$4`, the numbering follows the
  geometry) is no rename.
- The sheet alone is read: a name reaching the net from another sheet does
  not join it here, as the netlist of one sheet does not.
- Computed only when the query runs, never on each command. A step that
  added, changed or removed no part, wire, junction, label, sheet symbol,
  bus, bus entry or directive costs no netlist build.
- No `nets` when the step changed no connectivity, and none for a board or
  any other document.

## On the agent socket

The socket reads a project's provenance by naming its project file. Only
`query_provenance` may name an open project file there; every other command
names one of the project's sheets, as before.
