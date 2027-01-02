# Agent socket (#1924)

A person keeps Signex open; an agent works on the same project through the CLI.
The agent is a component of Signex, not a user of its window: it names its
document, uses the engine channel and never changes the person's active tab,
focus, panels, selection or tool. This page is the design of the running app's
side: the listener, its security and the registry. The CLI side (connect when a
live entry exists, otherwise run headless and hold the project; a GUI refusing
a project a headless run holds) is "Client" below and in [CLI.md](CLI.md).

Code: the wire types and their text form are `signex_commands::agent`, one
definition for both sides. The app's side is `crates/signex-app/src/app/agent/`;
the client's connection is `crates/signex-cli/src/channel.rs`. The runtime
folder (the files, the registry, the locks and the token) belongs to neither:
both reach it through the `ProjectLease` port of `signex-io`, whose adapter is
`crates/signex-io-native/src/project_lease/`.

## Off by default

Preferences > System › General > "Allow agent connections"
(`agent_connections_enabled` in `prefs.json`, default `false`). While it is off no socket and no token
exist and nothing listens or accepts a connection. The app still lists each
open project in the registry (below) and holds its lock, so that a headless
`signex-cli` run does not edit a file open in a window; those entries name no
socket. Turning the setting on at Save starts the listener and the entries
name its socket; turning it off at Save ends it: the socket is closed, the
connections are dropped, the socket and token files are removed, and the
entries lose their socket. A headless run never listens, whatever its config
root says, and lists nothing.

## Transport

The listener is an iced `Subscription` (`listener.rs`). One future owns the
socket, every connection and the files, so ending the subscription ends all of
them. A connection only frames lines; each request line becomes
`Message::Agent(AgentMsg::Request { .. })` (its own root family, routed to
`dispatch_agent_message`) and runs inside `Signex::update`,
like a click. That is one sequential queue: a person's edit and an agent's
request never interleave inside an edit. The reply goes back to the connection
when `update` has run the request. No window is created and nothing in
`iced::window` is called.

- macOS and Linux: a Unix socket `<runtime dir>/<boot id>.sock`, mode 0600.
- Windows: the named pipe `\\.\pipe\signex-agent-<boot id>`.
- No TCP port, no network.
- At most 8 connections at once; one that sits idle for 120 s is closed, and
  so is one that does not read a reply within 30 s.
- The listener's reports (`ListenerStarted`, `ListenerFailed`) carry its boot
  id; a report of a listener the app has since replaced is ignored.
- On Windows a client that connects and closes at once breaks the waiting pipe
  instance; it is replaced with a fresh one and is not counted as a failure.

## Origin

Every request the app reads runs with the origin `Agent { pid, client }` and
the app puts the person's origin back when it has answered, a refusal included
(`docs/AGENT_EDITS.md`, "Origin"). A command that changes a document is then
one labelled undo step. The Messages line "Agent request (pid N): ..." is the
same as ever.

## Wire format

JSON Lines: one request object per line, one reply object per line, in order.

```
{"token": "<session token>", "id": "apply_edits", "args": {"document": "<id or absolute path>", ...}}
{"id": "apply_edits", "status": "answered", "data": {...}, "messages": [...], "changed": ["/abs/path.snxsch"]}
```

`args` take the forms `signex-cli` sends (a string, a number, a boolean,
`[x, y]` for a point, the edit list of `apply_edits`, for `apply_edits` the
object `expect_revisions` of document to revision, for `restore_revisions`
the objects `revisions` (#3894) and `expect_revisions` (#3931) of document
to revision, and for `revert` the
list `documents` of strings). The reply is the headless
runner's envelope without its `run` and `seq`: `status` is `answered`, `ran`,
`refused` or `failed`, `reason` and `data` appear when there is one, `messages`
are the lines the command wrote to the Messages panel, its own only: those its
work and its owed solve logged. Lines the person, another request or a
background worker logged meanwhile that the request did not cause are not
included (#3687). `changed` the documents
whose content or unsaved state differ; a document is listed on every edit
that moves its revision, and one with no revision yet only when its
unsaved state flips; a component row, which has no file of its own, is
never listed ([CLI.md](CLI.md), the `changed` row, #4285). `id` is `null` until the token has
proved the request is from a client that holds it. The statuses and the reading
of a command's outcome are `signex_commands::agent::Status` and
`signex_app::headless::RequestOutcome`, shared with `signex-cli`: one mapping,
never a fake `ran`.

**Versions** (ADR-0006, "Compatibility"). The wire has a version of its own,
`signex-agent/1`, apart from the app's. A request says which form it is in by
its `protocol`:

| Field | No `protocol` | `"protocol": "signex-agent/1"` |
|---|---|---|
| `token`, `id` | required | required |
| `args`, `client`, `if_revision`, `mode` | optional | optional, the same meaning |
| what the client says it may do | `grants` | `claimed_rights` |

- A request is read strictly in its form: a field that form does not have is
  refused, `claimed_rights` without a `protocol` and `grants` with one
  included. Another `protocol` is refused with the versions the app reads.
- The form without a `protocol` is the one every client wrote before there was
  a version. It is accepted unchanged and gets no new field. Dropping it is a
  decision of its own.
- A reply has one form for both. A client ignores a field of it that it does
  not know.
- A client picks the form before its first line, from the `protocol` of the
  registry entry ("Registry" below). An app from before the versions advertises
  none and refuses the field, so `signex-cli` sends it the form without one.

**Events** (#2326). `changed` says which documents a request changed;
`events` says how:

```
"events": [{"event": "document_changed",
            "document": {"root": "/", "names": ["home", "ada", "p", "main.snxsch"]},
            "collections": ["wires", "junctions"], "cause": "edit"}]
```

| Field | Meaning |
|---|---|
| `event` | `document_changed`, the only one so far |
| `document` | the document's store key: its file system root and the names under it |
| `collections` | what changed on it: `symbols`, `wires`, `labels`, `text_notes`, `buses`, `bus_entries`, `junctions`, `no_connects`, `child_sheets`, `drawings`, `lib_symbols`, `paper`, `no_erc_directives`, `font_family`, `net_colors`, `directives`, `harness`, `unions`, `net_parameters` |
| `cause` | `edit`, or `step` for an undo step taken back or made again |

- They come with the reply to the request that made the change, one entry per
  document and cause. There is no subscription, and a client never sees what
  another client or the person changed. Text the person was typing that the
  request landed first is not in them, though `changed` names its sheet.
- A `revert` of the newest step says `step`. One that lands as a new step says
  `edit`: an older step (`allow_older`), several groups, or chosen `edits`. So
  does `restore_revisions`.
- Schematic sheets are the only documents that have events today. A change to
  a board, a library part or a project file is in `changed` alone, so
  `changed` stays the complete list.
- A reply with none has no `events` field: a query, a refusal, a preview. A
  client leaves out an event or a field it does not know.
- A headless `signex-cli` run writes the same field in its result line. An
  attached run writes only those of documents inside its own folders.

**`hello`** asks what the app speaks. It is a request with the id `hello`, the
token and no `args`, in either form, and no catalog command:

```
{"protocol": "signex-agent/1", "token": "<session token>", "id": "hello"}
{"id": "hello", "status": "answered", "data": {"app_version": "...", "features": [], "protocols": ["signex-agent/1"]}, "messages": [], "changed": []}
```

`features` names the optional parts of the protocol the app has; there are none
yet. `hello` runs no command and changes nothing. It leaves the Messages line
every request does ("Security" below), but no Command Log row and no journal
line, the `grants` line of the access journal included. An `if_revision` and a
`mode` have no effect on it. With a wrong token it is refused and recorded as
any other request.

The text below calls the claimed rights `grants`; in a `signex-agent/1`
request they are `claimed_rights`.

Two optional request fields name the client for the agent journals (#2253,
`docs/AGENT_JOURNALS.md`): `"client"` (a program name, `signex-cli`) and
`"grants"` (a list of what it may do: `read`, `edit`, `save`,
`allow-path:<dir>`). The app records them, never trusts them: its own checks
apply on top. The client name is also the `client` of the origin, a label
only: a socket request's undo steps and Command Log row are the socket's
whatever name it gives, `signex-cli` included (#3685). One grant
is read as an opt-in (#3065), and only to narrow the person's: `network-read`
is the person's grant (#3686), given per project in `prefs.json`
(`agent_network_read`, a list of project file paths; off by default, with no
Preferences control yet: #4033 adds one). A
command whose catalog row declares the network (`needs_network`) is refused
unless the person granted `network-read` on the named document's project
and `grants` names it too, so a client cannot widen what the person gave,
and a client that names nothing stays offline. No command on the allowlist reaches
the network yet. An `apply_edits` list never carries such a command, whatever
the grants: it runs as its own request. A third field, `"mode"`, names the
client's own permission mode; it can only make the person's stricter
("Permission modes" below), and a name that is no mode is refused.

One optional field is a precondition (#2495): `"if_revision"`, a whole number.
The request runs only while the document its `document` argument names is
still at that revision, the one `read_document` reports (a board whose
strings' glyphs alone moved its revision since still is). Otherwise it is
refused (`refused`, with the revision it is at) and nothing runs. A request
with `if_revision` and no `document` is refused too. The request goes through
the same path as every other surface's (`docs/EXTENSION_API.md`, "One request
path").

**Admission** (ADR-0008 SS-0b, #3720). Every request on this channel is
stamped as an agent acting for the app's one person; no field of the request
(`client`, `mode`, `grants`) makes it the person. Admission decides each
request but `hello`, which runs no command, once, in this order, and a denial
wins over everything after it:
the subject, the command's catalog row, the acting user's ceiling, then the
permission mode ("Permission modes" below). So a request admission denies
is refused at once and never waits for the person's answer. Each edit of an
`apply_edits` list is admitted as a command of its own before any of them
runs. Admission decides again before work a request left owed runs (its
reads landed, or the person allowed it); there a mode that now asks lets it
run, as before. Work that already made its change and still owes more (a
`footprint_sketch_move`, whose solve is owed) is not let in by an Ask: until
the person can be asked about it (#3731), it is refused with `owed-work`
and its change is taken back. A headless run's owed work meets admission
again too, under the subject its
run stamps (ADR-0008 D9). Owed work denied there is said in Messages with
the rule id, and a change it already made is taken back to the document's
last finished state. A refusal is `refused` with a reason that names the
rule:

| Rule id | Refused when |
|---|---|
| `no-ceiling` | the app holds no ceiling (ADR-0008 D6) |
| `not-a-member` | the acting user is not a member, or a `Service` call presents another core's handle |
| `no-project-read` | the acting user's ceiling holds no project read |
| `default-deny` | no rule allows it: a subject that does not match its surface, or the app's own `Service` asking for a catalog command |
| `no-catalog-row` | the command has no catalog row (the allowlist refuses such a request first) |
| `unclassified-row` | the command's row has no capability |
| `outside-ceiling` | the acting user's ceiling does not hold the row's capability group |
| `session-wide` | a session-wide command without the ceiling's session-wide flag (ADR-0008 D13): Save All, a change to what `project_settings` answers with (sheets, variants, libraries, annotation, version control, requirements, fonts), or to a rule (design rules, net classes, power rails, schematic layout rules, board teardrop and length rules, check waivers, and the No ERC, net parameter, net tie, Net Blanket, Compile Mask and Differential Pair directives); `signex_commands::admission::SESSION_WIDE` lists them |
| `mode-refuses` | the permission mode refuses it; the reason is Plan's, as before |
| `owed-work` | owed work that already made its change (a sketch move whose solve is owed) meets a mode that now asks; its change is taken back (ADR-0008 D9, until park-and-ask, #3731) |
| `consent-stale` | the request the person allowed changed since it was asked, or a document of its project did, or its document is now in another open project ("Consent tickets" below) |
| `consent-used` | its consent ticket was used already |

A request that passes is allowed by one of `ceiling-holds`, `mode-allows`,
`session-allowance`, `recorded-answer` or `owed-work`, or waits for the
person by `mode-asks`. The person's answer itself is refused by
`person-only` or `not-the-requester`. The core's own `Service` (its policy
and timer adapters, ADR-0008 D3) may do exactly its rows (apply a policy
snapshot, write and remove recovery copies, write set-aside copies, renew,
expire and release leases, settle owed work, and read for the
external-change poll), each allowed by `service-row`, and no catalog
command (`default-deny`); no adapter asks for one yet. The golden table
`app/core/ports/admission/testdata/admission.golden.tsv` pins every
decision over the facts admission reads.
A footprint's inline settle that ends with its sketch solve still owed is a
rejected solve, rolled back with `sketch-unsolved` and a Messages line
(ADR-0008 D11). The mode is clamped to the ceiling's most trusting mode.
Every id but `no-ceiling`, `multi-member-not-ready`,
`effect-exceeds-capability` and `sketch-unsolved` is one this slice chose
for a rule ADR-0008 D7 names without one. The desktop
and the CLI start with the full ceiling for their one person, so only the
mode refuses or asks there, as before.

## Journals

The app writes the access journal of every open project: a connection
accepted (after the peer check), refused (at connect, or a request turned away
before its command was looked at: a bad token, a malformed line, a command off
the allowlist; each with its reason), closed, and the `grants` a client
reports when it first reports them or changes them. Each request that reaches
the handler of a command that changes a document (or writes or closes one) is
a line in the edit journal. Every admission decision on an agent's request,
reads included, and every decision that does not allow, is a line in the
admission journal, with its rule id (ADR-0008 D7).
The session token is never written. See `docs/AGENT_JOURNALS.md`.

## Permission modes

The person decides what an agent may do without asking them (#2274, decided
by Caner on 2026-11-27). Four modes:

| Mode | Edits in a document (in memory, one undo step each) | Writes to disk (save, export, library writes, removals) | Reads and queries |
|---|---|---|---|
| Plan | refused | refused | allowed |
| Manual (the default) | each call asks the person, with "Allow for this session" | each call asks, with "Allow for this session" | allowed |
| Auto-edit | allowed | asks, with "Allow for this session" | allowed |
| Full auto | allowed | allowed, inside the project | allowed |

- **Where it is set.** Preferences ▸ General, "Agent permission mode",
  beside "Allow agent connections", for the project in view. It is kept in
  the person's `prefs.json` (`agent_permission_modes`, the project file's
  path to the mode name), never in the project, which may be shared through
  git. A project with no entry is Manual. Under it, "Connected agents" lists
  each client process (its client name, or its pid) with a mode of its own
  for as long as one of its connections lasts; Project follows the
  project's mode. A mode and the session allowances ("Allow for this
  session") still belong to the client
  process: every connection of one process shares them, and they end when
  its last connection closes (a mode per connection is #3607). The name is the
  one the client process gave on its first request (none if it gave none),
  kept until its connections close: a later name, or a request with none,
  stays on the same row and mode (#3301). Nothing an agent sends changes
  either: no catalog command sets a mode.
- **How a request is classed.** By its command's capability, the one
  helper `signex_commands::capability::capability_of` that `signex-cli`
  grants by too: `read` is a read, `edit` an edit, `save`, `export`,
  `library-write` and `delete` a write. The table itself is
  `signex_commands::permission::verdict`.
- **Where it is enforced.** In the app, where the request runs
  (`agent/handler.rs`, `run_agent_command`), after the allowlist and the
  document gate and before the request path. A request may carry
  `"mode": "plan" | "manual" | "auto-edit" | "full-auto"` (a `signex-cli
  --mode` run sends its own); the app applies the stricter of it and the
  person's, so a client can only lower its rights. Plan's refusal names the
  mode and is an access event.
- **Asking.** A request the mode asks about waits with nothing changed.
  Every open window (the main window and each undocked one, since an agent
  may act on an undocked board) shows the same line above its status bar,
  "Agent <client> wants to <command> <document>", with Allow, Allow for
  this session and Deny, and Messages says the same once. An answer in any
  window answers it, and the line goes from every window. After an answer
  the next request's buttons are greyed and take no click for 400 ms, so
  the second click of a double-click on Allow does not answer it (decided
  by Caner 2026-12-06, #3320). It is never a dialog and never takes the
  person's focus; later requests queue behind it ("+N waiting"). It paints
  above every open dialog (Preferences included), so it can be answered
  while one is up; only a blocking card (an error notice, Print Preview)
  hides it, and the 60 s still run then. A request naming a document with
  no file of its own (a component row) is asked about too. Allow runs
  the request as it would have run at once (one undo step, journaled) after
  the gate is checked again (connections on, the same token, the document
  still open, admission, its `if_revision`, and no branch switch since the
  request when it names a point, a pin or an item by its id, or carries another
  choice from an earlier answer, #4445); Allow for this session also lets the
  client process's next requests of the same class (edit, or write)
  run unasked until its last connection closes; Deny refuses it
  ("The person denied ..."). A request nobody answers is refused after 60 s
  ("No answer from the person within 60 s"), and one whose connection closes
  is refused then; when a process's last connection closes, its session
  allowances and its own mode go with it.
- **Work left waiting by a closed connection** (#3701). The listener numbers
  each connection it accepts, and a request's waiting work (an edit waiting
  for its reads, a check, owed work) keeps its connection's id. When the
  connection closes, the work is marked closed: when it lands it is turned
  away ("the connection that sent it closed"), with nothing changed, and
  files an export already wrote are reported with that note. It is never
  read as a headless run's work, and no process that later takes the same
  pid and client name decides it. The listener sees a connection close only
  once its pending reply is written, so today this guards against a closed
  connection's work outliving it rather than a path a client can reach.
- **Consent tickets** (ADR-0008 D7, #3720). An Ask opens a ticket bound to a
  hash of the request: its command, its arguments and the revision of every
  document of its project, open or not: its sheets and board, its project
  file, its Design Notebook, its export jobs and the block diagrams in its
  folder. A revision moves on every change of the document's content (an
  undo, a redo, an edit back to the saved state, a discard, a restore or
  reload, a project-wide Replace into a closed sheet, a run kept in an
  export job's history and a read of a file another program wrote included)
  and never returns to an earlier value; opening, closing or saving a
  document does not move it. Save As and rename do: the document at the new
  path is a change. A repair of a repeated document id is not.
  The core computes the hash and checks the ticket itself. The window's
  answer is the person's `answer` call: admission records it only from the person,
  of the request's own acting user, and with a ceiling (`person-only`,
  `not-the-requester`, `no-ceiling`); otherwise Messages says the answer was
  not recorded and the request still waits. The request then uses its
  ticket once: if any document of the project changed while it waited, or
  the request is not the one asked about, it is refused (`consent-stale`),
  and a ticket used once is refused again (`consent-used`). So an edit the
  person makes anywhere in the project while the line is up means the agent
  must ask again. An answered request whose document is now in another open
  project (its tab was closed or opened while the person was asked, #4338)
  is refused too (`consent-stale`), with "the document's project changed
  while you were asked; ask again". A session allowance is kept per acting
  user, connection and class.
- **Journal.** Each ask, answer, timeout and mode change is a line of the
  project's `agent-access.jsonl`: `event` is `approval_asked`, `approved`,
  `approved_for_session`, `denied`, `approval_timed_out` or `mode`, with the
  connection's `pid` and `client`, and `reason` the command and the
  document's name (for `mode`, the new mode's name, or `project` when a
  connection goes back to the project's).
- **Headless.** A headless run has nobody to ask: `signex-cli --mode`
  (default `auto-edit`, the `read,edit` it always held) decides alone, and a
  Manual run refuses its edits and writes ([CLI.md](CLI.md), "Permission
  modes").

## Allowlist

Derived from the command catalog (`allow.rs`), not listed by hand:

- the #2172 queries: `list_documents`, `document_info`, `resolve`, `find_items`,
  `read_document`, `query_pins`, `describe` (#2326, the schemas of one command:
  [CLI.md](CLI.md), "Command schemas"), the checks `check_erc` and `check_drc`
  (#2199) and `check_requirements` (#2339), each answered once its run lands,
  like an edit waiting for its reads
  ([CLI.md](CLI.md), "Checks on demand" and "Requirement checks"), and the Rules manager reads
  `rules_list`, `rules_get`, `rules_effective`, `rules_explain`,
  `rules_conflicts`, `rules_matrix_get` and `rules_preset_diff` (#2398), and
  the board queries `measure_board`,
  `query_board_nets` and `find_similar_items` (#2403), and the board's panel
  `board_panel` (#2410), the board's layout plan `layout_plan_get` and
  `layout_plan_status` (#2942), and the Project tab's `project_settings`
  (#1689-#1693), and the board against the schematic
  `check_board_against_schematic` (#2462) and the board's counters
  `board_status` (#2460), each answered once its reads land
  ([CLI.md](CLI.md), "Board against schematic" and "Board status"),
  `query_rail_budget` (#2943), answered once its parts are read
  ([CLI.md](CLI.md), "Rail budgets"; why a file was not read is one of the
  [words that `signex-cli` uses](CLI.md#unread-reasons)), the BOM's
  `bom_lines` (#1988;
  [CLI.md](CLI.md), "BOM lines"), `query_power_tree` (#1313), answered
  once its run lands ([CLI.md](CLI.md), "Power tree"), the project's image
  assets `list_image_assets` (#1116), answered once its scan lands
  ([CLI.md](CLI.md), "Images"), `render_view`
  (#3075), a sheet or a board drawn to a PNG in memory and answered with
  the image as base64 (`png_base64`), so no file is written; an image whose
  text would not fit one reply line (64 MiB, the client's read limit) is
  refused. Without `document` it draws the person's active document, the
  one query here that reads the active tab, and only reads it
  ([CLI.md](CLI.md), "Rendering a view"), and `query_provenance` (#3067,
  who made each applied undo step of any open document, a project named by
  its project file included; [CLI.md](CLI.md), "Who made each step");
- a command that names its document with a required `document` operand and
  takes no file path (the placements' optional `document` does not count; they
  stay reachable through `apply_edits`): today `apply_edits`, `revert`, `color_net`,
  `clear_all_net_colors`, the read-only board reports `board_report_bom`,
  `board_report_netlist`, `board_report_net_length` and
  `board_report_components` (#2404, each answers with its table as JSON),
  `board_assembly_drawing` (#2486; answers one assembly drawing as SVG text
  and writes nothing),
  `repour_all` (#2216; fills the named board's pours again and answers with
  each pour's pieces, copper area and removed islands; one undo step when
  it fills unfilled pours (#2506), so it needs `edit` and is journaled),
  `assign_net_class`, `autoplace_fields` (#1667; one undo step on the named
  sheet), `save_document`, `close_active_document`, the board
  view's layer commands `hide_layer`, `highlight_layer`, `hide_layer_group`,
  `show_layer_group`, `show_layer_set` and `save_layer_set` (#2394; view state
  of the named board, no undo step; `save_layer_set` also keeps the set in the
  person's preferences), the Layers panel's board view commands
  `set_layer_visible`, `set_active_layer`, `set_layer_color`,
  `show_used_layers_only`, `set_object_visible` and `set_object_transparency`
  (#2363; view state of the named board, no undo step), the Rules manager edits `rules_add`, `rules_set`,
  `rules_remove`, `rules_enable`, `rules_matrix_set`, `rules_set_create`,
  `rules_set_edit`, `rules_set_apply`, `rules_set_unapply` (#4329) and
  `rules_preset_apply` (#2398;
  `document` is the project or any document of it), the board's DRC
  results and net classes
  (#2399, #2400): `show_drc_violation`, `filter_drc_results`,
  `waive_drc_violation`, `unwaive_drc_violation`, the DRC fixes `fix_drc`
  and `fix_drc_violation` (#2940, one undo step on the board),
  `add_net_class`,
  `rename_net_class`, `delete_net_class`, `set_net_class_rules` and
  `assign_board_net_class`, each answering with what it did, the
  Interactive Routing options `route_options` (#2719; tool state, no undo
  step, [CLI.md](CLI.md), "Routing options"), the board
  edits `set_layer_stack`, `lock_board_items`, `unlock_board_items`,
  `set_via_span` and `set_layer_sizes` (#2401, #2407: each one undo step on
  the board it names, [PCB_LAYER_STACK.md](PCB_LAYER_STACK.md)), the pad edit
  `set_pad_shape` (#2242: a trapezoid with its `delta` or a custom pad with
  its `corners`, pad-local mm; one undo step), the pour edits
  `set_pour_corners` and `set_pour_fill` (#2578, #2579: corners and size,
  solid or hatched fill with its width and gap; one undo step each,
  answered with the pours and their fill, [PCB_TOOLS.md](PCB_TOOLS.md),
  "Corners and hatched fill"), and the board
  Tools edits (#2408, #2409, #3499) `stitch_vias`, `add_teardrops`,
  `remove_teardrops`, `remove_unused_pad_shapes`, `restore_pad_shapes`,
  `gloss_selected_routes`, `board_shape_from_selection`,
  `keepout_from_selection` and `arrange_in_box`, and `set_board_outline`
  (#4092, the outline from typed corners, [CLI.md](CLI.md), "Board
  outline"), each one board undo step
  answered with the uuids it added, removed and changed (the pad shape
  tools also with `pad_shapes`, the rings per copper layer)
  ([PCB_TOOLS.md](PCB_TOOLS.md), "Board Tools"), the board rule edits
  `set_teardrop_rule`, `set_pad_teardrop` and `set_pour_properties` (one
  board undo step each, answered with the rule, the pads or the pours as
  JSON; [PCB_TOOLS.md](PCB_TOOLS.md), "Teardrop rule" and "Pour
  properties"), and the board drawing edits
  `add_board_graphic` and `set_board_graphic` (#2424; one board undo step
  each, answered with the drawing as JSON), `set_board_string` (#4383; a
  placed string's font, bold, italic, inverted or inverted margin, one
  board undo step, [PCB_TOOLS.md](PCB_TOOLS.md), "Fonts and inverted
  strings"), the area tools
  `place_board_fill`, `place_board_region`, `place_board_polygon_pour`,
  `place_board_keepout` and `place_board_pour_cutout` with their board,
  layer, corners and net (#2470; one board undo step each, answered with
  the area as JSON, [CLI.md](CLI.md), "Board areas"), the edits of the
  board's click tools `move_board_origin`, `add_board_pad`,
  `add_board_string`, `add_board_arc`, `slice_board_pours` and
  `add_board_dimension` (#4418; one board undo step each, on a named layer,
  [CLI.md](CLI.md), "Pads, strings, arcs and dimensions of a board"), and
  `set_footprint_text` (#2368;
  a component's designator or comment placed, turned, sized or justified on
  its own, one board undo step, answered with the text as JSON), and the
  symbol editor's curve shapes `symbol_draw_elliptical_arc`,
  `symbol_draw_bezier`, `symbol_draw_round_rectangle` and `symbol_draw_pie`
  (#2838; one undo step of the named symbol's editor, answered with the
  graphic as JSON, [CLI.md](CLI.md) "Symbol shapes"), and
  `edit_symbol_pins` (#2817; the Pin table's bulk edit and Paste rows on a
  symbol file, one undo step on it, answered with the pins as JSON; an
  agent names only an open project's documents, so a loose symbol file is
  for the CLI; [CLI.md](CLI.md), "Symbol pins"), and the
  length tuning commands
  `tune_net_length` and `tune_diff_pair` (#2389; one undo step on the named
  board, for the net `net` names or the tracks `ids` names, answered with
  the tuned nets and their lengths as JSON), the pair
  width `set_diff_pair_width` (#2585; one undo step, for the pair of the net
  `net` names or the tracks `ids` names and those coupled to them, answered
  with the pair, its nets, the tracks changed and the gap), the
  length-matching commands
  `length_matching` (the groups as JSON), `set_length_group` and
  `remove_length_group` (#2797; one undo step each,
  [PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md)), the mechanical layer
  pairs `set_mechanical_pair` (#4331; one undo step, answered with the
  board's pairs, [PCB_BOARD_OPTIONS.md](PCB_BOARD_OPTIONS.md)), and
  `update_pcb_from_schematic` (#2470; for the project of the named sheet or
  board, `dry_run=true` or `apply=true`, answered with the change list once
  it is read; an apply is one undo step on the board, [CLI.md](CLI.md),
  "Update PCB from schematic"; its `document` is optional in the catalog,
  for a script's call on the active project, but the channel keeps it required, by
  hand in `DOCUMENT_NAMED_ON_CHANNEL`, since its gate acts only on a named
  document), and `annotate_schematic_quietly` (#2470; numbers the project of
  the named sheet as Annotate Schematics Quietly does, answered with each
  designator it changed once the project's sheets are read; also kept
  required by hand in `DOCUMENT_NAMED_ON_CHANNEL`; the Annotate dialog
  `annotate_schematic` is refused with a reason that names this form), and
  `run_drc` (#4123; Run DRC on the named open board, in view or not, its
  result kept as that board's last run; answered `ran` when the run starts,
  with no findings: `check_drc` answers them; also kept required by hand in
  `DOCUMENT_NAMED_ON_CHANNEL`), and the
  routing tools `place_board_route`, `place_board_track`,
  `place_board_quick_route`, `place_board_diff_pair`,
  `place_board_multi_route` and `place_board_via` (#2470; one undo step on
  the named board, answered with the tracks and vias made;
  [CLI.md](CLI.md), "Routing a board"), and the
  panel edits `panelize_board`, `remove_board_panel` and `set_board_panel`
  (#2410; one undo step on the named board each, answered with the panel as
  JSON), and `layout_plan_set` (#2942; one undo step on the named board,
  answered with the plan as JSON), and the board's `swap_pins`, `swap_gates`,
  `save_board_reuse_block` and `place_board_reuse_block` (#2410; a swap is
  one undo step across the board and its sheet, a save writes the block's
  file in the project's `reuse-blocks` folder and is answered when it is
  written or is not, and a place may wait for the
  project's blocks to be read like an edit waiting for its reads; a swap or
  a place names its component by `ids`, its uuid, or by `designator`,
  exactly one), and the same swaps on a sheet, `swap_schematic_pins` and
  `swap_schematic_gates` (#1261; one undo step on the named sheet, the
  board left for Update PCB, the part named by `ids`, one placed unit's
  uuid, or by `designator`), and the drawing order `bring_drawings_forward`,
  `bring_drawings_to_front`, `send_drawings_backward` and
  `send_drawings_to_back` and `delete_selection` (#2326; one undo step on
  the items `ids` names by uuid on the named sheet, or for a delete the named
  board, answered with `document`, `ids` and `changed`; a uuid that names
  nothing there refuses the whole command; [CLI.md](CLI.md), "Drawing order
  and Delete by uuid"), and the align, distribute, rotate, mirror, flip and
  drawing order commands of any object (#2326; one undo step on the objects
  `ids` names on the named sheet or board, answered with `skipped` as well,
  what stayed; [CLI.md](CLI.md), "Align, turn and order by uuid"), and
  `split_wire`, `add_bus_entry`, `add_sheet_drawing`, `add_harness_wire`,
  `add_harness_connector` and `add_harness_entry` (#4418; one undo step on the
  named sheet; [CLI.md](CLI.md), "Edits of the click tools";
  `add_sheet_table` names its sheet too and is refused, because no command
  fills its cells yet), and the
  Project tab edits `project_move_sheet`, `project_add_variant`,
  `project_rename_variant`, `project_remove_variant`,
  `project_set_active_variant`, `project_move_library`,
  `project_set_annotate_undo` and `project_set_version_control`
  (#1689-#1693; `document` is the project or any document of it), and the
  Requirements section's `project_add_requirement`,
  `project_set_requirement`, `project_remove_requirement`,
  `project_enable_requirement` and `project_run_requirements` (#2339), and
  `apply_board_schematic_differences` (#2462; the Compare Board with
  Schematic Apply for the rows named by id, one board undo step and one
  schematic undo group, answered once its reads land), and
  `project_set_rail` (#2943; one undo step of the project's history,
  [CLI.md](CLI.md), "Rail budgets"), and the schematic layout edits
  `set_net_drawing_policy`, `set_sheet_rule`, `add_sheet_keepout`,
  `remove_sheet_keepout`, `resize_sheet_keepout`, `create_module`,
  `rename_module`,
  `set_module_core`, `add_module_members`, `remove_module_members` and
  `delete_module` with the queries `get_schematic_layout_rules` and
  `list_modules` (#3666; each edit one undo step of the project, `dry_run`
  answers without changing it; [CLI.md](CLI.md), "Schematic layout rules
  and modules"), and
  the footprint editor's `footprint_move_pads` and `footprint_align_pads`
  (#3013; one undo step of the named footprint, answered with its named
  pads as JSON; [CLI.md](CLI.md), "Footprint pads"), and
  `footprint_sketch_move` (#3720; a sketch drag tick on the named
  footprint, answered once its owed solve landed, and taken back when its
  re-admission denies it; [CLI.md](CLI.md), "Footprint pads"), and
  `apply_library_updates` (#3013; the Library Updates dialog's Update
  Selected Components for the named sheet; [CLI.md](CLI.md), "Library
  dialogs"). The project-ownership gate (`document_gate`) passes a footprint
  open in a tab when one open project alone owns it (#3803). Its library is
  the deepest library, listed by an open project or open in the app, whose
  folder holds it. In a library exactly one open project lists as
  project-local, it is that project's. In no library, it is the project's
  whose folder is the deepest one holding it. Otherwise it belongs to no
  project and is refused with the reason, in this order: a library an open
  project lists as shared or global; an open library no open project lists;
  a library more than one open project lists; a folder that is the folder
  of more than one open project. The refusal puts the reason before the
  footprint and the library, so the Messages line keeps it. The owner is
  the one `DocumentState::project_of` gives, so a footprint of no project
  is not in the socket's listing and its journal lines go where a request
  naming no project's go. The gate reads no disk:
  libraries and folders are matched by how their paths are spelled, so a
  library reached through a symbolic link is matched by the spelling the
  tab's path uses, and a library path that is not absolute on this machine
  (`C:\…` read on macOS) holds no footprint. A library on disk that is
  neither open nor listed is not seen, and a footprint in it counts as
  loose. The save catches it instead (#3835): before it writes a footprint
  of an open project, the save finds the nearest `.snxlib` above the file
  on disk, and when the project does not list that library as
  project-local, an agent's save is refused with the reason in Messages.
  A headless run counts as an agent (ADR-0008 D3), so its save is
  refused the same way and its line fails with the reason
  ([CLI.md](CLI.md)). A person's save goes through, with a warning in
  Messages. A symbol save is checked the same way (#4034), its owning
  project found by the footprint rule above, with no IO. The check runs
  before the library is opened, since opening a
  library with a repository writes its Git settings. The save
  reads the ambient origin for this when it is asked for, and a save
  queued behind a running write of the file keeps it, until SS-1 threads
  the subject into saves. A footprint that is not open in a tab is not
  opened for the request. Its project's lease and fence cover its writes and commits
  (ADR-0008 D11). A headless run reaches them all. The other library dialog commands
  take a file path or name no document, so they stay off the channel, as do
  the library row writes
  (#2944; `library_add_row`, `library_set_row`, `library_remove_row`,
  `library_set_state` and `library_set_part`, [CLI.md](CLI.md), "Library
  rows"): they name a library, not a document. The Design Checklist's commands
  (#1291; [DESIGN_CHECKLIST.md](DESIGN_CHECKLIST.md), "Commands")
  `project_checklist`, `project_checklist_link_choices`,
  `project_checklist_templates`, `project_start_checklist`,
  `project_add_checklist_item`, `project_set_checklist_item`,
  `project_set_checklist_state`, `project_remove_checklist_item`,
  `project_reset_checklist`, `project_run_checklist` and
  `project_open_checklist_link` are on it: each edit is one step of the
  project's history, and a start or reset from a saved template only reads
  the person's template library. `project_save_checklist_template` is not:
  it writes that library, shared by all the person's projects, so an agent
  could replace a template of theirs whatever its grant (#3250). Its catalog
  row sets the `writes_user_config` flag, as do the other rows that write
  only the person's own config (`delete_layer_set`, `set_layer_tab_names`,
  `toggle_live_erc`, `reset_workspace_layout` and the `apply_layout_*` rows;
  #3686): a row with the flag is never on the channel. `route_options` and
  `set_object_transparency` write preferences too and stay on it; #4032
  decides whether they move to the project's settings. The Fonts section's `project_remove_font` and
  `project_set_font_license` (#1178; `project_add_font` takes a file path)
  and the sheet query `query_cross_references` (#1273) are on it too, as
  are the timing lane commands `bind_timing_lane` and
  `query_timing_diagrams` (#3522; [CLI.md](CLI.md), "Timing lanes and
  nets"). A test
  pins this set, so a catalog row that joins or leaves it is a visible
  decision.
  The window-layout commands `tile_windows_horizontally`,
  `tile_windows_vertically` and `untile_documents` (#2249), and the pane
  commands `tile_windows_grid`, `split_pane_right`, `split_pane_down`,
  `open_second_view`, `move_tab_to_other_pane`, `close_pane`,
  `sync_pane_zoom` and `equalize_panes` (mockup row 207), name no document:
  they are open to agents by the maintainer's rule that everything is
  AI-controllable, run the View ▸ Window menu row's or the pane menu row's
  handler (refused with its reason when the row is greyed, and a pane
  command with the pane's reason when it cannot act) and answer with the
  layout they left:
  `{"tiled", "layout": "stacked" | "side_by_side" | "grid" | null, "shares", "panes"}`,
  `shares` the pane sizes after a splitter drag (null when equal; left out
  when not tiled), each pane `{"focused", "document", "name", "tabs",
  "zoom"}` in pane order (`document` and `name` are null for a pane outside
  an open project; a second view names its document in two panes, one of
  them focused; `tabs` names the pane's tabs; `zoom` is its zoom in percent,
  null for a pane that shows no sheet or board). Split, Tile and Untile
  never change the active tab; Move Tab and Close Pane keep it, in another
  pane. Headless, they are refused like every window command. Two more
  name no document and act on the main window
  (#2470): `zoom_to_fit` runs View ▸ Fit on the active tab's view and
  answers `{"fitted": {"document", "name"}}`, and `set_dock_panel
  panel=<key> state=open|close|collapse|expand` opens or closes a dock
  panel by its layout key (`messages`, `properties`, `projects`, ...) or
  collapses or expands the region it is docked in, answering
  `{"panel", "open", "place", "collapsed"}` (`place` is `left`, `right`,
  `bottom`, `floating`, `window` or null). Both change what the person sees;
  neither changes the active tab. `view_rotate document=<board>
  [degrees=<angle>]` (#2550, Caner 2026-11-27) is GUI-only like its siblings
  and reaches agents only through this route: it names the board whose view
  turns (the document gate checks it as for any command), turns it by
  `degrees` (90 when left out, clockwise positive) in the window that shows
  that board (the main window first, else an undocked one) as the View row
  turns it there, and answers `{"document", "name", "view_rotation_deg"}`.
  A board no window shows is refused ("No window shows ..."), and so is a
  document that is not a board; nothing turns. A headless run refuses it
  ("only works in a window"), and its `document_info` answers
  `view_rotation_deg: null`. `signex-cli run --attach` lets these
  window-layout commands through though they only work in a window.
  The board writers `export_board_report`, `export_board_pdf` and
  `fabrication_outputs` (#2470) take a `path`, which on this channel must
  lie inside the folder of the named board's project. The gate refuses a
  path that is not absolute or holds `..` by its text (`write_target.rs`);
  whether it lies in the project is decided when the file is written, with
  the folder and the target both resolved and links followed
  (`confined_write`, the rule an agent's notebook export follows; for the
  fabrication folder the output store applies the same rule), so a
  folder in the project that links out of it writes nothing, and a project
  reached through a link (macOS `/var`, a linked home) is not refused for
  its spelling. The CSV and the PDF follow the one export rule
  (`export_target`, as the notebook exports do): the right extension, never
  a Signex document (`.snx*`), never inside a `.git` folder, on Windows no
  name ending in a dot or a space or holding `:`, and an existing file only
  with `overwrite=true`; the fabrication folder may not be inside `.git`
  either. All three are answered once their files are written, so a write
  that is refused is refused on the socket too. They need the `export`
  capability in `signex-cli`. `export_board_glb` writes under the same
  export rule, but it is not one of the board writers open to this channel
  yet, so it is CLI only. `export_assembly_svg`, `export_board_step`,
  `export_block_diagram` and `export_schematic_pdf` still take a path the
  channel does not check, so they are CLI only, as are the PNG pages
  `export_sheet_png`, an Export Job run `run_output_job` and the Export Job
  tab's commands (`new_output_job`, `open_output_job`, `read_output_job`,
  `add_job_output`, `set_job_output`, `set_job_profile`, `set_job_triggers`,
  `set_job_gerber_units`, `set_job_gerber_format`, `set_job_gerber_zeros`,
  `set_job_gerber_layers`, `set_job_gerber_apertures`,
  `set_job_gerber_legend_clip`, `stop_output_job`,
  `view_output_job_run`), which name the job by `path` (#1299,
  `docs/OUTPUT_JOBS.md`).

The last three are open to agents by the maintainer's decision (#1924):

- `save_document` writes the named document only, as a person's Save of that
  document does; its side writes stay confined to what the headless run allows
  (`save_side_writes`). It never saves another document. For a project
  document, `document_info` answers `save_writes`: the absolute paths a save
  would write besides the project file (its pending libraries), so a client
  that confines writes can check them before it asks; absent for a sheet.
  The save runs in the person's app as their own Save does, so it commits to
  git with the person's identity like their save, including `git init` and the
  first commit of a pending library that asks for `enable_git`; the commit does
  not say an agent asked for it (provenance is tracked in #2253).
- `close_active_document` closes the named document's tab as its close button
  does; a document with unsaved edits is parked, never discarded. It is refused
  when the document is the person's active tab, or is shown in a window of its
  own, since closing it would move their tab or close that window, and when the
  person has a pending title-block or paper-edge draft for that sheet, since
  closing would drop their unconfirmed typing. The close route itself refuses
  an agent's close of a sheet with a pending title-block or paper-edge draft,
  naming the draft, so the person's text is never committed or dropped by an agent (#2546).
  Both refuse the same way for a typed timing source draft on that sheet,
  pending or refused, in the main window's Properties or a window's (#3578).
  It is also refused while the person has text typed in place on that sheet and
  not entered, or while a power rail's new name typed there is still being
  applied to the project (#4571).
  A close that leaves the tab open, because the board's sketch could not be
  applied, is refused with that reason, never reported as run, for every
  caller.
- `assign_net_class` runs by document as in the headless run: the project's
  class table changes, and the pick is one step on that sheet's undo timeline
  (#2171), after the person's own steps. It takes any net of the project
  netlist stitched from the documents, a net named only by a label and every
  name of a shared wire included, never the canvas's style cache; a project
  with closed sheets is read off the UI thread first, as for an edit that
  reads the disk (#2549), and a person's edit to an open sheet of the project while that read
  runs refuses the pick with nothing applied, to be retried.

The board net-class commands (`add_net_class`, `rename_net_class`,
`delete_net_class`, `set_net_class_rules`, `assign_board_net_class`) are
flagged `mutates_doc,undoable` like `assign_net_class`, but their step is one
of the project's net-class history, not the board's: Edit ▸ Undo and `revert`
do not take it back, the board Net Classes panel's Undo and Redo do. An agent
puts a class back with the inverse command.

A schematic placement an agent makes (through `apply_edits`, as a CLI run with
operands does) takes what its operands name and the project's schematic
defaults for the rest: unrotated, the default text size and font, left and
bottom justified, the default shape width and fill, a wire of the default
width and the theme's colour. It never reads the person's pre-placement (Tab)
form, so what the person has set there does not change what an agent places
(#2326, [DECISIONS.md](DECISIONS.md) 2026-11-24). The person's own clicks
still place what their form holds. The two inputs that used to come from the
person no longer do. The off-grid check uses the edited sheet's own grid,
with snapping and hotspot capture always on, never the person's (#2874,
[DECISIONS.md](DECISIONS.md) 2026-12-11). `add_board_graphic` takes the
project's board drawing defaults (line width, text frame text height) for
what its operands leave out, never the person's PCB tool form (#2876).

A move or turn an agent makes takes its wire handling as an operand, never
the person's "keep wires" preference: `set_object_position` and
`set_object_rotation` take an optional `keep_wires` (default `true`, a part's
wires follow it; `false`, a plain move or turn), and `set_object_position`
also takes `wiring` ([CLI.md](CLI.md), "Editing placed objects";
[DECISIONS.md](DECISIONS.md) 2026-11-19 and 2026-11-25). A `keep_wires` that
is not `true` or `false` is refused. The person's own Position and Rotation
rows in Properties still follow their preference.

Refused with a reason: `undo` and `redo` (`PERSON_ONLY`, the one hand-kept
constant, checked against the catalog by a test; the agent takes back its own
step with `revert`), a command with a file path operand (`save_document_as`,
`new_document`) other than the board writers above and `open_document`, a
window-only command (`headless_refusal`, #2170) other than the window-layout
commands, `annotate_schematic` (the dialog; its reason names
`annotate_schematic_quietly`), and every tool, selection or view command,
which names no document.

`new_document` is refused on this channel: it takes a path and creates a
project. `new_pcb_document` stays off it too: its board tab is brought to
the front, which moves the person's tab (#2470). A document that is not
part of a project open in this app (a loose sheet) is refused too
(`query_provenance` alone may name an open project file itself, #3067), and while
an agent's request runs `document_entries` lists only project-owned documents,
so `list_documents`, `find_items` and `resolve` never show a loose sheet
either. A person's own view and the headless run are not filtered.

### Opening a document

`open_document path=<absolute path> [behind=true|false]` opens an existing
sheet or board of an open project (#4147). The gate resolves `path` as it
resolves a `document` (#2172): a sheet or a board the open project lists or
holds, so a path with a `.` or `..` segment, a path outside every open
project, a file the project does not list, a loose sheet and any other kind
are refused before anything is read (a library's `.snxlib` with the reason
a headless run gives: a library is not a document, #4062), and the open
reads the resolved
document's own path, never the client's spelling
(`DocumentState::client_open_path`). It creates, saves and
closes nothing; its catalog capability is `read`, so a permission mode
classes it as a read. `behind` defaults to `true` on this channel (the
channel adds it when the request leaves it out): the document loads with
its tab behind the person's tab, and the active tab, the view, the
selection, the text being typed and focus stay as they are. A document
with a tab already is left where it is. `behind=false` brings it to the
front. The request answers `ran` once the read has started. Rules:
[EXTENSION_API.md](EXTENSION_API.md), "Opening a document from a command
client". `query_document_holders` says whether a document is editable,
what holds it, and whether its save will be refused
([EXTENSION_API.md](EXTENSION_API.md), "Document holders").

## Security

1. **No network.** A Unix socket in a per-user directory (0700, socket 0600),
   or a Windows pipe whose security descriptor allows only the current user's
   SID (`D:P(A;;GA;;;<SID>)`) and which rejects remote clients.
2. **Peer check.** The client's user id comes from the kernel (`getpeereid` on
   macOS, `SO_PEERCRED` on Linux, through tokio's `peer_cred`) and must be the
   user running the app: `transport::unix::peer_allowed`, one decision, tested
   alone. On Windows the client's process is read from the pipe and its token's
   user must equal ours (`EqualSid`); a process that cannot be opened is
   refused. That fails closed: an elevated client of the same user connecting to
   a Signex that is not elevated cannot be opened, so it is refused; run both
   at the same level. A refused peer is logged (`PeerRefused`) and nothing is
   read. The socket itself is made with the process's umask and `chmod`ed 0600
   straight after; a `umask` call would be process-wide and race other threads'
   file creation, and until the `chmod` the socket is unreachable to others
   because its folder is ours and 0700.
3. **Session token.** 256 random bits from the OS, made at boot and again each
   time the setting goes off (so an old token never works again and a listener
   being dropped never removes the files of the next one), written to
   `<runtime dir>/<boot id>.token` (0600). Every request carries it; it is
   compared in constant time (`token.rs`). It is never logged: `AgentCall`'s
   `Debug` shows only the size of a request.
4. **Strict requests.** A line over 1 MiB is refused and the connection
   closed (the rest is read and dropped briefly so the reply is not lost to a
   reset). The request schema refuses unknown fields. Only the allowlist is
   accepted. A `document` resolves, through the #2172 resolution, to a document
   of an open project; no other path is read or written. A project that names
   a file outside its own folder is not read for an agent's query
   (`may_read_referenced`), as in a headless run.
5. **Visibility.** Every request is a line in Messages:
   `Agent request (pid N): `apply_edits` -> answered` (a refusal is a warning
   with its reason), and a refused peer is another. The log does not open the
   panel or take focus.
6. **Hygiene.** The runtime directory is created 0700; the app refuses to start
   if it is not a plain folder, is owned by another user or has any group or
   other permission. A file is removed (stale socket, temporary file, entry)
   only if it is the user's own plain file or socket, never a link or a
   folder; a link where a file goes is not followed or replaced and stops the
   start. The socket, the token and the registry entries of a boot are removed
   when the listener ends, and again on the quit path before the process exits.
7. **Off by default** (above).
8. **Local only.** Nothing here crosses machines.

The Windows directory is `%LOCALAPPDATA%\Signex\agent`, private to the user by
the profile's ACL; there is no mode or owner check there.

## Files

The runtime directory is `$XDG_RUNTIME_DIR/signex-agent`; on Linux, with the
variable unset (ssh, cron), `/run/user/<uid>/signex-agent` when `/run/user/<uid>`
is the user's own real folder, so a desktop app and such a shell name one
folder; else `<user temp>/signex-agent-<uid>` (macOS: the system's per-user
temp dir from `confstr(_CS_DARWIN_USER_TEMP_DIR)`, which does not depend on
`TMPDIR`, so a Finder launch and a shell without it agree; elsewhere
`temp_dir()`); on Windows `%LOCALAPPDATA%\Signex\agent`. A client (`look_up`,
`hold`) also looks at the user's other possible folders, and so does the
window when it opens a project (for a headless run's exclusive lock), each only
if it is a real folder of the user that nobody else can enter; a lock held
there counts. The window's claim makes one non-blocking attempt (no sleep inside
the update; the registry tick retries).

```
<runtime dir>/                       0700
  <boot id>.sock                     0600   the socket (Unix)
  <boot id>.token                    0600   the session token
  registry/                          0700
    <digest>.json                    0600   one per open project
```

`render_view` writes no file here or anywhere else: its answer carries the
image (see the allowlist above). On Linux `$XDG_RUNTIME_DIR` and
`/run/user/<uid>` are emptied at logout; the `<temp>/signex-agent-<uid>`
fallback is not.

`<boot id>` is 16 random hex characters, new at every app start. The headless
config-root override does not move this directory.

## Registry

One entry per open project, written whenever a project is open (listening or
not), rewritten when the set of open projects or the listener changes, and
removed when its project closes and when the app exits. The app holds the
project's lock file (below) for as long as the project is open and releases
it when it closes; the lock file itself is never deleted. It is written for
the canonical path of the project file; the file name is the first 32 hex
characters of the SHA-256 of that path, so two spellings of one path share an
entry and the name holds no path text.

```json
{
  "format": 3,
  "kind": "gui",
  "project": "/canonical/path/Demo.snxprj",
  "pid": 4242,
  "socket": "/run/user/1000/signex-agent/3f9c0d1e5a7b2c44.sock",
  "boot_id": "3f9c0d1e5a7b2c44",
  "protocol": "signex-agent/1"
}
```

`kind` is `gui` (a running app) or `headless` (a `signex-cli` run that holds
the project and has no endpoint: `socket` is empty and `boot_id` is only its
identity). A `gui` entry with an empty `socket` is an app that has the project
open and does not listen (agent connections off): nothing to attach to, and
the project is not to be edited behind it. Format 2 added `kind`; an entry
without one is a format 1 entry and reads as `gui`. Format 3 added the
`gui` entry without a socket, which a format 2 reader would misjudge as
stale, so it reads a format 3 entry as one it does not know.

`protocol` is the version of the wire a running app speaks ("Versions" above).
It is optional and the format stays 3: an older reader ignores it, and an entry
without it is an older app's, or a headless run's, which speaks none.

**The lock decides who has the project open.** Every window that has a project
open holds a SHARED lock on `registry/<digest>.lock`, beside the entry, from
the moment it opens the project (in the update that opens it, with one small
file open and a non-blocking lock) until it closes it; a headless run holds
the lock EXCLUSIVELY. So many windows can have one project open, a headless
run cannot take it while any window does, and a window cannot open a project a
run holds (it refuses, as above). A closed project keeps its lock while any
document write or library write (a queued or running write of any library) is
still running (it goes with the update that reports it done), and on quit the
locks go with the cleanup task, after the document, autosave and library
writes, so a run never reads a file a save is still writing. A lock that cannot
be made is said once in Messages and tried again at the registry retry tick
(5 s), not at every update; a run that took the project after that is said
once too, with its process id ("another signex-cli run" while it has no entry
yet). A stale entry is removed only if the project is still unlocked when it
is. Both sides take their own lock first and only then look at the user's other
runtime folders (a window for an exclusive lock, a run for any lock there), so
a run and a window that start together can both refuse but never both pass. The
kernel drops a lock with its process, so a process killed by a signal is found stale at once and a reused process id
means nothing. A reader asks for the lock exclusively without waiting: it
fails while anyone holds it, and if it succeeds every holder is gone.

A client finds its project's entry by the digest of the canonical path and
reads the token from `<boot_id>.token` in the runtime directory, and judges it
by the lock first. With nobody holding the lock the project is free, and an
entry that remains is stale (removed after the same owner and link check the
app makes). With the lock held an entry is never stale: if it names a live app
whose boot id has the right form, whose `socket` is the endpoint that boot id
names, whose process runs and whose endpoint answers, the client attaches;
if it is a `headless` entry (no socket) it is a headless run; anything else
(no socket, no entry yet, an entry that does not check out) is a project open
where there is nothing to attach to. A client never connects to anything an
entry names: it derives the endpoint from the boot id. The registry write
makes the runtime folder first (with agent connections off no listener does).
Registry writes run on worker threads and can reach the lock out of order, so
each carries a number and one older than the last applied is dropped.

Every reader opens an entry without following a link and without blocking (a
FIFO put in its place is not opened for reading), and checks the descriptor it
opened: a plain file of this user, no larger than 64 KiB. The GUI also checks
the runtime folder first (a real folder of this user that nobody else can
enter); one that is not holds nothing. An entry whose `format` is higher than
the reader knows is not the reader's: it is neither live nor stale, and is
never removed or replaced (`signex-cli` stops with a message; the app leaves it
and logs).

Two instances with the same project: an app removes only entries that carry
its own `pid` and `boot_id`, and writes over an entry only if there is none,
it is its own (same `pid` or same `boot_id`) or the entry is stale: its process
is gone, or its socket refuses a connection (a reused process id, or a
listener that has gone). An entry file is data another process wrote, so
only the endpoint its boot id gives is probed: the boot id must be 16
lowercase hex characters and `socket` must equal the endpoint that boot id
names in the runtime folder, or the entry is stale and nothing it names is
touched. The probe does not block, connects and closes at once without
sending a byte (the descriptor is close-on-exec), so the other instance logs
nothing. Where the connect would block, Linux answers `EAGAIN`, which counts
as there. macOS answers `ECONNREFUSED` for a full backlog, so there a stalled
peer whose backlog has filled may be taken for a dead one; the only effect is
that the registry then points at this instance. On Windows the pipe is opened
for identification only (`SECURITY_IDENTIFICATION`), so a server that squats a
stale entry's name cannot impersonate the user probing it. The entry of another
live instance is kept and Messages says the project is also open there;
closing the project in one instance never unregisters the other. An entry
that is already ours and unchanged is not rewritten. The registry is written
and removed under one lock, so those never interleave. A write that runs after
its listener's cleanup can still land, so the quit path cleans every boot id
this run reported (the last 32), not only the current one.

A write that fails, or leaves a project to another instance, is tried again:
while a listener is up and a project is unregistered, a timer asks for
another try every 5 s (no timer otherwise, and no write at every update).
Messages says so once per run of failures; the result of a write of a
listener that is gone is ignored, and a tick waits while a write is still
running. So when the other instance quits, this one registers the project
within seconds.

A listener that fails (it could not bind, or gave up accepting) is restarted
after 2, 4, 8, 16 and 32 s with a new boot id and token, which gives iced a
new subscription; after those five restarts it stays off and Messages says to
turn the setting off and on in Preferences. Only a listener that has served a
connection earns the count back (a listener that binds and then fails again
does not), and turning the setting on resets it. The boot ids of listeners
that have ended stay in the quit path's list, which keeps the last 32.

## Client

`signex-cli run` (PR B of #1924, behaviour in [CLI.md](CLI.md)) uses the
`ProjectLease` port and a `Connection` of its own:

- `ProjectLease::look_up` reads the entry of a project (the directory must pass
  the same owner and mode check as the app's) and answers `Free`, `Stale`,
  `App`, `HeadlessRun` or `NotListening`. `remove_stale` looks again and removes
  the entry only if it is still stale and the user's own plain file.
- `ProjectLease::channel_access` reads the token file, which must be a plain
  file of this user with no group or other permission, opened without following
  a link (`O_NOFOLLOW`), and checks the endpoint the boot id names is a socket
  of this user. `Connection::to` connects to it. On Windows the pipe is opened
  for identification only.
- `Connection::ask` sends one request line and reads one reply line, in the
  wire format above. A reply that is not the documented shape is an error.
  Replies are read by a thread of their own, which reads a reply only once its
  request is written: Windows runs the calls on one pipe one at a time, copies
  of its handle included, so a read that waited first would hold the request
  back. Dropping the connection ends that thread and closes the pipe once no
  read is pending. Replies are awaited for at most 120 s on every platform; a
  connect is bounded to 5 s (a full backlog blocks it).
  Replies are matched to requests by order: after any failure, a timeout above
  all, the connection is broken for good (a late reply must never be taken for
  the next answer) and every later `ask` fails; a reply that names another
  command than the one asked is a failure too.
- `ProjectLease::hold` takes the project's lock first (a few attempts, 5 x 20 ms: a reader's
  momentary lock must not fail a starting run; and the path must still name the
  locked file), then writes the `headless` entry (one format, the app's file
  writer). It fails if another run holds the lock or a window has the project
  open (its shared lock; its entry, when one is written, names it); a dead
  run's entry is replaced. Dropping the hold
  removes the entry (only if it is still the run's own). The lock file is never
  deleted: an empty 0600 file is harmless, and deleting a locked file would let
  a second run lock the unlinked one.

## The app refuses a held project

When the window opens a project (any way: Open, a recent file, the command
line) it takes the shared lock at once, and if a headless run holds it
exclusively the window refuses: a line in Messages and an Open Failed notice
(`<file> is being edited by a headless signex-cli run (process N), so it was
not opened`), and nothing in the app changes. This needs no setting: the lock
is taken whether or not agent connections are on. A project another window has
open opens as before (the shared locks coexist; the later entry write logs
that it is also open there). The lock is taken in the update that opens the
project, so a run cannot slip in between the open and the registry write. A
headless app (the CLI's own) and an app made for a test hold no lock and never
refuse: the run holds the project (a second run is refused before it starts,
by `signex-cli`).

Recovery: the notice names the entry file. A hold is live only while its run
holds the lock, so an entry that stays after its run was killed is stale and is
ignored; if the notice appears with no run alive (it should not), delete the
entry file it names.

## Library scope

The app holds every open project's libraries, but a request on the channel
(`agent.serving`) names only the libraries of the project that owns its
`document` (the project's `libraries` list, matched by id or by path). The
rows that resolve a library check this before any file of it is read or any
sheet written: `query_library` (which takes `document`, needed on the
channel), `place_component` (also inside `apply_edits`), `change_component`,
`assign_footprint` and `change_footprint`, the BOM alternates, the `resolves`
of `query_footprint_assignments`, and the library sweeps of `check_drc`,
`query_part_heights` and the DRC fixes. A library outside the project, and a
library that does not exist, get one refusal: "library `X` is not a library of
the document's project". The window keeps every open library (#3571). On the
channel a relative library path is read only against that project's folder;
with no project in scope nothing is looked up (#4048). A library's own name
names it when exactly one of the project's libraries has it (#4077); another
project's library name gets the same refusal. The headless CLI names
any open library by its id or absolute path, and reads a relative path only
against the project or sheet the run was started on ([CLI.md](CLI.md),
"Library rows").

The reads that take a whole library set use the same scope: `search_parts`
(which takes `document`, needed on the channel), the prices of `query_bom`,
the part states and prices of `check_requirements`, the DRC run behind it, the
library rows Update PCB, Back Annotate and Compare Board read, and
`apply_library_updates`, which is refused whole when a waiting update is from
a library outside the project. `variant_bom` answers only the project's own
lines and no library data. The CLI's attached run also replaces an error
reason that names a file outside its folders with the generic refusal.

## Known limits

- The lock keeps a window and a run apart (one or the other has it), but the
  entry is a separate write: two windows with one project both want to write
  its entry, the first keeps it and the other logs and retries every 5 s, so
  after the first closes the project there can be no entry for a few seconds;
  the lock still says it is open. A stale entry is removed after a re-read that
  shows it unchanged; an app that rewrites it between that read and the removal
  can lose its entry, which the app's retry timer restores.
- The lock is a file lock (`flock`, `LockFileEx`): on a runtime folder on a
  network file system whose locks are not honoured, a hold is not seen.
- A sheet opened loose, without its project, is not listed and not refused.
- On Windows the client is tested over a real pipe against a stand-in server,
  not against the app.
- The Windows code (`transport/windows.rs`) is compiled and linted for
  `x86_64-pc-windows-msvc` on its own, and has transport-level tests that run
  on the Windows CI job (a round trip, a hundred clients that connect and close
  at once, a second pipe of the same name refused). It was not run locally, and
  no test drives the whole app through the pipe.
- A crash leaves its token and socket behind (0600, a dead token). The next
  start of that boot id never happens, so they stay until a client or a later
  version sweeps the folder.
- A query on a project sheet that is not loaded reads it on the update thread,
  as the headless run does (#665 tracks synchronous reads).
- `save_document` of a symbol or footprint is answered once its write has
  settled (#4035): `ran` when the file was written, `refused` with the reason
  when nothing was (the project-local check of #3835, a write error, the same
  primitive changed on disk), so `signex-cli run --attach` exits non-zero. A
  save queued behind a running write of the file still answers `ran` at
  once. A sheet, board or project save, `save_all` and a close that saves
  still answer `ran` when the save has started; their result reaches
  Messages when the write finishes. It writes that sheet's unsaved work,
  including edits the person made; the `--save` gate is the CLI's (PR B).
