# signex-cli: running Signex commands without a window

`signex-cli` runs catalog commands by id against a project with no window, as
a script or an AI agent would (#1923). It boots the same application the GUI
runs (`signex_app::headless`), so a command id has the same effect as the menu,
the palette and the keymap. The GUI binary (`signex`) stays argument-free.

The CLI is for agents and scripts; people use the app. Its input and output
are JSON. The stable contract is the catalog (`signex-cli commands --json`),
the fields of a result line and the reasons it gives. Features for hand use
are out of scope: table output, several `--arg` commands in one call, or a
save after a one-command run. `--arg` stays for scripts and CI checks.

## Usage

```
signex-cli run <project> [options] < commands.jsonl
signex-cli run <project> <command-id> [--arg key=value]... [options]
signex-cli commands [--json]
signex-cli agent-log <project> [--access]
signex-cli notebook export-pdf --project <project> [options]
signex-cli library check <library> [--with <library>]... [--strict] [--json]
signex-cli library render <library> [--out <dir>] [--symbol <uuid|name>]... [--footprint <uuid|name>]... [--png]
signex-cli library textconv <file.snxfpt>
```

`agent-log` prints the project's agent journal as a table: the edits agents
made (`.signex/agent-edits.jsonl`), or with `--access` who connected and with
what rights (`.signex/agent-access.jsonl`). It only reads; what it skipped (a
partial last line, a line of a newer version) goes to standard error. See
`docs/AGENT_JOURNALS.md`.

`agent-log` takes the project's `.snxprj` or its folder. A `.snxprj` reads
the journal of the folder it is named in (a linked `.snxprj` reads the
journal beside the link, a bare file name the current folder's); a folder
named on the command line, a linked one included, is resolved and its own
journal read. It exits `0` with
the table (an empty one when the project has no journal yet), and `2` with
the reason on standard error and nothing on standard output when the
journal cannot be read: a path that does not exist (it never falls back to
the parent folder), a folder that cannot be bound safely, a `.signex` or a
journal that is a link, or a journal over the size cap. Folders that cannot
be bound include FAT32 and exFAT volumes on macOS and Windows shares and
mapped drives; copy the project to a local drive to read its journals there.
Known limit: while a window has the project open, `agent-log` reads the
journal as it is on disk then; lines the window has queued and not written
yet are not in it. This case has no automated test.

`<project>` is a `.snxprj` (or a loose `.snxsch`). The exit code is `0` when
every command was ok, `1` when a command was refused or failed or a headless
run ended with a typed timing source its sheet refused (each is named on
standard error and in the end-of-run Messages, #3579), `2` for a
usage error, a project that cannot be opened or a run that cannot be placed
(`--attach` or `--headless` below, an unsafe token file), and `2` for an
internal error (the run's thread could not start, or the run panicked; the
panic message is on standard error).

A run works in one of two places (#1924): in a running Signex that has the
project open, or headless, as described above. See "Working through a running
Signex".

| Option | Meaning |
|---|---|
| `--attach` | only work through a running Signex; fail (exit 2) if none has the project open |
| `--headless` | only run headless; fail (exit 2) if a running Signex has the project open |
| `--keep-going` | run the rest after a refused or failed command (default: stop at the first) |
| `--mode <mode>` | what the run may do without a person's yes (#2274): `plan` (reads only), `manual` (edits and writes ask the person of a running Signex; refused headless), `auto-edit` (the default: reads and edits) or `full-auto` (also saves). See "Permission modes" |
| `--save` | the same as `--mode full-auto`: also allow commands that write files (capability `save`) |
| `--dry-run` | run every command with `dry_run=true`: a wire or bus run reports and changes nothing. A read-only query and `open_document` run as given; any other command without that operand is refused, and so is `--dry-run` together with `--save` or `--allow save`. `--dry-run` cannot dry-run a placement in an attached run (placements reach a running Signex only through `apply_edits`, which has no `dry_run` operand); put `dry_run=true` on a wire or bus edit inside `apply_edits` instead (the other placements take no `dry_run`) |
| `--allow <caps>` | also allow capabilities (comma list) |
| `--allow-path <dir>` | also allow paths inside `<dir>` (repeatable) |
| `--trust-origin <origin>` | trust the library server `scheme://host[:port]` for a library on a server (repeatable, headless runs only; an attached run is refused it). See "Libraries on a server" |
| `--max-line-bytes`, `--max-commands`, `--max-file-bytes` | tighten or raise the input limits |

## Batch output for CI

`signex-cli` runs catalog commands (the runner). To get a report or an export
out of a project in a build pipeline (the ERC report, the BOM, the schematic
PDF, the netlist), use the separate `signex-batch` program instead: it takes no
command ids, reads no machine preferences and has the exit codes 0 (clean),
1 (findings or a refused export) and 2 (usage or an unreadable project). It
also runs the schematic and board outputs of an Export Job (`signex-batch outjob`). See
[BATCH_CLI.md](BATCH_CLI.md).

## Library tools

`library <verb>` runs a library tool. It needs no project and no window,
only reads (`render` writes only into its `--out` folder, `token` writes the OS
keychain), and takes none of the `run` options. The verbs are `check`, `render`,
`textconv` and `token`.

### `library check`

```
signex-cli library check <library> [--with <library>]... [--strict] [--json]
```

Checks a library folder (or its `.snxlib`) the way Signex loads and saves it,
with no window and no project (#3111). Library converters run it in their CI
to prove their output is valid; `docs/LIBRARY_FORMAT.md` is what it checks
against.

- the `.snxlib` opens, and every table's rows read;
- every row passes the checks a save runs (`row.invalid`), its `row_id` and
  its non-blank `internal_pn` are unique in the library, and its stored
  `content_hash` is the hash of its content;
- every symbol, alternate symbol, footprint, alternate footprint and sim
  reference resolves: into this library, or into a library given with
  `--with`. A library the manifest `requires` must be given with `--with`;
- library ids are unique across the checked library and the `--with` ones;
- every `.snxsym`, `.snxfpt` and `.snxsim` reads (its format token included),
  each footprint and sim file holds one item and is named by its uuid, and
  every file, the `.snxlib` too, re-saves as its own bytes;
- every footprint STEP attachment names a SHA-256 whose model is embedded
  in the footprint file and decodes to that size and hash, or, for a
  library written before `snxfpt/1.4`, is in `step/<hash>.step` with that
  hash.

The exit code is `0` when the check finds no error (warnings are allowed),
`1` when it finds one, and `2` for a usage error. With `--strict` a warning
fails the check too (exit `1`); converter CI runs `library check --strict`,
so a converter's output carries no warning either. Without `--json` it prints
one line per problem and a count; with `--json` one line:

```json
{"ok":false,"strict":false,"library":"Passives","errors":1,"warnings":0,"problems":[{"severity":"error","code":"ref.missing_footprint","file":"Passives.snxlib","item":"0194…","message":"row R-10K (\"resistors\"): footprint 0194… is not in library 0194…"}]}
```

`file` is relative to the library folder (empty for the library as a whole);
`item` is the row id, primitive uuid or table the problem is about, or
`null`. Codes are stable:

| Code | Severity | Meaning |
|---|---|---|
| `library.not_found`, `library.ambiguous` | error | no `.snxlib`, or more than one, in the folder |
| `library.unreadable` | error | the `.snxlib` or a library folder does not read |
| `library.duplicate_id` | error | a `--with` library has the id of another checked library |
| `with.unreadable` | error | a `--with` library does not open |
| `manifest.requires_malformed` | error | a `requires` entry is not a UUID |
| `requires.missing` | error | a required library was not given with `--with` (references into it are not checked) |
| `snxlib.not_canonical` | error | the `.snxlib` would be rewritten by a save |
| `table.unreadable` | error | a table's rows do not read |
| `row.invalid` | error | a save refuses the row |
| `row.duplicate_row_id`, `row.duplicate_internal_pn` | error | not unique in the library |
| `row.content_hash` | warning | the stored hash is not the row's; change detection is defeated |
| `ref.missing_symbol`, `ref.missing_footprint`, `ref.missing_sim` | error | the referenced primitive is not in its library |
| `ref.unknown_library` | error | the reference names a library that is neither this one nor a `--with` one |
| `ref.not_required` | warning | the reference resolves into a `--with` library the manifest does not `require` |
| `format.unsupported` | error | a primitive file's format token is refused |
| `symbol.unreadable`, `footprint.unreadable`, `sim.unreadable` | error | the file does not read |
| `symbol.duplicate_uuid` | error | two symbols share a uuid |
| `footprint.misnamed`, `sim.misnamed` | error | the file is not named `<uuid>` of its first item |
| `footprint.unreachable`, `sim.unreachable` | error | a second item in one file, which nothing can reach |
| `symbol.not_canonical`, `footprint.not_canonical`, `sim.not_canonical` | error | a save would rewrite the file |
| `symbol.legacy_token`, `footprint.legacy_token`, `sim.legacy_token` | warning | only the format token would be rewritten: a token this build reads but no longer writes |
| `model.bad_hash` | error | a STEP attachment's `content_hash` is not a lower-case SHA-256 |
| `model.hash_mismatch` | error | `step/<hash>.step` holds other bytes |
| `model.missing` | error | the model is neither embedded in the footprint file (`[[models]]`) nor in `step/<hash>.step` |
| `model.embedded_invalid` | error | an embedded model does not inflate to its `size` and SHA-256 |
| `model.unreadable` | error | `step/<hash>.step` is there but does not read |

`footprint.legacy_token` is a warning on purpose: the stock library's
footprints carry `snxfpt/1`, which Signex reads but no longer writes, so
their bytes change only in that line on the next save (the format's open
point 8). The stock library therefore passes `library check` and fails
`library check --strict`.

### `library render`

```
signex-cli library render <library> [--out <dir>] [--symbol <uuid|name>]...
                          [--footprint <uuid|name>]... [--png]
```

Renders the symbols and footprints of a library folder (or its `.snxlib`) to
SVG with no window (#3116), so a converted library can be compared with its
source by eye or by image diff. With no `--symbol` and no `--footprint` it
renders every primitive; with either it renders only the ones named, by uuid
or by name (a name matches without regard to case). A name that matches
nothing is reported and fails the run (exit `1`). `--out` defaults to
`./library-render`.

One file per primitive, named `<kind>-<slug>-<uuid8>.svg` (`symbol-r-0194ab12.svg`,
`footprint-chip-0603-019df45d.svg`): the kind, the name's slug as the library
files use, and the first eight hex digits of the primitive's uuid. Each written
path is printed. A symbol that draws nothing is reported as skipped.

The drawing is the editors', not a second renderer:

- a symbol is placed on a sheet and lowered by the schematic scene builder the
  Symbol Editor and the Components panel preview use, in Graphite Light, unit
  1, normal body, on that theme's paper;
- a footprint is built through the Components panel's preview model: pads
  through the PCB canvas's own lowering, then fab, silk, courtyard and pad
  numbers, in the board palette on the board backdrop.

Both are world-space scenes. `signex-renderer`'s `scene_svg` replays a scene's
buckets in the shared draw order (`GPU_SCENE_DRAW_ORDER`) as SVG, one unit per
millimetre; overlay and marker buckets are editing aids and are left out.
Numbers print to four decimals, so the same library gives the same bytes.
The SVG names its font family (Iosevka, then `sans-serif`) and embeds no glyphs,
so text looks as the viewer's installed fonts draw it; the PNG uses the bundled
fonts.

Differences from the live editor view: no grid, no selection, and a footprint
pad the board cannot hold (custom shape, slot, copper offset) is not drawn.

`--png` also writes `<same name>.png`, 1024 px on the longer side, through
`resvg`, which the UI toolkit already ships; text is set in the bundled
Iosevka. Without `--png` no rasteriser runs.

### `library textconv`

`library textconv <file>` prints a footprint file (`.snxfpt`) with the `data`
block of each embedded 3D model (`[[models]]`, `docs/FORMAT_VERSIONS.md`,
`snxfpt/1.4`) replaced by one summary line:

```
data = <deflate+base64, 482113 bytes, sha256 ab12cd34ef56…>
```

The size and hash in the line are those of the bytes the data inflates to,
the rule `library check` uses, not the entry's own `size` and `hash`; when
those do not match the data the line says so (`declared hash ab12cd34ef56…
does not match the data`), and data that does not decode (bad base64, a
stream cut short or with bytes after its end) shows the SHA-256 of its text
instead, so no change to a model's data can read as the same line. Only a
value the TOML parser reads as the `data` string of a `[[models]]` entry is
summarised; a line that only looks like one (inside another string, say) and
a file that does not parse are printed as they are. Every other line is
printed as it is, so a file with no embedded model comes out unchanged, and
a file that is not text is printed byte for byte. It is
meant as git's `textconv` driver, so that `git diff` and `git log -p` show a
changed model as its `hash`, `size` and summary lines instead of thousands of
base64 lines. When an imported library is initialised (#3114), and when an
ordinary library gets version control or is next opened (#3109), its git
setup always gets this `.gitattributes` line (for a library opened with an
older repository, in `.git/info/attributes`, so nothing tracked changes):

```
*.snxfpt diff=snxfpt
```

and, only when a program that prints this text is found (an absolute `PATH`
entry, or next to the running app), the local setting with its absolute path,
quoted for git's shell. The program is `signex-textconv`, which the release
packages install beside the app (the AppImage does not: its folder exists only
while it runs). It reads the file on standard input, prints the same text as
this verb and hosts nothing else of Signex. The setting is a shell function
that prints the file as it is once the program is gone, because git fails the
whole diff when it cannot start a driver:

```
f() { if [ -x '/path/to/signex-textconv' ]; then '/path/to/signex-textconv'; else cat; fi <"$1"; }; f
```

Where only a `signex-cli` is found, the setting names this verb, as every
repository set up before `signex-textconv` does; the verb stays for them:

```
git config diff.snxfpt.textconv "'/path/to/signex-cli' library textconv"
```

An ordinary library's repository keeps a driver it already names. When neither
program is found the setting is not
written (one line goes to the log) and git, given the attribute but no driver,
shows the full text diff, which is correct, only long. The exit code is `0`, or `2` when the file cannot be read.

### `library token` {#library-server-tokens}

```
signex-cli library token set <server-url> <name>
signex-cli library token remove <server-url> <name>
```

A library on a library server names its token as `auth = "@signex-keychain:NAME"`
in its `.snxlib`. `library token set` stores that token in the OS keychain
(service `signex-library-token`) under the server's origin and `NAME`:

```
printf '%s' "$TOKEN" | signex-cli library token set https://lib.example.com team
```

The token is read from standard input only, never from an argument, so it
stays out of shell history and `ps`. All of standard input is the token, with
one trailing line end removed; it must be one non-empty line of at most 16 KiB.
A terminal on standard input is refused, since it would show what is typed.
Nothing prints the token: on success one JSON line names the account, and an
error never carries it:

```
{"account":"https://lib.example.com team","command":"library token set","ok":true}
```

`<server-url>` is an origin with an optional path (`http` or `https`, no user
name, query or fragment). Only the origin counts: `https://lib.example.com:443/api`
and `https://lib.example.com` name the same account, so a library file pointing
at another server never reads this token. `set` replaces an earlier token;
`remove` deletes it and succeeds when none is stored. There is no plaintext
fallback: without a usable OS keychain (a headless Linux box with no Secret
Service) the command fails, and CI uses `auth = "${env:SIGNEX_NAME}"` instead.
The exit code is `0`, or `2` on a usage or keychain error. For the whole
setup (trust, `--trust-origin`, row locks) see
[Libraries on a library server](LIBRARY_SERVER.md).

## JSON Lines

One command per input line; one result line per command on standard output.
Blank lines are skipped.

```
{"id": "open_document", "args": {"path": "main.snxsch"}}
{"id": "color_net", "args": {"at": [5, 0], "color": "#336699", "document": "main.snxsch"}}
{"id": "place_junction", "args": {"at": [5.08, 0]}}
{"id": "save_document", "args": {"document": "main.snxsch"}}
```

The project-wide numbering commands (`annotate_schematic_quietly`,
`force_annotate_all_schematics`) write no file: each sheet they change, opened
or not, stays unsaved in memory. To keep the result, run with `--save` and send
one `save_document` naming each changed sheet (`list_documents` lists them). A
run that ends with changes unsaved names those sheets, and they are lost with
the run. A save never overwrites a file that changed since it was read.
A headless run counts as an agent (ADR-0008 D3), so its `save_document` of a
footprint or symbol in a library on disk that the owning project does not
list as project-local is refused (#3835, symbols #4034): the line fails with
the reason, the file is not written, and the run exits non-zero. List the
library in the project, or save it from the app, where a person's save goes through with a warning.
`undo document=<sheet>` never steps such a run, saved or not: it moves other
sheets too, so the command is refused with `the next step belongs to a
project-wide run (annotate, replace or re-prefix) and moves other sheets too;
undo it from the sheet it was run on`. Undo the run in the app window, where
Ctrl+Z restores every sheet until you save. Given `document=<sheet>`, they
number that sheet's project and answer with each change; see "Numbering and a
new board".

An argument is a string, a number, a boolean, or `[x, y]` for a point (mm).
The names, kinds and units of a command's arguments are in
`signex-cli commands --json`; the same checks as `Signex::parse_operands`
apply. Each entry there also gives its `capability`, `headless` (`runnable`
or `gui_only`, with the `reason`) and `writes_user_config` (`true` for a row
that writes the person's own config, which a run needs `save` for; #3686,
"Capabilities" below). A board command's `ids` that takes footprint
designators as well as uuids is listed with `"designators": true` ("Placing
footprints on a board"). The list is what the binary's command registry holds,
with its English labels; `signex-cli` takes no extension yet, so it holds the
built-in commands. A relative `path` is read against the project folder.

A command that acts on a document (`undo`, `redo`, `save_document`,
`save_document_as`, `close_active_document`, `color_net`,
`clear_all_net_colors`, `assign_net_class`) names it with `document`: a
document id (the hyphenated uuid, as `list_documents` prints it) or a path. A
`document` given as a path is confined and refused outside the project like a
`path`; an id is not a path and is never confined. A run never falls back to
the active document. `list_documents`, `document_info`, `resolve`,
`find_items`, `read_document`, `query_pins` and `describe` ("Command schemas"
below) are queries: their result line is
`answered` with the answer in `data`. `document_info` on a project answers
its `sheets` (each with `loaded`), its `net_classes` and, beside them,
`libraries` (#4054): every library the project file declares, in its order,
each with `name`, `id` (`null` when not open), `path` (the full path, a
relative one as declared read from the project folder), `scope`
(`project_local`, `shared` or `global`, as declared) and `loaded` (whether it
is open now), so a declared library that did not load is listed with
`loaded: false`. A headless run lists them only
for the project it was started on, and a command client on the socket only
for the request's scoping project; for any other project the `libraries` key is left
out and `sheets` stays. A run attached to the app is told, as for `sheets`,
only the libraries whose `path` is inside its folders. `query_pins document=<doc> designator=U1`
answers with `pins`, one entry per pin of every placed unit of that part
(`number`, `name`, `electrical_type`, `hidden`, `unit`, `shared`, `position` as
`[x, y]` in mm, `net`; `shared` is true for a pin every unit of a multi-unit part
carries, which has an entry at each placed unit's tip). `net` is the name of
the net the sheet's netlist makes the pin a terminal of, as `apply_edits`
answers a wire's net, and `null` when the pin is on no net (nothing lands on
its tip; a power port only touching it is no connection). The designator is the
one the netlist prints, matched exactly. An unknown or ambiguous designator, a
power port, a document that is not a schematic or one that cannot be read, or
a project whose sheet hierarchy is not read yet, is refused with the reason. A
board's parts have pads, not pins, so on a board the refusal names where they
are: `read_document kinds=footprint` (each footprint's `pads`), or a pad named
as `<designator>.<pad number>` (`U1.3`) where a board command takes a point.
`read_document document=<doc>` answers the document's data; `ids`, `kinds`,
`region` (`x1,y1,x2,y2` in mm) and `fields` narrow it, and `offset` and `limit`
(default 500) page it. `kinds` is a comma-separated list of the element kinds
to keep. A sheet takes `symbol`, `wire`, `bus`, `bus_entry`, `junction`,
`label`, `no_connect`, `text`, `sheet_entry`, `drawing`, `no_erc` and
`directive`; a board takes `footprint`, `track`, `via`, `zone`, `graphic` and
`text`. The plural of a kind reads as the kind (`labels`, `buses`,
`bus_entries`). A word that is not a kind of the document read (`pins`, say, or
`track` on a sheet), or a list that names no kind (`kinds=,`), is refused with
the valid list. A board's outline is no element kind: it is `header.outline`,
in the header every read answers with, so `kinds=outline` on a board is
refused saying so (ask for a kind the board takes, or leave `kinds` out).
A pad is no element kind of a board either: it is part of its footprint, in
the footprint's `pads`, so `kinds=pad` (or `pads`) is refused saying the pads
are listed inside `kinds=footprint`, that `measure_board ids=J1.A6` reads one
pad's place (#4107), and that the outline is `header.outline`; `query_pins`
on a board is refused pointing to `kinds=footprint` and `measure_board`.
`kinds` on a symbol, footprint or project is refused: those have no element
kinds. Beside the page, `counts` gives how many elements of each kind the
whole document holds (#4129), by the `kinds` word (`{"symbol": 14, "wire":
31, ...}`), whatever `ids`, `kinds`, `region`, `offset` and `limit` say, so
it is the same on every page. A count is the number of rows a full read of
that kind lists (a `symbol` is a placed symbol, power ports included, as the
read lists them); a kind the document has none of is left out, and a symbol,
footprint or project answers `{}`. A board is answered, and its `region`
read, in the edit frame (see "Board coordinates"). A project sheet that is not open is read without a tab
and stays loaded, still tabless, for the rest of the run (#4056): the
`revision` the read answers (from `read_document`, `query_pins`,
`query_net_ties` or `find_similar_items` naming that sheet) is one a following
edit's `expect_revision` can match, with no `open_document` first. Such a
sheet is edited and saved like an open one: an edit marks it unsaved, a run
that ends with it unsaved names it, and its save never overwrites a file that
changed since the read. A sheet that was only read is never written.
`find_items` and `resolve` still drop the sheets they load. A running app's
agent channel answers a closed sheet's read with `"revision": null`.
`open_document` and `new_document` answer with the new document's
`{id, path, kind}`. When no document results, the refusal gives the reason
the open or create failed for that path (a read or parse error, a folder that
refuses the project, a board file already in the project folder); a failure
that gave no reason says so. `open_document` of a library (`.snxlib`) is refused
before anything opens: a library is not a document, it opens with its
project. Read it with `query_library`; `document_info` lists a project's
libraries. The agent channel refuses it with the same reason (#4062). File ▸
Open in the window still opens a library in the Library Browser. A wire or
bus run from operands also answers (see "Wire intent").

`apply_edits` takes a list of edit commands as its `edits` argument and
applies them to one sheet as one undo step, and `revert` takes that step back
(an older one too with `allow_older=true`, #3895), or with `edits` only the
edits of it whose `step_id`s the answer's `edit_steps` gave (#4132);
`restore_revisions` puts the documents of its `revisions` object (document to
revision) back to those revisions as one undo step, refusing a document with
unsaved changes unless `allow_dirty=true` (#3894), and refusing the call when a
document moved past the revision its `expect_revisions` object gives for it
(#3931). All three answer in `data`. An `apply_edits` answer holds each
edit's answer in `results`; a label or power port edit answers
`{"net": {"name": ..}}`, the net it is on once the list has run (`null` when
it is on no net), and the list adds `nets` (every net its edits touched, by
name, with its `pins`; a name the list touched on two sheets is keyed
`<sheet file>:<name>` per sheet) and `warnings` (a power port it placed on a part's pin
without a wire, which does not connect), each only when not empty.
See [AGENT_EDITS.md](AGENT_EDITS.md).

On the command channel of a running Signex (`attached`), every edit that
landed in an undo group names it in `data` as `group` (#4075), the number
`revert` takes: a `ran` line carries `{"group": N}`, an answer gains the key
unless it has a `group` of its own (`revert` answers the group it took
back), and a run that changed nothing names none. A command that waited for
its reads names it too. The group is recorded as the client's step, so
`revert` takes it back, on a board as on a sheet: `document` may be a
board, `documents` names the group's other sheets and boards, and every one
goes back or none does, under the same checks (the newest step on each,
nothing to redo, the person busy on none, each lease asked). If one call
left several steps on a document, all of them go back together. The answer's
`sheets` lists every document taken back, boards included. `edits`, a list
of groups and `allow_older=true` stay sheets only; on a board they are
refused with the reason.

`preview_edits` takes the `document`, `expect_revision` and `edits` of an
`apply_edits` call and runs the list on a throwaway copy of the sheet, which
never changes (capability `read`). A running Signex shows the result on that
sheet's canvas as a pending ghost until the sheet changes or `clear_preview`
(`document`) takes it off. It answers `previewed`, `base_revision`, `edits`,
`results` and the ids the list would add, change and remove as `added`,
`changed` and `removed`; a stale `expect_revision` or an edit that names
another sheet is refused. See [AGENT_EDITS.md](AGENT_EDITS.md), "Previews".

```
{"run": "<uuid>", "seq": 2, "mode": "headless", "id": "color_net", "status": "ran",
 "messages": [{"level": "INFO", "message": "..."}], "changed": ["<path>"]}
```

| Field | Meaning |
|---|---|
| `run`, `seq` | the run id (also in the audit log) and the line's 1-based place in the run |
| `mode` | where the command ran: `headless` (this process, no window) or `attached` (a running Signex, below) |
| `id` | the command id, `null` when the line was not a command |
| `status` | `ran`, `answered` (a query, or a wire or bus run; the answer is in `data`), `refused` (nothing ran; `reason` says why) or `failed` (it ran and did not succeed; `reason`) |
| `code` | on a `refused` line only, the name of a refusal that has one, for a client to match on (#4132: the `revert` of chosen edits, [AGENT_EDITS.md](AGENT_EDITS.md) "Edits within a call"); absent on every other line |
| `messages` | what the app logged to its Messages panel during the command |
| `changed` | documents whose content or unsaved state differs after the command: every document whose revision the command moved (a sheet, board, symbol, footprint, block diagram or project file), saved or not (#4285); the revision is the one `DocumentState::document_revision` keeps for every kind. A document with no revision yet is listed only when its unsaved state flips. A component row is never listed: it has no file of its own, and the list reads files only (`Signex::change_snapshot`) |
| `events` | how the sheets among them changed (#2326): the document, the collections and whether it was an edit or an undo step; absent when there is none ([AGENT_SOCKET.md](AGENT_SOCKET.md), "Events") |

`open_document` and `new_document` take a `path` (a new project's `.snxprj`)
and do what the menu entry does after its dialog. `open_document` also takes
`behind` (#4147): `true` loads a sheet or a board with its tab behind the
active tab; it defaults to `false` here and to `true` from a command client
on the socket ([EXTENSION_API.md](EXTENSION_API.md), "Opening a document
from a command client"). A `new_document` whose path
already exists is `refused` without `overwrite: true`. `save_document_as` takes
`document`, `path` and `overwrite`: an existing target without
`overwrite: true` is `refused`. An open
or new that makes nothing, with an error notice, is `failed` with that notice.
A command with no operand that opens a dialog is `refused`, never `ran`, when
the dialog cannot be answered.

## Command schemas {#command-schemas}

`describe` (#2326) answers how a command is called and what it answers with,
as JSON schemas (draft 2020-12). It is a query, reads no document, and answers
the same headless, attached and on the agent socket:

```
{"id": "describe", "args": {"command": "list_documents"}}
```

| Field of `data` | Meaning |
|---|---|
| `protocol` | the version of the agent wire the schemas are for |
| `id` | the command described |
| `typed` | whether the answer has a schema |
| `input_schema` | the schema of `args`: each operand, which are required, and the JSON forms it takes |
| `output_schema` | the schema of the answer's `data`, `null` while `typed` is `false` |

An id the catalog does not have is refused with the nearest id. A client of
the agent socket, an attached run too, is answered that way about every `ext.`
id, installed or not, and no `ext.` id is offered to it.

- The output schema is derived from the Rust type the answer is written from
  (`crates/signex-commands/src/reply/`), so the two cannot part. Typed today:
  `check_erc`, `check_drc`, `check_requirements`, `describe`,
  `list_documents`, `set_board_string` and the six commands of "Pads,
  strings, arcs and dimensions of a board". A command without a type is on `scripts/untyped-replies.txt`,
  which may only shrink.
- The input schema comes from the command's catalog row. It covers the text
  form and the JSON forms of a number, a boolean, a point and `ids`. The JSON
  lists and objects of `edits`, `documents`, `part`, `query`, `revisions` and
  `expect_revisions` are not in it, nor is the JSON list of the `ids` of
  `read_document` and `save_board_reuse_block`: there it shows the text form
  only, though the list is accepted. Rules
  that take two operands together, and ranges a command checks itself, are not
  in it either; the command refuses those with its own reason.
- The operands themselves are locked in `scripts/command-operands.txt`: an
  operand that goes, changes its kind, or becomes required breaks the clients
  that send it, so the check stops the pull request.

## Naming the sheet of a placement

The placements (`place_net_label` and the other labels, `place_power_symbol`,
`place_junction`, `place_no_connect`, `place_no_erc`, `place_wire`, `draw_wire`,
`place_bus`, `draw_bus`, `place_text`, `place_text_string`, `draw_line`,
`draw_graphic_line`, `draw_rectangle`, the curve drawings `draw_ellipse`,
`draw_elliptical_arc` and `draw_round_rectangle` (#1267, see "Curve drawings"
below), `place_linear_dimension` and `place_aligned_dimension` (#2836, see
"Dimensions"), and the directives `place_blanket`,
`place_compile_mask`, `place_diff_pair` and `edit_blanket` (#2420) and
`place_parameter_set` (#1489: `at` on a wire, refused off one; optional
`class`, `diff_pair_class`, `width`, `clearance`, `via_diameter` and
`via_hole` in mm, and `current` in A, information only; `place_diff_pair`
and `place_parameter_set` also take `color=#rrggbb`, the flag's own colour,
#4405), and
`edit_no_erc_rules` (#1699, see
[SCHEMATIC_DIRECTIVES.md](SCHEMATIC_DIRECTIVES.md))) take an optional
`document`, an id or a path as for `apply_edits`. Given, the command runs on that sheet and never on
the active tab: pin references, the intent checks and their scratch copies, the
commit, undo and the dirty flag all go to it, and no tab or focus changes. An
unknown, unloaded, non-schematic or read-only document is refused with its
reason. Without it, the command acts on the sheet the edit targets (the
`apply_edits` document, else the session's own active sheet). Inside
`apply_edits` an edit may name another sheet of the call's project (the call is
then one group across the sheets, see [AGENT_EDITS.md](AGENT_EDITS.md)), but
not a sheet of another project. The optional `document` does
not put the placements on the agent channel: they stay reachable through
`apply_edits` only. When the run works through a running Signex (see "Working
through a running Signex"), a placement without `document` is refused there,
as every command that takes one is, so it never acts on the person's active tab.

A coordinate a placement takes must be on the grid of that sheet: the
`grid_mm` key of its `.snxsch` header, 1.27 mm when the file has none
(#2874). Snapping and the electrical grid are always on for it, so a wire
point within the capture radius of a pin end, wire end or junction lands on
that point. A coordinate the snap would move is refused, naming where it
would land. The person's own grid, Snap and Shift+E settings play no part.

## Pin references

A point operand (`at`, `start`, `end`) also takes `<designator>.<pin>`, split at
the first `.`: `R1.2`, `U1.VCC`. The pin is its number first, else a pin name
only one pin has (a pin with no number is known by its name, as in the
netlist). A multi-unit part is named by its bare designator (there is no `U1A.3`
form). The reference is the pin's tip on the sheet the edit targets (the
`document` of `apply_edits`, else the active sheet), never on whichever tab is
showing, and is accepted off the grid; the grid check stays for coordinates.
Coordinates keep working: a value with a comma is a coordinate. `color_net`
takes a coordinate only, and a bus no pin reference ("a bus does not connect to
pins").

The same position also takes `<sheet name>.<entry name>`: `Charger.SDA` is the
connection point of the entry (sheet pin) `SDA` of the sheet symbol `Charger`
placed on the target sheet, accepted off the grid like a pin tip. The sheet name
is the symbol's name as `read_document` reports it (`name` of the `sheet_entry`
element), the entry the sheet pin's `name`, both exact. The value is split at the
FIRST `.`, so an entry or pin name may contain a `.` (`U1.A.B` is pin `A.B`) but
a sheet name or designator may not; a space inside a name is kept
(`Power Stage.VIN`), the ends of the value are trimmed, and a value with a comma
is a coordinate. An end given so names exactly that sheet pin: another item on its point
(a part pin, another entry) is extra, and the project name check applies as for
any end. `ends` in an answer carries the reference as given. It is refused for a
sheet or entry that is not on the sheet, two sheet symbols with that name, two
entries with that name, and a name that a part designator and a sheet symbol
both carry (ambiguous); a bus takes none. Placing sheet symbols and entries
from operands is not part of this.

A reference is refused, with the reason, for a designator that is not on the
sheet, not annotated (`R?`), ambiguous or a power port; a pin that does not
exist, whose name matches several pins, that is hidden, or whose unit is not
placed on the sheet; a pin shared by every unit of a part that has several
units placed (it has several tips, which are named); a project whose sheet
hierarchy is not read yet or is being re-read ("ask again"). `query_pins`
refuses only a hierarchy that is not read yet.

## Decimal numbers {#decimal-numbers}

The maintainers decided (2026-11-08; #2053, #2063): "engineering values use
`.` as the decimal separator in every UI locale, for input and display; `,`
is never a decimal separator. Points stay `x,y`, and sketch expressions keep
`,` as a separator." So an angle, a turn, a length or a rule number typed
with a comma (`1,27`, and `1,000` too) is refused with "Use '.' as the
decimal separator.", never read as another number (#2182); an operand's
refusal names it: ``operand `margin` got `1,27`: Use '.' as the decimal
separator.`` The same words refuse such a number in the window's fields.
Points (`at=1,27` is x 1, y 27), lists and CSV files keep splitting on `,`.
The rule lives in one helper, `signex_types::measure::parse_engineering_number`.

In the window, the numeric keypad's decimal key types `.` in a numeric
field even on a layout that gives it `,` (Turkish, German)
(`signex_widgets::numpad_point`, #2182). The fields it covers are listed in
the 2026-12-17 #2182 row of DECISIONS.md.

## Points {#points}

A point operand (`at`, `start`, `end`, ...) takes one point in mm in any of
these forms (Hakan, 2026-11-08; #2182). A displacement pair (`delta` of a
board edit or a smart paste, `by` of a replayed sketch drag) still takes
`x,y` only:

| Form | Example |
|---|---|
| `x,y` (canonical) | `at=5.08,10.16` |
| `(x,y)` | `at=(5.08,10.16)` |
| `[x,y]` | `at=[5.08,10.16]`, the shape of the JSON Lines CLI's `[x, y]` array |
| `[x y]` | `at=[5.08 10.16]`, space-separated |

Spaces around the separator and inside the brackets are allowed
(`( 5.08 , 10.16 )`). The Command Log and the journals keep a bracketed
point as `x,y`. Mismatched brackets, a missing or extra coordinate and a
mixed form (`[1, 2 3]`, `(1 2)`) are refused naming the accepted forms.
`;` is kept for a list of points (`0,0; 10.16,0`, `[0 0; 10.16 0]`), so a
one-point operand refuses it. `[1,5 2,5]` is refused with the decimal
reason above. The one reader is `signex_types::typed_point::split_typed_point`.

In a shell, quote the bracket and space forms: `[...]` is a glob pattern in
zsh and a space splits the argument (`at="[5.08 10.16]"`). The JSON Lines
CLI takes a real array.

## Board coordinates {#board-coordinates}

A board point a command takes or answers is in the **edit frame** (#4098): mm from
the board origin, X to the right and Y up, as the status bar and Properties
show it. A new board's origin is the bottom-left corner of its area, so a
board with the outline stored as (0, 40)-(50, 80) and its origin at (0, 80)
reads (0, 0)-(50, 40). The file and the model store points with Y down from
the model's zero; that frame is never answered, so a point read from one
command is the point another takes.

- Answered in the edit frame: `read_document` of a board (every element
  kind, the header's `outline`, its free arcs, pads and dimensions, the
  rooms, and what the board sketch baked: keepouts, cutouts, holes and
  V-scores; `region` reads the elements there too), `resolve` and
  `find_items` on a board, the `evidence.at` of a `check_drc` finding, the
  `at_mm` of `show_drc_violation`, `filter_drc_results`, `fix_drc` and
  `fix_drc_violation`, `measure_board`, the route, area, graphic and room
  commands, the footprint commands, and `render_view`'s `region` operand
  and its `region` and `bounds` answers on a board (#4103).
- Not moved, still in the stored frame:
  - a footprint's own pads and drawings (in the footprint's frame, about
    its origin);
  - every angle and rotation (as stored, as Properties shows it; Y is
    mirrored, so an arc or a turn that runs counter-clockwise on disk
    reads clockwise here);
  - the header's `options`, which hold the origin itself
    (`options.origin.at`), the guides (`options.guides[].at`) and the
    extra grids (`options.grids[].origin`);
  - a dimension's `offset` side and its `text_at`, which are relative to
    its line: its points move, so the side the offset names reads
    mirrored;
  - the board sketch's own parametric data (`sketch.sketch`).
- A board's `render_view` answer says its frame with `"frame": "edit"`
  (see "Rendering a view"). With the origin stored at (`ox`, `oy`)
  (`options.origin.at`), a stored point (`xs`, `ys`) is the edit point
  `x = xs - ox`, `y = oy - ys`, and back `xs = ox + x`, `ys = oy - y`. A
  rectangle's `min` and `max` swap their y on the way.
- Run DRC's Messages lines and the DRC panel's Location column are in the
  edit frame too, as the status bar shows the cursor (#4104).
- `board_status` answers no points.

## Wire intent

A person clicking a wire sees what its path touches; a CLI or an agent does not.
So `place_wire` and `draw_wire` from operands apply the run to a copy of the
sheet first and judge the result with the netlist derivation
(`signex_net::wire_intent`; there is no second connectivity model):

1. Only horizontal and vertical segments: `corner` bends the run, and left out
   the window's draw mode does, as it bends a click run. A segment that is still
   diagonal (Angle45, FreeAngle) is refused. `corner` is `90` (the horizontal
   leg first), `90_vertical` (the vertical leg first), `45_start`, `45_end` or
   `any_angle` (`free` is read as `any_angle` too), the corner modes of the
   board routes plus `90_vertical`; the last three only pass where they draw no
   diagonal.
2. No segment crosses the open interior of a symbol body, a power port
   included; running along a body edge or ending on one does not count.
3. **Extra connection** (never allowed): the run pulls another pin, label,
   junction or wire into the net, wherever on its path or bend ("the wire also
   touches R5.1 at 20.32,5.08"). "Touches" is what the netlist joins. A pin
   end the run passes over gets an automatic junction (2026-11-18), so it is
   joined and named like a pin the run ends on. What an end intends is what is
   connected there before the run (wire ends, junctions, labels, connected pins,
   sheet pins) and what the caller named: a pin reference names only that pin
   (another pin on the same tip is extra), a coordinate names the pins at the
   point. A start
   or end on a wire's interior is a T the caller asked for only for a
   coordinate with no pin tip there; for a pin reference, or any end on a pin
   tip, a wire passing under the tip is not intended, so its net is extra.
   One exception (#4088): a power port on the tip of the pin an end names
   joins with it, connected before or not, and the answer names it in
   `joins_ports`. Power ports of different values on that tip are refused,
   both named, since the join would short them; a port the run only passes
   over is still extra.
4. **Short**: the two nets the run joins are a short by the name rule below
   (every label text and power-port value of each net counts, not only the
   best name: own names `{DATA, P}` and `{DATA, Q}` differ); refused unless
   `allow_merge=true` ([Why `allow_merge`](#why-allow_merge)). On every sheet
   a hierarchical label is an alias, not an own name, so on a child a wire
   from the hierarchical `SDA` net to the net labelled `I2C_SDA` is accepted
   on that sheet; the project check may still refuse it (rule 6 below).
5. **Open end**: an end with no pin tip, wire, junction, label, sheet pin or
   bus entry (either end of it) under it; refused unless `allow_open=true`.
6. The two ends must be on one net afterwards; a run that is not is refused
   whatever the flags (it cannot happen for a connected run, so it signals a
   bug rather than a choice).

Names are judged across the project, by net identity, not by name text. When
the sheet belongs to a project, rule 4 (and a placement's name change) compares
the project's stitched nets (`signex_net::project_name_changes`; net scope is
`docs/NET_NAMING.md`: net labels local, global labels and power ports joined
project-wide by name, hierarchical labels through the matching sheet pin, each
placement of a child sheet with its own nets) before and after. The name rule
is frozen by [#2199 comment 6761836527](https://github.com/alplabai/signex/issues/2199#issuecomment-6761836527);
it is a heuristic that catches what names can tell apart and leaves the rest
(a signal tied to a rail through an entry, two outputs tied together) to ERC:

1. **Own names and aliases.** A net's own names are its net labels, global
   labels/ports and power ports (power flags name nothing). Its aliases are
   the names of hierarchical labels.
2. **Two own-named nets** joined whose own-name sets differ are a short
   (`VCC` + `GND`, `I2C1_SDA` + `I2C2_SDA`); the same own names join freely.
3. **An own-named net joined to an alias-only net** joins freely, and the
   answer lists the aliases (`+5V` to `Regulator.VIN`; `I2C1_SDA` to
   `SensorA.SDA` and `SensorB.SDA`).
4. **Two alias-only nets** joined that share no name are a short (`SDA` +
   `SCL`); sharing a name they join freely (`SDA` + `SDA`, `{SDA, I2C_DATA}` +
   `SDA`).
5. **Rename:** a label or power port that adds an own name to a net that
   already has own names and does not carry that name (own or alias). A
   hierarchical label never renames.
6. **Each edit is judged by what it changes.** A child's local names that
   were already behind a hierarchical label before the edit play no part on
   the parent (a sensor's internal `SDA_INT`). Names that the edit itself
   brings behind a port do count: a new hierarchical `GND` on a child net
   labelled `VCC`, whose entry the parent wired to `GND`, is a short. "The
   parent" is seen from the edited sheet: only names below or beside it are
   hidden. On the edited sheet and its ancestors local names stay names (a
   parent's `PNET` behind its own port is a name of the child's net, so a
   label `Y` on that net in the child is a rename). On the child itself,
   a wire from the
   `SDA`/`SDA_INT` net to a net labelled `GND` is a short, and a label `FOO`
   on it a rename, as on a loose sheet (while a global `SDA_INT` there
   carries a name the net has). Where this project check runs (the sheet is
   in a project and the net reaches another sheet), its net-name verdict is
   the only one; the per-sheet one decides loose sheets and the rest. So the
   same final design reached by a different order of edits can get a
   different verdict; the check judges the edit, not the design.
7. **Buses** follow the same rule with bus names (hierarchical bus labels are
   aliases), and a bus run ending on a sheet entry is connected, not open.
   Limit: bus names are judged on the edited sheet only. The project check
   compares member nets, not bus names, so a bus name that reaches the run
   from another sheet (the parent's `ADDR[0..7]` on the entry the child
   labels `D[0..7]`) is not seen: `DATA[0..7]` placed on that child run is
   not refused.

Limit: a sheet counts as part of a project for these checks when the project
file lists it or an open sheet of that project references it as a child. A
sheet that is neither (for example a grandchild added only through its parent
sheet, opened without that parent) is judged on its own sheet only, as a loose
sheet is; open its parent sheet too to have names judged across the project.

Limit: in a project with several root pages, every root page counts as an
ancestor of the edited sheet, and a sheet placed both above and beside the
edited sheet counts as above it. Both can only keep a local name visible that
would otherwise be hidden, so the check errs towards refusing (pass
`allow_merge=true`).

A short or rename is refused unless `allow_merge=true`. The rule is one
function (`signex_net::join_rule`), read by the per-sheet checks, the bus
checks (bus names, on the edited sheet) and the project check (net names). A run's answer lists the names the joined net
carries only as aliases in `aliases`. The extra rule stays per sheet. A net that reaches no sheet pin,
hierarchical or global label or power port, and a bus run that reaches no
hierarchical or global bus-name label or sheet pin (by the bus analysis), is
judged on its sheet only and costs no project read. A no-connect and a power
flag are not judged. A bus run is judged like a wire. When the project cannot be read
completely (a sheet missing or unreadable, a child reference leaving its
folder, or the edited sheet not among the project's sheets) and the net reaches
another sheet, the edit is refused with the reason, and `allow_merge=true`
places it anyway. In an `apply_edits` list each wire edit is judged against
the sheet as it stands, except for its two ends, which are judged on the
sheet the whole list leaves: a later edit (a power port, a label, a wire) may
connect an end, so a route sent as chained `place_wire` edits (A to B, then B
to C) needs no `allow_open=true`, and a later edit that deletes what joined an
end, or moves the end off it, leaves it open. An end with nothing to connect
to refuses the list, naming the edit and the end, and for an end that met
something when its wire landed or was joined later, the edit that cut it off; a wire the
list deleted is not judged, and a dry run's ends are judged on their own.

`dry_run=true` (`--dry-run`) answers the report and changes nothing: no undo
step, no dirty flag, and no Messages line from the run or its checks (reading a
closed sheet of the project may still show that sheet's own load warnings). A
run that lands answers
`{"dry_run": false, "ends": [{"ref": "R1.2", "at": [x, y]}, {"at": [x, y]}],
"segments": [[x1,y1,x2,y2],...], "net": {"name": "N$3", "pins":
["C1.1","R1.2"]} | null, "merged": [names], "aliases": [names],
"joins_ports": [{"port": "#PWR01", "net": "GND", "at": "R1.2"}]}`;
`joins_ports` lists the power ports an end's pin joins (rule 3), empty when
none; `net` is
`null` when no pin is on the run's net, and in an `apply_edits` list it is the
net after the whole list (`merged` and `aliases` stay what the edit itself
joined); `aliases` are the names the joined net
carries only through a child sheet's hierarchical label. `ends` records both ends as given: the pin reference (`ref`,
only for an end given as one) and the point it resolved to (`at`), so a
journal of the run holds both; it carries no file path. `dry_run` is in every
answer, dry or not. A bus answers the same with `"bus": [names]` for `net`.
`place_wire`, `draw_wire`, `place_bus` and `draw_bus` answer `answered`, not
`ran`; the point placements (label, power port, junction, no-connect) still
answer `ran`.

## Why `allow_merge`

Merging two named nets or buses on purpose does happen: giving a signal a
second name, or tying AGND to GND at a single point. An agent must never do it
silently, so the caller states it: `allow_merge=true` is the explicit "yes, join
them". Without it a wire, a bus, a junction, a label or a power port that would
short differently named nets is refused with the names it would join. It is
not an escape for the other refusals: touching things the run was not drawn to
(extra connections) has no escape.

## Labels, power ports, junctions and no-connects

`place_net_label`, `place_local_net_label`, `place_global_label`,
`place_hierarchical_label`, `place_power_symbol`, `place_junction` and
`place_no_connect` from operands, at a coordinate or a pin reference, are all
checked by one rule, the way a wire is: the placement's real engine command is
applied to a copy of the sheet, and the copy is compared with the sheet by the
netlist's own connectivity and by the bus analysis (`signex_net::placement_intent`).

- **Name change.** A short or a rename by the name rule of "Wire intent"
  (points 2 to 5), for nets and, with bus names (judged on the edited sheet
  only, point 7), for bus runs: a hierarchical
  label is an alias and renames nothing on its sheet (a short it makes
  through a wired entry is the project check's, point 6): refused ("a
  label at 12.7,25.4 would join the nets {VCC} and {GND}", "a label at
  57.15,38.1 would add D[0..7] to the bus {A[0..15]}"), unless
  `allow_merge=true` ([Why `allow_merge`](#why-allow_merge)). A name the net
  already carries (an alias included), an unnamed net, nothing at `at`, and
  unnamed nets tied by a junction stay allowed. A power flag
  (`power:PWR_FLAG`) never names a net and is never refused for names, so it
  reads no project.
- **Extra, by pin reference only (no escape).** Anything not on the pin's net
  before that ends up on it: another pin on the tip, a power port, a sheet pin,
  a wire passing under the tip ("the label on R1.2 also touches
  pin C1.1 ... would join them to the net"). This is the end rule of "Wire
  intent", applied to the tip. A coordinate has no extra check: it is the
  caller's own T.

There is no `dry_run` for these commands, and they answer `ran`.
`place_junction` on a point that already has a junction adds nothing and
answers the junction that is there, `{"id": "<uuid>", "kind": "junction",
"added": false, "changed": false}`, alone and as its item of an
`apply_edits` list's `results`; a junction it adds answers `ran` (`null` in
`results`), so a caller tells the two apart. Its Messages line names the
junction too, no undo step is made and the sheet is not marked changed, so
an `apply_edits` list applies its other items (#4059). The
other refusals of `place_junction` stay. The
pin-reference placements that are join-checked are the wire, the label, the
power port, the junction and the no-connect.

One more refusal is for a power port by pin reference:
- A power port on a pin whose tip has no wire end, junction or label is refused
  ("would touch the pin without connecting"): pin to pin is no connection, so
  draw a wire to it first or place a label. A no-connect flag does not count as
  a connection.

## Bus geometry

`place_bus` and `draw_bus` from operands follow the geometry rules of a wire
(orthogonal segments, `corner`, no body crossing, no pin references) and refuse a
dangling end: an end must sit on an existing bus (an end or its interior), a
bus entry (either end), a bus-name label or a sheet entry, unless
`allow_open=true`.

They are intent-checked too, with the one bus analysis (`analyse_buses`) applied
to the sheet before and after the run (`signex_net::bus_intent`):

- **Extra connection** (never allowed): another bus run touched by its end or
  interior along the path or at a bend, a bus entry, or a bus-name label that
  ends up on the new run and was not on a run an end attaches to ("the bus also
  touches bus D[0..7] at 12.7,38.1 ..."). What an end attaches to is the intent.
- **Merge**: the runs the two ends attach to, and a bus-name label at an end
  that sits on no run yet, are a short by the name rule of "Wire intent"
  with bus names (hierarchical bus labels are aliases): two runs with
  different own bus names, or two alias-only runs that share no name;
  refused unless `allow_merge=true` ([Why `allow_merge`](#why-allow_merge)).
  One name and one unnamed run, or an own-named run and an alias-only run,
  is allowed. Bus names are judged on the edited sheet only (point 7 of the
  name rule): a bus name from another sheet is not seen.

There is no net diff: bus connectivity is the bus analysis, not the netlist.
`dry_run` works as for a wire; the answer is `{"dry_run", "ends", "segments",
"bus": [names of the run], "merged": [names], "aliases": [names]}`, `aliases`
as for a wire (the member nets' names that reach them only through a child's
hierarchical label).

## Placing parts and hierarchy

`place_component`, `place_sheet_symbol`, `place_sheet_entry` and
`sync_sheet_pins` run from operands (#2199, decision
https://github.com/alplabai/signex/issues/2199#issuecomment-6769277106). Each
is one undoable edit of the sheet the edit targets (the named `document`, else
the active sheet) and none writes a file. Without operands, in a window, they
do what they always did: `place_component` opens the component picker, the
sheet tools arm, and Sync Sheet Pins acts on the selection. A headless run
without operands is refused with the operand it needs.

**The connection rule.** An edit from operands connects nothing it does not
name. A placed part whose pin tip, or a sheet entry (placed or synced) whose
connection point, lands on a wire (its end or its run), a junction, a label, a
sheet entry or another pin tip is refused with no escape ("the part would land
on another wire at 12.7,25.4 ..."); place it clear and wire it afterwards with
`place_wire start=U1.1 ...`. The edit's real commands are applied to a copy of
the sheet and the new connection points are read from it
(`signex_net::placement_contacts`). A part body over a wire is not a
connection and is not judged; pin to pin counts here, though the netlist joins
nothing pin to pin, because the caller did not name it. A bus-named sheet
entry (`D[0..7]`) placed on a bus, at an end or mid-span, is refused: the
netlist would join the bus to the child's bus. A part pin tip, or an entry
with a plain name, on a bus connects nothing and is accepted. A pin tip or
sheet entry placed on a no-connect marker is refused: it would mark the new
point unconnected. The connection rule has no escape; only
`place_sheet_symbol` takes `allow_merge`, for the names its file brings in
(below). None takes `dry_run`, so `--dry-run` refuses them.

### `place_component`

```text
place_component library=<id, path or name> part=<row id or part number> at=x,y
                [unit=N] [designator=U1] [value=..] [rotation=0|90|180|270]
                [mirror=x|y] [document=..]
```

- `library` names an open library by its id or by the path of its `.snxlib`
  file or folder; a relative path is read from the sheet's project folder (a
  loose sheet's folder), or, in a headless run without `document`, from the
  run's own project. Paths are compared with `..` folded and the
  project's case rule, without looking at the disk. A library's own name (the
  `name` `new_library` and `query_library` answer) names it too when no path
  matches and exactly one library the request may use has that name; several
  are refused with their ids and paths, and a name that matches nothing is
  refused with the libraries the request can use. A project's libraries open
  with the project (`open_document`
  of the `.snxprj`), and the bundled stock library opens with the app; a
  library that is not open is refused ("library `...` is not open"). Nothing
  here mounts a library.
- `part` is a row id, else a part number (internal or manufacturer) that
  exactly one row carries. None, or several ("matches 2 rows ... give the row
  id"), is refused.
- `at` is a coordinate where a click lands (the grid), never a pin reference.
- `unit` (default 1) must be a unit of the part. `designator` is used as given;
  without it the next free designator is used, as a click numbers it, counting
  the project's closed sheets. A `designator` already in the project is
  accepted only for another unit of that same library row placed on no sheet
  of the project yet (closed sheets included), so units of one part share it:
  `place_component ... unit=2 designator=U1`. A unit placed twice, or another
  part's designator, is refused.
- `value` replaces the row's value; `rotation` is the stored rotation;
  `mirror=x` flips up/down (the X key), `mirror=y` left/right (the Y key).

The row's symbol and the project's closed sheets are read off the UI thread
before the edit runs, and the answer comes when it has run (see "Edits that
read the disk" in `docs/AGENT_EDITS.md`); it can be one of an `apply_edits`
list. It runs the engine commands a click
runs: one undo step, the same document a pick and click make.
The answer is `{"designator", "unit", "lib_id", "at", "pins": [{"number",
"name", "at"}]}`, the pins of the placed unit (shared pins included), so the
next edit can wire them.

### `place_sheet_symbol`

```text
place_sheet_symbol start=x,y end=x,y name=Charger file=charger.snxsch
                   [allow_merge=true] [document=..]
```

`start` and `end` are the two corners (on the grid, each edge at least 5.08
mm), as for `draw_rectangle`. `file` is the child sheet's reference, relative
to the sheet's folder: a `.snxsch` inside the project folder (a link that
leaves it included), checked as the Create Sheet dialog checks it. A name with
the extension of another kind of document (`sub.snxsym`, in any letter case) is
refused, and the reason names the kind. A sheet that a symbol already places
under a name that does not end in `.snxsch` is not read. The operand is text,
not a path operand: nothing is opened, created or written, so the CLI does not
confine it, and the handler refuses any reference that leaves the project
folder (whether a link leaves it is read off the UI thread first). A name
another sheet symbol on the sheet has, or a file another one refers to, is
refused. `place_sheet_symbol` refuses a `file` that is the edited sheet or one
above it in the project hierarchy (a sheet cannot contain itself). Ancestors
come from the project as the edit reads it (its closed sheets read off the UI
thread first), and from the hierarchy a window already shows for the sheet;
a `file` whose own sheet symbols place the edited sheet below it is refused
too, on a loose sheet as well (the file's subtree is read first). The nets
the file brings into the project are judged by the name rule of "Wire
intent" ("Why `allow_merge`"): a file whose labels or power ports would short
two project nets or rename one (a child wire carrying the globals `VBUS` and
`VBAT`, each naming a net elsewhere) is refused unless `allow_merge=true`,
whether the file is open or closed. A file that does not exist yet brings no
nets. In a project that cannot be read completely (a sheet missing or
unreadable), the names on the other sheets are unknown: a file whose sheets
carry a global label or a power port is refused unless `allow_merge=true`,
and one that carries neither is placed. A label or power port whose text is
empty or only whitespace names no net, so it does not count (#3692). A sheet symbol on a loose sheet (no
project) is not judged for names. A `file` that is a page of the project, or
that a sheet symbol on another sheet of it already places, is refused unless
`allow_merge=true`: placing it here changes its nets (its local names become
this placement's). A `file` that cannot be read, or that places a sheet that
cannot be read, is refused unless `allow_merge=true`, which passes both its
unknown names and its unknown subtree (a loop through an unreadable sheet is
not seen); a loop through sheets that read is refused with no escape.
Creating the child file stays a window action
(`create_sheet_from_sheet_symbol`, `gui_only`). The answer is `{"id", "name",
"file", "at", "size"}`.

### `place_sheet_entry`

```text
place_sheet_entry sheet=Charger at=x,y name=SDA [direction=input] [document=..]
```

`sheet` names one sheet symbol on the sheet (none or two of that name is
refused). `at` must be on its border, away from the corners, on the grid; a
point that is not is refused with the nearest border point. `name` must be
new on that symbol. `direction` is `input`, `output`, `bidirectional`,
`tri_state` or `passive`; without it the edge decides (input on the left,
output on the right, bidirectional on top and bottom). The answer is
`{"sheet", "name", "direction", "at"}`, and `Charger.SDA` names the entry in
the next edit.

### `sync_sheet_pins`

```text
sync_sheet_pins sheet=Charger [document=..]
```

Sync Sheet Pins for the sheet symbol named `sheet`, with no selection: its
entries are matched to the hierarchical and global labels of its child file,
as the menu action does (every symbol on the sheet that refers to that file
follows). A closed child file is read off the UI thread before the sync runs;
one that does not exist or cannot be read is refused with the reason, and so
is one that lies outside the project folder or that a link leads out of it, as
`place_sheet_symbol` refuses it. The menu action, run by a person, keeps its
read in place. The answer is `{"sheet", "file", "added", "removed", "kept"}`
(entry names); Messages reports it as the menu action does.

### Bottom-up hierarchy {#bottom-up-hierarchy}

```text
create_sheet_symbol_from_sheet path=power.snxsch [at=x,y] [allow_merge=..] [document=..]
sync_sheet_entries symbol=<id or name> direction=to_symbol|to_sheet [document=..]
```

The operand forms of Design ▸ Create Sheet Symbol From Sheet and Design ▸
Synchronize Sheet Entries and Ports (#1276); rules in
[MENU_BAR.md](MENU_BAR.md#bottom-up-hierarchy).

`create_sheet_symbol_from_sheet` places one sheet symbol for the sheet file
`path` with an auto-generated entry for every port of the file, as one undo
step. `path` is checked as `place_sheet_symbol`'s `file` is: inside the
project folder, not through a link out of it, not this sheet, not a sheet
above it at any depth, not a file whose subtree places this sheet, and the
frozen name rule (a page of the project, a file placed elsewhere, or names
that would short or rename a net need `allow_merge=true`). A file this sheet
already places is refused. `at` is the top-left corner (a grid coordinate,
never a pin reference); without it the symbol goes under the sheet's content.
The file is read off the UI thread before the edit runs. The answer is
`{"id", "name", "file", "at", "size", "entries"}`. It takes a file path, so it
is not an edit of `apply_edits`, as `place_design_block` is not. Without
`path` a headless run is refused for the missing operand; the file picker of
the menu row is never opened.

`sync_sheet_entries` applies what the dialog's preview would show for
`direction`, at once, on the sheet symbol `symbol` (its id, or its unique
name): `to_symbol` changes the symbol's entries (a renamed entry keeps its
place and wires; only auto-generated entries of `symbol` are renamed, and
only auto-generated entries are removed), `to_sheet`
changes the child sheet's Hierarchical labels (never a Global label) as one
undo step of the child, left unsaved; a closed child goes to a tabless
engine. The closed child file is read off the UI thread first; a sheet that
changed while it was read is refused with nothing applied, as any edit is.
Before the read the child passes the place check of `place_sheet_symbol`, in
both directions: one that lies outside the project folder, or that a link leads
out of it, is refused.
Inside `apply_edits` or an agent's one-step run, `to_sheet` brings the child
into that step (#2501): the child's change commits with the step's other
sheets under its undo group, so one undo reverts the parent and the child,
and a refusal anywhere in the step leaves both as they were
(`docs/AGENT_EDITS.md`, "Sheets an edit brings in"). The answer is
`{"symbol", "name", "file", "direction", "added", "removed", "renamed"}`,
`renamed` a list of `{"from", "to"}`; empty lists when the two sides agree.

## Changing a part's component

```text
change_component document=<sheet> id=<part uuid> library=<id, path or name> part=<row id or part number>
                 [pins=old:new,..] [drop=Name,..] [dry_run=true]
```

Change Component from operands (#1297, #2954): the placed part `id` (its
uuid from `find_items` or `read_document`, every unit of it on the sheet) on
the sheet `document` names takes the drawing, footprint, datasheet and
identity fields of a library row, as the dialog's Change applies it: one
engine edit, one undo step, position, rotation and designator kept. Without
operands, in a window, it opens the Change Component dialog on the selected
part as before. It is the swap half of "Place or swap" below.

- `library` and `part` name the row as for `place_component`; the row is read
  off the UI thread before the edit runs. A power symbol row is refused.
- The pins map by number, then by name. `pins` maps by hand: each `old:new`
  pair gives an old pin's new pin, `old:-` leaves it on no pin; a new pin
  serves one old pin, so the old pin it served before is left on none. A pin
  either part does not have is refused. With a hand mapping, what ends on a
  connected old pin's tip moves to its new pin's tip; a mapping whose carried
  wires would join another net is refused with the reason.
- User and override parameters (those the new part does not supply) are
  kept; `drop` names the ones cleared. A name that is not one of them is
  refused with the list. Library-owned fields always come from the new part
  (DECISIONS 2026-11-19).
- A locked unit, units on other sheets, or a sheet that could hold units but
  is not open refuse the change, with the same advice the dialog gives; so
  does a new part with no drawing for a placed unit.
- `dry_run=true` answers and changes nothing.

The answer is `{"designator", "id", "changed", "from": {"lib_id",
"library", "part"}, "to": {"lib_id", "library", "part", "internal_pn"},
"pins": {"dangling", "moved", "carried", "gained"}, "mapped_by_hand",
"mapping": [{"old", "old_name", "new", "new_name", "net"}], "kept",
"dropped", "dry_run"}`: `pins` lists the pin numbers whose connection the
swap leaves, moves, carries along a hand mapping or makes, as the dialog's
warnings list them; `mapping` is one row per old pin, `new` and `new_name`
null when it goes to no pin, `net` null when nothing is connected to it and
the name the netlist and `query_net_ties` give the net otherwise (`N$4` for
an unnamed one). `changed` is false on a dry run and when
the swap changed nothing. In an `apply_edits` list its library row is read
with the list, as for `place_component`.

## Editing placed objects

The Location and Parameters rows of a placed object in Properties run these
commands' edits (#2418). Each is one engine edit and one undo step; `id` is
the object's uuid (from `find_items` or `read_document`) on the sheet the
edit targets, and `document` names that sheet as for a placement. Points are
stored mm, Y down from the paper's top, as every operand point is; the
Properties rows read the panel's unit and the page origin instead. The answer
is `{"id", "kind", "position", "rotation"?, "size"?}` after the edit.

```text
set_object_position id=<uuid> at=x,y [keep_wires=true|false] [wiring=auto|horizontal_first|vertical_first|straight|angle45_start|angle45_end] [document=..]
set_object_rotation id=<uuid> rotation=0|90|180|270 [keep_wires=true|false] [document=..]
set_sheet_symbol_size id=<uuid> size=w,h [document=..]
set_symbol_parameter id=<uuid> name=Manufacturer [value=..] [document=..]
```

- `set_object_position` moves a part, label, sheet symbol, sheet entry, wire
  or bus (its start only, see below), bus entry, junction, no-connect,
  No-ERC directive or text note so its position is `at`. Its wire handling is in its operands,
  never the person's settings (#2552): `keep_wires` (default `true`) makes
  the wires on a moved part follow it, and `wiring` (default `auto`) bends
  them as the drag wiring mode of that name does (`angle45_start` and
  `angle45_end` are the 45° modes, #2516). It is the edit a drag of
  the same distance commits, with the same rubber band and guard. A contact
  the guard cannot keep is left as a plain move; the answer adds
  `moved_wires` (ids of wires whose ends changed and of wires the move
  added), `removed_wires` (ids of wires it removed) and `fallbacks`, one
  `{"kind", "names", "message"}` per notice (`pins_not_kept` names the pins,
  `grip_end_left` carries `at` instead of `names`, `message` is the Messages
  line). An agent reaches it only inside `apply_edits`, where its answer is
  that edit's entry of `results`; the fallbacks are named there too, while
  their Messages line waits for the list's commit. A sheet entry stays on
  its symbol's border. A pin reference is refused here. The Position row in
  Properties makes the same move with the "keep wires" preference and
  `auto`. On a wire or bus, `at` sets its start only and the end stays, as
  the Start row in Properties does (#2640): `keep_wires` and `wiring` have
  nothing to bend, the answer has no wire fields, and an `at` on the end is
  refused because the two ends would meet.
- `set_object_rotation` turns a part in place or sets a label's angle. A
  part's wires follow it when `keep_wires` (default `true`) is set; the
  operand, never the person's "keep wires" preference, decides (#2326). The
  answer has no wire fields. A power port takes the absolute angle its
  Rotation row always set. Any other kind is refused. The Rotation row in
  Properties makes the same turn with the "keep wires" preference.
- `set_sheet_symbol_size` keeps the top-left corner; entries on the right and
  bottom edges travel with them. Refused with the reason, nothing changed,
  when an edge is under 5.08 mm, an entry would fall off its shortened edge,
  or a moving entry is connected or would land on a connection.
- `set_symbol_parameter` sets one custom parameter of a placed part (left out
  or empty `value`: the parameter stays, with no value). `reference`, `value`
  and `footprint` have their own rows and commands and are refused here.

`set_text_note_format id=<uuid> format=plain|typst [document=..]` sets how a
text note's text is read, as the Format row of the note in Properties does
(Plain / Rich text, mockup row 203), in one undo step; none when the note
already has that format. The text is never changed, so switching back keeps
the source as it is. Any other kind, or another word, is refused with the
reason. The answer is the placed-object answer above plus `format`.

### Part texts

A placed part draws its designator, its value and each parameter switched on
in Properties (the eye of its Parameters row, #4070) as a text of its own.
`set_part_text` shows, hides and places one of them, as one engine edit and
one undo step; it takes an optional `document` like the placements and can be
an edit of `apply_edits`.

```text
set_part_text id=<uuid> text=designator|value|<parameter> [shown=true|false] [show_name=true|false] [at=x,y] [rotation=0|90|180|270] [font_size=<mm>] [font=<family>] [justify_h=left|center|right] [justify_v=top|center|bottom] [bold=true|false] [italic=true|false] [document=..]
```

- `text` names the designator, the value or one of the part's own parameters
  by its exact name (`Tolerance`). `reference`, `value` and `footprint` are
  not parameters here, and a name the part does not have is refused.
- Each operand given is set and the rest are kept; at least one is needed.
  `at` is the text's anchor in stored mm on the sheet, `rotation` its turn
  relative to the part, `font_size` its height in mm, `font` a family name (empty:
  the sheet's font). `show_name` draws `Name: value` and is for a
  parameter only. `bold` and `italic` set the text's style, each on its
  own (#4394); the canvas and the exports draw it.
- A parameter shown for the first time is placed one line under the part's
  lowest text, as the eye places it, with the operands given applied; hiding
  it keeps its place, so showing it again brings it back there.
- A power port's text stays fixed to the port and is refused, as is a locked
  part.
- The answer is the placed-object answer plus `part_text`: `{"text",
  "shown", "show_name", "at", "rotation", "font_size", "font", "justify_h",
  "justify_v", "bold", "italic"}` as stored after the edit (`show_name` is `null` for the
  designator and the value).

### Rich text notes

A rich note (#1114, mockup row 203) has Frame and Size sections and an
in-place editor; each has a command. The first three take an optional
`document` like the placements and can be edits of `apply_edits`; the rest
act on a note of the sheet in view. Rules:
`docs/architecture/snxsch-note-format.md`.

```
set_text_note_frame id=<uuid> frame=none|border|filled|sticky [border=<mm>|auto] [padding=<mm>] [document=..]
set_text_note_size id=<uuid> sizing=fit_text|fixed_width|fixed_box [width=<mm>] [height=<mm>] [document=..]
apply_rich_note_edit id=<uuid> source=.. [document=..]
edit_rich_note id=<uuid> [line=<n>] [column=<n>]
cancel_rich_note_edit id=<uuid>
wrap_rich_note_selection id=<uuid> style=bold|italic|heading|list|math|link|table
open_rich_note_link id=<uuid> target=<link>
compile_rich_note id=<uuid>
```

- `set_text_note_frame` and `set_text_note_size` set the sections in one
  undo step; a length is in mm, a finite number at or above zero. The answer
  is the placed-object answer plus `frame`, `border_mm` (`null` is Auto),
  `padding_mm`, `sizing`, `width_mm` and `height_mm`.
- `apply_rich_note_edit` makes `source`, the note's full text, its text, one
  undo step. A call without `source` is refused and reads nothing from the
  editor; only the editor's own Apply applies the person's typing. A plain
  note is refused. The answer adds `text` and `applied`.
- `edit_rich_note` opens the editor, the cursor at 1-based `line` and
  `column` (characters); the answer is `{"id", "editing", "source",
  "edited", "cursor": {"line", "byte"}}`. `wrap_rich_note_selection` is a
  toolbar button (the selection wrapped, or the empty markup at the cursor)
  and answers the same plus `style`; `cancel_rich_note_edit` drops the
  typing and answers `{"id", "cancelled"}`.
- `open_rich_note_link` opens a link the note's source makes: an `http(s)`
  address, or a document or picture under the project folder (by extension:
  `pdf`, `png`, `jpg`, `jpeg`, `gif`, `webp`, `bmp`, `tif`, `tiff`, `txt`,
  `md`, `csv`); anything else, a program or a shortcut included, is refused.
  It answers `{"id", "target", "opens": "web"|"file"}` once the launch ran
  (#3275). A symbolic link, a path that resolves outside the project folder,
  a folder, a file marked executable, a PDF or picture whose first bytes are
  another type, or a launch that failed is refused with why, and said in
  Messages too. A headless run launches nothing, so it is refused.
- `compile_rich_note` and every other note compile stop after 20 s and report
  the stop as the note's error. At most two note compiles run at once; while
  both slots are held by stopped compiles, `compile_rich_note` answers
  `"compiled": false` with the problem "earlier notes that did not finish are
  still running", and that answer is not cached (#3248).
- `compile_rich_note` compiles the note off the UI thread (or answers from
  the cache) with `{"id", "key", "compiled", "cached", "width_mm",
  "height_mm", "shapes", "links", "problems", "compile_ms"}`; each problem
  is `{"severity", "line", "column", "message"}`, lines counted in the note.

`set_object_text id=<uuid> field=designator|value|text|name|file_name [value=..] [document=..] [allow_merge=true]`
sets a part's designator or value, a power port's name (its `value`), a
label's name or a text note's text (`text`), with the engine edit the
Properties row of that field sends, in one undo step (#2953). A double click
on a Name or Value cell of the Object List edits it in place and Enter runs
this edit. A left-out `value` is empty. A designator is written for the
placement the sheet in view shows, so it is set on the sheet in view only.
On a project sheet whose hierarchy is not known yet, a designator edit is
refused with `the designator cannot be written on this sheet: <why>` (#4063).
A field the object does not have is refused with the reason. The answer is the
object's `{"id", "kind", "position", …}` plus `"text": {"field", "value"}`,
the text as stored after the edit.

`[bold=true|false] [italic=true|false]` set the style of that same text
(#4394): each one named is set, the other kept, in the same undo step as the
text. With either and no `value`, only the style is set and the text is
kept; the answer's `"text"` is then `{"field", "style"}`, and with a `value`
it gains `"style"`: `{"bold", "italic"}` as stored. A part whose designator
or value has no stored text of its own is refused. As the font family, the
style stays open on a locked label or text note. A rich (Typst) note is
drawn from its own markup, so its stored style shows only when it is drawn
as plain text: its answer's `"text"` also has `"style_drawn": false` and a
`"style_why"` line.

A sheet symbol's `field=name` or `field=file_name`, and a sheet entry's
`field=text`, take their font only (#4400): `[font=..]` (empty: the sheet's
font), `[font_size=..]` in mm, `bold` and `italic`, at least one of them, in
one undo step. A `value` is refused, as those words are written in
Properties, and `font` and `font_size` are refused on any other text. The
answer's `"text"` is `{"field", "font", "font_size", "bold", "italic"}` as
stored; `font` and `font_size` are `null` while unset.

Renaming a label (`text`) or a power port (`value`) renames that one object
only. When the new name joins two nets of the sheet (another net already has
the name) or splits one (the object was one of several that held the net
together by name, such as one of two `GND` ports), the edit is refused unless
`allow_merge=true`, as a placement is ([Why `allow_merge`](#why-allow_merge)):
"renaming the power port to AGND would split the net {GND} into {AGND} and
{GND}; pass allow_merge=true ...". With `allow_merge=true` it runs and the
answer adds `"regrouped": {"joined": [[names], ...], "split": [{"net":
[names], "into": [[names], ...]}]}`. A rename to a name no other net has
runs without it. When the renamed net can reach another sheet of the project
(a power port always can; a label that is global, hierarchical, or on a net
with a sheet entry, a port or a power port), the rename is also judged on the
whole project by its component pins, as a rail rename is: a join or a split
through another sheet is refused the same way, "renaming the power port to
GND would join the nets {GND} and {VCC} of the project, on the sheets
a.snxsch, b.snxsch; pass allow_merge=true ...", and with `allow_merge=true`
the answer's `"regrouped"` names each net by its netlist name and adds
`"sheets"`, the file names of the sheets those nets sit on. A project that
cannot be read completely is refused with what is missing, unless
`allow_merge=true`, as a placement is. The Object List's cell edit is a
person's: it is applied,
and Messages warns with the same nets. To rename a whole rail, rename the
power port in Properties or on the canvas, which renames every member of the
rail ([NET_NAMING.md](NET_NAMING.md), "Renaming a rail") (#4068).

`set_sheet_variable name=<NAME> [value=..] [remove=true] [document=..]` sets
one variable of the sheet (what `${NAME}` and expressions on it resolve), as
the Sheet Variables rows in Properties do, in one undo step. A left-out or
empty `value` keeps the variable with no value; `remove=true` deletes it and
takes no `value`. A new variable named `pi` is refused, because expressions
read the constant π; one the sheet already has can still be set or removed.
A name is letters, digits and `_` and does not start with a
digit. Variables that then do not evaluate (a cycle, an unknown name) are
reported in Messages. The answer is `{"name", "value", "variables"}`.

`repair_pin_junctions [document=..]` adds a junction dot on every pin end
of the sheet that lies inside a wire with none, as Tools ▸ Repair Pin
Junctions does, in one undo step; the answer is `{"added"}`.
`reset_board_origin document=..` and `reset_layer_colors document=..` are
the Reset rows of the board menus on the board named: the origin to the
bottom-left of the outline (answer `{"document", "origin"}`), and every
layer back to the palette colour. A read-only board is refused, by
`reset_layer_colors` and by `set_layer_color` alike (#2684); so is a board
that takes no edit now, because another program holds it, with that reason
(#2326).

A locked object is refused with the lock's reason before anything is sent.
Without operands (the palette, a key) each says which Properties row to use.

### Drawing order and Delete by uuid

The Arrange rows and Delete act on the selection in a window; with operands
they act on the items `ids` names, by uuid, on the document named (#2326).
Each is one undo step; the answer is `{"document", "ids", "changed"}`.

```text
bring_drawings_forward document=<sheet> ids=<drawing uuids>
bring_drawings_to_front document=<sheet> ids=<drawing uuids>
send_drawings_backward document=<sheet> ids=<drawing uuids>
send_drawings_to_back document=<sheet> ids=<drawing uuids>
delete_selection document=<sheet or board> ids=<uuids>
```

- The drawing order moves only drawings: a uuid that is no drawing of the
  sheet refuses the whole command (`sheet-target-unknown`).
- `delete_selection` deletes objects of an open sheet (a part's uuid is the
  part, never only its designator or value field) or items of an open board
  (a footprint, track, via, area, text, arc, free pad, dimension, drawing or
  room; a pad's uuid is no board item). A deleted room's parts stay where
  they are (#2693). A uuid that names nothing there refuses
  the whole command (`sheet-target-unknown`, `board-target-unknown`); any
  other document is refused (`delete-document-not-open`). Locked objects on
  a sheet are skipped and named in Messages, as a key press does; a locked
  footprint refuses a board delete with the placement's reason, a locked
  room with the rooms' reason.
- A headless run without operands acts on the session's own selection, as
  the window's key does. Delete in a footprint editor stays the editor's own
  route until slice S-L and takes no operands.

### Align, turn and order by uuid

Align, Distribute, Rotate, Mirror, Flip and the drawing order of any object
act on the selection in a window; with operands they act on the objects `ids`
names, by uuid, on the document named (#2326). Each is one undo step; the
answer is `{"document", "ids", "changed", "skipped"}`. A headless run without
operands acts on the session's own selection, so the catalog lists `document`
and `ids` as optional; a call that gives any operand gives both, or it is
refused, and the agent channel takes no call without them.

```text
align_left document=<sheet or board> ids=<uuids> [keep_wires=<true|false>]
align_to_grid document=<sheet> ids=<uuids> [grid_spacing=<mm>] [keep_wires=..]
rotate_clockwise document=<sheet or board> ids=<uuids>
    [keep_wires=<true|false>] [grid_spacing=<mm>] [snap=<true|false>]
flip_selection document=<board> ids=<footprint uuids> [snap=<true|false>]
bring_to_front document=<sheet> ids=<uuids>
```

- As `align_left`: `align_right`, `align_top`, `align_bottom`,
  `align_horizontal_centers`, `align_vertical_centers`,
  `distribute_horizontally` and `distribute_vertically`.
- As `rotate_clockwise`: `rotate_counterclockwise`, `mirror_x` (left to right)
  and `mirror_y` (top to bottom). `rotate_selection_cw`, `rotate_selection`,
  `flip_selected_x` and `flip_selected_y` are second names of the four. On a
  board a mirror puts the footprint on the other side.
- As `bring_to_front`: `move_to_front`, its second name, and `send_to_back`.
  They order each object within its own kind; a board is refused.
- On a sheet `ids` also takes a text of a part, as `<part uuid>/designator`,
  `<part uuid>/value` or `<part uuid>/<parameter>`. Texts named alone turn in
  place; named with its part a text goes with it. No alignment, mirror or
  drawing order moves a text by itself. A text the part does not draw, and the
  name or value of a power port, names nothing. The name of a parameter may
  hold a comma: one starts a new entry only when a uuid follows.
- What is left out is never read from the window: wires follow
  (`keep_wires=true`), `grid_spacing` is the grid of the sheet named, and
  footprints turn about a centre on the board's grid (`snap=true`).
  `keep_wires` and `grid_spacing` are refused on a board, `snap` on a sheet.
- A locked object on a sheet stays, and still sets the line an alignment goes
  by. With nothing but locked objects an alignment answers `changed: false`
  and a turn is refused. The drawing order moves a locked object too. A locked
  footprint refuses the whole command on a board.
- `skipped` names what stayed: a locked object as Messages names it (a part by
  its designator), an object the command cannot act on by its uuid, such as a
  drawing in an alignment or a junction in the drawing order.
- A uuid that names nothing on the sheet refuses the whole command
  (`sheet-target-unknown`), and so does one that is no footprint of the board,
  or a document that is no open sheet or board (`arrange-document-not-open`).
- A headless run without operands acts on the session's own selection, as the
  window's key does.

### Thermal relief

How a polygon pour joins the pads of its net (#2580, #2593; the rules are in
`docs/PCB_TOOLS.md`, "Thermal relief"). Both act on the board `document`
names, are one undo step each, need the `edit` capability and are refused on
a read-only board.

```text
set_pour_thermal_relief document=<board> ids=<pour uuids> [on=true|false] [spoke_width=<mm>] [air_gap=<mm>]
set_pad_thermal_relief document=<board> ids=<pad uuids> [air_gap=rule|<mm>] [spoke_width=rule|<mm>] [spokes=rule|<n>]
```

- `set_pour_thermal_relief` sets the switch, spoke width and air gap of
  polygon pours together, the pour panel's Thermal Relief rows. At least one
  of the three is needed; a length is above 0 mm. Switching on a pour with no
  stored width or gap sets 0.254 mm and 0.508 mm. A uuid that is no pour of
  the board refuses the whole command. The answer is `{"document", "pours"}`,
  each pour `{"id", "thermal_relief", "spoke_width", "air_gap"}`.
- `set_pad_thermal_relief` sets footprint pads' own values: `rule` follows
  the pour again, a value is the pad's own (a length above 0 mm, a spoke count
  from 1 to 4); a value left out is kept. A pad of a locked footprint is
  refused, as for every pad edit, and so is a uuid that is no footprint pad.
  The answer is `{"document", "pads"}`, each pad `{"id", "air_gap",
  "spoke_width", "spokes"}`, a number or `"rule"`. A library footprint's pads
  are set in the footprint editor's pad Properties; placing it carries them.

### Footprint pads

Move Selection By and Align Selection in the footprint editor (mockup row
140) make these edits on the selection; with operands they make them on the
pads `pad_numbers` names on the open footprint `document` names (#3013). Each is
one undo step of that footprint; nothing is written until the footprint is
saved, and the selection is not touched.

```text
footprint_move_pads document=<footprint> pad_numbers=<numbers> by=dx,dy
footprint_align_pads document=<footprint> pad_numbers=<numbers> [horizontal=left|center|right|space|none] [vertical=top|center|bottom|space|none]
```

- `pad_numbers` is pad numbers, comma separated. A number no pad has, or that more
  than one pad has, refuses the command with nothing moved.
- `by` is the offset in mm, as the dialog's X and Y.
- `horizontal` and `vertical` are the dialog's two rows; a left-out axis is
  `none`, and both `none` is refused. `space` keeps the outer pads and
  makes the gaps between the centres equal. An axis the pads are too few
  for (2 to align, 3 to space) is skipped and named in `skipped`, as the
  dialog skips it; with no axis left the command is refused.
- The answer is `{"document", "pads", "changed"}` (and `skipped` for an
  align), each pad `{"number", "x", "y"}` after the edit.
- `undo document=<footprint>` is not available for a footprint yet; Undo in
  the footprint editor steps the edit back.

`footprint_sketch_move` is one sketch drag tick on a named entity (#3720):
it moves the sketch Point `entity` (its id), or the Line by both its ends,
by `by` (dx, dy) mm on the open footprint `document` names, as dragging it
in the sketch does.

```text
footprint_sketch_move document=<footprint> entity=<id> by=dx,dy
```

- The move applies at once and owes its solve, which runs after it. An
  agent's request and a headless run are answered once the solve landed.
- Until then the move is owed work: it meets admission again under its
  issuer (ADR-0008 D9). Denied, the footprint's owed moves are taken back to
  the last solved sketch, Messages names the rule, and the request is
  refused. The whole owed batch goes back, another issuer's moves in it
  included. A move the sketch's constraints refuse is taken back and
  refused too.
- On a footprint an extension holds (#3076) it is refused and moves
  nothing.
- An edit list refuses it: its solve cannot be waited on inside a list.

These footprint editor actions stay in the window, each for its reason:

- Rectangular Pattern… arms the sketch's pattern tool, which takes its
  objects and its count from clicks on the canvas.
- Edit Sketch is `footprint_mode_sketch`, a switch of the editor's mode.
- Grid Properties… sets how the editor's grid is drawn and snapped, which a
  run with no window has no use for; the pad commands take exact mm.

A footprint file opens without a window: `open_document path=<x>.snxfpt`
answers `{"id", "path", "kind": "footprint"}`, and the pad commands then name
it by that path or id.

### Library dialogs

The actions of the library dialogs (mockup rows 132-138, #3013). Each
command fills the dialog a person would see and presses its button, so it
has the dialog's behaviour, refusals included. A dialog the person has open
is never taken over: the command is refused until it is closed.

```text
set_library_document_options library=<id or .snxlib> [sheet_color=black|white|dark_gray|light_gray|cream] [grid=true|false] [grid_spacing=<mm>] [unit=mm|mil|inch|um]
apply_library_updates document=<sheet> [designators=<list>|all] [use_library=<designator>:<field>,...]
copy_stock_to_library name=<stock primitive> kind=symbol|footprint path=<.snxlib>
recover_library path=<.snxlib> action=locate|remove|skip|reinit|read_only [located=<.snxlib>]
new_library document=<project> path=<.snxlib> [git=true|false] [lfs=true|false]
```

- `set_library_document_options` is Document Options' Apply (row 132). A
  setting left out keeps its value. The settings live in memory for the
  session, as the dialog's do; it needs the `read` capability. The answer
  is the library's settings after it. While a branch switch or a library
  rename or delete runs, it is refused in that operation's words and nothing
  is applied (#3250).
- `apply_library_updates` is Library Updates' Update Selected Components
  (row 135) for the updates waiting for the sheet. `designators` ticks the
  parts named (a part ticks the parts that share its embedded symbol, as
  the checkbox does); left out, the dialog's own ticks stand: patch and
  minor bumps ticked, major ones not. `use_library` answers a conflict with
  the library's value; the field is `footprint`, `manufacturer` or `mpn`.
  The answer lists the parts `updating` and those `kept`. The library
  symbols are read off the UI thread; each updated symbol is one undo step
  of the sheet when they land, before the next command of a headless run.
  It needs `edit`.
- `copy_stock_to_library` is Copy to Library's "Copy to <library>" (row
  134). The stock primitive is named as the stock library lists it; `path`
  is an open, writable library. The copy is written off the UI thread and
  opens in its editor, as from the dialog. The command is answered once the
  copy is written, the answer then also carrying `copy` (the copy's file),
  `reused` (`true` when the library already held a current copy, which is
  opened and nothing written) and `older_copy` (`null`, or the `path`,
  `version` and `stock_version` of a copy older than the stock footprint:
  a new copy is made beside it, the old one is left as it is and library
  rows that use it still point at it, #4249), or refused with why the copy
  failed. It needs `save`.
- `recover_library` answers the recovery open for the library (row 138):
  Library Missing's Locate… (`locate`, with `located`), Remove from project
  (`remove`) and Skip for now (`skip`); Git Repository Missing's Re-init
  (`reinit`) and Skip for now (`read_only`, the library opened read only).
  A Library Missing recovery the person skipped is raised again first, as
  the status bar chip raises it. `reinit` is answered once `git init` and
  the first commit land, or refused with why they failed; it is refused up
  front for a read-only library or one still being written. `read_only` is
  answered once the library is mounted, or refused with why it did not
  open; a library already open is answered at once, and one whose open is
  still preparing is refused (run it again once that has finished).
  `locate` is answered once the picked library is open and the entries
  repointed, or refused with why it did not open (#4064). `remove` and `skip` are
  answered when done. It needs `save`, as Re-init writes the library's Git
  history.
- `new_library` is the New Library dialog's Create Library (row 133). The
  library is registered with the project and written when the project is
  saved; the answer is `{"project", "library", "library_id", "name", "git",
  "lfs", "pending": true}`. It needs `edit`.

These library dialog actions are not commands here, each for its reason:

- Broken Binding's Re-bind… (row 138) picks a symbol or footprint file in
  the primitive picker, a window.
- Broken Binding's Remove row deletes a library row: a library row write,
  #2944's `library_remove_row`.

## Start screen projects

The Start screen project row menu's actions (mockup row 3, #2696). `path`
is a recent or pinned project as the lists spell it; any other path is
refused.

```text
show_project_in_folder path=<.snxprj>
copy_project_path path=<.snxprj>
remove_recent_project path=<.snxprj>
locate_project path=<.snxprj> [located=<.snxprj>]
```

- `show_project_in_folder` answers `{"path", "folder", "shown"}`; in a
  window the file manager shows the file, a headless run launches nothing.
- `copy_project_path` puts the path on the clipboard and answers
  `{"path", "copied"}`.
- `remove_recent_project` takes the project off the recent list (a pin
  stays) and answers `{"path", "removed"}`. The project must be on the
  recent list. It needs `save`: the list is saved in the preferences.
- `locate_project` points the project, in place, at the `.snxprj` it moved
  to, in the pinned and recent lists, as a renamed project's entries
  follow it. The file is checked off the UI thread, so the command answers
  `{"path", "located", "started"}` and the lists change before the next
  command of a headless run; a file that is not a project on disk changes
  nothing and is said in Messages. Without `located` a window asks for the
  file; a headless run is refused. It needs `save`.

## Curve drawings

`draw_ellipse center=x,y radius_x=.. radius_y=..`,
`draw_elliptical_arc center=x,y radius_x=.. radius_y=.. start_angle=..
end_angle=..` and `draw_round_rectangle start=x,y end=x,y
[corner_radius=..]` (#1267) place one drawing, one undo step, as the clicks
of the same tool do. The centre and corners are points, refused off the grid
as for any placement; the radii and the corner radius are lengths in mm above
zero. Angles are degrees within ±360, measured counter-clockwise from the
+X direction in sheet coordinates, and the arc runs counter-clockwise from
the start angle to the end angle. A left-out corner radius is 1.27 mm; any
radius is held to half the short side. Width and fill are the project's shape
defaults. A shape with no visible size, or an arc whose two angles are the
same, is `refused`. The run answers with the drawing's `id` and its `kind`
(`ellipse`, `elliptical_arc` or `round_rect`):

```json
{"id": "0192f3a4-...", "kind": "ellipse"}
```

## Edits of the click tools

What the wiring and drawing tools of a sheet do with clicks (#4418). Each
command is one undo step on the sheet `document` names, an id or a path. The
operand is required: a call without it is refused, and the sheet in view is
never used in its place. An edit of an `apply_edits` list that names none takes
the list's.

```text
split_wire document=.. id=<wire> at=x,y
add_bus_entry document=.. at=x,y [size=w,h]
add_sheet_drawing document=.. kind=arc start=x,y middle=x,y end=x,y [width=mm] [fill=..]
add_sheet_drawing document=.. kind=circle center=x,y radius=mm [width=mm] [fill=..]
add_sheet_drawing document=.. kind=polygon points=x,y;x,y;.. [width=mm] [fill=..]
add_sheet_drawing document=.. kind=bezier start=x,y control_1=x,y control_2=x,y end=x,y [width=mm]
add_harness_wire document=.. start=x,y end=x,y [corner=..]
add_harness_connector document=.. start=x,y end=x,y [harness_type=..]
add_harness_entry document=.. connector=<id> [name=..] [at=x,y]
add_sheet_table document=.. at=x,y
```

Points are refused off the grid of that sheet, as for a placement (see "Naming
the sheet of a placement").

- `split_wire` cuts the wire in two at a point between its ends. The first half
  keeps the id, the answer names the second.
- `add_bus_entry` puts the entry's bus end on the nearest bus within one grid
  step of `at`; with no bus there it stays at `at`. The answer does not say
  which of the two happened. A turned or mirrored entry has a negative width or
  height in `size`.
- `add_sheet_drawing` takes only the operands of its `kind`. `polygon` is the
  Polyline tool's: at least two points, closed only if the last is the first.
  Width and fill are the project's shape defaults when left out.
- `add_harness_wire` bends like a bus, one harness wire per segment. A
  left-out `corner` is `90`, the horizontal leg first, whatever draw mode the
  window is in.
- `add_harness_connector` takes the corner of the body and then its width: an
  `end` left of `start` points the tip left, and the y of `end` is not used.
  Without `harness_type` it is the project's first definition, else `HARNESS`.
  A type the project does not define gives a connector without entries.
- `add_harness_entry` goes to the slot nearest `at`, else after the last entry.
  Without `name` it is the next entry of the definition the connector lacks,
  else `ENTRY_n`.
- `add_sheet_table` places an empty table of three columns by three rows. No
  command fills its cells yet, so it is refused on the agent channel and in an
  `apply_edits` list. The other commands run on both.

A pin reference is taken by the points of `split_wire`, `add_sheet_table` and
`add_sheet_drawing`, `points` excepted, and `refused` by the others. The run
answers with the sheet, the kind and the ids of what was added; a harness
connector's ids are its own and then its entries', and `name` is its type (for
an entry, the entry's name):

```json
{"document": "/p/main.snxsch", "kind": "wire", "ids": ["0192f3a4-..."]}
```

## Symbol shapes

The symbol editor's curve tools (#2838) draw on the open symbol `document`
names, a `.snxsym` id or path:

```text
symbol_draw_elliptical_arc document=.. center=x,y radius_x=.. radius_y=.. start_angle=.. end_angle=..
symbol_draw_bezier document=.. start=x,y control_1=x,y control_2=x,y end=x,y
symbol_draw_round_rectangle document=.. start=x,y end=x,y [corner_radius=..]
symbol_draw_pie document=.. center=x,y radius=.. start_angle=.. end_angle=..
```

Points are in the symbol's own mm, as the editor's status bar reads them,
taken as given; a pin reference is `refused`. Angles are degrees within
±360, counter-clockwise from the start angle to the end angle, stored in
`[0, 360)`. A left-out corner radius is the tool's 1.27 mm; any radius is
held to half the short side. Each shape is one undo step of the symbol's
editor, with the tool's stroke and no fill, on the part and body the editor
shows. A shape with no visible size, an arc or pie whose angles are the same,
or a Bezier whose four points are one is `refused`. A symbol that is not open
in an editor is `refused`: open it first with `open_document`. So is one that
was repaired as it opened, until the person saves it. The run answers with
the graphic:

```json
{"document": "/lib/R.snxsym", "index": 3, "kind": "pie", "part": 1,
 "body_style": 1, "stroke_width": 0.15, "shape": {"...": "..."}}
```

These commands are on the agent channel; `apply_edits` does not carry them,
since a symbol keeps its own editor's undo stack.

## Symbol pins

`edit_symbol_pins` is the Pin table tab's bulk edit, Delete selected and
Paste rows (mockup row 122b, #2817) on an open symbol file. Open the file
first (`open_document path=<.snxsym>`); write it with `save_document`. A file
that was repaired as it opened is `refused`, a dry run too, until the person
saves it.

```text
edit_symbol_pins document=<.snxsym> [symbol=<name>] pins=<json> [dry_run=true]
edit_symbol_pins document=<.snxsym> [symbol=<name>] paste=<rows> [fields=..] [mode=..] [dry_run=true]
```

- `pins` is a JSON object of pin number to the fields to set:
  `{"1": {"name": "OUTA", "electrical": "output"}, "4": null}`. `null`
  removes the pin. The fields are `number`, `name`, `electrical` (the type
  ids `query_pins` answers with, such as `input`, `power_input`, `passive`),
  `part` (0 to 255), `length` (mm, by the Properties field's rule),
  `orientation` (`left`, `right`, `up`, `down`), `hidden` and
  `description`. A row finds its pin by the number it has before the edit,
  so two pins can swap numbers in one call.
- `paste` is read as the Paste rows box reads it: a row per line, cells
  split on a tab or a run of two or more spaces, datasheet type words (`I`,
  `O`, `I/O`, `P`) and dashes read as there. An operand cannot carry a line
  break or a tab, so write `\n` and `\t`; `\\` is a backslash. `fields` is
  the column map, comma separated, from `number`, `name`, `electrical`,
  `part`, `length`, `description` and `ignore`; columns past it are read as
  number, name, type and description. `mode` is `update_by_number` (the
  default), `append` or `replace_all`. New pins go on part 1's normal body,
  whatever part the editor shows.
- Give `pins` or `paste`, not both. A file of more than one symbol needs
  `symbol`. A row naming a number no pin has, or one two pins share, a
  field or value that cannot be read, or a length a pin cannot have refuses
  the whole command and nothing is written. A pasted length a pin cannot
  have keeps the pin's length, as in the tab, and is counted. A pasted
  length with a comma (`2,54`) is not read (#2182, "Decimal numbers"): the
  pin keeps its length, a new pin gets the default 2.54 mm, and the answer
  counts them in `lengths_comma` with the reason in `lengths_comma_reason`
  (`null` when there are none); the tab says the same once in Messages.
  In the tab's bulk edit, a length with a comma refuses the whole Apply
  (no pin changes, the typed fields stay) while a length a pin cannot have
  only skips the length: the comma is a typing slip the person fixes in
  place, and applying the other fields without it would leave the pins
  half edited.
- The edit is one undo step on the symbol file (`undo document=<.snxsym>`
  takes it back); the same values again change nothing and make no step.
  The answer is `{"document", "symbol", "changed", "dry_run", "updated",
  "added", "removed", "replaced", "lengths_refused", "lengths_comma",
  "lengths_comma_reason", "duplicate_numbers", "pins"}`, each pin with the
  fields above. With `dry_run=true` the answer
  is what the edit would leave, and the symbol is not changed.
- In a window without operands it says what it needs and does nothing; a
  person uses the Pin table tab.

## Placement extras

The operand forms of three placement extras (#1667). Each is one undo step
and ends in the commit its key and its click end in.

```text
autoplace_fields id=<part uuid> document=..
place_design_block path=<sheet .snxsch> at=x,y [document=..]
import_graphics path=<drawing .dxf> at=x,y [document=..]
```

- `autoplace_fields` puts the reference and value of the part `id` where the
  autoplacer puts them, also when the user had moved them, and answers
  `{"id", "moved"}`. It names its `document`, since an agent has no
  selection; a locked part is refused with the lock's reason.
- `place_design_block` places the parts, wires, buses, labels, junctions,
  no-connects, text notes and drawings of the sheet file `path` (with the
  bodies its parts use), and answers `{"placed", "skipped_sheet_symbols"}`.
  Sheet symbols in that file are left out: each names a child file relative
  to its own sheet. Designators are numbered as a paste numbers them.
- `import_graphics` places the LINE, CIRCLE, ARC, LWPOLYLINE and POLYLINE
  entities of the ASCII DXF file `path` as sheet drawings in the project's
  shape line width, scaled from the file's `$INSUNITS` to mm (no units: mm;
  a stated value that is not a number, or is empty, or a code it does not
  read, microinches included, is refused in the words the board DXF import
  uses), Y turned down. It answers `{"placed", "skipped"}`;
  `skipped` counts the entities it does not read (text, blocks, hatches, splines). A polyline's
  bulges are read as straight segments. A circle, arc or polyline whose
  plane faces down Z (extrusion `0,0,-1`) is mirrored back in X. A file over
  64 MiB is refused before it is read.

`at` is where the grid-snapped centre of the content lands, as the cursor
holds it; a point off the grid is refused as for any placement. The file is
read off the UI thread before the edit runs. Without operands, in a window,
`place_design_block` and `import_graphics` open a file dialog and put the
content on the cursor; `autoplace_fields` acts on the selected parts.

## Images

```text
place_graphic path=<PNG, JPEG, GIF or SVG file> at=x,y [width=<mm>] [document=..]
```

`place_graphic` (#1116) places an image as a project asset: the sheet stores
the file's project-relative path and its content hash, never the picture. A
file from outside the project gets a name under `assets/images/` and is
copied there when the sheet is saved (`copied_on_save` in the answer); a file
inside the project is placed where it is. `at` is the image's centre, refused
off the grid; `width` is in mm and the height follows the aspect ratio;
without it the image fills the sheet's free area. It answers
`{"placed", "id", "file", "hash", "format", "width_px", "height_px", "size",
"copied_on_save"}`. A file over 32 MiB or 64 Mpx, one that is not an image,
and an SVG that refers to anything outside itself are refused with the
reason. Without operands, in a window, it opens the Place Image dialog and
puts the chosen image on the cursor. Rules in
[SCHEMATIC_IMAGES.md](SCHEMATIC_IMAGES.md).

```text
set_image id=<image> field=<field> value=<value> [document=..]
relink_image path=<image file> (file=<project file> | id=<image>) [document=..]
show_image_in_folder id=<image> [document=..]
list_image_assets document=<sheet>
```

`set_image` sets one field of a placed image (`width`, `height`, `scale`,
`keep_aspect`, `opacity`, `border`, `border_width`, `border_color`,
`placement`, `bounds`), as its
Properties ▸ Image row does, one undo step; it answers with the image.
`relink_image` points every image naming `file`, on every sheet of the
project, at the new file (Relink…), or the one image `id` (Replace…), one
undo step; it answers `{"relinked", "sheets", "file", "hash", …}`.
`show_image_in_folder` answers the file's `path` and `folder`; a headless
run launches nothing. `list_image_assets` is a query: it scans the project's
`assets/images/` and every file its images and its placed parts' pictures
name off the UI thread and answers each file's facts, use count and whether
it is missing. A picture of a placed part (#4367) counts one use per part
that draws it, and its sheet is in `sheets`. Without
operands, `set_image`, `relink_image` and `show_image_in_folder` say which
Properties row runs them.

## Timing lanes and nets

```text
bind_timing_lane document=<sheet> id=<diagram> lane=<index> [net=<net>]
query_timing_diagrams document=<sheet>
```

`bind_timing_lane` (#3522) binds lane `lane` of the timing diagram `id`
(its index from 0, spacers counted) to `net`, a net or a bus member such as
`D3`, as a pick in Properties ▸ Lanes and nets does, one undo step. The
binding records the lane's name now, so binding a stale lane again (or
Keep for <new name>) makes it current. Without `net`, or with an empty one,
the binding is removed and the lane links by name again. A lane the
diagram does not have, a source that does not read, a locked diagram, and
a `net` no sheet of the design names ("NOPE is not a net of this design;
nothing was bound", #3575) are refused with the reason. The app reads the
open sheets only, so that last refusal comes only while every sheet of the
project is open; with one closed, a `net` no open sheet names is bound. It
answers `{"changed", "bindings": [{"lane", "lane_name", "net"}]}`.

`query_timing_diagrams` is a query: `closed_project_sheets`, how many
sheets of the project are not open, and per diagram of the open sheet its
`id`, `name` (the name, else the head text, else "Timing diagram N"),
`kind` (`signal` or `register`, none when the source does not read),
`position`, `rotation`, `scale_percent`, `size_mm`, `locked`, `error`,
`warnings`, its `bindings`, and each named lane `{index, name, net, how,
candidates, stale_as, not_checked}`. `how` is `bound`, `exact`,
`case_folded`, `ambiguous` (then `candidates` lists the nets that match
ignoring case and `net` is null) or `none` (a lane bound to a net the design
no longer has is `none` too, its `net` null and the net still in
`bindings`); `stale_as` is the name a binding was made under when the lane
has been renamed since. While a sheet of the project is closed, a lane bound
to a net no open sheet names stays `bound` and `not_checked` says why ("Not
checked: 1 project sheet is closed"); otherwise it is null. The rule is in
[architecture/snxsch-timing-diagram.md](architecture/snxsch-timing-diagram.md),
"Lanes and nets". Without operands `bind_timing_lane` says which Properties
section runs it.

## Timing diagrams

```text
place_timing_diagram at=x,y [template=<id> | source=<WaveJSON>] [scale=<percent>] [name=..] [document=..]
set_timing_diagram id=<diagram> [source=<WaveJSON> | template=<id>] [scale=<percent>] [rotation=0|90|180|270] [name=..] [document=..]
```

`place_timing_diagram` (#3522) places a timing diagram with its top-left
corner on `at`, refused off the grid as any placement. Without `template` or
`source` it holds the timing skeleton (one lane `clk`); `template` is an id
of the crate's 18 templates (`spi_transaction`, `uart_byte`, …; a wrong id
is refused with the list). `scale` is 10 to 1000 percent. One undo step.
`set_timing_diagram` sets what Properties ▸ Timing Diagram sets, as one undo
step; a locked diagram or a read-only sheet refuses it with the reason. Both
store the size the source draws at, so the selection box matches the
drawing, and both answer `{"id", "changed", "name", "position", "rotation",
"scale", "size", "lanes"}`, with `"error"` (line, column and message) when
the source does not read: such a source is placed or set all the same, as
the text is the caller's. Without operands, in a window,
`place_timing_diagram` puts the skeleton on the cursor; `set_timing_diagram`
says which Properties row runs it. Rules in
[architecture/snxsch-timing-diagram.md](architecture/snxsch-timing-diagram.md).

## Dimensions

The operand form of the sheet's two dimension tools (#2836). It is one undo
step and ends in the commit the tool's third click ends in.

```text
place_linear_dimension start=x,y end=x,y at=x,y [direction=..] [units=..]
    [precision=..] [arrows=..] [text=..] [document=..]
place_aligned_dimension (the same operands)
```

- `start` and `end` are the two measured points and `at` a point the
  dimension line runs through, the tool's three clicks. Each is refused off
  the grid, as for any placement; a pin reference is the pin's tip.
- `direction` is `horizontal`, `vertical` or `aligned`. Left out, a linear
  dimension is horizontal or vertical by the axis its points are further apart
  along (horizontal on a tie), and an aligned one measures the straight
  distance.
- `units` is `mm`, `mil` or `in`, `precision` the decimals written, 0 to 3,
  and `arrows` is `filled_inside`, `filled_outside` or `open`: the words the
  sheet file stores. `text` is written instead of the measured value; left
  out or blank, the measured value is written.
- What is left out takes the tool form's defaults (mm, two decimals, filled
  arrows inside), never what the person typed in the armed tool's form.
- Points that measure nothing in the dimension's direction, a precision above
  3 and an unknown word are refused with the reason.

The answer is `{"id", "kind": "dimension", "label", "measured_mm",
"dimension"}`: `label` is the text on the sheet and `dimension` the dimension
as stored. Without operands, in a window, each command arms its tool.

### Smart Paste {#smart-paste}

The Smart Paste dialog's choices as operands (#2665, mockup row 155): the
copy made with `copy` pasted once at an offset or as an array, placed at once
as one undo step.

```text
smart_paste [at=x,y] [delta=dx,dy] [copies=n] [designators=next_free|keep_if_free]
            [nets=keep|rewrite] [net_pattern=..] [net_start=n] [document=..]
```

- `at` is where the dialog's click lands; left out, the copy's own place, so
  copy 1 sits `delta` from the original. A pin reference is refused.
- `delta` is the offset of copy 1 and the step between copies, `<x>,<y>` in
  mm; left out, the copy's width on the grid plus one grid step, as the
  dialog opens.
- `copies` makes the paste an array of that many copies (1 to 64); copy `k`
  sits `k` steps from `at`.
- `designators`, `nets`, `net_pattern` and `net_start` are the dialog's
  Designators and Net names choices, with its defaults (`next_free`,
  `rewrite`, `${Net}_${n}`, `2`). Power nets are never rewritten: a net label,
  Port or power label keeps its name when a power port or power label of the
  copy or of the target sheet has it (#4046). A sheet entry of that name joins
  no port by name, so it is rewritten.

The project's closed sheets are read off the UI thread first, for their
designators and net names. As in the dialog, a rewritten net name the project
already uses, or a project sheet that cannot be read while a net is
rewritten, refuses the paste and names it; nothing is placed. The answer is
`{"document", "at", "copies", "delta", "items", "designators", "nets"}`:
each copied designator with what each copy is called (`{"from", "to"}`),
and each copied net with its names after the paste (`"after"`: a list,
`"joins"` when kept, `"power"` for a power net). A name on both a kept label
and a rewritten sheet entry has two rows. Without operands a
headless `smart_paste` keeps its offset paste beside the sheet's content
(Edit ▸ Paste Special in [MENU_BAR.md](MENU_BAR.md)). An edit list does not
carry `smart_paste`: the copy it pastes is the person's.

## Snippets and templates

A snippet is a saved circuit fragment, a template the frame or settings a
new sheet or project starts from (#1283). Where each is kept and what it
carries: `docs/SNIPPETS_AND_TEMPLATES.md`.

```text
save_snippet name=.. [scope=project|library] [ids=..] [document=..] [overwrite=true]
place_snippet name=.. [scope=project|library] at=x,y [document=..]
list_snippets
list_templates [kind=sheet|project]
new_schematic_sheet [name=..] [profile=..] [template=.. [scope=..]]
new_project_with_profile name=.. location=.. [..] [template=..]
```

- `save_snippet` writes the items `ids` names on `document` (the selection
  on the sheet in view when left out) as the snippet `name` of `scope`
  (`project` when left out) and leaves the sheet as it is. It answers, when
  the write lands, `{"name", "scope", "file", "items", "document"}`. A name
  already taken is refused unless `overwrite=true`.
- `place_snippet` places the snippet as `place_design_block` places a file,
  one undo step, and answers `{"name", "scope", "file", "placed",
  "skipped_sheet_symbols"}`.
- `list_snippets` answers `{"snippets": [{"name", "scope", "file"}],
  "unreadable": [..], "folders": {"project", "library"}}`; `list_templates`
  answers the same shape with `"templates"`, each entry also carrying
  `"kind"` (`sheet` or `project`). A folder that is not there lists nothing;
  one that cannot be read is named in `unreadable`. `folders` is `null` for
  a scope with no folder (no project open, no user config folder).
- `new_schematic_sheet name=..` refuses a name with the extension of another
  kind of document (`power.snxpcb`), and names the kind.
- `new_schematic_sheet template=..` gives the new sheet the frame and the
  circuit of the sheet template of `scope`, its parts numbered on from the
  project's designators; `new_project_with_profile template=..` starts the
  project from the library's project template, with its settings, sheets
  and board (#3456). A template name that
  fails the name rules is refused; a template that cannot be read makes
  nothing (the write fails and Messages says why).

Without operands, in a window, `place_snippet` opens a file dialog on the
snippets folder and puts the picked snippet on the cursor; `save_snippet`
saves the selection to the project, named after its parts' designators.

## Why a file was not read {#unread-reasons}

A command that could not read a file of the project names the file and gives
one of these words, the same from `signex-cli` and for a command client. They
are in the `reason` of an entry of `unread_sheets` and `unread_boards`, and in
brackets after the path in a refusal. A word keeps its meaning; a later version
may add one, so take a word you do not know as "not read".

| Word | Meaning |
|---|---|
| `missing` | nothing is there |
| `outside_project` | a sheet symbol's file leaves its sheet's folder |
| `refused` | outside the project folder, not a regular file, or larger than 64 MiB (67108864 bytes). A refusal or a warning says which after the word, as in "refused: outside the project folder"; over the limit, the size and the limit follow, as `size` and `limit` in an entry |
| `too_large` | larger than a read takes |
| `not_a_file` | a folder or a device is in its place |
| `read_failed` | the system could not read it |
| `newer_format` | written by a newer Signex |
| `not_a_sheet` | its text is not a sheet this version reads, or its name does not end in `.snxsch` |
| `not_a_board` | its text is not a board this version reads, or its name does not end in `.snxpcb` |
| `symbol_bodies_missing` | a sheet whose symbols are neither in the open project nor in the project file the sheet names |
| `folder_not_bound` | the project folder is not bound, so the file was not read. A query and an edit of a variant's parts say it in the refusal, with the cause after the word when it is known, as in "folder_not_bound: the folder is not there"; a copy of a variant and an edit of every channel say it of each such sheet |

An entry is `{"path", "reason"}`. One over the size limit also has `size` and
`limit`, in bytes. One with `symbol_bodies_missing` has `bodies_file`, an entry
of the same shape, when the project file the sheet names for its symbols is
there and was not read.

The checks (`check_erc` and the others) and `query_bom` word this in their
`warnings` instead.

The edits of a variant's parts (`project_set_variant_fit`,
`project_set_variant_alternate`, `project_set_variant_override` and
`project_duplicate_variant`) use the same words. A refusal that only says to
open one file first, because the project folder is not bound, has
`folder_not_bound` after the folder, and the queries say it the same way. What the system or the reader itself
said about the file is not in their refusal: it is a warning on this machine,
in Messages and in the log (standard error). A headless run has no
Messages panel, so its result line lists that warning in `messages`, apart from
`reason`; the reply to a command client on the socket does not carry it.

## Queries that need every sheet {#every-sheet}

A result that leaves a part out without saying so is wrong, so these queries
are refused when a sheet of the project was not read (#2326):
`compare_variants`, `query_power_tree`, `query_rail_budget` and `variant_bom`.

- The refusal names every such sheet with its reason word
  ([Why a file was not read](#unread-reasons)); over the size limit, the size
  and the limit follow in bytes. For a sheet whose symbols were not found, the
  project file it names for them follows with its own reason when it is there
  and was not read. A page the project declares counts also when no sheet
  symbol places it.
- The rules are the same for a person, a headless run and a command client.
- In a project that declares no root sheet, `compare_variants` and
  `variant_bom` start at its first page, whichever sheet is open. They name
  the sheet they started at in `start_page` and say in `root_declared` whether
  the project declares it as its root. `query_power_tree` and
  `query_rail_budget` are refused in such a project.
- `variant_bom` reads the sheets that are not open itself, by the same rules,
  also in a project folder that is not bound.
- For the others, a sheet that is not open is read through the bound project
  folder, as for `list_diff_pairs`: the query waits while the folder is being
  bound or moved and is refused when it could not be bound. When every sheet
  is open nothing is read, and the query answers in a project that is not
  bound too.

## Answers of one state {#one-state}

A query over a whole project reads the open documents as they are in memory
and the closed ones from disk. A branch switch changes the files at once and
the open documents when they are read again, so in between the two are of
different branches. These queries never answer from both (#4445):
`board_status`, `bom_lines`, `check_board_against_schematic`, `check_erc`,
`check_requirements`, `compare_variants`, `list_annotations`,
`list_image_assets`, `notebook_attachments`, `notebook_measurements`,
`notebook_timeline`, `query_bom`, `query_cross_references`,
`query_footprint_assignments`, `query_power_tree`, `query_rail_budget` and
`variant_bom`.

- While a branch switch over the project folder has not finished, or an open
  document of the project is being reloaded, the query waits.
- When a document was opened, reloaded, saved, moved or closed, or a branch
  switch landed, while it was reading, it reads again. A check run that is
  dropped this way gets no run number. An edit does not start it again.
- All waits and new starts of one query take at most 30 seconds together.
  After that it is refused with "The project is still being read again".
- When files changed in a branch switch and the project stayed open as it was,
  the query is refused: close the project and open it again.
- When an open sheet was not read again after the switch (its file is gone, or
  it was edited meanwhile), the refusal names it, until it is reloaded, saved
  or closed. The queries that read the board too (`board_status`, `bom_lines`,
  `check_board_against_schematic`, `check_requirements`, `query_bom`,
  `query_rail_budget`, `variant_bom`) say the same of an open board.
  `list_annotations` reads files only and is not refused for either reason.

With no switch and no reload under way a query answers without a wait. Unsaved
edits, and a file another program changed, do not refuse it: the open document
counts as it is.

Known limits:

- `find_items` and `project_checklist_link_choices` are not among these
  queries. Between the reloads of two open sheets they can list items of both
  branches.
- Every opened, reloaded, saved or closed document counts, also one of another
  project. So a query that already had to read again once, and whose next read
  takes longer than 30 seconds, is refused when any document is opened or
  saved during that read.

The commands that write files made from the project follow the same rule:
`export_schematic_pdf`, `export_sheet_png`, `fabrication_outputs`,
`export_board_pdf`, `export_assembly_svg`, `export_board_glb`,
`export_notebook_pdf`, `export_notebook_timeline`, `notebook_timing_svg` with
`path`, `generate_design_notebook` and `run_output_job`. So does
`board_assembly_drawing`, which writes no file.

- They wait for a branch switch or a reload, at most 30 seconds in all. One
  that is refused begins with "Nothing was written" and names the document.
- When a switch started, or a document of the project was read again, after the
  command read the project and before its first file, it starts again within
  the same 30 seconds or is refused. `run_output_job` checks the whole package
  this way, so its files are never of two branches.
- `overwrite=true`, or `update=true` of `generate_design_notebook`, does not
  hold for the file of another branch. When a branch switch changed files after
  the command was sent, it writes to a free name and leaves a file that is
  there; look at that file and send the command again. After a reload with no
  switch it replaces the file as asked. The time a request of an agent waits
  for the person's Allow counts too, also for `export_board_report`.
- A document that is only opened, edited, saved or closed meanwhile does not
  start them again.
- `run_output_job` that waited or starts again reads its job file again. It is
  refused when the file is gone or no longer has the profile named.
- The board drawings (`export_board_pdf`, `export_assembly_svg`,
  `board_assembly_drawing`, `fabrication_outputs` with an assembly document)
  mark parts not fitted as the sheets say. When neither an open sheet nor the
  variant settings of the project decide it for a footprint, the closed sheets
  are read at that moment, and the command is refused when one cannot be read.
  A footprint without a part of the schematic, such as a mounting hole, is one
  of those. An assembly drawing asks this for the side it draws only.
- `export_board_report` and `export_board_step` read the open board and nothing
  else, so they do not wait: they write the board as it is in memory.

The commands that change the board or the schematic by the other one follow it
too: `update_pcb_from_schematic`, `apply_board_schematic_differences` and
`back_annotate_schematics`, their dry runs included.

- One that is refused changes nothing, on the board or on any sheet; it begins
  with "Nothing was changed" and names the document.
- `update_pcb_from_schematic` and `back_annotate_schematics` wait as above. They
  check once more before the first change, and start again within the same 30
  seconds or are refused.
- `apply_board_schematic_differences` carries ids chosen from an earlier check,
  and the same id can stand for another value on the other branch. So it does
  not wait and does not start again: it is refused while a switch or a reload
  runs, and when one came between its read and its change. Check again and
  choose from the new answer.
- A switch or a reload that ended before the Apply was sent does not refuse it.
  `expect_revision` compares the board only: a change of the sheets alone is
  not noticed by it (#4478). After a switch or a reload, check again first.
- `update_pcb_from_schematic` without `document` stays with the project that
  was active when it was sent, also when it waits.
- `apply_board_schematic_differences` whose read lands while the files are being
  switched is refused because a branch switch was running, and is not run
  later. Check again once the switch has ended.
- A switch in any open repository counts, also one of another project.

`annotate_schematic_quietly` and `force_annotate_all_schematics` wait and start
again like `update_pcb_from_schematic`, for the project they number. Without
`document` a run that waits stays with the sheet that was in view when it was
sent.

An edit that joins the sheets of its project (the name check of a wire or a
label, the designators for `place_component`, the entries of
`sync_sheet_pins`) waits the same way when it names no item by its id. One that
names an item by its id, and an `apply_edits` list with such an edit, is
refused while a switch or a reload runs or when one came while it read: read
the sheet again and choose from the new answer. `preview_edits` waits or is
refused in the same way. An edit that names a point (`start=10,20`) or a pin
(`R1.2`), and a list with one, waits too, but is refused when the branch
changed before it ran: read the document again and take the place from there.
The time it waits for the person's Allow counts too, for every command that
names a place, also as text (`points`, `corners`, `through`, `pins`, `pin`) or as
the value of a coordinate `field` (`x`, `y`, `start_x`, `bounds`, ...);
`docs/AGENT_EDITS.md` lists what does not count as a place. It counts for an
edit that names an item by its id too. An edit with no place, no id and no other
earlier choice then runs. After a reload with no branch switch an edit at a
place runs; `if_revision` on a socket request, or `expect_revision` of a list,
then refuses it when the sheet changed.
Known limit: a `git checkout` made outside Signex counts as a reload, not as a
branch switch, so an edit at a point then runs.
`docs/AGENT_EDITS.md`, "Edits that read the disk", has the details.

`project_set_variant_fit`, `project_set_variant_alternate` and
`project_set_variant_override` name a part by a designator read before, so they
are refused while a switch or a reload runs, and also when the branch changed
while they waited for the person's Allow, as is
`apply_board_schematic_differences`. `project_duplicate_variant` waits.

`create_rooms_from_sheets` waits and starts again like
`update_pcb_from_schematic`, for the project of the board. With `rooms`, whose
names were read before, it is refused as the variant commands above are: check
the sheets again and choose from the new answer. `generate_block_diagram` and
`regenerate_block_diagram` wait and start again like the commands that write
files, before the diagram is written; so does a `regenerate_block_diagram` that
only lists its changes. A `generate_block_diagram overwrite=true` that waited is
refused when a branch switch changed files after it was sent and its file
exists: look at the file and send the command again.

`place_design_block` and `place_snippet` count the designators on every sheet
of the project when the paste preference is Keep unless taken or Next free.
They name a point, so they wait and are refused like an edit that names one.
With Keep or Reset they need only the sheet they place on: they do not wait, and
are refused while that sheet is read again or is of the branch before a switch.
`new_schematic_sheet template=..` gives its parts the next free designators, so
it waits and starts again like `update_pcb_from_schematic`; without a template
it does not wait.

`save_document_as` of a sheet to a file beside it in its project points the
sheets that place it at the new file. So it waits, and one that is refused
wrote no file. With `overwrite=true` it is also refused when a branch switch
changed files while it waited and the target exists, because that may be another
file than the one you agreed to replace: look at it and send the command again.
A Save As into another folder, or of a sheet of no project, does not wait.

A switch that ended before one of these commands was sent is not noticed
(#4478).

## Checks on demand

```text
check_erc document=<sheet> [baseline=<run>]
```

`check_erc` (#2199, decision
https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157) runs
ERC when an agent asks for it, not after every edit. It checks the project of
the named sheet (a loose sheet on its own, with the sheets its sheet symbols
place) the way Run ERC does: the same rules, the project's stored rule set or
else (in a headless run) the built-in defaults or the profile the run names
with `--rules`,
the pin matrix, the project's `erc.dsl`, its waivers and
the project-wide passes. Open sheets are checked as they are in memory, unsaved
edits included; closed ones are read from disk off the UI thread, and the
answer comes when the run lands. It is read-only: the check itself writes
nothing to the ERC panel, the ERC results or Messages, and `run_erc` (F8, the
panel) is unchanged. Two lines that are not the check's can still appear in
Messages: over the agent socket, the `Agent request (pid N): ... -> answered`
line every request gets ([AGENT_SOCKET.md](AGENT_SOCKET.md), "Security",
Visibility), and the repair of a duplicated document id that every query runs
first (`reconcile_document_ids`).
Unlike Run ERC it does not check loose tabs outside the project. It is a query
(no edit journal line) and is on the agent channel; a palette or key call is
refused, as for every query.

```bash
signex-cli run demo.snxprj check_erc --arg document=main.snxsch
```

The answer (`data` of the `answered` line) is a check report, the shape every
on-demand check shares (`signex_types::check`; `check_drc` below uses it
too):

```json
{"check": "erc", "run": 2,
 "findings": [{"rule": "builtin::unused_pin", "severity": "warning",
   "message": "...", "evidence": {"rule_name": "Unused pin", "space": "sheet",
   "at": [63.5, 50.8], "pin": "1", "waiver_key": {"rule_id": "...",
   "objects": ["..."], "fingerprint": "..."}},
   "items": ["<uuid>"], "sheet": "/abs/main.snxsch", "key": "<32 hex>"}],
 "waived": [{"finding": {...}, "waiver": {"kind": "finding", "rule_id": "...",
   "objects": ["..."], "fingerprint": "...", "reason": "...", "author": "...",
   "date": "...", "message": "..."}}],
 "lapsed": [{"kind": "finding", "rule_id": "...", "objects": ["..."], "...": "..."}],
 "warnings": ["ERC: sheet /abs/x.snxsch could not be read (<error>)",
   "ERC: sheet /abs/../y.snxsch is not read: /abs/../y.snxsch is outside the project folder (or a link out of it); a headless run does not read it"],
 "incomplete": true,
 "rule_set": {"source": "project", "profile": "...", "sha256": "<64 hex>",
   "rule_source": "project"},
 "baseline": {"run": 1, "new": ["<key>"], "gone": null, "unobserved": ["<key>"],
   "coverage": {"status": "incomplete", "novelty": "certain",
     "resolution": "uncertain", "reasons": [
       {"pass": "current", "code": "unclassified",
        "message": "ERC: sheet /abs/x.snxsch could not be read (<error>)"},
       {"pass": "current", "code": "unclassified",
        "message": "ERC: sheet /abs/../y.snxsch is not read: <reason>"}]}}}
```

- `rule`, `severity` (`error`, `warning`, `info`), `message`, `items` (the
  uuids of the objects the finding is about) and `sheet` (the path of the
  sheet it is filed under) are what every check has. ERC's own facts are in
  `evidence`: the rule's name, `space` (`sheet`, `child_sheet`, `net` or
  `unplaced`), `at` (the point in that sheet's own coordinates, mm, when it
  has one), `child_sheet`, `net` (`name` and `pins` as `R1.1`), `pin`, and the
  `waiver_key` a waiver of this finding would record.
- `key` names the same finding in every run. It is a hash of the sheet path,
  the rule id and the objects of the finding's waiver identity (its objects,
  pin, tag or net, `docs/ERC_RULES.md`, "Waivers"), so moving or editing the
  object keeps it; a finding that names no object is keyed by its message.
  Keys are unique within `findings` and within `waived` (not across the
  two): a repeat gets `#2`, `#3`, in report order.
- Order: by sheet path, then errors, warnings and info, then rule, message,
  key and evidence. The same project gives the same `findings`, `waived`
  and `lapsed`, byte for byte (`run` and `baseline` differ from run to run).
- `waived`: the findings a per-finding waiver (`"kind": "finding"`) or a net
  waiver (`"kind": "net"`, with `rule_id` and `net`) hides, each with that
  waiver; they are not in `findings`. `lapsed`: the per-finding waivers whose
  finding changed since it was waived, so the finding is in `findings` again,
  or in `waived` when a net waiver hides it.
- `warnings`: what Run ERC would say as a warning or error in Messages, in
  its words, said nowhere else: an unreadable sheet, an `erc.dsl` that does
  not compile, a broken hierarchy, a child sheet reference that leaves its
  folder (each once), a stored rule set this build cannot read (the warning
  names the rules used instead, in the words Run ERC uses too: the profile
  the run names with `--rules`, the window's `User Default`, or the built-in
  defaults) and a rule entry it does not recognise. Run ERC's
  info lines (the totals, "no saved rule set") are not repeated; `rule_set`
  says which rules ran. Run ERC's rule-profile drift check ("Cannot check
  this project's rule profile for changes: ...") is not part of `check_erc`.
- `incomplete` (every check, #3887): `true` when the run skipped a part of
  the design (a sheet it did not read, a rules file it did not load), which
  is when `warnings` has an entry other than a DRC caution; `false` for a run
  that covered it all. A DRC caution (a rule that lowers a clearance or asks
  below the fab floor, #3919; a footprint that still has a stock land drawn
  mirrored before 0.0.2, #4244) is listed in `warnings` but does not make the
  run incomplete. A script reads this instead of parsing `warnings`.
  Validate counts each entry of `warnings` as an error of its check, except
  a caution, which it counts as a warning.
- `rule_set` (a field every check may fill, its content the check's own):
  for ERC, `source` (`project`: the project's stored rule set; `machine`:
  this machine's ERC rules, used when the project has none or one this build
  cannot read), `profile` (the profile it was saved from, or `null`),
  `sha256` (the rule set's hash, as the ERC report prints it), `rule_source`,
  `rule_profile` when a named profile ran, and `rule_source_note` when the
  built-in defaults ran (why), unsaved edits ran, or a named profile was not
  used.
- `rule_source` (#3600, ERC and DRC): `project` (the project's stored rule
  set), `user_default` (the person's `User Default` profile), `named_profile`
  (another profile of theirs), `edited_unsaved` (over the agent channel: the
  window's rules as edited this session, with no `User Default` file holding
  them yet, #3640) or `built_in_defaults`. `source` stays `machine` for every
  rule set that is not the project's.
- Without `--rules` a headless run checks a project that stores no rules
  with the built-in defaults, and `rule_source_note` says no profile was
  named. It reads no profile of the person's, so the same command gives the
  same result on every machine (#3625, decided by Hakan 2026-12-06 after
  ADR-0006 N11; this reverts #3600, which read `User Default` by default).
  Over the agent channel the check runs in the person's Signex and uses the
  window's own rules (its `User Default`), as Run ERC does.
- With `--rules` the run's checks use the profile it names (see "Rule
  profiles" below): `rule_source` is `user_default` or `named_profile`,
  `rule_profile` and `profile` name it, and `sha256` is the hash of its rules
  (its `drc` section for DRC). The project's stored rules come first: such a
  project is checked with them, `rule_source` is `project`, and
  `rule_source_note` says the named profile was not used.
- For a sheet of a project, in a headless run or for an agent, the check
  reads from disk only what a query may read (`docs/AGENT_SOCKET.md`,
  "Security"): a page, the root, a child sheet or `erc.dsl` outside the
  project folder (or a link out of it), not a regular file (a FIFO) or over
  the size cap is not read, and a warning names it. Open sheets are read
  from memory. A loose sheet (in no project) is held to its own folder the
  same way, and a loose board's `check_drc` too (#3886). Run ERC is not
  limited this way.
- `run`: this run's number. The app keeps the last 8 runs in memory
  (`KEPT_CHECK_RUNS`), each with its finding keys and what it did not cover.
  The count of runs is bounded; the number and size of each run's coverage
  reasons is not. With `baseline=<run>` the answer also has `baseline`:
  `new` lists the keys of this run that run did not have, `gone` the keys only
  it had. A baseline that is not kept (never made, or older than the last 8)
  or that checked another project is refused with the reason, and the refused
  run is not numbered or kept. The runs are kept by the process: a headless
  `run` keeps them for its own command lines, a running Signex for every
  agent request until it quits. A run a design notebook made
  (`generate_design_notebook`) is kept the same way and can be named as a
  baseline.
- A comparison with an incomplete run (#4158) says only what both runs
  observed. `new` is established only when the earlier run was complete,
  and `gone` only when this run is. A side that is not established is
  `null`, even when it would be empty, and the keys it would list are under
  `unconfirmed` (in this run, not in an incomplete earlier run: it may have
  missed them) or `unobserved` (in the earlier run, not in this incomplete
  one: it may not have looked). `baseline.coverage` is then present:
  `status` `incomplete`, `novelty` (`new`) and `resolution` (`gone`), each
  `certain` or `uncertain`, and `reasons`, each `{"pass", "code",
  "message"}` with `pass` `baseline` (the earlier run) or `current` (this
  one), the earlier run's first. `code` is the note's catalog id where the
  check types it (DRC, as in `drc_coverage`), else `unclassified`; a
  caution is no reason. Read `baseline.coverage`, never `warnings`. The
  findings, `warnings` and `incomplete` of this run are unchanged. When
  both runs are complete, `baseline` is `{"run", "new", "gone"}` exactly as
  before, with no `coverage`. `check_drc` and `check_requirements` compare
  the same way.

  | earlier | this run | `new` | `gone` |
  |---|---|---|---|
  | complete | complete | list | list |
  | incomplete | complete | `null`, `unconfirmed` | list |
  | complete | incomplete | list | `null`, `unobserved` |
  | incomplete | incomplete | `null`, `unconfirmed` | `null`, `unobserved` |

  These checks always run in full. Only the check of a route, via or
  dragging `set_footprint_position` answer starts from an earlier one
  (#4139), and only from one that was complete
  (`signex_types::check::KeptBaseline::is_reuse_eligible`).

Known limits:

- Findings that share a key (one rule firing twice on the same identity
  objects) are numbered `#2`, `#3` by message, then by evidence (which holds
  the position), so a new repeat whose message sorts first takes the bare key
  and the old finding shows as `new`, and moving one of several repeats can
  swap their numbers. This is rare.
- A baseline's scope is the project file. In a project with no
  `schematic_root` the netlist root is the named sheet, so two runs made with
  different `document=` sheets can differ in root-dependent findings, which
  then show as `new` and `gone`. Compare runs made with the same `document=`.
- A file can change between the check that allows it and its read (a link
  put in its place). The headless queries have the same gap; using it needs
  write access to the project folder.

### Rule profiles

```text
signex-cli run <project> --rules user_default|<profile name>
```

A run names the rule profile its checks use with `--rules` (#3625, decided
by Hakan 2026-12-07, ADR-0006 N11: a run is seeded only with what its flags
give). The profile is one of the person's rule-profile library
(`rule-profiles/*.snxrules` in their config root, the ones Preferences ▸
Rule Profiles shows) or the shipped one: `user_default` (or `User Default`)
for their `User Default` profile, else a profile's name, compared as
written. It is a name, never a file path. The run reads it once, read-only,
before it boots, and every `check_erc` and `check_drc` of a project that
stores no rules uses it (see `rule_source` above). Naming the shipped
profile (`Signex Default`) runs the built-in rules, reported as
`named_profile`.

```bash
signex-cli run demo.snxprj --rules user_default check_erc --arg document=main.snxsch
```

- A name no profile has, a path, the shipped profile's name in another case
  (`list_library` leaves such a file out) or a profile file that cannot be
  read refuses the whole run before any command: no result line, a non-zero
  exit, and the reason on stderr, which lists the names there are
  (`user_default` and each profile's name in quotes). It never falls back
  to other rules.
- `--rules` is refused when the run works through a running Signex
  (`--attach`, or a Signex that has the project open), as `--trust-origin`
  is: the window checks with its own rules.
- The CLI never writes, renames or deletes a profile; creating one from the
  CLI is #3629, and listing the profiles waits for it too.

### `toggle_live_erc`

```text
toggle_live_erc [enabled=true|false]
```

Live ERC (#1288) re-checks the nets an edit changes in a window
([ERC_RULES.md](ERC_RULES.md), "Live ERC"); a headless run never runs it and
checks with `check_erc`. `toggle_live_erc` turns the preference (`live_erc`
in `prefs.json`, off by default since #3493) on or off: `enabled` sets it, and without it
the command flips it, as its palette row does. Its group is `read`, but it
writes the person's own config, so a run with no window needs `save` for it
as for any write (`--save`, or `--mode auto-edit --allow save`; #3686,
"Capabilities" below), and an attached run never runs it;
a headless run writes the preference under its own config root, never the
user's (see "No code execution, no network" below). The agent channel
refuses it: a person's preference is theirs. The answer is the preference after the call
and whether the call changed it:

```bash
signex-cli run demo.snxprj toggle_live_erc --arg enabled=false
```

```json
{"enabled": false, "changed": true}
```

### `run_drc`

```text
run_drc [document=<board>]
```

`run_drc` is Run DRC (Tools ▸ Design Rule Check). With `document` (#4123)
it runs on that open board, in view or not, and keeps the result as that
board's last DRC run, which the DRC panel, the status bar, `board_status`
and `layout_plan_status` read; the board in view does not change. Without
`document` it runs on the board in view, as the menu row does. A board that
is not open is refused as the other board commands refuse it ("<board> is
referenced by a project but not open; open it first"), and so is a board
whose Run DRC is already in flight (a `check_drc` in flight is superseded,
not waited for). It answers `ran` when the run starts, with
no findings: `check_drc` answers with them, and records its run the same
way. On the command channel `document` is required.

### `check_drc`

```text
check_drc document=<board> [baseline=<run>] [libraries=<files>]
```

`libraries` (#3032) lists the `.snxlib` files the parts' 3D models are read
from when a rule measures a body, separated as a `PATH` list is on the host
(`;` on Windows, `:` elsewhere). Left out, the app's open libraries are read,
as Run DRC reads them; given, only those files are, so the answer does not
depend on what the session has open. A model that cannot be read (a file
that does not open, a footprint it does not hold) is a note of the run and
that part's stored height is used. `fix_drc_violation`, `fix_drc` and
`query_part_heights` take the same operand.

`check_drc` (#2199, decisions
https://github.com/alplabai/signex/issues/2199#issuecomment-6817821301 and
https://github.com/alplabai/signex/issues/2199#issuecomment-6818011610) runs
DRC on the one `.snxpcb` named, with Run DRC's checks and its choice of rule
layers (the project's `rules.drc` when the project stores a rule set, else
this machine's layer: in a headless run the built-in defaults or the `drc`
section of the profile the run names with `--rules`, in a window its User
Default; the
rule text compiled for the run). The
project is the board's own: the one that lists it as its `pcb_file`. A board
in no open project is checked with its own setup rules and this machine's
layer, and `warnings` says so. Run DRC takes the same project, whichever
project is active (#2332). A closed board is read
off the UI thread, within the same headless read limits as `check_erc`, and
the answer comes when the run lands; a board open in the app is checked as it
is in memory (in the app's own process, in a headless run and over the agent
channel, #2331). A board that cannot be read is refused with the reason. It
writes nothing to Messages. A check of an open board is also the board's
last DRC run (#4093), as a Run DRC is: the DRC panel, the status bar,
`board_status` and `layout_plan_status` read it, and a waiver can be set
after it. It changes no document, adds no undo step and leaves the dirty
flag alone. A board keeps one last run, so a check replaces the run before
it, of that board or of another; of a check and a Run DRC, the one begun
last is kept, whichever lands last. A Run DRC of the board asked while its
check runs is not refused: it begins a newer run, and the check's run is
dropped when it lands (the check is still answered). A closed board's check
keeps no run. It is
a query on the agent channel, like `check_erc`; a board no open project
names is refused there, as a loose sheet is.

```bash
signex-cli run demo.snxprj check_drc --arg document=demo.snxpcb
```

The answer is a check report (above), `"check": "drc"`:

```json
{"check": "drc", "run": 1,
 "findings": [{"rule": "builtin::clearance", "severity": "error",
   "message": "clearance 0.15 mm, needs 0.2 mm, GND / VCC",
   "evidence": {"nets": ["GND", "VCC"], "layers": ["TopCopper"],
     "at": [0.0, -0.2], "measured_nm": 150000, "required_nm": 200000,
     "waiver_key": "<32 hex>", "rule_source": "board_setup"},
   "items": ["<track uuid>", "<track uuid>"], "sheet": "/abs/demo.snxpcb",
   "key": "<32 hex>"}],
 "waived": [], "lapsed": [],
 "warnings": ["DRC: No clearance rule set on this board; checked with 0.2 mm. Set it in Board Setup."],
 "incomplete": true,
 "rule_set": {"source": "project", "profile": "...", "sha256": "<64 hex>",
   "clearance_nm": 200000, "from_default": true}}
```

- `rule`: `builtin::<kind>` (`short`, `clearance`, `unconnected`, `keepout`,
  `track_width`, `via_diameter`, `via_drill`), or `user::<name>` for a
  finding of a written rule. `severity` is the rule's resolved severity:
  built-in defaults, then the profile layer, then the project layer, and a
  written rule's own `then` severity. A rule switched `off` reports nothing.
- `sheet` is the board file's path: for DRC it is the document the finding
  is filed under, not a schematic sheet. `items` are the uuids of the
  tracks, vias and footprints involved, a pad as `<footprint uuid>/<pad uuid>`
  (a pad's own uuid repeats across placements of one footprint).
- `evidence`: `nets` (two names; the same net twice for an unconnected link
  or a keepout, `net <n>` for a net with no name), `layers` (copper layer
  names), `at` (mm, in the edit frame: see "Board coordinates"; the place
  `set_footprint_position` and the route commands take), `measured_nm` and
  `required_nm` (as
  Run DRC's panel shows them), `waiver_key` (`signex_drc::waiver_key`, the
  id `waive_drc_violation` and the DRC panel name the finding by), `keepout`
  (the keepout's uuid) and `rule_source` (`written`, `net_class`,
  `board_setup` or `default`; for a clearance or a written limit). A length
  finding (`builtin::matched_length`, `builtin::matched_length_skew`,
  `builtin::matched_length_unrouted`, #4365) adds `length_group` (the
  group's name) and, for one member's finding, `member` (the net name).
- `key`: a hash of the board path, the rule id (and, for a written rule,
  the kind of limit broken), the items and the keepout, so moving an item
  keeps it; a length finding's key adds its group and member. The board
  path is the document entry's own: the tab's path when the board is open,
  the project folder joined with `pcb_file` when it is closed; another
  spelling of `document=` resolves to the same entry. A finding that names
  no item (an unconnected link with no pad at either end) is keyed by its
  message, as ERC keys one. An unconnected link with one pad
  that joins two islands can give two findings on the same items; those are
  told apart by report order (`#2`).
- `warnings`: a board in no open project (checked with its own setup rules
  and this machine's DRC rules, no net classes), then what Run DRC says about
  its rules in Messages, in its words: unrecognised severity entries, the
  rule text's notes, rule text or rules not applied, a clearance taken from
  the default; then one line per keepout and per item the run could not
  check (#2300). A remark (a rule scoped to a net the board lacks, or to a
  net class with no net on this board) is info and not here (#3919); a
  rule for a net class that does not exist is. A note that a rule lowers a clearance or
  asks below the fab floor is here, and Validate counts it as a warning,
  not an error.
- `rule_set`: `source` (`project` or `machine`), `profile` (as for ERC),
  `sha256` (the hash of the `drc` section the run used), `clearance_nm`,
  `from_default` (no clearance set in Board Setup), and `rule_source`,
  `rule_profile` and `rule_source_note` (as for ERC; the profile layer is
  the `drc` section of the profile `--rules` names, else the built-in one).
- `waived` and `lapsed` come from the board's own waivers, the ones the DRC
  panel and Run DRC read (`[board_options] drc_waivers` in the `.snxpcb`,
  #2307). A waived finding is in `waived` with its waiver, not in
  `findings`. A waiver whose objects changed since it was waived (moved,
  resized, on another layer or net) has lapsed: the finding is back in
  `findings` and the waiver is in `lapsed`. A waiver object is
  `{"kind": "finding", "rule_id", "key", "fingerprint", "reason"}`; `key` is
  the finding's `evidence.waiver_key`. A finding of a rule switched `off` is
  not listed and its waiver is in neither list. To waive a finding, run
  `waive_drc_violation document=<board> id=<evidence.waiver_key>
  text=<note> [author=<name>]` after a `check_drc` or a Run DRC of the
  open board: pass the finding's `evidence.waiver_key`, not its `key`. It
  is refused when the board, its project's net classes or the rules the
  check applies (the project's stored DRC rules, else this machine's rule
  profile) changed since that run: an edit of the rules makes every DRC
  result of the boards it applies to stale, and a new waiver waits for a
  new run (#4259; `docs/architecture/pcb-drc.md`, "Waivers").
- The baseline is scoped to the board file: a run of another board, or an
  ERC run, is refused as a baseline. A comparison with an incomplete run
  (a pour whose fill failed, say) is qualified as for `check_erc` above
  (#4158): `baseline.coverage.reasons` carry the DRC note's catalog id
  (`drc-note-pour-not-filled`), the codes `drc_coverage` uses.

Known limits:

- The minimum track width and via sizes of Board Setup are not enforced;
  only a written rule sets them (`docs/architecture/pcb-drc.md`).
- The DRC panel does not show severities yet; the report does.
- The key uses the document entry's path, which is the tab's path while the
  board is open and the project folder joined with `pcb_file` while it is
  closed. A `pcb_file` spelled differently from the tab path (case,
  `sub/../`) can change the keys between an open and a closed check, and a
  baseline made in the other state is then refused.

### Fixing DRC findings

```text
fix_drc_violation document=<board> violation=<evidence.waiver_key> [dry_run=true] [libraries=<files>]
fix_drc document=<board> [rule=<kind>] [dry_run=true] [libraries=<files>]
```

`fix_drc_violation` fixes one finding of the named board, by the
`evidence.waiver_key` `check_drc` answers for it; `fix_drc` fixes every
finding of one rule kind, or of every kind when `rule` is left out (or
`all`). The kinds with a fix are `clearance`, `track_width`,
`annular_ring`, `hole_to_hole`, `silk_to_pad` and `mask_sliver`, written
bare or as `builtin::<kind>` (the rule key `check_drc` prints); any other
`rule` is refused with that list. A short has no automatic fix:
`rule=short` (or `builtin::short`) is refused saying to remove the offending
copper with `delete_selection document=<board> ids=<track or via ids>`.
What each fix changes: `docs/DRC_RULES.md`, "Fixing findings" (#2940).

The board must be open (`open_document` first in a headless run). The
check reads the rules of the project the target was named through (else
the board's own project) and the parts' 3D bodies, as `check_drc` does
(#4332). The fixes are worked out off the UI thread on a copy of
the board and the answer comes when they land; a board edited meanwhile
refuses the run with nothing changed (run it again). A fix never
waives a finding and never changes a locked item; one it cannot make, or
whose change would make a new finding, is left with the reason. Every fix
of one run is one undo step on the board, labelled "Fix DRC Violations";
nothing is written to disk until the board is saved. With
`dry_run=true` (or `--dry-run`) the answer is the same and the board is not
changed. Both need the `edit` capability. A key no open finding has is
refused; run `check_drc` for the current keys (a fixed finding's key is
gone, not moved).

```bash
signex-cli run demo.snxprj --save <<'EOF'
{"id": "open_document", "args": {"path": "demo.snxpcb"}}
{"id": "fix_drc", "args": {"document": "demo.snxpcb", "rule": "clearance"}}
{"id": "save_document", "args": {"document": "demo.snxpcb"}}
EOF
```

The answer:

```json
{"board": "/abs/demo.snxpcb", "dry_run": false, "changed": true,
 "fixed": [{"id": "<32 hex>", "rule": "builtin::clearance",
   "kind": "builtin::clearance",
   "message": "clearance 0.1 mm, needs 0.15 mm",
   "items": ["<track uuid>", "<track uuid>"], "at_mm": [5.0, 0.175],
   "changed": ["<track uuid>"], "cleared_by": null}],
 "left": [{"id": "<32 hex>", "rule": "builtin::clearance",
   "kind": "builtin::clearance", "message": "...", "items": ["..."],
   "at_mm": [1.0, 2.0], "reason": "locked",
   "why": "the fix would change track <uuid>, locked"}],
 "remaining": {"count": 1, "complete": true, "waived": 0,
   "findings": [{"id": "...", "rule": "...", "kind": "...",
   "message": "...", "items": ["..."], "at_mm": [1.0, 2.0]}]},
 "warnings": []}
```

- `changed`: whether the board changed (an undo step was made); `false`
  for a dry run and for a run that fixed nothing.
- `fixed`: each finding fixed (for a dry run, each it would fix), in report
  order. `id` is its waiver key, `rule` its rule id (`user::<name>` for a
  written rule), `kind` the built-in kind, `items` what the finding names
  (a pad as `<footprint uuid>/<pad uuid>`), `at_mm` where it is (in the
  edit frame, see "Board coordinates"), `changed` the items the fix
  changed. A finding an earlier fix of the same run cleared has an empty
  `changed` and that fix's key in `cleared_by`.
- `left`: each finding left as it is, with `reason` (`no_fix`, `waived`,
  `locked`, `cannot_change`, `new_violation`, `not_cleared` or
  `refused`) and `why` in words. `fix_drc` with no `rule` lists the
  findings of the kinds with no fix here too, as `no_fix`.
- `remaining`: a check of the board after the fixes (for a dry run, of the
  board the fixes would leave): the open findings in the same shape, their
  `count`, and how many are `waived`. A rule switched `off` is not listed.
  `complete` is `false` and `count` is `null`, never a 0 the check could
  not vouch for (#2986, #3044), exactly when `check_drc` would call that
  check incomplete (#4313): the board is in no open project; the project
  stores no rules and the machine's rule profile could not be read, so the
  built-in defaults ran; the rule text was not applied (a syntax error), a
  written rule was not applied, or the rules ask what the check does not
  (a rule set limit this version does not know, a rule's warning that
  something is not checked); a clearance was taken from the default; a
  part's 3D model could not be read (that part was judged on its stored
  height); or a keepout, item or drawing, the board edge, a pour's fill or
  a pad's shape could not be checked. Both commands read the same leading
  warnings (`pcb_drc_check::drc_leading_warnings`) and the same run notes
  (`signex_drc::findings::run_is_complete`). A caution (a clearance over
  10 mm, a disabled rule's warning, a mirrored stock land) leaves the
  check complete, and so does a headless run without `--rules`: `check_drc`
  names where its rules came from in `rule_set.rule_source_note` only.
- `warnings`: every reason the check behind the fixes is incomplete, and
  its cautions, in `check_drc`'s words and order: the leading warnings
  (no open project, an unreadable rule profile), then the run's
  notes (`run_notes_by_level`), then each 3D model it could not read.
  A remark (a rule scoped to a net the board lacks, or to a net class with
  no net on this board) is not here; Run DRC says it as info (#3919).

Known limits:

- A clearance fix moves a track or via; it does not reroute a track that
  cannot move. A part's own silkscreen and a pad's mask opening are the
  footprint's and are left.
- The fixes are worked out off the UI thread, one check per fix tried, so
  a large board with many findings answers later; the window stays live.

## Requirement checks

```text
check_requirements document=<project, or one of its sheets or its board> [id=<requirement>] [baseline=<run>]
```

With `id=` the run checks that one requirement alone (#3066): the report's
findings, `passed` and `verdicts` name only it, `rule_set` adds `only` (the
id), and the run's baseline must be a run of the same id. An id no entry
has, or one more than one entry has, is refused before anything runs.

A project keeps a list of requirements, its own targets (#2339). Each one is
a deterministic check that passes or fails with evidence, and
`check_requirements` runs the whole list on demand and answers with a check
report in the shape `check_erc` and `check_drc` use (above). It is a Community
feature, read-only like the other checks: it writes nothing to a panel, the
ERC or DRC results or Messages, and it is a query on the agent channel and in
`signex-cli`. The list is edited in the Project tab's Requirements section
or with the `project_*_requirement` commands ([PROJECT_TAB.md](PROJECT_TAB.md)).

```bash
signex-cli run demo.snxprj check_requirements --arg document=demo.snxprj
```

The list is the top-level `requirements` key of the `.snxprj`, beside
`rules`, not inside it: it is not part of the rule set's hash, a rule profile
or Update from profile. Each entry is an object with an `id` (unique in the
list), a `kind`, an optional `severity` (`error`, the default, `warning` or
`info`; the severity of the findings it raises), an optional `enabled`
(`true`, the default; a requirement with `false` is kept, not checked, never
in `passed`, and named in the report's `warnings`), an optional `waiver`
and the kind's fields. A
project save writes every entry back as it was read: defaults left out stay
left out and `100` stays `100` (keys come out sorted, as in the rest of the
file).

A `waiver` is an object with a `reason` (#3066), set with
`project_set_requirement field=waiver value=<reason>` (other keys of a
hand-written waiver are kept). An empty reason removes it in the editing
model, but a command's `value` cannot be blank, so removing a waiver is a
hand edit of the file for now. When the requirement
fails, its measured shortfalls go to the report's `waived`, each with the
waiver (`kind` `requirement`, `rule_id`, `reason` and the stored keys), and
its verdict stays `fail` with the waiver; it is never in `passed`. What could
not be evaluated is never waived and stays a finding. A waiver with a blank
reason waives nothing and is named in `warnings`. A project with a waiver
writes `snxprj/1.2` ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)).

| `kind` | Fields | Passes when |
|---|---|---|
| `erc_clean` | `allow_warnings` (default `false`) | the project's ERC run (as `check_erc` runs it from the root sheet) has no error finding, and no warning finding unless allowed |
| `drc_clean` | `allow_warnings` (default `false`) | the DRC run of the project's board (as `check_drc` runs it) has no error finding, and no warning finding unless allowed |
| `board_size` | `max_width_mm`, `max_height_mm` | the bounding box of the board outline is at most that wide and high |
| `parts_state` | `states` (default `["released"]`; of `draft`, `in_review`, `released`, `deprecated`, `obsolete`), `variant` (optional: `Base` or one of the project's variants; left out, the active variant), `fitted_only` (default `true`, written only when `false`) | every part of that variant's BOM was placed from a library row, of an open library, in one of the states; with `fitted_only` only the parts the variant fits are checked |
| `net_class` | `nets` (a `*`/`?` pattern), `class`, `min_trace_width_mm`, `min_clearance_mm` (all but `nets` optional, at least one given) | every board net matching `nets` is in `class`, and the class of each sets at least the given track width and clearance |
| `bom_cost` | `quantity`, `currency`, `max_unit_cost` | the BOM costs at most `max_unit_cost` per board in `currency` when `quantity` boards are built |
| `rail_budget` | `net` (a name or a `*`/`?` pattern), `voltage`, `tolerance_percent`, `max_current_a`, `margin_percent` (all but `net` optional) | every rail matching `net` has a voltage, one source and its loads, its voltage matches, and the summed load is within the source's supply less `margin_percent` (and at most `max_current_a`); see [Rail budgets](#rail-budgets) |
| `layer_count` | `min_layers`, `max_layers` (at least one given) | the board has at least `min_layers` and at most `max_layers` copper layers |

```json
"requirements": [
  {"id": "erc", "kind": "erc_clean"},
  {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
  {"id": "usb", "kind": "net_class", "nets": "USB_*", "class": "USB",
   "min_trace_width_mm": 0.2, "severity": "warning"},
  {"id": "cost", "kind": "bom_cost", "quantity": 100, "currency": "USD",
   "max_unit_cost": 12.5}
]
```

The report:

- `check` is `requirements`; the run is numbered and kept like the other
  checks, and `baseline=` compares with an earlier run of the same project
  (any document of the project names it). A run of another check is refused
  as a baseline. A comparison with an incomplete run (a requirement note, an
  ERC or DRC run it made that skipped a part) is qualified as for
  `check_erc` (#4158).
- A finding's `rule` is `req::<id>`, its `severity` the requirement's.
  `evidence` holds the `kind` and what was measured: the board's
  `width_mm`/`height_mm` and the limits; a part's `designator`, `library_row`
  and `state`, with `count`, how many parts its BOM line holds, and `parts`,
  how many parts were checked in all; a net's `net` and `class`, or a
  class's set and minimum values; the cost's `unit_cost`, `total_cost`, `quantity` and `currency`;
  for `erc_clean`/`drc_clean` one finding with the counts (`errors`,
  `warnings`, `info`, `waived`, `run_warnings`) and the run's `rule_set`, not
  a copy of every ERC or DRC finding; for `rail_budget` the `rail` (its
  `query_rail_budget` entry without `problems`: `net`, `voltage`,
  `tolerance_percent`, `source`, `sources`, `loads`, `total_a`, `supply_a`,
  `headroom_a`), with `total_a`, `limit_a`, `supply_a`, `margin_percent` and
  `max_current_a` on an overload and the rail's and the wanted `voltage` and
  `tolerance_percent` on a voltage that does not match; when the board was not
  read and a part is on the rail, the `rail` also has `incomplete` and
  `uncertain`, its `headroom_a` is `null`, and one finding gives the `board`
  and the `reason` word ([Why a file was not read](#unread-reasons)); for
  `layer_count` the
  board's `count` of copper layers, `min_layers` and `max_layers`.
- `sheet` is the board file for `board_size`, `net_class`, `layer_count` and
  `drc_clean`, the project file otherwise.
- `key` is a hash of the project file, the rule and what the finding is
  about (a part's designator, a net, a class and its value), so it holds
  while the measured values change.
- `passed` lists the requirements met (`req::<id>`), in list order. It is an
  addition to the shared shape: ERC and DRC leave it out. An id used by more
  than one entry, readable or not, is never in `passed`: the first entry is
  checked, every later one is a finding.
- `warnings`: what the ERC and DRC runs could not do (prefixed `ERC:` and
  `DRC:`), the sheets the BOM could not read, and `The project lists no
  requirements` for an empty list.
- `rule_set`: `source` (`project`), `requirements` (how many) and `sha256`
  (the hash of the list as stored, keys sorted), so two runs over different
  lists can be told apart.
- `verdicts` (#3066): one per entry checked, in list order: `rule`, `index`
  (from 0), `id` and `kind` when the entry has them, `status` (`pass`,
  `fail` or `not_checked`), `reason` for an entry not checked for itself
  (turned off, unreadable, no id, an id an earlier entry has), `waiver` for
  a waived failure, and `evidence`, one `{message, sheet, evidence}` per
  finding of the entry, waived or not. `fail` is a measured shortfall; a
  requirement with only what could not be evaluated (the list below) is
  `not_checked`, and one with both is `fail`. A repeated id is never in
  `passed`, but its first entry's verdict still says how it came out.

A requirement that cannot be evaluated is a finding, never a pass: an entry
this build cannot read (an unknown kind, a missing or mistyped field, a field
it does not know; it is kept in the file as written), an id used twice, a
limit that is no positive length, no board or an unreadable one, a pattern no
board net matches, a class the project does not have, an ERC or DRC run that
did not finish, a part with no library row or one in no open library, a
BOM line with no cached price in the currency, a pattern no rail matches, a
rail with no voltage, no source, more than one source, no load or a rail
parameter that is no current, a rail with a part on it while the project's
board was not read, rails the project file holds in a form this build cannot
read, and a `layer_count` whose `min_layers` is above its `max_layers`. A
finding of this kind cannot be waived.

When the board of the project was not read, `reason` in the `evidence` of
`board_size`, `net_class`, `layer_count`, `drc_clean` and `rail_budget` is its
reason word ([Why a file was not read](#unread-reasons)), and the message has
the word and its cause, as in "refused: outside the project folder". What the
parser said is in the log on this machine only (standard error); the window
shows it to a person in the message. In the other findings of this kind, such
as an ERC run that did not finish or a BOM that could not be built, `reason` is
a sentence for a person.

How each kind is measured:

- `board_size` takes the outline's axis-aligned bounding box; a rotated board
  is not turned to fit.
- `parts_state` checks the parts the BOM buys (fitted, in the BOM and on the
  board, the variant applied), each placement of a child sheet once. Its
  `variant` names the BOM (Base, or a variant compared without ASCII case;
  left out, the project's active variant), and a variant rename follows into
  it. With `fitted_only` off it also checks the parts that variant does not
  fit (DNP, not fitted, out of the BOM or off the board). A `variant` the
  project no longer has is not checked: the finding says so. A part's
  `evidence` also carries `variant` and `fitted_only` (#2686).
  The states come from the libraries open in the app.
- `net_class` reads the nets of the project's board; a class's `0` (unset)
  value fails a minimum.
- `bom_cost` prices the BOM as the BOM export groups it, from the prices the
  open libraries cached; it never fetches a price. Each line buys its fitted
  quantity times `quantity`, at least the distributor's minimum order, at
  that quantity's price break (the BOM export's own pricing); the line costs
  are rounded to cents and the total is divided by `quantity`. A price in another currency is not
  converted; the cost is then not known and the requirement fails.
- `rail_budget` reads the project's rails and the parts the BOM buys, as
  [Rail budgets](#rail-budgets) says.
- `layer_count` counts the copper layers of the board's layer list, the count
  the layer tabs and the layer stack show (two when the list names none).

Known limits:

- A project lists one board (`pcb_file`), so `drc_clean`, `board_size`,
  `net_class` and `layer_count` check that board.
- Over the agent channel `document=` names one of the project's sheets or its
  board: the project file itself is refused at the agent gate, as for every
  command, because it is not a document of a project.
- The ERC and DRC runs a requirement uses are not numbered or kept; run
  `check_erc` or `check_drc` for their findings.

## BOM lines

```text
bom_lines document=<sheet> [template=<template text>] [variant=<name>]
          [grouping=grouped|ungrouped|flat]
```

`bom_lines` (#1988) answers with the bill of materials of the named sheet's
project, rolled up as File ▸ Export ▸ Export BOM… rolls it up: the open
sheets as they are in memory, the library's current part names, the cached
prices, the parts the open board leaves out of the BOM. `template` is the text
of a BOM template (`snxbomt/1`, [BOM_COLUMNS.md](BOM_COLUMNS.md)); without one
the columns are the export dialog's defaults. A text operand holds no control
characters, so each line break of the template is written as the two
characters `\n`; the answer's `template` is written the same way and can be
passed back as it is. `variant` is one of the
project's variants or `Base`; without one, the project's active variant.
`grouping` defaults to `grouped`. It is a query: it changes nothing, writes no
file, writes nothing to Messages and is on the agent channel.

```bash
signex-cli run demo.snxprj bom_lines --arg document=main.snxsch \
  --arg template="$(awk '{printf "%s\\n", $0}' power.snxbomt)"
```

```json
{"document": "/abs/main.snxsch", "variant": "Base", "grouping": "grouped",
 "columns": [{"header": "Designator", "kind": "standard", "key": "designator"},
   {"header": "MPN", "kind": "field", "field": "MPN"},
   {"header": "Power", "kind": "computed", "expression": "= VCC^2 / Value"}],
 "lines": [{"line": 1, "references": ["R1", "R2"], "qty": 2, "fitted_qty": 2,
   "cells": ["R1, R2", "RC0603-10K", "2.5mW"],
   "computed": {"Power": {"state": "value", "text": "2.5mW"}}}],
 "issues": [{"line": 3, "references": ["C1"], "column": "Power",
   "error": "unknown parameter 'VCC'"}],
 "warnings": [],
 "template": "format = \"snxbomt/1\"\\n\\n[[columns]]\\ncolumn = \"designator\"\\n..."}
```

- `cells` are the texts an exported CSV holds, one per column. A computed
  cell's `computed` entry is `{"state": "value", "text": ...}`,
  `{"state": "differs"}` (a grouped line whose parts give different results;
  its cell reads `(members differ)`) or `{"state": "error", "error": ...}`
  with `member`, the part it failed for, on a line of several parts (its
  cell is empty).
- `issues` lists every failed computed cell, by line in export order, then
  column; the export dialog writes the same lines to Messages.
- `warnings` are what the export would report about the project's hierarchy.
- `template` is the template of the columns used, as Signex writes it: saved
  to a file and passed back, it gives the same columns and the same text.
- A template that has no or a newer token, a standard key Signex does not
  know, a computed column without a name or whose expression does not start
  with `=` or does not parse, an unknown grouping and a variant the project
  does not define are refused with the reason.

## Design notebook generation

`generate_design_notebook` (#2945, mockup row 201) builds the project's
design report: requirements and how each was met, the architecture, key
decisions, a BOM summary, the ERC, DRC and requirement results, simulation
results, outputs produced, open items and the change log. The report is its
own notebook file, `notebook/generated/design-report.snxnbk`; the
hand-written `notebook/design.snxnbk` is only read.

```text
generate_design_notebook document=<project, or one of its documents>
    [sections=<list>|all] [variant=<name>] [template=design-report-a4]
    [document_number=<text>] [revision=<text>] [checks=run|last]
    [fail_on=requirements,checks] [save=true] [update=true]
```

It answers once its run lands with the summary below. Nothing is written
without `save=true`, and an existing report is replaced only with
`update=true`. `checks=run` (the default) runs ERC, DRC and the requirement
checks; `checks=last` uses the newest runs the session keeps. `fail_on`
names the conditions that make the summary's status `fail`. Its capability
is `save`.

The same from a terminal, with no window, is the `notebook generate` verb of
`signex-cli` ([Design Notebook](#design-notebook)):

```text
signex-cli notebook generate --project buck-3v3.snxprj --json
    [--force] [--fail-on requirements,checks] [--sections <list>]
    [--variant <name>] [--template <name>] [--document <number>]
    [--revision <rev>] [--checks run|last] [run options]
```

The result line's `data` is the summary:

```json
{
  "command": "notebook.generate",
  "project": "buck-3v3.snxprj",
  "revision": "B", "variant": "Base",
  "output": "notebook/generated/design-report.snxnbk",
  "pages": 9,
  "sections": ["summary", "requirements", "architecture", "decisions", "bom",
               "checks", "simulation", "outputs", "open-items", "changelog"],
  "requirements": { "total": 6, "pass": 5, "fail": 1, "failed": ["REQ-005"] },
  "checks": { "erc": { "errors": 0, "warnings": 2, "waived": 0 },
              "drc": { "errors": 0, "warnings": 0, "waived": 0 } },
  "open_items": ["ISS-004", "ISS-005"],
  "stale_references": 0,
  "written": true,
  "status": "ok",
  "sources": [{ "section": "checks", "from": "ERC run for this report" }],
  "not_read": [{ "section": "simulation", "why": "no simulation run is recorded for the project" }]
}
```

- Exit code 0 when the report was made, a failing requirement included.
  `--fail-on requirements` exits 1 when a requirement fails, `--fail-on
  checks` when ERC or DRC has an error or was never run or read. A project
  with no board leaves DRC out (`"drc": null` with `"drc_does_not_apply":
  true`), so a schematic-only design with no ERC error passes; a board
  whose DRC never ran still fails. The summary then says
  `"status": "fail"` and names them in `failed_on`. A report that does not
  compile is `"status": "error"`, exit 1.
- A report that is already there is never replaced without `--force`: the
  command is refused (the result line's `"status": "refused"`, exit 1) and
  changes no file.
- A bad command line or a project that cannot be opened exits 2.
- Two runs on the same project write the same file: nothing in it depends
  on the clock.
- A block meets a requirement when its title or text names the
  requirement's id; the measurements that name it are its evidence. See
  `docs/DESIGN_NOTEBOOK_GENERATE.md`.

## Rail budgets

```text
project_set_rail document=<project, or one of its documents> net=<name> [voltage=<V>] [tolerance_percent=<%>] [current_limit_a=<A>] [remove=true]
query_rail_budget document=<project, or one of its documents>
```

A power rail's budget (#2943) is what its source can supply against what its
loads draw. The data lives in two places:

- **The rail** — its nominal voltage, tolerance and current limit, by net
  name, in the top-level `rails` object of the `.snxprj`:
  `"rails": {"+3V3": {"voltage": 3.3, "tolerance_percent": 5,
  "current_limit_a": 1.5}}`. `voltage`
  is a number of volts other than 0 (negative for a negative rail);
  `tolerance_percent` is optional, from 0 to below 100; `current_limit_a`
  is optional, a number of amps above 0 (#3052): when set it is the rail's
  supply and wins over the `Rail Supply <net>` parameter, and the rail needs
  no source part. A project that sets no
  rail writes no `rails` key, a save writes every rail nobody edited as it was
  written, and an older build keeps the key as one it does not know. A
  `rails` value this build cannot read (another shape, a key it does not
  know, a voltage of 0) is kept as written; `project_set_rail` refuses to
  edit over it and `rail_budget` reports it.
- **The parts** — a part names the current it draws from a rail with the
  parameter `Rail Load <net>`, and a source part the current it can supply
  with `Rail Supply <net>` (`set_symbol_parameter`, or the part's
  Parameters). The value is in A: a number, optionally followed by `A`, `mA`,
  `uA` or `µA` (`0.25`, `250mA`). Only the parts the BOM buys count (fitted,
  in the BOM and on the board, the active variant applied, each placement of
  a child sheet once), as for `parts_state`.

`project_set_rail` sets the rail `net`: `voltage`, `tolerance_percent` and
`current_limit_a` (amps) as typed (a new rail needs a `voltage`; an empty
`tolerance_percent` or `current_limit_a` clears it),
or `remove=true` takes the rail out. It is one undo step of the project's
history (the Project tab's Undo takes it back), marks the project unsaved and
writes nothing until it is saved. It needs the `edit` capability. It answers
`{"rails": <the rails as stored>, "unreadable": null or why, "changed":
true|false}`; a refused value changes nothing and says why. On a project an
extension holds it is refused with the reason; `changed` false only says the
rail already was as asked.

`query_rail_budget` changes nothing and needs only `read`. The parts are read
off the UI thread (closed sheets from disk, within the folders a headless run
may read), so the answer comes once that read lands. It answers:

```json
{"project": "/p/demo.snxprj", "count": 2, "warnings": [],
 "incomplete": false, "unread_boards": [],
 "rails": [
  {"net": "+3V3", "voltage": 3.3, "tolerance_percent": 5,
   "source": {"designator": "U1", "current_a": 1.0},
   "sources": [{"designator": "U1", "current_a": 1.0}],
   "loads": [{"designator": "U2", "current_a": 0.25}],
   "total_a": 0.25, "supply_a": 1.0, "headroom_a": 0.75, "problems": [],
   "incomplete": false, "uncertain": []}
 ]}
```

- `rails` lists, by name, every rail the project sets and every rail a
  fitted part's parameter names.
- `source` is the rail's one source, `null` with none or more than one
  (`sources` lists them all); `supply_a` is the rail's listed
  `current_limit_a` (also in the answer as `current_limit_a`) when it sets
  one, else the one source's supply, and `null` with neither; `headroom_a`
  (`supply_a` less `total_a`, no margin) is `null` then too. A listed limit
  takes away the no-source and several-sources problems.
- `problems` says what keeps the budget from being told: no voltage, no
  source, more than one source, no load, a rail parameter that is no
  current. A `rail_budget` requirement reports each one as a finding.
- `incomplete` is `true` when the project's board was not read.
  `unread_boards` names the board with its reason word
  ([Why a file was not read](#unread-reasons)), and `warnings` says it in a
  sentence with the same word. What the parser said about the board is a
  warning in Messages and in the log on this machine, as for the edits of a
  variant ([Why a file was not read](#unread-reasons)). The board says which parts the BOM leaves out, so without it a
  part may be counted that should not be. What can be worked out from the
  other parts is still answered, but it is not a verdict:
  - A rail a part is on has `incomplete` `true`, and `uncertain` lists the
    fields of the rail that could differ with the board read. Its `headroom_a`
    is `null` and `problems` has an entry that says the board was not read, so
    a client that knows neither new field does not take the rail for one
    within its budget.
  - A rail no part is on has `incomplete` `false`: the board only takes parts
    away.
- The run's exit code is 0 when the query was answered, also when the answer
  is incomplete. It says nothing about the rails.
- Refused when the project's rails cannot be read, when it has no root sheet,
  and when a sheet of it was not read
  ([Queries that need every sheet](#every-sheet)).

A `rail_budget` requirement checks each rail matching `net`: `voltage`
without `tolerance_percent` must equal the rail's voltage; with it, the
rail's own band (its voltage ± its tolerance) must lie inside `voltage` ±
`tolerance_percent`. The limit is the source's supply less `margin_percent`,
and at most `max_current_a`; the summed load must not be over it. While the
project's board was not read, a matching rail with a part on it is `not_checked`,
whether its load comes out within the limit or over it: a part the board leaves
out of the BOM may be in the sum. The voltage is still compared, and a rail no
part is on is judged as with the board read. A design checklist item linked to
such a requirement does not pass.

Known limits:

- A rail parameter is trusted: whether the part is connected to that net is
  not checked.
- A rail has one source; parallel sources are a finding, not summed.

## Schematic layout rules and modules

```text
get_schematic_layout_rules document=<project, or one of its documents>
set_net_drawing_policy document=<..> target=<net:NAME|class:NAME|default> policy=<none|direct|label|power|port> [dry_run=true]
set_sheet_rule document=<..> applies=<template:ID|size:PAPER|other> min_spacing=<mm|none> [dry_run=true]
add_sheet_keepout document=<..> applies=<..> name=<name> x=<mm> y=<mm> w=<mm> h=<mm> [dry_run=true]
remove_sheet_keepout document=<..> applies=<..> name=<name> [dry_run=true]
resize_sheet_keepout document=<..> applies=<..> name=<name> x=<mm> y=<mm> w=<mm> h=<mm> [dry_run=true]
list_modules document=<..>
create_module document=<..> title=<title> members=<refdes,..> [core=<refdes>] [dry_run=true]
rename_module document=<..> id=<module> title=<title> [dry_run=true]
set_module_core document=<..> id=<module> core=<refdes|none> [dry_run=true]
add_module_members document=<..> id=<module> members=<refdes,..> [dry_run=true]
remove_module_members document=<..> id=<module> members=<refdes,..> [dry_run=true]
delete_module document=<..> id=<module> [dry_run=true]
```

The project's layout rules (#3666) are the `layout` block of its `rules`
section: how each net is drawn (a policy for every net, overridden by a net
class's and then by the net's own) and, per kind of sheet, the least gap
between two part bodies and the keepout areas no part may cover. Its modules
are the top-level `layout` key: groups of parts, each with an optional core
part the others serve. The stored shapes are in
`docs/architecture/snxprj-format.md`.

- `get_schematic_layout_rules` answers `{"net_policies": {"default",
  "classes", "nets"}, "sheet": [{"applies", "min_spacing_mm", "keepouts":
  [{"name", "x", "y", "w", "h"}]}], "modules": [{"id", "title", "core",
  "members"}], "unreadable": {"rules": bool, "modules": bool}}`.
  `list_modules` answers `{"modules", "unreadable"}`. Both change nothing
  and need only `read`.
- `set_net_drawing_policy` sets the policy of a net, a net class or the
  default. `none` on a net or a class takes its row out, so it follows the
  level above again; the default may be `none` (not checked). It answers
  `{"changed", "dry_run", "net_policies", "not_found_in_open_sheets"}`.
- `set_sheet_rule` sets the least part spacing of the sheets `applies`
  names: those drawn on a sheet template, those of a paper size, or every
  other sheet. `none` clears it; a rule left with no spacing and no keepout
  is dropped. `add_sheet_keepout` adds a keepout, in mm from the top-left
  corner of the frame's inner border, y down: `x` and `y` finite, `w` and
  `h` above 0, its `name` unique in the rule. `remove_sheet_keepout` takes
  one out by name. `resize_sheet_keepout` places the keepout `name` of the
  `applies` rule anew at `x`, `y`, `w`, `h` (the same fields and limits),
  keeping its name and its place in the rule; it is the edit a keepout grip
  drop on the canvas makes, and a name the rule does not hold is refused.
  Each answers `{"changed", "dry_run", "sheet"}`.
- `create_module` makes a module of `members` (designators, comma
  separated), with `core` one of them.
  Its id is made from the title: lower-case letters and digits with `_`
  between words (`Power supply` is `power_supply`), `_2`, `_3`, ... when
  taken, `module` when the title has no letter or digit. A rename keeps the
  id. A part belongs to one module: one named by `create_module` or
  `add_module_members` that is in another module moves, and that module's
  core is cleared when it was the core. `remove_module_members` takes out
  members (each must be one); taking out the core clears it.
  `set_module_core` takes a member, or `none`. Each answers `{"changed",
  "dry_run", "module", "moved": [{"part", "from", "was_core"}],
  "modules"}`, and `create_module` and `add_module_members` add
  `"not_found_in_open_sheets"`; `delete_module` answers the module as it
  was.

Every edit is one undo step of the project: a rule edit on the rule history
the Rules tab and the ERC dialog share (a project that stores no rules has
this machine's stored first, in the same step), a module edit on the
Project tab's history. It marks the project unsaved and writes nothing until
it is saved, and needs the `edit` capability. `dry_run=true` answers what the
edit would leave, the same answer with `"dry_run": true`, and changes
nothing. A refused edit changes nothing and says why: a bad `target`,
`policy`, `applies` or number, an unknown module, a core that is not a
member, a keepout name used twice in a rule or one that is not there, or a
rule set or module list this build could not read.

Known limits (Caner 2026-12-08):

- Nets, net classes and parts are looked up in memory only: the project's
  open sheets, its net classes and the project net index the app last
  built, if any. No sheet file is read. A name not found there is taken all
  the same and listed in `not_found_in_open_sheets` (a dry run lists it
  too); ERC flags a policy row or a module member that names nothing.
- No Project tab section edits these values yet.

## Board queries

Four queries read one open board (#2403), through the same domain code as
Measure Distance, the Net Inspector and Find Similar Objects on a board. Each
answers with data, changes nothing, and is on the agent channel. A sheet or a
board that is not loaded is refused with the reason.

```text
measure_board document=<board> start=x,y end=x,y
measure_board document=<board> ids=<item>,<item>
measure_board document=<board> ids=<item>
query_board_nets document=<board> [net=<name>]
query_unrouted_connections document=<board> [net=<name>]
find_similar_items document=<board or sheet> id=<uuid> [fields=kind,value,...]
```

- `measure_board` answers `kind` (`point_to_point`, or `edge_to_edge` for
  `ids`: the closest approach of the two items' copper, footprint body or
  area outline), `distance_mm`, `dx_mm`, `dy_mm`, and `from` / `to` in mm.
  `start`, `end`, `from` and `to` are in the edit frame (see "Board
  coordinates"), and `dy_mm` is positive when `to` is above `from`.
  Each `ids` item is a uuid, a designator (its footprint, `U1`) or a pad
  reference `<designator>.<pad number>` (`J1.A6`), mixed in one list
  (#4107). One item answers `kind` `item`, its `id` (and `pad`, as
  `J1.A6`, for a pad), `at` (a footprint's origin, any other item's box
  centre), `size_mm` and `bounds` (`min`, `max`) of the box around its
  copper, body or outline, and `to_outline`: `{"distance_mm", "from",
  "to"}` from the item to the nearest board outline edge, 0 where it
  crosses one, `null` on a board with no outline; all in the edit frame.
  An item named twice is one item, and two parts that name one item are
  refused, as edge to edge needs two. A designator no footprint carries,
  or a pad reference naming no pad, is refused with the reason.
- `query_board_nets` answers `count` and `nets`, by name: `net`, `name`,
  `routed_length_mm` (the tracks' centre lines), `tracks`, `vias`, `pads`,
  `unrouted` (connections still to route) and `routed`.
- `query_unrouted_connections` lists the connections still to route, one
  for each line of the ratsnest the canvas draws and `board_status` counts
  (it reads the same connection counts, so `count` is `connections.unrouted`
  there), in net order and, within a net, in ratsnest order. When those
  counts are not worked out yet for the board as it is now, the query
  waits for the work, done off the UI thread and shared with the canvas,
  and is answered when it lands; a board edited or closed meanwhile
  refuses it (ask again), and work that failed refuses it with the
  reason. It answers
  `count` and `connections`; each has the `net` (name) and `net_number`,
  the two ends `from` and `to`, `length_mm` (straight line) and
  `pour_will_connect` (a pour of the net whose fill computed is on the
  board, so reaching its pads will make the connection) and `failed_pours`
  (the net's pours whose fill could not be computed, each `zone` and
  `reason`: they connect nothing). The answer's `coverage_complete` is
  `false` when a net asked about (every net, or the one `net=` names) has
  such a pour, even a net with no unrouted line, and its `failed_pours`
  names each with its `net`: until it fills, the lines may include
  connections its copper would make.
  An end is `designator` (`null` for a free
  pad), `pad` (its number) and `at_mm`, the pad's centre as `[x, y]` in the
  edit frame (see "Board coordinates"). `net=<name>` (compared without
  case) lists that net's connections; an unknown net is refused, and a net
  with none lists none, as does a board whose nets are all routed. There is
  no autorouter: the list says what to route, and `place_board_route` (pad
  to pad, e.g. `U1.3`) routes one.
- `find_similar_items` answers the `kind` of the document (`pcb` or
  `schematic`), the `seed`, the `criteria` (each property and the seed's
  value) and the matching `ids`. `fields` names the properties that must
  match, the dialog's Same choices (every other one is Any), `kind` when
  left out: `kind`, `value`, `footprint`, `library_part`,
  `designator_prefix`, `net_name`, `label_type`, `text`, `name`,
  `file_name`, `layer`, `width`, `size`, `drill`, `shape`. A property the
  seed does not have is refused. On a sheet `id` is the uuid of a part,
  wire, label, sheet symbol or any other object of that sheet, and a sheet
  of the project that is not open is read for the answer, as `query_pins`
  reads one.

Find by text on a board is `find_items` (designator and value).

## Routing options

`route_options` (#2719) reads the Interactive Routing options for the board
it names, and sets each option it is given first. It changes no board and
makes no undo step; it is on the agent channel. The options are the ones
the router reads, the same the routing keys set (`cycle_route_mode`,
Shift+W since #3497; Shift+Space), so a mode set here is the mode the next
leg routes in. In a window the conflict mode is saved per user in
`prefs.json` (`interactive_routing`) with the routing page's switches.

```text
route_options document=<board>
  [conflict_mode=ignore_obstacles|walkaround|push_and_shove|stop_at_obstacle]
  [corner_mode=90|45_start|45_end|any_angle] [width=<mm>]
  [via_diameter=<mm>] [via_hole=<mm>]
```

The answer:

- `conflict_mode` and the `conflict_modes` there are; `corner_mode`, the
  `corner_modes` there are and `corner_flipped` (Space swaps the two legs).
  The corner mode is the board's own (#3495): `45_end` (a straight leg,
  then a 45° one) until one is picked; in a window a mode set here is
  saved in `prefs.json` (`board_corner_mode`) like one picked in a board
  run. Wires keep their own.
- `layer`: the board's active layer, which a route starts on
  (`set_active_layer` sets it).
- `width_mm` and `width_from`: `route` (the route being drawn), `set` (by
  this command or the tool's form) or `net_class_or_board` (the board's
  track width is shown; a route takes its net class's width when the class
  sets one).
- `via_diameter_mm`, `via_hole_mm` and `via_from` (`set` or `board`): the
  via a layer change adds, before the written rules grow it to their
  minimum; a hole larger than the diameter is held to the diameter.
- `route`: `null` unless a route is being drawn on the board; else its
  `net`, `name` and `class` (`null` for no net or no class), `layer`,
  `routed_length_mm` (the net's tracks on the board, `null` for no net)
  and `draft_length_mm` (the legs not landed yet; `null` for Track, whose
  clicks land as they go).
- `loop_removal`: the person's loop removal switches (#3498),
  `remove_loops`, `loop_vias` and `net_antennas`, read only.
- `gloss`: the person's gloss efforts (#3498), `route` and `pushed`, each
  `off`, `weak` or `strong`, read only.

A token that names no mode, or a size not above zero, refuses the command
with the reason and changes nothing. So does `remove_loops`, `loop_vias`,
`net_antennas`, `gloss_route` or `gloss_pushed` (#3498): loop removal and
gloss are the person's Properties settings, and a routing command takes
them per call (see "Routing a board"). Delay and the step 2 behaviours of
#2719 (arc corners and the rest) are not options until the router does
them.

## Export Jobs and PNG pages

`run_output_job path=<job.snxout> [name=<output>] [profile=<profile>]
[selected=true]` runs an Export Job of an open project: a run profile (the
job's default when `profile` is left out; Validate, Generate, Package), every
enabled output of a job with no profile, or the one `name` names, into the
job's folder. A profile's Validate that would ask stops the run instead.
`export_sheet_png document=<sheet> path=<folder> [dpi=<n>]` writes the pages
of the sheet's project as PNG files (300 dpi when `dpi` is left out); a
`path` inside a `.git` folder is refused, and so is a folder whose name
ends in `.snx` and anything (any letter case, `.snxlib` included, and also
`out.snx_backup`: the #4254 rule of a file's name, #4313), before any
folder is made; the document is
left as it is. A folder below such a name (`board.snxpcb/out`) and a place of a library the
app knows (its own folder, unless it is an open project's folder, or one
inside the folders a library delete takes, `classes/`, `symbols/`,
`footprints/`, `sims/`, `3dmodels/` and `assets/datasheets/`, or the
library writer's `step/`) are refused too (#4287, #4313), as for `export_assembly_svg`;
a library the app does not know is not caught yet, and a link into one is
not followed (#4306). A schematic of the project must be
open, and the board for a board output. Both need `--allow export`, and both answer once the files are written with
`folder`, `variant`, `outputs` (each `name` and its `files`), `skipped` and
`warnings` (and `profile`, `checks`, `zip` and `removed` when they apply); a
run that cannot build every output writes nothing and is refused with the
reason. A headless run leaves the job's history as it is.

The Export Job tab's actions are commands too: `new_output_job`,
`add_job_output`, `set_job_output`, `set_job_profile`,
`set_job_triggers` and the Gerber settings `set_job_gerber_units`,
`set_job_gerber_format`, `set_job_gerber_zeros`, `set_job_gerber_layers`,
`set_job_gerber_apertures` and `set_job_gerber_legend_clip` write the job
file (`--save`); `read_output_job`,
`open_output_job`, `stop_output_job` and `view_output_job_run` read or show.
The file format, the commands' operands and the rules are in
[OUTPUT_JOBS.md](OUTPUT_JOBS.md).

## Net ties

A net tie joins two named nets on purpose (#1277; `docs/NET_TIES.md`).

```text
set_net_tie id=<uuid> on=true|false [document=..]
query_net_ties document=<sheet or board>
```

- `set_net_tie` makes the placed part `id` a net tie (`on=true`) or an
  ordinary part again, in one undo step. A power port, any object that is
  not a part, and an unknown id are refused with the reason. The answer is
  the placed-object answer ("Editing placed objects" above) with
  `net_tie`. Without operands it says what it needs. A part placed from a
  library symbol of type Net Tie is a tie already.
- `query_net_ties` changes nothing and is on the agent channel. On a sheet
  it answers `{"document", "kind": "schematic", "count", "ties"}`, each tie
  `{"id", "designator", "nets", "pins": [{"pin", "net"}], "status"}`; on a
  board `kind` is `pcb` and each tie is a net-tie footprint
  `{"id", "designator", "component_type", "nets", "pads": [{"pad", "net"}],
  "status"}`. `nets` are the distinct nets, sorted; a pin or pad on no net
  is left out. `status` is `joins` (two or more nets), `one_net` (every pin
  on one net) or `open` (fewer than two pins on a net). A project sheet that
  is not open is read for the answer, as `query_pins` reads one.

## Differential pairs

`list_diff_pairs document=<project or one of its documents>` lists every
differential pair of the project's sheets (#2952), so they can be checked
before Update PCB. A sheet that is not open is read for the answer (#4112),
through the bound project folder (#2326); an open sheet counts with its unsaved
edits, so the list is the same whichever sheets are open. In a headless run or
for a command client an open sheet outside the project folder is not taken: it
is refused as the file on disk is. It is a query: it answers with data, changes
nothing, and is on the agent channel. A pair is
found by a Differential Pair directive (or a Net Parameters directive naming a
diff-pair class) or by name alone (`X_P` / `X_N`, `XDP` / `XDN` or `XDM`, `X+`
/ `X-` on one sheet); a pair found by name is listed once, and not at all when
a directive lists the same two nets. The answer is `{"project", "count",
"incomplete", "unread_sheets", "pairs"}`; each pair is `{"name", "positive", "negative",
"class", "found_by", "directive", "sheet"}`, with `found_by` `directive` (and
the directive's uuid) or `suffix`, and a missing half `null`. `unread_sheets`
lists the sheets that could not be read, so their pairs are not listed
(#4122), sorted by path, each with its reason word
([Why a file was not read](#unread-reasons)). It is `[]` when every sheet was
read. `incomplete` is `true` when it is not empty; the exit code is 0
either way. A page the project declares counts as inside the project when its
path, as written, lies in the project folder.

A sheet that is not open can only be read when the project folder is bound
(#2326). While the folder is being bound or moved the command waits, at most
30 seconds, and then says so. It is refused when the folder could not be bound,
for example on a USB or network volume without a stable identity; the refusal
names the sheet, the folder and the reason. Open the sheets first with
`open_document`, or copy the project to a local drive and open the copy. It is
also refused when the project folder was removed, or replaced since the project
was opened. When every sheet is open nothing is read, and the command answers
in a project that is not bound too.

A change under way does not get into an answer (#2326). While a branch switch over
the project folder has not finished, or an open document of the project is
being reloaded, the command waits, and it starts again when the documents or
files Signex opened, reloaded, saved or moved changed while it was reading. An
edit does not start it again: the answer has the open sheets as they are when
it is made. All of its waits and new starts together take at most 30 seconds;
after that it is refused with "The project is still being read again", also
when every sheet is open. When files changed in a branch switch and the project
stayed open as it was, it is refused, and the refusal says to close the project
and open it again. When only an open sheet was not read again after the
switch (its file is gone, or it was edited meanwhile), the refusal names that
sheet, until it is reloaded, saved or closed. Unsaved edits, and a file another
program changed, do not refuse the command: the open sheet counts as it is
(#4445).

## Length matching groups

`length_matching document=<board>` answers the board's groups, and
`set_length_group document=<board> name=<group>` makes or changes one as
one undo step ([PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md), "Commands").
Its operands are `rename`, `target`, `tolerance`, `topology`, `members` and
`skew` (#4366), the most the longest and shortest member may differ, in mm.
A `skew` that is a number sets it, `skew=` with nothing after it clears it,
and leaving `skew` out keeps it. A skew below zero, or not a number the
board can store, is refused with the board file's own wording, "the skew
cannot be negative". Each group in the answer carries `skew_mm` (`null`
with none) and `spread_mm`, the longest minus the shortest measured member
(`null` while fewer than two members are routed), the spread Run DRC checks
against the skew.

A new group needs `target` and `tolerance`, or a `skew` (#4365 item 1): a
skew-only group is checked against its skew only, and its `target_mm` and
`tolerance_mm` answer `null`. `target=` with nothing after it, alone or
with `tolerance=` empty, drops the band of a group that keeps a skew; an
emptied band field beside a value for the other, or `tolerance=` empty
alone, is refused, and so is an edit that would leave a group with
neither.

## Design Notebook

`notebook <verb>` runs a Design Notebook command by its own name, as `run`
would run its catalog command (mockup rows 201 and 202). It is the one
command-line front end of the Design Notebook; its verbs are `generate` and
`export-pdf`. It takes the project with `--project` (or as the first word
after the verb), every `run` option, and `--json`, which changes nothing:
every answer is a JSON line.

```
signex-cli notebook generate --project buck-3v3.snxprj [--force]
    [--fail-on requirements,checks] [--sections <list>|all]
    [--variant <name>] [--template <name>] [--document <number>]
    [--revision <rev>] [--checks run|last] [--json] [run options]
```

`generate` is `run <project> generate_design_notebook --arg
document=<project> --arg save=true --arg ... --allow save`: it writes the
design report into `notebook/generated/design-report.snxnbk` and answers
with its summary ([Design notebook generation](#design-notebook-generation)).
`--force` is `update=true`, `--document` is `document_number`. The exit code
follows the summary's `status`: anything but `ok` exits 1.

```
signex-cli notebook export-pdf --project buck-3v3.snxprj [--out <file>] [--overwrite]
    [--notebook generated/design-report] [--pages all|current|3-7]
    [--paper document|a4|letter] [--variant <name>] [--annotations <kinds>]
    [--stale warn|fail] [--no-title-block] [--no-contents] [--no-bookmarks]
    [--print-block-source] [--json] [run options]
```

`--print-block-source` prints the source of Python cells and timing blocks
above what they print (#3522); `--python-source`, its old name, still works.

`export-pdf` is `run <project> export_notebook_pdf --arg document=<project>
--arg ... --allow export`: it writes the notebook as a PDF file (the default
name in `Project Outputs/notebook/` without `--out`) and answers with the
pages, paper, references and stale ones, the bookmarks written and the
SHA-256 of the file. A notebook named without an extension is a `.snxnbk`
file. A stale reference under `--stale fail` refuses the export (exit code 1).
The file is a `.pdf`, never a Signex document, and a file that is there (the
default one included) is replaced only with `--overwrite`.
The settings and the answer are in [NOTEBOOK_PDF.md](NOTEBOOK_PDF.md).

```
signex-cli run <project> notebook_timing_svg --arg document=<project> \
    --arg label=<block> [--arg path=<file.svg>] --allow export
```

`notebook_timing_svg` (#3522) draws the notebook's timing block `label` as
SVG, in the print theme on a transparent background. Without `path` the
answer holds the SVG text (`label`, `svg`); with it the file is written
(relative to the project folder, a `.svg`; a file there is replaced) and
the answer holds `label`, `path` and `bytes`. A label
no block has, or a block whose WaveJSON does not read, is refused with the
reason. `notebook_insert --arg kind=timing --arg name=<template>` inserts a
template into the open notebook tab. See
[DESIGN_NOTEBOOK_TAB.md](DESIGN_NOTEBOOK_TAB.md), "Commands".

### Part heights

```text
query_part_heights document=<board> [libraries=<files>]
```

`query_part_heights` (#2939) answers each part of one open board, in board
order, with the height the component height and 3D body clearance rules
measure (see [`DRC_RULES.md`](DRC_RULES.md), "Component height and 3D body
clearance"). The library models of the footprints the parts came from are
read off the UI thread, as a DRC run reads them, and the answer comes when
they land. It changes nothing and is on the agent channel. A board that is
not open is refused ("open the board first"), and so is a document that is
not a board.

```json
{
  "document": "/work/demo/demo.snxpcb",
  "parts": [
    { "id": "<uuid>", "designator": "U1", "side": "top", "height_mm": 3.0,
      "bottom_mm": 0.0, "source": "stored", "problem": null }
  ],
  "unread": []
}
```

- `side` is `top` or `bottom`; `height_mm` is the tallest point of the body
  above that face, `bottom_mm` where the body starts (above 0 for a body
  raised off the board).
- `source` is where the height came from: `model` (the model file attached
  to the library footprint, measured as the box of its points), `body` (the
  library footprint's 3D Body), `stored` (the Height stored on the part, over
  its courtyard or pads) or `none` (no model and no Height: `height_mm` is
  `null` and the rules do not check it).
- `problem` says why a part's body could not be measured (a coordinate that
  is no length); `null` otherwise.
- `unread` lists the models that could not be read; those parts fall back
  to their stored Height.

## Update PCB from schematic

`update_pcb_from_schematic` brings the board of a project in line with its
schematic without the dialog (#1312, #2470). It reads the same change list
the Update PCB dialog shows ([UPDATE_PCB.md](UPDATE_PCB.md)) and answers
with it as JSON.

```text
update_pcb_from_schematic [document=<project, one of its sheets or its board>] dry_run=true
update_pcb_from_schematic [document=<project, one of its sheets or its board>] apply=true
```

- `document` names the project. Left out, the run acts on the active
  project's board, so `update_pcb_from_schematic apply=true` works as it
  did before #2470. The active project is the workspace's: the project
  opened (or opened again) last, headless too, so `signex-cli run` on one
  project acts on that project; closing it makes a neighbour active. It is
  never the tab in view. With one project open and none made active, that
  project is the default.
- Another project's board is never updated in the active one's place.
  When the active project has no board, the run is refused and the refusal
  lists the other open projects' boards to name with `document=`; with
  several projects open and none active it is refused and lists every open
  project's board. With no board to list it is refused as having none, and
  with no project open as not part of a project.
- Over the agent channel `document` is always required and is one of the
  project's sheets or its board: the channel's gate needs a named document
  (an agent never acts on the person's active one), so the active-project
  default does not apply there.
- `dry_run=true` lists the changes and changes nothing: no undo step, no
  dirty flag. When `apply=true` is given too (`--dry-run` on a script), the
  dry run wins.
- `apply=true` executes the rows ticked by default, as the dialog's Execute
  does: one labelled undo step on the board, refused with nothing changed
  when the board is closed with unsaved edits, read-only or moved on while
  the list was read. The rules the schematic's Net Parameters directives ask
  for are applied with it, as Execute does. The person's tab does not move.
- Without either the command is refused, a bare headless run included (it
  opens no dialog). It is refused too while another run waits for its
  list; the dialog does not open over a run that waits. An open Update PCB
  dialog does not refuse it (#3688): the run reads its own list, and an
  apply leaves the dialog's list stale until Refresh.
- The project's board is opened when it is not; a project with no board is
  refused (make one with `new_pcb_document`).
- It needs `edit` (`apply=true` changes the board). The answer comes once
  the list is read, as for a check.

The answer:

```json
{"dry_run": true, "project": "/p/demo.snxprj", "board": "/p/demo.snxpcb",
 "revision": 7, "board_revision": 7, "applied": 3,
 "counts": {"add": 2, "change": 1, "remove": 0, "problems": 1},
 "changes": [
   {"kind": "add_footprint", "action": "add", "object": "R1",
    "footprint": "<uuid>", "value": "10k", "to": "<library footprint>",
    "ticked": true, "applies": true, "blocked": null},
   {"kind": "set_value", "action": "change", "object": "R2",
    "footprint": "<uuid>", "from": "1k", "to": "10k",
    "ticked": true, "applies": true, "blocked": null},
   {"kind": "pad_net", "action": "add", "object": "R1.2",
    "footprint": "<uuid>", "pad": "<uuid>", "from": null, "to": "N$1",
    "locked": false, "ticked": true, "applies": true, "blocked": null}
 ],
 "pad_locks": ["U1.4"],
 "notes": ["..."]}
```

- `revision` is the board revision the list was read at; `board_revision`
  is the board's revision after the run (the same for a dry run, or when
  nothing was applied).
- `applied` counts the rows that apply: what a dry run would do, what an
  apply did. A row applies when it is ticked, not blocked, and every row it
  needs applies too.
- `counts` are the dialog's tiles: rows by action, and the blocked rows.
- `pad_locks` lists the pads with no symbol pin, as `U1.4`, that keep their
  net and are locked along with the rows that apply: what a dry run would
  lock, what an apply locked. They are not changes and are not counted in
  `applied`; with no row to apply the list is empty (#3060).
- Each change has a `kind`: `add_footprint`, `remove_footprint`,
  `change_footprint` (a footprint swap, with `reason` `footprint` or
  `other_version`; another library version starts unticked, and one whose
  pads move adds `pads_move`, the count of pad numbers at another place,
  added or removed, #4244; [UPDATE_PCB.md](UPDATE_PCB.md), "Another library
  version whose pads move"; one that drops free text looks the board gave
  adds `text_looks_lost`, how many, #4582),
  `set_designator`, `set_value`, `link`, `add_net`, `remove_net`,
  `rename_net` (with the board `net` number), `pad_net` (a pad's net,
  with `locked`), and `add_pour`, `change_pour` and `remove_pour` (a Net
  Blanket's board pour, #2664, with the pour's `zone` uuid and its copper
  `layer` token; `object` is the net, and a change's `from` / `to` the old
  and new net). `action` is `add`, `change` or `remove`: a pad that gets
  its first net is an add and one that loses it a remove. `object` is a
  designator, a net name, or a pad as `R1.2`. `footprint` is the board
  footprint's uuid (for an add, the uuid the new footprint gets), `pad` the
  pad's. `from` and `to` are the old and new designator, value, footprint
  or net; `null` is a pad with no net.
- `blocked` says why a row cannot be ticked (a missing footprint, a part to
  annotate, a designator used twice); the rest still runs.
- `notes` are the list's notes, as the dialog shows them.
- `net_classes` names the board's net classes the Net Blanket and Net
  Parameters directives add or change, as the dialog's summary line counts
  them: put on the board by an apply, for a dry run what an apply would put
  ([SCHEMATIC_DIRECTIVES.md](SCHEMATIC_DIRECTIVES.md), "Update PCB classes").
- A dry run adds `execute_blocked` when an apply would be refused now (the
  board closed with unsaved edits, or read-only).

## Numbering and a new board

These run what their menu entries run, from operands and without a dialog
(#2470). None writes a file: what they change stays unsaved in memory, so a run
needs `edit`, never `save` (see the numbering paragraph under "JSON Lines" for
keeping the result).

```text
new_pcb_document [document=<project or a document of it>] [profile=<token>] [name=<file>]
annotate_schematic_quietly document=<sheet>
force_annotate_all_schematics document=<sheet>
reannotate_board document=<board> [order=x_then_y|y_then_x] [bottom=after_top|with_top] [dry_run=true]
back_annotate_schematics document=<project, its board or a sheet> [dry_run=true]
```

- `new_pcb_document` makes the project's one board with the profile's rules,
  as the New PCB dialog's Create does, and opens it unsaved; the project names
  it and is unsaved too. `document` names the project, else the project in
  view; `name` is the board's file in the project folder (`.snxpcb` added when
  missing), else `<project>.snxpcb`. A project that already names a board makes
  that board, and a `name` other than it is refused. It answers with the new
  board's `{id, path, kind}`, as `new_document` does.
- `annotate_schematic_quietly` numbers the parts whose designator ends in `?`,
  `force_annotate_all_schematics` resets and renumbers every part, across the
  whole project of the sheet named, by that project's numbering scheme,
  whatever tab is active. Without `document` a headless run is on the sheet in
  view and answers the same way (`answered`, with the lists below; before, it
  said only `ran`). A sheet of no project numbers on its own. One in an
  open project's folder that the project does not list is numbered with the
  project when a sheet of the project places it, also a closed one, and is
  refused when a sheet of that project cannot be read. The run is the menu's:
  the same undo step (one for the project, or one per sheet when the
  project's Annotate undo setting asks for that) and the same refusals. It
  answers `mode` (`incremental` or `reset_and_renumber`), `changes` (each
  `{sheet, symbol, old, new}`: the sheet file, the symbol's uuid, the
  designators before and after), `sheets_changed`, and two lists that are
  always there and empty when nothing was left out. `unread_sheets` names
  each sheet of the project the run did not read (`{path, reason}`, with the
  reasons `list_diff_pairs` gives), also a listed page with no file: its
  designators are unknown, so a new one may repeat one of them.
  `skipped_sheets` names each sheet it read and left as it was
  (`{path, reason}`): `read_only` (written by a newer Signex), `leased` (an
  extension holds it), `busy` (a History restore, a read or a save of it
  still runs) or `failed` (it could not be numbered; Messages has the
  error). `notice` says the first two in words. A sheet unticked in the open
  Annotate dialog is left out of a named run too, and is in neither list.
  Nothing to number is an answer with no changes. A refused run, and a
  `force_annotate_all_schematics` run that was taken back because a sheet
  failed, are refused with the reason and the sheet.
- `reannotate_board` is Positional Re-Annotate on the board named: one labelled
  board undo step. It answers `board`, `applied`, `renames` (each
  `{footprint, old, new}` in numbering order), `kept` (each
  `{footprint, designator, reason}`, `reason` being `locked`, `no_prefix` or
  `unlinked`) and `unchanged` (the parts already in order). `dry_run=true`, or a
  board with nothing to rename, answers with `applied: false` and changes
  nothing. A read-only board is refused.
- `back_annotate_schematics` reads the project's design against its board and
  writes the rows the Back Annotate dialog ticks by default, as its Execute
  does: one undo group across the changed sheets, a closed sheet loaded and
  left unsaved. The board must be open. It answers `board`, `rows` (each
  `{kind, footprint, designator, old, new, placement, sheet, applies,
  blocked}`: `kind` is `designator`, `value` or `footprint`, `placement` the
  part's place in the hierarchy, `sheet` its sheet file, `blocked` why a row
  cannot apply, or `null`; a `footprint` row is always
  `footprint_from_board`: take it with `assign_footprint`), `unread_sheets`
  (`{path, reason}` of each sheet of the project that was not read, whose
  parts are in no row; `[]` when all were), `applied` and `sheets_changed`.
  `dry_run=true` lists the rows and changes nothing. A sheet that changed on disk since the
  read, or a board or sheet edited meanwhile, refuses the whole write.
- `reannotate_board` and `back_annotate_schematics` are on the agent channel
  (over it, `document=` names the board or a sheet: the project file is refused
  at the gate). The others take an optional `document`, so they run headless
  only. None of them can be an edit of `apply_edits`: each is its own step.

## Routing a board

The routing tools and the Via tool run from operands on the board
`document` names (#2470), so a board is routed net by net from the command
line through the same interactive router a person drives with clicks. There
is no autorouter: each command routes the nets it names, along the points
it is given. Each is one undo step and changes the board in memory only
(capability `edit`); `save_document` writes it.

```text
place_board_route document=<board> start=<pt> end=<pt> [through=x,y;x,y]
                  [layer=..] [width=..] [net=..] [corner=..] [mode=..] [loops..]
                  [gloss..] [dry_run=..]
place_board_track document=<board> start=<pt> end=<pt> [through=..] [layer=..]
                  [width=..] [net=..] [corner=..] [dry_run=..]
place_board_quick_route  (the operands of place_board_track, [loops..] and [gloss..])
place_board_diff_pair document=<board> net=<either net> start=<pt> end=<pt>
                  [through=..] [layer=..] [corner=..] [loops..] [dry_run=..]
place_board_multi_route document=<board> nets=<a,b,..> start=<pt> end=<pt>
                  [through=..] [layer=..] [corner=..] [loops..] [dry_run=..]
  loops: [remove_loops=on|off] [loop_vias=on|off] [net_antennas=on|off]
  gloss: [gloss_route=off|weak|strong] [gloss_pushed=off|weak|strong]
place_board_via document=<board> at=<pt> [net=..] [layers=<from>,<to>]
                  [via_diameter=..] [via_drill=..] [dry_run=..]
```

- A point is `x,y` in mm in the edit frame (see "Board coordinates"), or a
  pad as `<designator>.<pad number>` (`U1.3`), its centre.
  `through` lists the corners between `start` and `end`, in order; each one
  ends a leg, as a click does.
- `layer` is a copper layer of the board (`TopCopper`, `Inner1Copper`);
  left out, the layer of the netted copper under `start`. With no copper
  under `start` it is needed.
- `net` and `width` take the place of what the tool's form would set.
  Left out, the route takes the net of the copper under `start` and the
  width of its net class (else the board's), held within the rules' track
  width limits; Track does not hold it there, as its click does not. Copper
  under `start` off `layer` starts the route with a via.
- `corner` bends each leg: `90`, `45_start`, `45_end` (the default, a
  straight leg then a 45° one, as a click with no corner picked; #3495) or
  `any_angle`: the corner modes `route_options` lists, under the same names
  (#4105; `free` is read as `any_angle` too). `mode` is Interactive
  Routing's: `walkaround` (the default) goes around other nets' copper at
  the rule clearance, `shove` pushes their tracks aside. The person's own
  corner rule, route mode and tool form are never read.
- What each tool does at a leg is what its click does: Interactive Routing
  routes around other nets and refuses a leg it finds no way for; Track and
  Quick Route lay straight legs and do not avoid other nets (Track refuses a
  leg that ends on a pad of another net); a pad of no net that a routed leg
  ends on joins the route's net in the same step; a pad off the leg's layer
  is reached with a via. A pair takes its net class's coupled width and gap
  and starts each net at its copper nearest `start`; Multi-Route runs the
  nets named side by side. See `docs/PCB_TOOLS.md`, "Interactive Routing".
- `place_board_via` places the board's via (its setup size) at `at`, on the
  net under it unless `net` names one, through from top to bottom unless
  `layers` names the two copper layers it joins.
- `dry_run=true` answers as the command would and changes nothing; the ids
  in its answer are not on the board. `--dry-run` sets it.
- Loop removal (#3498): `remove_loops=on` takes off, in the route's undo
  step, an old run between the same two pads or vias the route joins;
  `loop_vias=on` lets that run go through vias; `net_antennas=on` takes
  its dead-ended stubs too. Each takes `on` or `true`, `off` or `false`
  (anything else is refused with the reason) and is off unless given, on
  every call: the person's Properties switches are never read. Interactive
  Routing, Quick Route, Differential Pair Routing and Multi-Route take
  them; `place_board_track` refuses any of them with the reason, since
  Track never removes a loop. Rules: `docs/PCB_TOOLS.md`, "Interactive
  Routing", Loop removal.
- Gloss (#3498): `gloss_route` glosses the route's own tracks and
  `gloss_pushed` the tracks it pushes, each `off`, `weak` (cuts that keep
  the corner rule) or `strong` (any angle), off unless given, on every
  call: the person's efforts are never read. Interactive Routing and Quick
  Route take them; `place_board_track` refuses them with the reason; the
  pair and Multi-Route forms do not take them. A route of one net of a
  differential pair (#3547) is not glossed at all, whatever both efforts
  say: neither its own tracks nor the tracks it pushes. `glossed` and
  `glossed_away` answer empty and the answer adds `"gloss_skipped":
  "pair"`, which says why. The field is left out when the gloss ran
  (whatever it cut) or was not asked for. A pushed track of a pair's net
  or of a length group's member is never glossed; that only narrows the
  gloss, so it adds no `gloss_skipped`.
  The glossed route is checked
  in full as it lands and lands unglossed when any check fails. Rules:
  `docs/PCB_TOOLS.md`, "Interactive Routing", Gloss while routing.

A route answers `{"document", "dry_run", "revision", "layer", "width_mm",
"nets", "tracks", "vias", "pushed", "joined_pads", "removed", "glossed",
"glossed_away"}`, plus `"gloss_skipped"` when an asked gloss could not
run at all (see Gloss above): the nets by name
(`null` for no net); each track as `{"id", "start", "end", "width_mm",
"layer", "net"}` and each via as `{"id", "at", "layers", "via_type",
"diameter_mm", "drill_mm", "net"}`, points as `[x, y]` in the edit frame; the
ids of the other nets' tracks it pushed; each pad an end of its tracks
or one of its vias lands on, of the route's net or of no net it joins, as
`{"pad", "net"}` with `pad` as `<designator>.<pad>` and the net the pad
has after the route (empty only when no end touches a pad, #4106); the
ids of the tracks, arcs and vias loop removal took off (or would, for a
dry run); and the ids of the tracks gloss moved and of the pushed tracks
it merged away (the tracks listed are the glossed ones). A via answers
`{"document", "dry_run", "revision", "vias"}`.

Every route command and the via also answer with the design rule findings
their own copper made (docs/DECISIONS.md, 2026-12-20). DRC runs on the
board after the command (for a dry run, on a copy with the route applied),
and `drc` lists each finding that names the route's copper, in
`check_drc`'s finding shape (`rule`, `severity`, `message`, `evidence`,
`items`, `sheet`, `key`). The route's copper is the tracks and vias it
added and the tracks of other nets it pushed (`mode=shove`, which keep
their ids). A finding the board had before the command is not listed: new
copper has new ids, so no older finding names it, and when the route
pushed tracks the board before it is checked too and a pushed track's
findings from before are left out. `drc_summary` says it in one line: `DRC:
no new finding on the new copper`, or how many are listed. `check_drc`
reports the whole board. The board in memory is checked with the rules the
route was planned with (Run DRC's), without reading a library, so a part's
3D body is its stored height. When the check cannot run (for a dry run
whose commands would not apply, say), `drc` is `null` and `drc_summary`
gives the reason.

The check is a full DRC run, so it runs off the UI thread, as `check_drc`
does (#4114). The route lands at once, one undo step as before, and the
command answers once, when the check lands, with the fields above and
`drc`. A socket client waits for that one reply; a headless run waits for
it before the next line. When the board was closed or changed by the time
the check lands (an undo, another edit), the answer lists no finding:
`drc` is `null`, `drc_reason` says why (`the board was closed before the
check finished`, `the board changed before the check finished`) and
`drc_summary` repeats it. The check is not run again. A save or a switch
to another document changes nothing of the answer.

When the check did not cover the whole board, one of these answers, and
the answer of a `set_footprint_position` that dragged copper, says so in
`drc_coverage` (#4141). A complete check has no `drc_coverage`: its answer
is exactly as described above, byte for byte. Read `drc_coverage.status`
when it is there, never the English of `drc_summary`:

- `incomplete`: a pass skipped part of the board (a pour whose fill failed,
  an item or keepout that did not convert, the board edge, a rule not
  applied, a clearance taken from the default). `drc` is `null`, since its
  findings are not the whole answer; what the check did find is under
  `drc_coverage.partial_findings`, in the same finding shape. `drc_summary`
  says the check is incomplete. A Messages WARN line says it too, once per
  edit, with the reasons.
- `failed`: the check did not run. `drc` is `null` and a Messages WARN
  line says why. A failed check is never a failed edit: the answer is
  still `answered`, and nothing is retried.
  - After an applied edit (rules that did not compile,
    `rules_not_compiled`; a check that failed in its worker,
    `check_failed`) the edit landed, once, as one undo step.
  - On a dry run (`preview_not_applied`: the dry run's commands would not
    apply to a copy of the board) nothing was edited, as for every dry
    run; there is no board after the edit to check.
- `stale`: the board was closed or changed before the check landed, as
  above. No finding of any kind is published and no WARN line is said.

`passes` lists the checks that were attempted: `after` (the board after
the edit), then `before` when the edit moved copper the board already had
(a pushed track, dragged copper). A `before` pass that failed is still
listed; its failure is its `reasons` entry (`pass` `before`, `code`
`check_failed`), and `novelty` is `uncertain`. A route that pushed nothing
attempts no `before` pass: every piece of copper it made has a new id, so
no finding before the edit can name it, and `novelty` is `certain`.
`reasons` lists what was not covered, each
`{"pass", "code", "message"}`: `pass` is `after` or `before`, or `null`
for a `failed` or `stale` check; `code` is the catalog id of the DRC note
(`drc-note-pour-not-filled`, say), `unclassified` for a note without one,
`check_failed` for a `before` pass that failed, or for a `failed`
check `preview_not_applied`, `rules_not_compiled` or `check_failed`, and
for a `stale` one `board_closed` or `board_changed`. `novelty`, for an
`incomplete` check, is `certain`, or `uncertain` when the `before` pass
was incomplete or failed (`check_failed`): the partial findings may then
include ones the board already had. When the `before` pass failed, the `after`
pass's findings on the edit's copper are all kept as partial findings. A
caution (a rule that lowers a clearance, one below the fab floor, an old
mirrored stock land) is no gap, as in Validate; a clearance taken from the
default (none set, or 0) is a gap, so an assumed constraint stays visible.
An incomplete check is never a baseline: an incomplete `before` pass takes
no finding away from the `after` one, even one with the same key, so each is
kept as partial with `novelty` `uncertain`. `check_drc`'s findings are
unchanged by this;
its `baseline=` comparison with an incomplete run is qualified (#4158,
"Checks on demand").

`drc` is a list only for a complete check, so a client written before
#4141 that reads `"drc": null` as "not checked" stays safe. A drag answer
has no `drc`, except a stale one, which keeps the `"drc": null` and
`drc_reason` it had before #4141; its `drc_coverage` is the same object.
Its WARN lines name the shorts of the copper the check covered: "now
touches another net's copper" only when `novelty` is `certain`, else that
whether the move made the short is uncertain. A person's run whose check
is incomplete or failed, whether it failed at once or in its worker,
settles its Command Log row as a warning.

These rules were decided by Hakan (2026-12-20 and 2026-12-21). No tagged
release contains the ambiguous answer (28 remote tags checked,
2026-12-21); untagged builds and independent backports are not covered by
this check.

Refused with the reason, nothing changed: a pad that is not on the board or
names more than one pad, a layer the board does not have, a net it does not
have, a leg with no way that keeps the clearance, a leg that ends on a pad
of another net, a net in no differential pair, fewer than two nets for
Multi-Route, a via hole wider than its copper, and a read-only board. A
headless run without operands is asked for `document`; in a window, the
same ids with no operands arm the tool, as before.

## Board areas

The area tools take operands in place of their clicks (#2470): the board,
the layer, the outline and, for copper, the net. Each adds one area to the
open board `document` names as one board undo step, the same area the
tool's clicks add for that outline, and is on the agent channel. The
person's Properties form for the tool is not read: a pour's clearance,
priority and island rules are the board's defaults, and Properties changes
them afterwards. A read-only board, or one that is not open, is refused.

```text
place_board_fill document=<board> layer=<copper> start=x,y end=x,y [net=<name>]
place_board_region document=<board> layer=<copper> corners=x,y;x,y;x,y.. [net=<name>]
place_board_polygon_pour document=<board> layer=<copper> corners=.. [net=<name>]
place_board_keepout document=<board> layer=<copper or keep-out> corners=.. [forbids=<kinds>]
place_board_pour_cutout document=<board> layer=<copper> corners=..
```

- Points and corners are mm in the edit frame (see "Board coordinates"),
  and are not moved onto the grid. A Fill is the rectangle
  between `start` and `end`; the other areas take three or more `corners`.
- `layer` is a layer name (`TopCopper`, `Inner1Copper`, `TopKeepout`). A
  copper area or a cutout takes one of the board's copper layers; a keepout
  takes a copper layer or a keep-out layer, which stands for its copper
  layer. Any other layer, or a copper layer the board's stack does not have,
  is refused, as is an outline that encloses no area.
- `net` names a board net (in any case), or is empty for no net. Left out,
  the area takes the net of the copper under its corners, as a click does.
  A net the board does not have is refused. A keepout and a cutout have no
  net.
- `forbids` (a keepout only, #4355) names what the keepout keeps out, kind
  names separated by commas: `routing` (tracks), `vias`, `copper` (tracks,
  vias and pads), `pours`, `smd_pads` (surface pads), `th_pads` (drilled
  pads), `drilling` (vias and drilled pads on every layer) and
  `components` (part bodies). Left out, the keepout keeps out all copper,
  as before; `routing,vias,copper,pours` is that same all copper and is
  stored as Properties stores it, as no set (#4357). An unknown name, an
  empty list, or `forbids` on another area is refused.
- The answer is `{"document", "id", "kind", "layer", "net", "net_name",
  "revision", "zone"}`: `kind` is `fill`, `region`, `pour`, `keepout` or
  `pour_cutout`, and `zone` the area as stored. A keepout's answer also
  has `forbids`, the kinds it keeps out by name. A pour's answer also has
  `fill`, its copper as `repour_all` reports each pour (`zone`, `filled`,
  `pieces`, `area_mm2`, `islands_removed`, ...).

Without operands, in a window, each command arms its tool, as before.

## Pads, strings, arcs and dimensions of a board

What the board's click tools make, from operands (#4418): the origin moved,
a free pad, a string, a track arc or a dimension added, and the pours of a
layer sliced. Each is one undo step on the open board `document` names, the
same object a click with the same values makes, and is on the agent channel.
The tools' own ids (`place_board_pad`, `set_board_origin`, ...) only arm a
tool in a window.

```text
move_board_origin document=<board> at=x,y
add_board_pad document=<board> at=x,y layer=<layer> [designator=..] [size=<w>,<h>] [hole=<mm>] [shape=<shape>] [degrees=<d>] [net=<name>]
add_board_string document=<board> at=x,y layer=<layer> text=.. [font_size=<mm>] [degrees=<d>]
add_board_arc document=<board> layer=<layer> start=x,y through=x,y end=x,y [width=<mm>] [net=<name>] [end_cap=round|square|flat]
slice_board_pours document=<board> layer=<copper> start=x,y end=x,y
add_board_dimension document=<board> kind=<kind> layer=<layer> <what it measures> [width=<mm>] [font_size=<mm>] [precision=0..6]
```

- Points are mm in the edit frame (see "Board coordinates"), and are not
  moved onto the grid. `at` of `move_board_origin` counts from the origin the
  board has now; points given afterwards count from the new one.
- `layer` is always named: the person's active layer is not read. A pad on
  `TopCopper` or `BottomCopper` is a surface pad of that side and takes no
  `hole`; on any other layer it is a through-hole pad.
- `shape` is `circle`, `rect`, `oval` or `roundrect`. A `circle` pad has two
  equal sizes, and a hole fits inside its pad.
- `net` names a board net, or is empty for no net. Left out, a pad takes the
  net of the copper under it and an arc the net under its start, as a click
  does. An arc off copper takes no net.
- What a dimension measures depends on its `kind`:
  - `aligned`, `horizontal`, `vertical`: `start`, `end` and `at`, where its
    line passes.
  - `radial`, `diameter`, `center_mark`: `target`, the id of an arc, a circle
    or a round pad (with `pad_hole=true`, that pad's round hole), and `at`,
    the side it runs to. A centre mark may leave `at` out.
  - `angular`: `target=<edge id>,<edge id>`, two tracks or straight lines,
    and `at`, where its arc passes.
  - `baseline`, `datum`: `points=x,y;x,y;..`, the base or origin first.
  - `leader`: `points`, its tip first and where its text goes last, and
    `target`, the id of what it points at. Without `target` it follows
    nothing, even with its tip on an object, and `follows` in the answer is
    empty. Its text is set in Properties.
- A dimension's look starts from the project's dimension defaults, else the
  built-in ones, never from the person's Preferences.
- The answers: `move_board_origin` gives `{"document", "origin", "changed"}`,
  `origin` in the board file's own mm with Y down; a pad, string or arc gives
  `{"document", "id", "kind", "layers", "net", "revision"}`; a dimension
  `{"document", "id", "kind", "layer", "follows", "values", "revision"}`; a
  slice `{"document", "layer", "cut", "added", "locked", "revision"}`, where
  `locked` lists the locked pours the line crosses, which stay whole.
- Where a click does nothing, the command is refused with the reason: a slice
  that cuts no pour, three points that make no arc, a dimension that measures
  nothing, a layer that takes no string.

## Board outline

`set_board_outline` (#4092) gives the open board `document` names its
outline from numbers, as one board undo step, on the command channel. It
needs no file (`import_dxf_outline` reads a DXF file) and no lines drawn
first (`board_shape_from_selection` makes the selected lines the outline
and leaves them on the board).

```text
set_board_outline document=<board> corners=x,y;x,y;x,y..
set_board_outline document=<board> start=x,y end=x,y
```

- Corners are mm in the edit frame (see "Board coordinates"). `corners`
  is a polygon of three or more corners in order, either winding; the last
  joins back to the first, which is not repeated. `start` and `end` are the
  opposite corners of a rectangle, stored as four corners from `start`.
  One form per call.
- The answer is `{"document", "revision", "outline", "corners", "size_mm",
  "replaced"}`: `outline` the stored corners as `[x, y]` pairs in the edit
  frame, `size_mm` the width and height of their bounding box, `replaced`
  whether the board had an outline before.
- Refused, changing nothing: fewer than three corners ("`corners` takes
  three or more corners x,y;x,y;x,y"), a corner that is not a finite number,
  a corner repeated next to itself or the first repeated as the last
  ("`corners` repeats the corner <x>,<y>"), edges that cross ("the outline
  crosses itself near <x>,<y> mm"), corners on one line or a rectangle with
  no width or height ("the outline encloses no area"), both forms or
  neither, `start` without `end`, a corner the board file cannot store, and
  a board whose sketch owns the outline.

Rounded corners are not taken: the outline stores straight edges only, and
the command has no corner radius operand (#4069, `docs/DECISIONS.md`,
2026-12-21).

## Placing footprints on a board

These edits put a component of the board `document` names in place, by id
(#2936). The footprint is named by `id` (its uuid), `designator`, or `ids`
(a list), exactly one of them. `ids` names each footprint by uuid or by
designator, mixed in one list (`ids=J1,U1,<uuid>`), the designator found as
`designator` finds it; a footprint named twice counts once. A designator no
footprint carries is refused with its name (`no component on the board is
named J9`), and one several footprints share with their uuids (`several
components on the board are named R1 (<uuid>, <uuid>); name one by its
uuid, or annotate the board first`). The same list form is taken by
`change_footprint` and `arrange_in_box`; `commands --json` marks these `ids`
with `"designators": true`. Points are in the edit frame (see "Board
coordinates"). Each command is one board undo
step; a locked footprint refuses the whole edit with the reason (`U2 is
locked`) and nothing changes.

```text
set_footprint_position document=<board> id=<uuid> at=x,y
set_footprint_position document=<board> ids=<uuid or designator>,.. points=x,y;x,y
set_footprint_rotation document=<board> id=<uuid> degrees=<degrees> [snap=true|false]
set_footprint_side document=<board> id=<uuid> side=top|bottom
```

- `set_footprint_position` moves the footprint's origin to `at` as a drag
  does: the track ends on its pads follow, bent by `corner` (`90`,
  `45_start`, `45_end` or `any_angle`, as for the route commands; `45_end` when
  left out, as for the route commands since #3495, whatever the window's
  corner rule is). With `ids`, `points` holds one point per id in the same order, and
  the whole list is one undo step; a track between two listed footprints
  follows both.
- `set_footprint_rotation` turns each footprint about its own origin to the
  rotation the Component view's Rotation row sets; the tracks on its pads
  stay, as they do for a rotation in the window. `degrees` is any angle
  within ±360 (`45`, `-30`), named as every free-angle operand is (#3027);
  the old `rotation` operand is refused on this command
  (`` `set_footprint_rotation` takes no operand `rotation` ``), while the
  commands that take right angles only keep `rotation`. `degrees` is
  read as the Rotation row reads it and stored in 0..360 (`-90` reads back as
  `270`); its pads, courtyard and silkscreen turn with it, and DRC checks the
  part turned. `snap=true` rounds the angle to the board angle step (Board
  Properties ▸ Grid Manager ▸ Angle step, #3672) as the Rotation row does:
  the nearest multiple; after the angle is taken into 0..360, a tie goes
  to the larger multiple (`359` on a 15° step is `0`). With the step Off, `snap=true` keeps the angle
  exact; without `snap`, or with `snap=false`, it is always exact.
- `set_footprint_side` flips each footprint onto that side about its origin,
  as the Component view's Layer row does.

The answer is the footprint after the edit, with the board and whether
anything changed; with `ids` the footprints are listed under `footprints`.

```json
{"id": "<uuid>", "designator": "R1", "position": {"x": 20.0, "y": -15.0},
 "rotation": 90.0, "side": "bottom", "document": "<board path>", "changed": true}
```

When `set_footprint_position` drags copper (docs/DECISIONS.md,
2026-12-20), its answer adds `dragged`: each track and copper arc the move
moved or bent, for every footprint named, as `{"id", "net"}` (`null` for no
net). Dragged copper that now touches copper of another net (a new DRC
short on it: the board is checked before and after the move, since the
dragged copper keeps its ids) is said as a WARN line in Messages, one per
track or arc and short, naming it and the nets. A move that drags nothing
answers as above, without `dragged`. The check runs off the UI thread
(#4114): the move lands at once, and a move that drags copper answers once
the check lands, with `dragged`, its WARN lines in that reply's Messages.
When the board was closed or changed by then, no WARN line is said and the
answer adds `"drc": null` and `drc_reason`, as the route commands' do.

Without operands (the palette, a key) each says to drag the footprint or to
use the Component view.

## Footprint assignment

A part's footprint and a board footprint are set from a library footprint
(#2937), written `footprint=<library>:<footprint>`: the library by its id,
path or name, the footprint by its id or name in that library. The
footprint's pads are read from the library first, then the edit runs as its
window does. Each edit is one undo step.

```text
assign_footprint document=<sheet> id=<part uuid> footprint=<library>:<footprint>
change_footprint document=<board> id=<uuid> footprint=<library>:<footprint> [unmatched=refuse|keep]
query_footprint_assignments document=<project or sheet>
```

- `assign_footprint` sets the footprint of the part (`id`, `designator` or
  `ids` on that sheet) through Tools ▸ Assign Footprints' Apply: every unit
  of the part on the sheet, as one undo step. The part's own library row
  must offer the footprint, as in the dialog. The answer is
  `{"document", "footprint", "changed", "parts": [{"id", "designator",
  "footprint"}]}`.
- `change_footprint` swaps each named board footprint for the library one
  as the footprint picker does: the position, rotation, side, designator,
  value and pad nets (by pad number) stay, and each linked schematic part on
  an open sheet takes the same footprint in the same undo step. The answer
  is `{"document", "footprint", "changed", "footprints": [..as above..],
  "parts_not_updated": [designators], "pads_dropped": ["R1.1", ..]}`.
  `unmatched` is what an old pad no new pad takes over does: `refuse` (the
  default) refuses the swap naming those pads; `keep` makes the swap, lists
  them in `pads_dropped` and says them, and the parts whose sheet could not
  follow, in Messages. The footprint picker's Swap is this command with
  `unmatched=keep` and the selection as `ids`. Without operands it opens
  the footprint picker for the selection, as before.
- `query_footprint_assignments` answers `{"document", "parts":
  [{"id", "sheet", "designator", "value", "footprint", "binding",
  "resolves"}], "sheets_not_open"}` for the open sheets of the project (or
  the one sheet named). `binding` is the library footprint the part is
  built with, `null` when its footprint text was typed over; `resolves` says
  whether an open library has it.

A footprint that is not in the library is refused with the reason. One
whose pads do not cover the part is refused with the pins it lacks
(`R1 pins 1, 2`), and a board footprint whose old pads the new one lacks
with those pads (`R1.1, R1.2`) unless `unmatched=keep`; nothing changes.

## Rooms and placement

The rooms of a board (#2457, `docs/PCB_ROOMS.md`) and Auto Place in Rooms
(#2941) run from operands on the open board `document` names. Each is one
board undo step and needs the `edit` capability; none writes a file.
Coordinates are board mm in the edit frame (see "Board coordinates",
#2985); a point is
`[x, y]`, and a rectangle's outline is answered by its lower-left corner.
A refusal names what is wrong (`room` not on the board, `side` not top, bottom
or both, an outline without area) and changes nothing.

```text
place_board_room document=<board> (start=x,y end=x,y | corners=x,y;x,y;x,y..) [name=<name>] [sheet=/<uuid>..] [side=top|bottom|both]
create_rooms_from_sheets document=<board> [margin=<mm>] [shape=around_parts|even_grid] [side=..] [move_parts=true] [keep_parts_inside=true] [replace=false] [rooms=<name>,..]
arrange_in_room document=<board> room=<name or uuid>
set_board_room document=<board> room=<name or uuid> [start=x,y end=x,y | corners=x,y;x,y;x,y..] [locked=true|false] [dry_run=true]
auto_place document=<board> [rooms=<name or uuid>,..] [weights=connection:3,thermal:1,separation:2,edges:5] [thermal_gap=<mm>] [separation_gap=<mm>] [marks=<designator>:<role>,..] [dry_run=true]
```

A room in an answer is `id`, `name`, `sheet` (the placement path, or
`null`), `channel` (or `null`), `side`, `outline` (`{"shape": "rectangle",
"x", "y", "width", "height"}` or `{"shape": "polygon", "corners": [[x, y],
..]}`), `area_mm2`, `color`, `keep_parts_inside`, `margin_mm`, `locked` and
`parts`: each member as `id`, `designator` and `inside` (its body inside the
outline shrunk by the margin). A moved part is `id`, `designator`, `from`
and `to`.

- `place_board_room` answers `document` and the `room` it placed. Without
  `name` it is `Room N`, the lowest free number; a name the board already
  has is refused. `sheet` links the room to a sheet placement, so the parts
  of that sheet and the sheets below it are its members. An outline with
  no area is refused, and so is one the board file cannot store: a corner,
  or a rectangle's width or height, beyond its range (#3044).
- `create_rooms_from_sheets` reads the sheets of the board's project off
  the UI thread, as `check_erc` does, and answers once the rooms are made:
  `document`, `rooms` (each room made), `moved` (the parts packed into
  their rooms), `kept` (names of rooms already on the board that were
  kept), `replaced` and `unread_sheets` (each sheet that could not be read
  and changes no room, as `{"path", "reason"}`, with `size` and `limit` in
  bytes for one over the size limit). Its options are the dialog's, with the dialog's
  defaults; `margin` is above zero. `rooms` makes only the rooms it names
  (a sheet placed N times has rooms `<sheet>_CH1`..`<sheet>_CHN`). While a
  sheet the rooms need is missing, cannot be read, is over 64 MiB, lies
  outside the project folder (also through a link) or is placed from outside
  its folder, the command is refused and changes nothing, also when `rooms`
  names only others; the reason names the first 20 such sheets and why, and
  counts the rest. Which sheets the rooms need: `docs/PCB_ROOMS.md`, "Create
  Rooms from Sheets".
- `arrange_in_room` packs the room's unlocked parts inside it, as Arrange in
  Box packs, clear of its locked parts and of other parts inside it. It
  answers `document`, `room`, `moved` and `outside`: the designators of
  the parts that did not fit, which go in rows below the room.
- `set_board_room` moves or reshapes a room, or locks or unlocks it, as one
  undo step, through the engine's `MoveRoom` and `EditRoom` as dragging the
  room and its corners do. `start` and `end` (or `corners`) are the room's
  new outline, in the board's frame as `place_board_room` takes it. When the
  outline's lower-left corner is not where the room's is, the room moves
  there and **carries its unlocked member parts by the same distance**; a
  new size or shape then leaves the parts where they are, so a room dragged
  across the board takes its parts along and one resized on the spot does
  not. Locked parts stay. `locked=true` or `false` sets the room's lock; the
  lock is set last, so a call can place a room and lock it. A locked room
  refuses a new outline, with nothing changed (unlock it first); that is a
  call of its own. At least one of an outline and `locked` is needed.
  Answers `document`, `dry_run`, `changed` (`false` when the room is as
  asked: no undo step is made), the `room` as it is left and `moved`, each
  part carried. With `dry_run=true` the room and `moved` are what a run
  would leave, and nothing changes. A part of the room that is outside it
  stays outside; `arrange_in_room` packs it in. Capability `edit`; an edit
  list refuses it, as it does the other rooms commands (AGENT_EDITS.md).
- `auto_place` places the unlocked parts of each room inside it, one at a
  time, where the weighted score is lowest; it only places parts, it routes
  nothing, and it neither turns nor flips a part. The priorities are
  `connection` (parts that share nets close together), `thermal` (parts
  marked `hot` keep `thermal_gap`, 5 mm by default, from each other and from
  parts marked `heat_sensitive`), `separation` (parts marked `noisy` keep
  `separation_gap`, 10 mm by default, from parts marked `sensitive`) and
  `edges` (connectors near the board edge). A weight left out is 1; 0 turns
  a priority off. A part's marks are the words of its `Placement` property;
  a part marked `connector`, or with designator J, P or CN and a number, is a
  connector. `marks=U3:hot,U5:quiet` names parts' roles for this call
  only, in the same words (`quiet` is `sensitive`); a part named twice plays
  both. A marked part plays exactly the roles its marks give, in place of
  those of its `Placement` property (a designator J, P or CN and a number
  still makes it a connector); parts not named keep theirs. The marks count
  by the weights as the properties do: a weight of 0 turns what a mark asks
  off. Nothing is written to the board, so the parts' properties are as they
  were and one undo takes back the moves alone. A designator no part has,
  or more than one part has, or a word that is no role refuses the call, and
  the answer lists the `marks` it ran with (`id`, `designator`, `roles`).
  Locked parts and parts of rooms not named stay and are kept
  clear of, as are keepouts that forbid components; parts keep the 0.5 mm
  arrange gap. The answer is `document`, `dry_run`, `rooms`, `weights`,
  `gaps_mm`, `moved` (each with `room`, `rotation` and `side` too),
  `not_placed` (`id`, `designator`, `room` and `reason`: `no_space` or
  `unreadable`; such a part stays where it is) and `score`: `before` and
  `after`, mm per priority, lower is better. The same board and weights give
  the same placement. With `dry_run=true` nothing changes.

```
{"id": "auto_place", "args": {"document": "board.snxpcb", "weights": "connection:3,edges:5", "dry_run": true}}
```

## Board against schematic

```text
check_board_against_schematic document=<board, or a sheet or the file of its project>
apply_board_schematic_differences document=<same> [to_board=<id>,<id>] [to_schematic=<id>,<id>] [expect_revision=<n>]
```

`check_board_against_schematic` (#2462) is Compare Board with Schematic as
a query: the same reads, the same report and the same default directions as
the dialog ([UPDATE_PCB.md](UPDATE_PCB.md), "Compare Board with
Schematic"), answered as JSON once the reads land. It changes nothing and
opens no dialog. A board names the project that lists it as its `pcb_file`;
a sheet or the project file names its project, and the board is the one the
project lists. The board must be open (`open_document path=<board>` first);
a project with no board or no root sheet is refused with the dialog's
reason. Capability `read`.

```bash
signex-cli run demo.snxprj --keep-going < compare.jsonl
# {"id": "open_document", "args": {"path": "demo.snxpcb"}}
# {"id": "check_board_against_schematic", "args": {"document": "demo.snxpcb"}}
```

```json
{"board": "/abs/demo.snxpcb", "project": "/abs/demo.snxprj",
 "revision": 12, "matches": false, "summary": "3 differences",
 "compared": {"parts": 2, "nets": 0, "footprints": 3},
 "count": 3,
 "kinds": {"missing_on_board": 0, "extra_on_board": 1, "net_difference": 0,
   "footprint_mismatch": 0, "value_change": 2},
 "differences": [
   {"id": "5f0c2a9e41d7b3c8", "kind": "extra_on_board",
    "object": {"designator": "TP3"}, "label": "TP3",
    "schematic": null, "board": {"value": "TestPoint", "footprint": "TP_1mm"},
    "fixes": [{"direction": "update_pcb", "action": "remove_from_board", "opt_in": false},
      {"direction": "update_schematic", "action": "add_to_schematic", "opt_in": false}],
    "blocked": [],
    "default": "skip", "waits": false, "removes_from_board": true,
    "removes_from_schematic": false,
    "board_item": "<footprint uuid>", "schematic_part": null,
    "schematic_net": null, "board_net": null},
   {"id": "...", "kind": "value_change", "object": {"designator": "R1"},
    "schematic": {"text": "10k"}, "board": {"text": "22k"},
    "fixes": [{"direction": "update_pcb", "action": "set_value", "opt_in": false},
      {"direction": "update_schematic", "action": "take_board_value", "opt_in": false}],
    "blocked": [], "default": "update_pcb", "...": "..."}],
 "notes": ["TP7 is not linked to a part"]}
```

- `matches` is `true` and `summary` is `Board matches schematic` when there
  is no difference; otherwise `summary` is `N differences`.
- `id` names the difference in every read of the same board and design: a
  hash of the change list keys it pairs (footprint, pad, part and net ids,
  never its place in the list). It is what the apply form takes.
- `kind`: `missing_on_board`, `extra_on_board`, `net_difference`,
  `footprint_mismatch`, `value_change` (designators are value changes, as in
  the dialog). `object` is `{"designator"}`, `{"net"}` or a pin
  `{"designator", "pad"}`.
- `schematic` and `board` are the two sides: `null` when the object is not
  on that side, `{"text"}`, a part `{"value", "footprint"}`,
  `{"no_net": true}` for a pad on no net, or `{"unlinked": true}` on the
  board side of a `link_footprint` row: the footprint is there, its link to
  the part is not.
- `fixes` lists the directions the row allows and what each does
  (`add_to_board`, `link_footprint`, `remove_from_board`, `add_net`,
  `remove_net`, `rename_net`, `move_pin`, `connect_pin`, `disconnect_pin`,
  `swap_footprint`, `take_board_footprint`, `set_value`, `take_board_value`,
  `set_designator`, `take_board_designator`, `add_to_schematic`,
  `remove_from_schematic`), each with `opt_in`; `blocked` the directions it
  does not, with the reason in the dialog's words. Update schematic on a
  Missing on board, Extra on board or pin row (#2691) adds the board-only
  part to the root sheet by the page's right edge (#3509), removes the part
  the board lacks, or moves the pin
  to the board's net (`move_pin`, `connect_pin`, `disconnect_pin` then name
  what happens to the schematic pin); a link row and a net-table row
  (`add_net`, `remove_net`, `rename_net`) have none, and name why under
  `blocked`, as the pin rows carry their change. `default` is the dialog's
  starting choice, never an Update
  schematic of those rows; `waits` is true for a row whose change needs a
  row that starts skipped. `removes_from_schematic` is true for a row whose
  Update schematic deletes a part. Removal is opt-in per row (#3509): its
  `update_schematic` fix has `opt_in: true`, and naming the row in
  `to_schematic` is the opt-in; no other fix needs one. A footprint placed on the board without
  a part is an `extra_on_board` row (#3394) whose `update_pcb` is under
  `blocked` ("placed on the board without a part; Update PCB keeps it")
  and whose `removes_from_board` is false.
- `board_item` (a footprint uuid), `schematic_part` (`sheet` as the
  placement path, `symbol` uuid), `schematic_net` and `board_net` say where
  the difference is on each side.
- `notes` are the notes of both change lists, as Export report… words them.

`apply_board_schematic_differences` (#2462) is the dialog's Apply for the
rows named: each id in `to_board` takes Update PCB, each in `to_schematic`
Update schematic, and every other row is skipped. The PCB side is one
labelled board undo step ("Compare Board with Schematic") and the schematic
side (values, designators, parts added or removed, pins moved) entries
across its sheets, as from the dialog; Messages gets the dialog's line. All
of them, with the board links step of a part added under a new uuid, are one
undo group (#4146): one Undo, on the board or on a sheet, takes the whole
Apply back and one Redo brings it back, and the reply names it as `group`.
A schematic side or links step refused after the board step landed takes
that board step back, leaving nothing in either history, and says so.
Naming a deletion in `to_board` or `to_schematic` is its confirmation. It
is refused, with nothing applied, when no id is named, an id is unknown
or named twice, a direction is one the row does not allow (its `blocked`
reason, for example a pin whose wire also connects other
pins), a row named
`to_board` needs a row that is not named, the board is not at
`expect_revision` (the `revision` the check answered, of the board only: a
change of the sheets alone does not move it), the board or a sheet
the read used changed since, a closed sheet changed on disk, a branch switch
or a reload runs or came before the change ("Answers of one state"), or the
board is read-only. Naming a footprint row can change the net rows; a net row named
with it whose id changed is refused, so apply the footprint rows first, then
check again. Capability `edit`; it cannot be one of the edits of an
`apply_edits` list.

```json
{"board": "/abs/demo.snxpcb", "read_at": 12, "revision": 13,
 "to_board": ["<id>"], "to_schematic": ["<id>"], "removed_from_board": [],
 "removed_from_schematic": [],
 "board_changes": 1, "schematic_changes": 1, "sheets": 1}
```

`board_changes` and `schematic_changes` count the change list rows applied
each way (a row of the report can carry more than one), `sheets` the sheets
the schematic side changed, `revision` the board's revision after it. A
board-only part added under a uuid its footprint's link does not name is
linked on the board by the same apply, which counts as a board change
(#3509).
`removed_from_schematic` lists the rows whose part was deleted from the
schematic.

## Board status

```text
board_status document=<board>
```

`board_status` (#2460) answers the numbers the board's status bar shows,
read from the same state, with the counters the bar does not show yet. It
changes nothing. Capability `read`.

```json
{"board": "/abs/demo.snxpcb", "revision": 12,
 "parts": {"total": 24, "off_board": {"count": 2, "ids": ["<uuid>", "<uuid>"]}},
 "connections": {"total": 46, "routed": 38, "unrouted": 8},
 "unrouted_nets": 3,
 "drc": {"ran": true, "violations": 4, "waived": 1, "edits_since": 2, "stale": true,
   "finished_at": "2026-12-20T10:15:02.120Z"},
 "routed_length_mm": 512.4,
 "schematic": {"matches": false, "differences": 3, "summary": "3 differences",
   "revision": 12}}
```

- `connections` are the status bar's Routed and Unrouted counts (a net
  needs one connection fewer than its pad islands; a connection a pour will
  make counts as unrouted). `unrouted_nets` is the number of nets with an
  unrouted connection.
- `parts.off_board`: the footprints whose body (the courtyard outline, else
  the box of the pads) reaches outside the board outline, the parts the DRC
  rule `builtin::part_outside_board` reports, one function deciding both
  (`docs/DRC_RULES.md`); Update PCB stages a new part beside the board, so
  it counts here until placed. A part whose body cannot be measured counts
  too. `null` for a board without an outline. The layout plan's "placed"
  (`layout_plan_status`, "Layout plan") makes the same test against the
  outline, and also takes a part inside its room for the rooms the plan
  names.
- `drc` is the last DRC run of the board, from Run DRC or from a
  `check_drc` of the open board (#4093): `violations` counts every
  finding of the report whose rule is on, the waived ones too, not only
  the rows the DRC panel lists; `waived` how many of those are waived
  (#2986). A finding of a rule switched `off` counts in neither (#3044).
  `edits_since` is the board's edits since the run; `stale` is true when
  the board, its project's net classes or the rules the check applies
  changed since (#4259), as the DRC panel and `layout_plan_status` read
  it. `finished_at` is when the run landed (RFC 3339, UTC), so a reader
  can tell which run it sees. Before any run
  `ran` is `false` and `finished_at` is `null`. `board_status` itself
  does not run DRC: run `check_drc` (or `run_drc`) for that.
- `routed_length_mm` sums the routed length of every named net, as
  `query_board_nets` gives it per net.
- `schematic` is the board against its schematic, the count
  `check_board_against_schematic` answers: the answer comes once that read
  lands. A board in no open project, or one whose project has no root
  sheet, answers at once with `"schematic": null`.

Known limits: the status bar does not show the off-board, waived, schematic
and routed length counters yet; `board_status` reads them now.

## Layout plan

A board keeps a layout plan (#2942): the settings of its layout stages, in
the order a design runs them, so a script does not pass them on every
command and a person can read what a script used. It is saved with the
board and changed only by `layout_plan_set`, one undo step per call (the
window's Undo takes it back too).

```text
layout_plan_get document=<board>
layout_plan_set document=<board> stage=<stage> [<setting>=<list>]... [remove=true]
layout_plan_status document=<board>
```

| Stage | Setting | Holds |
|---|---|---|
| `placement` | `weights` | the weight of each auto-place priority, `<priority>:<weight>` (`connection`, `thermal`, `separation`, `edges`; a number, 0 or more) |
| `placement` | `rooms` | the rooms whose parts are placed, by name; none places every part |
| `placement` | `keep` | the parts left where they are, by designator |
| `routing` | `nets` | the nets to route, in order; `class:<name>` stands for every net of a net class; none routes every net |
| `routing` | `skip` | the nets left unrouted |
| `pours` | `pours` | the pours to fill, by uuid, in fill order; none fills every pour that is not shelved |
| `checks` | `rules` | the DRC rule ids that must pass (`builtin::clearance`, `user::<name>`); none is every rule |
| `checks` | `requirements` | the project requirement ids that must pass |

- Each setting is a comma list. A setting given replaces that setting, one
  left out keeps it, and an empty value clears it; `remove=true` clears the
  whole stage. A setting of another stage, a stage that is not one of the
  four, an entry listed twice, a priority or weight that does not read, a
  pour that is no uuid and a built-in rule this build does not have are
  refused, and nothing changes. A room, part, net, net class, pour or
  requirement the board or its project does not have is kept and named in
  `warnings`: a plan may be written before the board has them.
- `layout_plan_get` and `layout_plan_set` answer with the plan:

```json
{"document": "/abs/demo.snxpcb", "revision": 7, "empty": false,
 "stages": [
   {"stage": "placement", "set": true,
    "settings": {"weights": {"connection": 3.0, "edges": 5.0}, "rooms": [], "keep": ["J1"]}},
   {"stage": "routing", "set": true,
    "settings": {"nets": ["class:Power", "GND"], "skip": []}},
   {"stage": "pours", "set": false, "settings": {"pours": []}},
   {"stage": "checks", "set": false, "settings": {"rules": [], "requirements": []}}],
 "warnings": ["net class `Power` is not in the project"]}
```

  `layout_plan_set` adds `stage` (the stage it set) and `changed` (`false`
  when the values were already those, and then no undo step is made).
- `layout_plan_status` answers how far each stage is:

```json
{"document": "/abs/demo.snxpcb", "revision": 7, "drc_current": false,
 "stages": [
   {"stage": "placement", "set": true, "state": "done", "reasons": [], "parts": 12, "placed": 12},
   {"stage": "routing", "set": true, "state": "failing",
    "reasons": ["net `GND` has 2 connections to route"], "nets": 4, "routed": 3},
   {"stage": "pours", "set": false, "state": "done", "reasons": [], "pours": 1, "filled": 1},
   {"stage": "checks", "set": false, "state": "not_started",
    "reasons": ["the board has no DRC run since its last change; run check_drc or run_drc"],
    "findings": 0, "waived": 0}],
 "next": "routing"}
```

  `state` is `not_started`, `done` or `failing`; `reasons` says why a stage
  is not done (at most 20 items named, then `and <n> more`), and `next` is
  the first stage not done (`null` when all are). A stage with nothing in
  scope is `not_started`, never `done`. A stage that names something the
  board or its project does not have is `failing`, and its first reasons say
  what.
  - placement: each part in scope (every part, or the parts of the rooms
    named, less the parts kept) is placed when its body lies inside the
    board outline, or inside its room shrunk by the room's margin. `failing`
    when some are placed, `not_started` when none is or the board has no
    outline.
  - routing: each net in scope (every net with two pads or more, or the nets
    and classes named, less the skipped ones) is routed when copper joins
    all its pads. `not_started` while no net in scope has a track or a via.
  - pours: each pour in scope is done when it fills (not shelved, not
    unfilled). `not_started` while none fills.
  - checks: reads the board's last DRC run, only when it ran on the board as
    it is now (`drc_current`; a `check_drc` of the open board or Run DRC,
    `run_drc`, makes one). Each open
    finding of a rule in scope (a waived finding is not open, a lapsed one
    is) fails the stage. A requirement named keeps the stage from `done`:
    the status does not run `check_requirements`; run that for them.
- Setting the plan, and the window's Undo or Redo of that step, keeps the
  board's DRC run current: DRC does not check the plan.
- The board must be open. `layout_plan_get` and `layout_plan_status` are
  queries (capability `read`); `layout_plan_set` needs `edit`. All three
  are on the agent channel, and an edit list (`apply_edits`) refuses
  `layout_plan_set`: run it as its own command.
- File form: `[board_options.layout_plan]` in the `.snxpcb`, one sub-table
  per stage that sets anything, each setting under its operand name. A board
  with a plan writes `snxpcb/1.12`; a board without one keeps its token,
  byte for byte ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)).

```toml
[board_options.layout_plan.placement]
keep = [
    "J1",
    "H1",
]

[board_options.layout_plan.placement.weights]
connection = 3.0

[board_options.layout_plan.routing]
nets = [
    "class:Power",
    "GND",
]
```

Known limits:

- The commands that would use the plan when their operands leave a setting
  out (auto-place, routing, repour) do not read it yet.
- The plan has no panel in the window; it is read and set by these commands.

## BOM and part search

The priced BOM, the alternate parts of a BOM line, the parametric part
search and the swap of a placed part (#2938, #1297). Prices, stock and
lifecycle states come from what the open libraries cached; nothing here
fetches a price. `query_bom` and `search_parts` are queries (capability
`read`); the alternate edits and `change_component` change a project or a
sheet in memory (capability `edit`) and reach the disk only through a save.

```text
query_bom document=<project, sheet or board> [quantity=<boards>] [currency=<code>] [variant=<name>]
bom_add_alternate document=<project> line=<key> library=<id, path or name> part=<row id or part number>
bom_remove_alternate document=<project> line=<key> library=.. part=..
bom_set_alternate_order document=<project> line=<key> library=.. part=.. position=<n>
search_parts [query=<words> or a JSON list of them] [value=..] [package=..] [tolerance=..] [rating=..]
             [min_stock=<n>] [quantity=<n>] [refresh=false] [limit=<n>]
change_component document=<sheet> id=<part uuid> library=<id, path or name> part=<row id or part number>
```

### `query_bom`

The project's BOM grouped as the BOM export groups it (every sheet, each
placement of a child sheet once, closed sheets read off the UI thread, the
parts the project's board leaves out not listed), priced for a build of
`quantity` boards (default 1) as `bom_cost` prices it: each line buys its
fitted quantity times `quantity`, at least the distributor's minimum order,
at that quantity's price break, rounded to cents. `variant` is a variant of
the project, or `Base`; without it the project's active variant is used. The
BOM follows the project's variant settings for that variant (a fit or a value
set in the Variant Manager) and reads the project's parameters and name, as
the BOM export does; a value that reads `active_variant` reads the variant
built, as print and PDF do, not the project's active one. The requirements
check, `query_rail_budget` and the generated design report build their parts
lists the same way. The answer comes when the build lands:

- `project`, `variant` (`null` for the base design), `source` (`cache`),
  `quantity`, `currency` (upper-cased, `null` when not given) and `warnings`
  (sheets or a board that could not be read).
- `lines`, each with `key` (what the alternate edits name the line by: its
  library row `<library id>/<row id>`, else `mpn:<MPN>`; `null` for a line
  with neither), `designators`, `quantity` (fitted per board),
  `build_quantity`, `name`, `value`, `footprint`, `description`,
  `library_row`, `mpn`, `price` (the line's part priced for the build:
  `distributor`, `currency`, `unit_price`, `extended_price`, `buy_qty`,
  `stock`, `age`; `null` without a cached price), `unpriced` (`no_price` or
  `other_currency` when the line is left out of the total, else `null`),
  `alternates` (each `row` and its `price` for the build, or `null`) and
  `served_by`: when the line's part has no price, a price only in another
  currency, or less stock than the build needs (`reason`: `no_price`,
  `other_currency`, `no_stock`), the first alternate that has a price and the
  stock, with its `price`; else `null`.
- `totals` (the counted lines' cost for the build, per currency), `total` and
  `unit_cost` (the build's cost and the cost per board, when every line is
  counted in one currency, else `null`), `known_total` (the counted lines'
  cost when some line is not, else `null`) and `unpriced` (the designators of
  each line left out). A line with no price in the currency is reported here,
  never counted as zero; the total stays the part's own price, not the
  alternate's.

### Alternates

A BOM line lists alternate parts, library rows in order of preference,
stored in the project file under `bom_alternates` (no format token change;
skipped when there are none). Each edit is one step of the project's
General history (Undo in the Project tab takes it back), marks the project
unsaved, and answers `{line, alternates, changed}`. `line` is the `key`
`query_bom` answers; `library` and `part` name the row as `place_component`
does, or, for a library that is not open, by the library id and the row id.
`position` is 1 for the most preferred. An alternate already listed, the
line's own part, an alternate not listed and a position past the list are
refused with the reason. On a project file an extension's lease hook holds
([EXTENSION_API.md](EXTENSION_API.md), "Document lease hook") every edit is
refused with the reason, also one that would change nothing; `changed: false`
only says there was nothing to change. The BOM export's Alternates column (off
by default) lists a line's alternates.

### `search_parts`

The rows of every open library that match: `query` is read as the
Components panel reads its search words (`100n`, `4k7` and `16V` match a
parameter of that value, other words the part numbers, manufacturer and
description; case folds by the same rules whatever the window's language,
so `pic` finds `PIC16F` under Turkish too, #2986). A text word also
matches the part's category (`class`), read with its `_` as spaces, so
`regulator`, `switching` and `regulator switching` all find a
`regulator_switching` part (#4055); every word must still match. Parts that
match every word by name, description or parameter are listed first, then
the parts that needed their category for some word, each group in library
order, and `limit` counts across both. Each parameter
operand must hold too: `value` (the row's
value, as a number with a prefix and unit, else as text), `package`
(the package, case ignored), `tolerance` (at most this, `1%`), `rating`
(at least this, `16V`, read from `rating`, `voltage_max`, `power` or
`current_max`) and `min_stock` (a cached offer with that many in stock).
The answer is `source` (`cache`), `count` (how many matched), `truncated`
and `matches` (at most `limit`, default 50, up to 500), each with `library`,
`library_name`, `part` (the row id), `internal_pn`, `mpn`, `manufacturer`,
`description`, `lifecycle`, `parameters`, `stock` (the largest cached) and
`offers` (`distributor`, `currency`, `stock`, `breaks`, `unit_price` at
`quantity`, default 1, and `age`). `refresh=true` is refused: the search
never fetches; refresh the library's prices in the Library panel first.

`query` may be a JSON list of strings (`query='["10k","LM317","4,7k"]'` on
the command line, a JSON list from the command client, as `documents` is):
each query is searched alone with the same parameter operands, and the
answer is `{"queries": [{"query": "10k", <the answer above>}, ...]}`. Any
other text is one query, commas included (`query=4,7k` is a decimal comma),
and answers as above. Text that starts with `[` and reads as a JSON list of
strings is taken as a list, so a single query can never be such text. When a query finds nothing, no `value` operand was
given and its last word is a value with a prefix or unit (`100nF`, `4k7`,
`22pF`; not a bare number), the words before it are searched again, keeping
only the rows whose `value` parameter is that value (a measurement, or text
that reads as one: `0.1uF` finds a `100nF`). That answer adds
`"value_filter": "100nF"`. When no row has that value, the rows with no
`value` set (a part whose value is set when it is placed, such as a stock
resistor or capacitor) answer instead, with `"value_filter": "100nF"` and
`"value_unmatched": true`; `value_unmatched` is left out when the value
kept rows. A row whose `value` is set to another value is never listed.
When no row is left either, the plain empty answer stands. A query that
finds rows is never filtered. In a list, each query falls back on its own.

### Place or swap

A match is placed with `place_component library=<library> part=<part>`
(above), or swapped for a placed part with `change_component`: the part
`id` names on the sheet `document` names gets the row's symbol, footprint
and parameters, as the Change Component dialog's Change does with every
Keep now box ticked (unless `drop` names some): one undo step, the row read
off the UI thread first. The pins, the refusals and the answer are in
"Changing a part's component" above. Without operands, in a window,
`change_component` opens the dialog as it always did.

Over the agent channel `document=` names one of the project's sheets or its
board, as for the requirement checks; the project file itself is refused at
the agent gate.

## Library rows

```text
query_library library=<id, path or name> [part=<row id, part number, placed part id or library symbol id, or a JSON list of them>] [text=<text>] [document=<sheet or project>]
```

On the agent channel `document` is needed and names the project whose libraries
may be read; a library outside it is refused as a library that does not exist
(#3571, [AGENT_SOCKET.md](AGENT_SOCKET.md), "Library scope").

`query_library` (#2944) answers the rows of one open library as the app
holds them: no file is read and no library server is reached. `library`
names it as `place_component` does (its id, or the path of its `.snxlib`).
A relative path, such as the one the project file lists, is read against the
folder of the project `document` names (a sheet's project, or the project
itself), or the folder of a loose sheet it names. Without `document`, a
headless run reads it against the project it was started on (a loose sheet's
own folder), whichever sheet is edited; the window reads it against the edited
sheet's project (a loose sheet's own folder), or, with no sheet open, the only
open project (#4048). The library row commands below take no `document`, so
they read a relative path the second way. A path that names no open library is
refused saying whether that project declares it. In a headless run a `document`
in any other project it opened, or a loose sheet outside the folder of the file
it was started on, is out of scope for a relative path: the refusal says
"library `X` is not a library of the run's project", and nothing of the other
project is looked up or told. An id or an absolute path still names any open
library; the scope is not an access limit. On the agent
channel the base is the request's scoping project alone (see
[AGENT_SOCKET.md](AGENT_SOCKET.md), "Library scope").
Without `part` or `text` every row is listed, table by table in name order;
`part` narrows the answer to the row with that id or the one row with that
part number (internal or manufacturer), and `text` to the rows whose part
numbers, manufacturer, class or description hold it (case folded). A
library that is not open, or a part it does not have, is refused with the
reason. When `part` is no row id or part number of the library but the id of
a part placed on the sheet `document` names (the loaded sheets of the
project it names, the active one first; the active sheet without
`document`), it names the row that part was placed from, and the answer adds
`"resolved_from": {"symbol": <id>, "designator": <designator or null>,
"document": <sheet id>}`; a placed part from another library, or placed from
no row, is refused saying so. An id found on no loaded sheet `document`
names (a sheet that is not loaded, or a project) is refused saying to name
the loaded sheet. When `part` is none of those but the id of a symbol of the
library (bare, or the `<library id>:<symbol id>` key a placed symbol carries),
it names the rows that use that symbol, as their default symbol or an
alternate (#4096): one row answers as its part number would, adding
`"resolved_from": {"library_symbol": <given>}`; several rows answer as a list
does (`{"library": <library>, "parts": [...]}`, tables in name order), each
entry with that `resolved_from`; a symbol no row uses is refused:
"`<id>` is a symbol of <library> that no part uses". In a list, such a
symbol adds one entry per row. `part` may be a JSON list of strings
(`part='["R-1","C-1"]'` on the command line, a JSON list from the command
client, as `documents` is): the answer is
`{"library": <library>, "parts": [...]}`, each entry the answer that part
gets alone, or `{"part": <given>, "error": <refusal>}` for a part not
found, which does not refuse the call. Any other text is one part, commas
included (`part=4,7k`), and answers as before; text that starts with `[`
and reads as a JSON list of strings is taken as a list, so a single part
value can never be such text. It is a query on the agent channel and needs
only `read`. The
answer's `library` object is a declared path key of the row (#3568): an
attached run gets the answer only when the library's `path` lies inside its
own project folders, as for a document, and never one of another open
project's libraries.

```json
{
  "library": { "id": "<uuid>", "name": "parts", "path": "/work/demo/parts.snxlib" },
  "count": 1,
  "rows": [
    { "id": "<uuid>", "table": "R", "internal_pn": "R-1", "class": "resistor",
      "description": "", "state": "draft", "version": "0.0.1", "released": false,
      "manufacturer": "", "mpn": "RC0603-10K", "alternates": [],
      "symbol": { "library": "<uuid>", "id": "<uuid>", "version": "0.0.1" },
      "footprint": null, "parameters": {}, "revision": 42 }
  ]
}
```

`state` is one of `draft`, `in_review`, `released`, `deprecated`,
`obsolete`; `revision` is the base revision a later write of the row is
checked against (`null` for a row not read from a store).

### Writing rows

```text
library_add_row    library=<id, path or name> table=<table> part=<part number> [class=<class>] [description=<text>] [manufacturer=<name>] [mpn=<part number>] [symbol=<name or id>] [footprint=<name or id>]
library_set_row    library=<id, path or name> part=<row id or part number> [field=<field> [value=<text>]] [symbol=<name or id>] [footprint=<name or id>] [revision=<n>]
library_remove_row library=<id, path or name> part=<row id or part number> [revision=<n>]
library_set_state  library=<id, path or name> part=<row id or part number> state=draft|in_review|released|deprecated|obsolete [revision=<n>]
library_set_part   library=<id, path or name> part=<row id or part number> [manufacturer=<name>] [mpn=<part number>] [revision=<n>]
```

These are the Library Browser's own row edits (#2944). Each is committed to
the library at once, through the write path a click takes (the library's
write queue, the adapter's revision check, the re-read that follows), so a
command and a click have one behaviour. There is no pending layer and no
library undo: a library's history is its version control. A headless run
writes only a library that is open and writable, and holds `library-write`
for it (`--allow library-write`); the library's `.snxlib` is checked as a
write target, so a library outside the project folder (and the
`--allow-path` folders) or a link is refused, as is a write that names no
library; the run then writes exactly the file it checked. The agent channel does not
take them (it takes no command that names no document), so an attached run
is refused them. The library names its row as `query_library` does, and a
row can be named by a part number only when one row carries it.

- `library_add_row` adds a draft row to a table the library already has,
  with the part number `part`; `class` is `generic` when left out. `symbol`
  and `footprint` link it to a symbol and a footprint of the same library
  (#4044); one left out is not bound, as on a New Component row, and can be
  bound in the browser or with `library_set_row`.
- `library_set_row` sets one `field`, as a cell commit does: `internal_pn`
  (not empty, and not another row's), `class` (not empty), `description`,
  `manufacturer`, `mpn`, or `parameters.<name>` (a parameter that holds a
  number or a boolean keeps its type and is refused a value that is not one;
  a measurement is edited in the browser's dialog). A `value` left out is
  empty: it empties `description`, `manufacturer`, `mpn` or a text parameter.
  `symbol` and `footprint` set the row's default symbol or footprint to one of
  the same library (#4044), alone or with a `field` in the same write; a link
  left out, and every other cell, keeps its value. One of `field`, `symbol`
  and `footprint` is needed, and a `value` without a `field` is refused.
- `symbol` and `footprint` name a primitive of the library the row is in, by
  its id or by its name. A name no symbol (footprint) of the library carries
  is refused listing the names it has; a name several carry is refused
  listing their ids, to give one instead. A refused link writes nothing. A
  newly linked symbol or footprint is not pinned to a version, as on a New
  Component row; the browser's Pick pins the symbol's version.
- `library_remove_row` is the browser's confirmed Delete Row.
- `library_set_state` sets the lifecycle state.
- `library_set_part` sets the primary manufacturer part; a side left out
  keeps its value, and one of the two is needed.

`revision` is the base revision the caller read (`query_library`'s
`revision`). Given, the write is refused when the row has moved on since,
even by an earlier write of the same run. Left out, the base is the row as
the app holds it, and a write queued behind another write of this app is
built on top of it, as two quick edits of the browser are.

The answer is the row after the edit, in the shape of `query_library`
(`count` is 1; `revision` is the row's new one). `library_remove_row`
answers `count` 0, `rows` empty and the row as it was in `removed`. The
command is answered when the write has landed.

A command writes nothing and is refused with its reason, in `reason`, for:
a library that is not open, a part it does not have, a library that is
read-only, a table being renamed (the browser's own text), a stale
`revision`, an unknown `field`, an invalid `value`, a part number another row
holds and an unknown `state`.

### Libraries on a server {#libraries-on-a-server}

A project can list a library whose `.snxlib` is in `database` mode: its rows
live on a library server. A headless run opens it from the server, never as a
local copy.

- **Trust.** The run contacts a server, with a token or without, only when it
  is named by `--trust-origin <scheme://host[:port]>` on its command line
  (repeatable): every library on a server needs it, so a downloaded project
  cannot point a run at an address of its own choosing. The origin is
  compared with the library's, exactly: scheme, host and port, with a default
  port folded away (`https://h:443` is `https://h`), so `https://h:8443` does
  not trust `https://h`. The flag takes an origin and nothing more: a path,
  query or user info is refused. An origin named only in a project or library
  file is never trusted, and neither is one the person confirmed in Signex:
  a headless run uses a throwaway settings folder.
- **Which auth.** A keychain entry (`@signex-keychain:NAME`), an
  `${env:...}` reference, a token written in the file and no `auth` at all
  each need the library's origin trusted. A headless run reads an
  `${env:...}` token only from `SIGNEX_LIBRARY_TOKEN` or a variable named
  `SIGNEX_LIBRARY_TOKEN_<name>`: the file does not choose which variable is
  read, and a reference to any other name is refused before anything is read.
  Signex with a window never opens an `${env:...}` library from a file.
- **Refusal.** With no `--trust-origin`, or a different one, the library is
  not opened and no request is sent. The message names the library's origin
  and the origins the run trusts, and never a token or the value of the
  variable.
- **Write confinement.** `library-write` still applies. A local library file
  is checked as a write target (inside the project folder or an `--allow-path`
  folder). A library on a server is not: its `.snxlib` only names the
  server, so the target is the server's origin and its keychain entry, and
  the local-folder check does not apply. A library that resolves to neither
  is refused.
- **Row locks.** A row write to a library on a server takes the row's edit
  lock, writes, and releases it. A row someone else is editing is refused
  with `reason` naming them (`... is being edited by <name>`), and the row is
  not changed. A row the run holds a lock on already is written under it. A
  server that requires locks (`SIGNEX_REQUIRE_LOCKS`) takes the write because
  it locks. Adding a row takes no lock: the row is not on the server yet.

## Rendering a view

```text
render_view [document=<sheet or board>] [region=x1,y1,x2,y2] [width=<px>] [height=<px>] [theme=light|dark]
```

`render_view` (#3075) draws an open sheet or board to a PNG, headless or
through a running Signex, and answers with the image itself. Without
`document` it draws the whole extent of the active document (not the
window's camera, so a run and a window give the same image); on the agent
socket too it reads the person's active tab for this, and only reads it.
`region` is a rectangle in mm in the sheet's coordinates, or on a board in
the edit frame of "Board coordinates" (#4103), as every other board answer;
`bounds` and `region` answer in the same frame, and a board's answer
carries `"frame": "edit"`, a sheet's no `frame`;
without it the whole document is drawn with a small margin. `width` and
`height` are pixels, 1024 x 768 when left out (each side on its own: a
call that names only one keeps the other's default) and at most 4096 on a side;
the region is centred and keeps its aspect, so the image may show more of
the document in one direction. `theme` picks the Graphite light or dark
sheet colors (`light` when left out); a board keeps the dark board canvas
in both, as the editor shows it.

The drawing is the window's own (#3147): the scene the schematic and PCB
canvases build from the document, replayed as SVG and rasterised, so a
sheet's wires, symbol bodies, pins, reference and value text, text notes, net,
global and hierarchical labels, power ports and junction dots are drawn, and
a board's copper tracks, pads, vias and pours (the computed copper, with the
clearance cut) in the board canvas colours, with the board area, its outline
stroke, its cutouts and mounting holes drawn open, keepouts, and the
silkscreen, fab and board drawings and not-fitted crosses over the copper
(#3513). Text is set in the bundled faces, so the image does not depend on
the fonts of the machine. A board is drawn from the document alone, whatever
the window shows of it: every layer and kind of object shown, seen from
the top, with top copper as the active layer, no layer highlighted, no
single-layer mode, no net in focus, nothing dimmed by Show only unrouted and
none of the transparencies set in the window; its own layer colours and the
project's active variant apply (#3513). What the window adds for editing is left out:
selection, DRC and ERC markers, the ratsnest, the grid, and board and
footprint text, which the window draws on a canvas layer of its own.
The PNG is encoded in memory and the answer carries it
as base64 text in `png_base64`, with `media_type` `image/png` and the
image's `width` and `height`; no file is written, so nothing is left behind
for anyone else to read.

```json
{
  "document": { "id": "<uuid>", "kind": "schematic", "path": "/work/demo/top.snxsch", "name": "top", ... },
  "media_type": "image/png",
  "png_base64": "iVBORw0KGgo...",
  "width": 1024, "height": 768, "theme": "light",
  "region": { "min": [-1.22, -1.22], "max": [16.46, 41.86] },
  "bounds": { "min": [-21.1, -1.22], "max": [36.34, 41.86] }
}
```

`region` is what was asked for (or the document's extent), `bounds` the
rectangle the whole image shows. It changes no document and needs only
`read`. A document that is not open (a sheet a project lists but nobody
opened), one that is not a sheet or a board, a size outside 1 to 4096, a
theme other than `light` or `dark` and a region without area are refused
with the reason. So is an image whose base64 text, with the rest of the
answer, would not fit one reply line of the agent socket (64 MiB, the
client's read limit); the reason names the limit, and a smaller `width` and
`height` fit.

## Who made each step

```text
query_provenance document=<document> [since=<revision>]
```

`query_provenance` (#3067) lists the applied undo steps of any open
document, oldest first: a sheet, a board, a symbol or footprint file, a
block diagram (#3174), a component row, or a project (its General, rule and
net-class histories as one timeline). For each step: the history it is
on, the catalog command that made it, the operands it ran with, where it
came from (`window`, `cli` or `socket`), the name the socket client gave
itself (`client`, #3894; `null` for the window, a headless run and a client
that gave none), the admission rule the request
was allowed by (ADR-0008 D7; `null` for a step no request made) and the
objects it added, changed and removed. With `since` only the steps applied after that revision are
listed; `revision` in the answer is the one to pass next time. An undone step is not listed, and comes back
with its command when it is redone. A board in sketch mode also answers
`sketch_steps`, the steps of the sketch's working copy. A document that is
not loaded is refused. It reads the histories only. The rules are in
[PROVENANCE.md](PROVENANCE.md).

```json
{
  "document": { "id": "<uuid>", "kind": "schematic", "path": "/work/demo/a.snxsch" },
  "revision": 812,
  "since": 0,
  "steps": [
    { "history": "sheet", "revision": 790, "command": "delete_selection",
      "operands": {}, "origin": "window", "client": null,
      "rule": "ceiling-holds", "added": [], "changed": [],
      "removed": [ { "kind": "wire", "id": "<uuid>" } ] },
    { "history": "sheet", "revision": 812, "command": "apply_edits",
      "operands": { "document": "/work/demo/a.snxsch", "edits": "[...]" },
      "origin": "socket", "client": "review-bot", "rule": "ceiling-holds",
      "added": [ { "kind": "junction", "id": "<uuid>" } ],
      "changed": [], "removed": [] }
  ]
}
```

## What holds a document

```text
query_document_holders document=<document>
```

`query_document_holders` (#4147) says whether a document is editable here
and, when it is not, what holds it: `editable` and a `holders` list, each
with its `kind` (`lease`: an extension's lease hook, another editor's
checkout or lock, with the extension's name in `by`; `newer_format`: a
sheet, board or block diagram written by a newer format, with its
`format`; `read_only`: a library device sheet, with its `library`, a sheet
that waits for its symbol bodies, or a symbol file that was repaired as it
opened and is not saved yet) and a `reason` that says why. `list_documents`
answers `read_only: true` for the documents with a `newer_format` or
`read_only` holder; a lease does not set it. A
document that is not loaded answers `loaded: false`, and only a lease can
hold it. It changes nothing and logs nothing. The rules are in
[EXTENSION_API.md](EXTENSION_API.md), "Document holders".

`editable` and `read_only` speak of edits. Whether a save will be refused is
in `save_refused`, which both queries answer for a document: `null`, or an
object with a `cause` and a `reason`. It is about a save to the place the
document is at, not about Save As. `null` means that no reason is known. It
does not promise that a save will succeed: the disk can still refuse it, or
another operation on the document. The causes, and what is not among them,
are in [EXTENSION_API.md](EXTENSION_API.md), "Whether a save will be refused".

## Board reports and PDF

`export_board_report` writes a board report as CSV and `export_board_pdf`
prints the board to PDF (`docs/BOARD_OUTPUT.md`). Both need the `export`
capability (`--allow export`) and an open board.

```text
export_board_report document=<board> kind=bom|netlist|net_length|components path=<file.csv> [overwrite=true]
export_board_pdf document=<board> path=<file.pdf> [overwrite=true] [layers=..] [pages=..] [scale=..] [..]
```

- `path` follows the one export rule of the notebook exports (#2470): the
  `.csv` or `.pdf` extension, never a Signex document (`.snx*`), never inside
  a `.git` folder, and on Windows no name ending in a dot or a space or
  holding `:`.
- A file already at `path` is refused, and left as it is, unless
  `overwrite=true`. This is new in #2470: a run that wrote over an earlier
  report or PDF now names `overwrite=true`.
- The result line comes once the file is written: `answered`, with the path
  and the rows or pages, or `refused` with the write's reason.
- On the agent channel of a running Signex the `path` must also lie inside
  the board's project folder ([AGENT_SOCKET.md](AGENT_SOCKET.md),
  "Allowlist").

## Board 3D models

`export_board_step` writes the board and its parts as a STEP model and
`export_board_glb` as a binary glTF file (`docs/BOARD_OUTPUT.md`, "STEP
export" and "GLB export"). Both need the `export` capability (`--allow
export`) and an open board. Both leave the via drills out of the board
unless `vias=true`.

```text
export_board_step document=<board> path=<file.step> [schema=ap214|ap242] [vias=true|false]
export_board_glb document=<board> path=<file.glb> [overwrite=true] [vias=true|false]
```

- `export_board_step` answers once the file is written, or with the reason it
  was not. A file already at `path` is replaced; a `path` that names a Signex
  document or lies in a `.git` folder is refused, and so is one that is not a
  `.step` or `.stp` file (any letter case; the refusal names both). Nothing
  is written then. A relative `path` is read against the project folder.
- `export_board_glb` follows the export rule of "Board reports and PDF"
  above: the `.glb` extension, never a Signex document, never inside a
  `.git` folder, and a file already at `path` is kept unless
  `overwrite=true`. Its result line comes once the file is written:
  `answered` with `document`, `path`, `vias`, `parts` and `warnings`, or
  `refused` with the reason.
- `export_board_glb` is refused, and writes nothing, when a sheet of the
  board's project cannot be read, is missing, or is a child sheet outside
  its parent's folder: which parts are fitted would be unknown. The reason
  names the sheet. In a headless run a sheet is read only inside the
  project folder.
- Each part is its library footprint's model or 3D Body, as in the 3D view,
  else its plain body box. `warnings` lists a board body made up from the
  copper because the board has no outline, the holes and pockets left out
  of the board body, the copper zones with no copper in the file (a pour
  whose fill could not be computed, a pour not filled, a solid zone whose
  outline cannot be converted; each by its id and layer), the models that
  could not be read (those parts are plain bodies), and the footprints with
  no part because their placement could not be read.
- The `.glb` file records its own limits: `asset.extras` holds `variant`
  (`null` for a board in no project), `vias` and `warnings`, and each part
  node's `extras.shape` is `model`, `body` or `placeholder`. The file's
  `warnings` are the answer's, in the same order, worded for the file: it
  never holds a local path. A model that could not be read is named there
  by its parts' designators alone, with no source or reason; the answer
  keeps the full reason.

## Fabrication outputs

`fabrication_outputs` writes what File ▸ Fabrication Outputs' Generate
writes (#2470): the same files, built the same way from the board as it is in
memory, into a folder. It needs the `export` capability (`--allow export`)
and an open board (`open_document` it first). It changes nothing on the
board and makes no undo step. On the agent channel of a running Signex
(#2470), as for `export_board_pdf` and `export_board_report`, its `path`
must lie inside the board's project folder ([AGENT_SOCKET.md](AGENT_SOCKET.md),
"Allowlist").

```text
fabrication_outputs document=<board> path=<folder> [kinds=<list>] [name=<stem>] [whole_panel=<bool>]
```

- `path` is the output folder, made when missing; a relative one is read
  against the project folder. Files of the same name are replaced; older
  files of the same stem are listed, never deleted. A symbolic link inside
  the folder on a file's way (a `<name>-odb` folder link, or a link left
  in place of one output file) refuses the whole run before anything is
  written (#2983); a link swapped in between that check and the write is
  not caught. A folder no folder export writes into is refused before
  anything is written (#4287): one inside a `.git` folder, one named as a
  Signex document (a `*.snxlib` library folder) or below such a name
  (`board.snxpcb/out`, after a `..` is taken out), a place of a library the
  app knows (its own folder, unless it is an open project's folder, or one
  inside the folders a library delete takes, `classes/`, `symbols/`,
  `footprints/`, `sims/`, `3dmodels/` and `assets/datasheets/`, or the
  library writer's `step/`; #4313), and on Windows a name ending in a dot or a space or
  holding `:`. The Fabrication Outputs dialog's folder is checked the same
  way. A library the app does not know is not caught yet, and a link into
  one is not followed (#4306).
- `kinds` lists what to write, comma separated: `gerber`, `drill` (Excellon,
  with its drill table), `centroid` (pick and place), `test_netlist`
  (IPC-D-356), `ipc2581`, `odb` (the ODB++ archive), `odb_folder` (the ODB++
  job as a folder), `assembly_pdf`, `assembly_svg`, `step`. Left out, the
  kinds the dialog has ticked for the board (its project's `fab_outputs`).
  A job file is written whenever a kind other than the drawings and the
  STEP model is.
- `name` is the file-name stem (`<name>-centroid.csv`); the board's file
  name when left out.
- A board with a panel writes the whole panel unless `whole_panel=false`.

The result line is `answered` once every file is written:

```json
{"document": "/p/board.snxpcb", "folder": "/p/fab", "name": "board",
 "kinds": ["gerber", "drill", "centroid"], "whole_panel": false,
 "files": [{"name": "board-centroid.csv", "path": "/p/fab/board-centroid.csv",
            "kind": "centroid", "bytes": 214, "sha256": "<64 hex digits>"}],
 "notes": [{"severity": "warning", "text": "..."}],
 "stale": []}
```

- `files` lists every file written, in the job file's order: `kind` is
  `gerber`, `drill`, `drill_table`, `centroid`, `test_netlist`, `ipc2581`,
  `odb` (the archive, or each file of the folder form, named with `/`),
  `job`, `assembly_pdf`, `assembly_svg` or `step`; `sha256` is the SHA-256 of
  the bytes written, in lowercase hex.
- `notes` are the dialog's notes: what the files leave out (`warning`) and
  older files beside them (`error`), worded as in Messages.
- `stale` names the older files of the same stem in the folder.

A board that is not open, an unknown kind or `kinds` naming none is
`refused` before anything is written; so is a board with no outline or a bad
`name`, and a folder or file that cannot be written, once the run is tried.
`docs/FABRICATION_OUTPUTS.md` describes the files.

## Block diagrams

A block diagram is a `.snxblk` document (mockup row 171, #2796;
`docs/architecture/snxblk-format.md`). `open_document path=<file>.snxblk`
opens one and answers its id; `new_block_diagram [name=]` makes an empty one
named after the project (or `name`) in the open project's folder, unsaved,
and answers `id`, `path` and `kind` (`block_diagram`). Nothing is written
until `save_document document=<diagram>`, and the first save of a new
diagram refuses to replace a file already at its path. `list_documents`
lists open diagrams as kind `block_diagram`.

A diagram is not listed in its project, so `document` also names a
`.snxblk` by path (relative to the project folder) anywhere in an open
project's folder. An edit or `query_block_diagram` on a diagram that is not
open reads it first and runs once the read lands, as if `open_document` had
run; the diagram stays held without a tab. A file that does not read is
refused with the reader's reason. A save is refused, with nothing written,
when another program changed the file since it was read or saved.

Every edit names its diagram by path or id, is one step of the diagram's
own history (`undo` / `redo document=<diagram>`), and answers with the `id`
of what it made or changed:

```text
block_add document=<diagram> name=<text> [at=x,y] [size=w,h] [function=] [note=]
          [shape=rectangle|rounded_rectangle|ellipse|hexagon] [color=#rrggbb]
          [group=<group id>] [rails=VIN,VOUT] [specs=Vout=3.3 V;Fsw=570 kHz]
block_set document=<diagram> id=<block> [the same properties] [clear=color,group]
block_remove document=<diagram> id=<block>
block_port_add document=<diagram> block=<block> name=<text>
               [side=left|right|top|bottom] [offset=<mm>] [direction=input|output|bidirectional]
block_port_remove document=<diagram> id=<port>
block_link document=<diagram> from=<block or port> to=<block or port>
           [interface=signal|bus|power|analog|spi|i2c|uart|usb|lvds|<any name>] [label=]
block_link_set document=<diagram> id=<connection> [interface=] [label=]
block_unlink document=<diagram> id=<connection>
block_group document=<diagram> name=<text> [ids=<block>,<block>] [color=#rrggbb]
block_group_set document=<diagram> id=<group> [name=] [color=] [clear=color]
block_ungroup document=<diagram> id=<group>
query_block_diagram document=<diagram>
```

- `block_add` without `at` places the block right of the others, where the
  tab's Add Block puts it. `block_add` and `block_set` answer the `block`;
  `block_link` and `block_link_set` the `connection`; `block_group_set` the
  `group`; `block_port_add` the port's `block`.
- `block_remove` answers the `connections` that went with the block (its
  ports go too); `block_port_remove` the connections that ended on the port;
  `block_ungroup` the `blocks` it freed, which stay.
- `query_block_diagram` answers `id`, `path`, `dirty`, `saved` (false until
  the first save), `read_only` and `diagram`: `groups`, `blocks` (with their
  `ports` and `sheet` link) and `connections` (`from` and `to` as `block`
  and `port`, `interface`, `label`, `derived_from`), lengths in mm.
- A diagram from a newer Signex opens read-only: every edit and its save are
  refused with the reason.

## Block diagram export

`export_block_diagram` writes a block diagram (`.snxblk`) as an SVG or PDF
file (#2796). It reads the diagram's saved file, not unsaved edits, so the
diagram need not be open: `document` names it by path in an open project's
folder (see "Block diagrams"). It needs the `export` capability.

```text
export_block_diagram document=<diagram.snxblk> path=<file> [kind=svg|pdf] [monochrome=true] [title_block=false]
                     [pages=blocks,power_tree,budget] [paper=a4|a3|a2|letter|tabloid]
                     [orientation=landscape|portrait] [variant=<name>]
```

- `document` is the diagram: a path (relative to the project folder) or the
  id of an open or listed document. Anything but a `.snxblk` is refused.
- `path` is the file to write; it is replaced if it exists. The format is
  `kind`, else the extension of `path` (`.svg` or `.pdf`); a path with
  neither and no `kind` is refused, as is a `path` that names a Signex
  document or lies in a `.git` folder. With `kind`, any other name is
  written, unlike `export_board_step` and `export_schematic_pdf`, whose
  extension is checked.
- `monochrome=true` draws every mark in black. `title_block=false` leaves
  the PDF's title block off; an SVG has none.
- `pages` lists a PDF's pages in print order: `blocks` (the diagram, the
  default), `power_tree` (the project's power tree as an outline in one
  chain, each rail with its problems, sources, loads and capacitors and
  each converter once under its first input rail, POWER_TREE.md "One
  chain") and `budget` (one row per rail: voltage, source, limit, load,
  headroom; "at least" and "at most" for a rail whose loads are not all
  known). A table runs on over as many pages as it needs. An SVG is the
  diagram only; another page is refused. The power pages read the project
  whose folder holds the diagram, for `variant` (its active variant without
  it); a variant the project does not have is refused.
- `paper` (default `a4`) and `orientation` (default `landscape`) set the
  PDF's page.

The command is answered once the file is written, with `document`, `path`,
`kind`, `blocks`, `connections`, `groups`, `bytes` (the size written),
`extent_mm` (`min` and `max`, diagram mm), `scale` (page mm per diagram mm
on the PDF page; `null` for SVG, which is 1:1), `uncovered_chars`
(characters no bundled font covers, PDF only) and `read_only` (the file is
from a newer Signex; it still exports), `pages` (the page tokens printed)
and `page_count` (pages written, 1 for SVG). A diagram that cannot be read is
refused after the read, with nothing written. What is drawn is in
[BLOCK_DIAGRAM_EXPORT.md](BLOCK_DIAGRAM_EXPORT.md).

## Block diagrams from the hierarchy

Two commands make a block diagram (`.snxblk`) from the project's sheet
hierarchy and keep it in step with it (#2968, mockup row 171). Both need
`--save`, read the hierarchy off the UI thread and are answered when the run
lands. `document` is the project or one of its documents; `path` is the
diagram file, read against the project folder, and the project's
`<name>.snxblk` when left out.

```text
generate_block_diagram document=<project> [path=<file.snxblk>] [overwrite=true]
regenerate_block_diagram document=<project> [path=<file.snxblk>] [apply=true] [unlink=apply|skip]
```

- `generate_block_diagram` writes a new diagram: one block per sheet, linked
  to the sheet by its document id, its sheet entries as ports, and one
  connection per signal group that crosses sheets. An existing file is
  refused without `overwrite=true`, which holds for the file as it was when
  the run started: one that was changed, made or removed since is left as it
  is and the run is refused; look at the file, then run the command again.
  The answer holds `path`, `written`,
  `summary` (`blocks`, `connections`, `unlinked`) and the whole `diagram`.
- `regenerate_block_diagram` reads the diagram and lists what the hierarchy
  changes in it as `changes`, each with its `change`: `block_added`,
  `sheet_moved` (a renamed or moved sheet, with `from` and `to`),
  `name_followed` (the block still had the name the old file gave it, so
  it takes the new one; a name the person typed is kept),
  `sheet_removed` (the block stays, marked unlinked), `sheet_returned`,
  `rails_changed`, `port_added`, `port_removed`, `port_changed`,
  `connection_added`, `connection_changed` and `connection_removed`.
  Nothing is written unless `apply=true`; then `written` is true when there
  was a change. Positions, sizes, names, colours, notes, groups and
  hand-drawn blocks and connections are kept. `unlink=skip` leaves a block
  whose sheet left the project as it is, linked, with its connections, and
  lists its `sheet_removed` under `skipped` instead of `changes`;
  `unlink=apply`, the default, unlinks it. `skipped` is always answered.

A sheet that is in the project but does not read refuses the run, so its
block is never marked unlinked by mistake. So does a sheet that would be a
block but has no document id in its file yet: the nil `schematic_id` of a
file no build has saved since ids came in, or an open sheet whose id was
given when it opened and is not saved. No block can link to it for good, so
the run names it instead of leaving it out. Opening it is not enough: save
each such sheet (Ctrl+S on its tab; Save All skips a sheet with no edits),
then run again. A run that writes (generate, or
regenerate with `apply=true`) is refused while the diagram is open in a tab,
also in one opened while the run worked; close the tab first. In a window, the palette's
Generate Block Diagram runs on the project in view and Regenerate Block
Diagram lists the changes in Messages without applying them. Grouping and
layout rules: [architecture/snxblk-format.md](architecture/snxblk-format.md),
"Generate and regenerate".

## Power tree

`query_power_tree` answers the power tree of the project a document belongs
to (#1313, mockup row 171): every rail with its voltage, its sources and
loads, the current each load draws, the total, the limit and the budget
level; the converters with what they deliver and draw; the rails at the top
of the tree; and the power budget per sheet, which is the budget of the block
that stands for the sheet in a block diagram. It is worked out from the
schematic off the UI thread and answered once the run lands, changes
nothing, and is on the agent channel.

```text
query_power_tree document=<project, or one of its documents> [variant=<name>]
```

`variant` names the variant whose fitted parts count (`Base` is the parts
without a variant); without it, the project's active variant counts. A name
the project does not have is refused, and so is a project with a sheet that was
not read ([Queries that need every sheet](#every-sheet)). Which parts are
rails, sources, converters and loads, where the numbers come from and the
answer's shape: [POWER_TREE.md](POWER_TREE.md).

## Working through a running Signex

When a person has the project open in Signex with Preferences > System ›
General > "Allow agent connections" on, `run` sends each command to that process
instead of booting its own (#1924; the app's side, the registry and the
security rules are in [AGENT_SOCKET.md](AGENT_SOCKET.md)). The command runs
inside the app's update loop like a click, so the person sees the change at
once and keeps their tab, selection, tool, panels and focus; a drag they are
in the middle of continues.

- **Finding it.** The CLI reads the registry entry of the project's canonical
  path in the user's runtime folder. A live entry (the process runs, and the
  endpoint its boot id names answers) is attached to. No entry, or a stale one
  (dead process, a socket or boot id the app would not have written, another
  project), means headless; a stale entry is removed, but only if it is the
  user's own plain file (never a link). The CLI connects to the endpoint the
  boot id gives and to nothing an entry names.
- **Token.** The session token is read from the file beside the socket. It
  must be a plain file of this user with no group or other permission; a link,
  a wide mode, a file of another user or one that is not a token ends the run
  with exit 2. It does not fall back to headless: the app has the project.
- **Same result lines.** Each reply line has the headless shape, with `"mode":
  "attached"`; `messages` is always empty (see below) and `changed` is the
  documents whose content or unsaved state differ. Replies are matched to
  requests by order, so after any failed request (a timeout above all: its reply
  may still arrive) the connection is closed for good: every later command of
  the run fails with "the connection ... failed earlier" and the run never falls
  back to headless.
- **Placements go through `apply_edits`.** The 17 placement commands are not
  on the app's agent channel: sent on their own, with or without `document`,
  the CLI refuses them ("reaches a running Signex only through
  `apply_edits`") and sends nothing; send them as edits of an `apply_edits`
  call. `update_pcb_from_schematic` and `annotate_schematic_quietly` also
  take an optional `document`, but the channel takes them as commands with
  it named (#2470), so they are sent on their own and refused without one.
- **Window layout.** The commands that act on the main window rather than a
  document (`tile_windows_horizontally`, `tile_windows_vertically`,
  `untile_documents`, `zoom_to_fit` and `set_dock_panel`) are sent by an
  attached run though they only work in a window, so a headless run refuses
  them ([AGENT_SOCKET.md](AGENT_SOCKET.md), "Allowlist").
  `set_dock_panel panel=<key> state=open|close|collapse|expand` names a
  panel by its layout key (`messages`, `properties`, `projects`, ...).
- **Only this run's folders are shown.** The app answers a query across every
  project it has open, so the CLI filters each answer before it prints it:
  a document whose `path` lies outside the folders this run may use (the
  project folder and `--allow-path`) is dropped, and so is an element whose
  `document` is outside. Only the keys the command's catalog row declares
  in `path_keys` are judged (#2959): an object under `document`, `element`
  or `project` that is outside refuses the whole answer, and a list under
  `documents`, `sheets`, `libraries`, `elements` or `not_loaded` keeps what
  is inside. The `libraries` of `document_info` and `project_settings`
  (#4054) are judged by each library's `path`. `project_settings` answers
  the path as stored and leaves it so; the CLI judges where the app
  resolves it: an absolute one as it is, a relative one of any kind
  (`project_local`, `shared` or `global`) read from the project file's
  folder as `document_info` reads it (#4217). A relative library inside the
  folder is shown; one whose `../` leaves the folder, an absolute one
  outside, and one that does not resolve (no or an empty `path`, or no
  project folder to read a relative one from) are not.
  The `sheets` of `document_info` and `project_settings` on a project list
  the project's sheets: each is kept when its `path` is inside the run's
  folders, headless and attached, though the call named only the project
  file (#4186, #4187). `project_settings` gives each sheet its `file` as
  the project stores it and its `path`, that file read from the project
  folder, `..` kept as stored, judged where the system takes it (a link
  before the `..`); an entry with no `path` is not shown, nor one whose
  file is over `--max-file-bytes`, which every answer's paths are held to.
  The `sheets` of any other
  command (`apply_edits`, `revert`, one added later) keep only the sheets
  the call named itself.
  Every query whose answer names a document as an object declares it, among
  them `render_view` and `query_provenance` (#3516). A test runs every query
  on one fixture and fails for an answer with an undeclared top-level
  document or element object; the queries that fixture cannot answer (they
  need a board, a library, a notebook or files on disk) are listed in the
  test with why, and a new query is checked unless it is added to that
  list. A `render_view` with no
  `document` draws the person's active tab, and when that is another
  project's the answer is refused ("names files outside the folders this
  run may use"). The rest of an answer, such as a `read_document`'s
  instances and libraries, comes back whole, because a `path` inside it is
  not a file. `count` is recomputed.
  `resolve` of an id outside answers `{"found": false, "what": "unknown"}`,
  the same as for an id that does not exist. `changed` keeps only files
  inside. The app's log lines (`messages`) are shown for no command, queries
  or edits: they are free text that may name any open project's files (the
  app's own Messages panel keeps them all). The filter fails
  closed: a document is shown only if it can be proven this run's, by its own
  `path` or, for a sheet never saved (a null `path`), by its owning
  `project.path`; a listed document or element that says neither is hidden.
  So a never-saved sheet of this project shows in `list_documents`, but its
  elements (their `document` names no project) are hidden from `find_items`
  and `resolve` until the sheet is saved.
- **Policy first, the app's allowlist on top.** Capabilities, `--save`,
  `--allow-path` and the input limits are applied to every command, and to
  every edit inside `apply_edits`, before anything is sent. The app then
  applies its agent allowlist and refuses what an agent may not do, and its
  reason comes back as the result line's `reason` (`undo` and `redo`, which
  are the person's; a command with a file path; anything that does not name
  its document; a close of the person's active tab or of a document with a
  pending draft). A command that acts on a document (it has a
  `document` operand and is not a query) and is sent without one is refused
  here with "name the document": the app would use the person's active
  document, which is never checked against the run's folders. Every `document` operand, an id or a path, in
  the command and in each edit of `apply_edits`, is first resolved by the app
  (a `document_info` query on the same connection) to the file it holds, and
  that file is confined like a path operand: inside the project folder or
  an `--allow-path`, no link out. A document of another project the same app has
  open is refused, as in a headless run; an id the app does not know is refused
  with the app's reason. `close_active_document` and `assign_net_class` name
  their document and are confined the same way. `save_document` also needs
  `--save`, and its named file is checked as a write target as in a headless
  run. A save of a project file writes libraries besides it (the headless run
  lists them with the app's `save_side_writes` and confines each); the running
  app tells them in the `save_writes` of its `document_info` answer, and the
  save is sent only when the project file and every file in `save_writes` are
  inside the run's folders. Otherwise it is refused without naming the file
  (it may belong to another project; `--allow-path` adds a folder); an answer
  without the list is refused too. `save_writes` is never printed: the CLI
  removes it from the `document_info` answer it shows (a headless run shows
  its own project's, the pending libraries of the project it holds). A sheet's
  plain save writes nothing else. The resolve, the `document_info` that lists
  the writes, and the command are separate requests, so a document that is
  re-pointed or a project that gets another pending library between them (a
  person saving as, closing and reopening, adding a library) is the same
  residual race as above: what the save writes is what the person's app holds
  when it runs.
- **Without `--save`.** Nothing is written to disk by the CLI when
  attached. What a command changes stays in the person's open app as unsaved
  changes; the person saves, or undoes it. With `--save`, a `save_document` of a
  sheet asks the app to save that sheet, which writes the person's unsaved work
  on it too.
- **Audit.** The app lists every request, with the CLI's process id, in its
  Messages panel. The CLI itself logs nothing when attached.
- **`--attach`** fails with exit 2 and no output if no running Signex has the
  project open. **`--headless`** fails with exit 2 if one does: the CLI does not
  edit a file that is open in a window. Without either flag: attach if a
  running Signex has it, else headless.

### Holding the project

A headless run holds its project for the run: it takes an exclusive lock on
the project's lock file in the registry folder and writes an entry of kind
`headless` for the project (no endpoint). It removes the entry when the run
ends (an error, a panic, a refused command); the empty lock file stays, as
deleting a locked file would let a second run lock the unlinked one. A run
killed by a signal cannot clean
up, but the kernel drops its lock with the process, so its entry is found stale
at once, whatever process reuses its id; the next run or Signex removes it.
A Signex that opens the project meanwhile refuses with a line in Messages and
an Open Failed notice that names the entry file, and changes nothing; it
opens once the run has ended.

A headless run (default or `--headless`) that finds another headless run
holding the project is refused with "the project is held by another
signex-cli run (pid N)" and exit 2. A run never goes without its hold: if it
cannot read the registry (a folder others can enter, a newer entry format), or
cannot write its entry, it fails with exit 2. If a running Signex registered
the project between the look and the hold, a default run attaches to it; a
forced `--headless` fails.

### A project open in Signex that does not listen

A Signex window holds a shared lock on every project it has open, from the
moment it opens it until it closes it (many windows can have one project open;
a headless run holds the lock exclusively, so it cannot take a project any
window has), and lists it in the registry, even while "Allow agent
connections" is off; its entry then names no socket. A run that finds the
project's lock held (and no entry it can attach to) does not run headless on
the same files (two copies of the document would diverge). On any route
(`--attach` too) it stops with exit 2 and no output:

```
<project> is open in Signex (pid N). To let an agent work on it, turn on Preferences > Allow agent connections.
```

(With the lock held and no entry yet, the message says the project is open in
Signex or held by a run that is just starting, without a pid.) Once the person
turns the setting on, the same entry names the socket and the run attaches. A
Signex that crashed leaves its entry, but its lock is gone, so the entry is
stale and the run goes on. An entry is never stale while its lock is held.

The lock and the entries live in one runtime folder per user, and the window
and the CLI must name the same one: `$XDG_RUNTIME_DIR/signex-agent`; on Linux,
with that variable unset (a shell over ssh, cron), `/run/user/<uid>/signex-agent`
when that folder of the user exists (a real folder of theirs, not a link), so a
desktop Signex and such a shell agree; else `<user temp>/signex-agent-<uid>`.
On macOS the user temp is the system's per-user folder (`confstr`,
`_CS_DARWIN_USER_TEMP_DIR`), not `TMPDIR`, so a Finder launch and a shell
without `TMPDIR` name the same one (if `confstr` fails, `TMPDIR`/`/tmp` is
used). Windows uses the local application data. Both sides also look in the
user's other possible folders (the `TMPDIR` one, `/tmp/signex-agent-<uid>`, the
`/run/user/<uid>` one, `$XDG_RUNTIME_DIR`), through the same trust rule as the
primary (a real folder of the user that nobody else can enter), and count a
lock held there: a CLI `lookup` or `hold` sees a window or a run that keeps its
folder in another place, and the window refuses to open a project a headless
run holds exclusively in another one. Known limit: a lock is only looked at in
those other folders, not taken, so two apps that name different folders and
start at the same moment can still both pass.

## Permission modes

`--mode` (#2274, decided by Caner on 2026-11-27) is the run's side of the
agent channel's permission modes ([AGENT_SOCKET.md](AGENT_SOCKET.md),
"Permission modes"). It picks the capabilities the run holds; `--allow`
adds groups on top:

| `--mode` | Holds | Headless | Attached to a running Signex |
|---|---|---|---|
| `plan` | `read` | edits and writes refused | the same |
| `manual` | `read` | edits and writes refused: there is no person to ask | edits and saves are sent, and the app asks its person for each; exports and library writes are refused here and never reach the app |
| `auto-edit` (default) | `read`, `edit` | writes refused unless `--allow` names them | the same |
| `full-auto` (`--save`) | `read`, `edit`, `save` | as headless runs with `--save` always did | the same |

- With no `--mode` and no `--save` a run is `auto-edit`: the `read,edit` it
  always held, so a script that ran before still runs.
- `--save` is `--mode full-auto`; giving both is fine, but `--save` (or
  `--mode full-auto`) with another `--mode` is refused, and so is
  `--dry-run` with either ("--dry-run changes nothing").
- `plan` and `manual` take no `--allow` of a group they would refuse or ask
  about (`--allow read` is accepted). So an attached `manual` run is
  stricter than the app's own Manual mode: the app would ask about an
  export or a library write, but the run never sends one (`export` and
  `library-write` need `auto-edit` or `full-auto` with `--allow`).
- A refused command names the mode and the flag that gives its capability:
  "`save_document` needs the `save` capability; pass --save (--mode
  full-auto)", or "...; the run's mode is plan, which only reads; pass
  --mode auto-edit". The end-of-run log names the mode when it did not save.
- Attached, each request carries the run's mode and the app applies the
  stricter of it and the person's mode for the project, so neither side can
  widen the other: a `full-auto` run in a Manual project still asks before
  each edit, and a `plan` run in a Full auto project still only reads. A
  request the app asks about is answered when the person answers, or refused
  after 60 s.

## Security

The input may come from an agent that read untrusted text, so every rule below
is enforced before the app sees a command.

- **No writes without `--save`.** `save_document`, `save_document_as` and
  `new_document` need the `save` capability, which only `--save` grants.
  Nothing is saved at exit. In a run without `--save`, the result lines and
  the end-of-run log say what would change; no project file is written, and
  no agent journal (`.signex/`, #2253). A headless run with `--save` journals
  its commands and its start and end; an attached run is journaled by the
  running Signex, never by the CLI.
- **Path confinement.** Every path argument is resolved first (symlinks
  followed, `..` removed) and must then sit inside the project folder, unless
  its folder is named with `--allow-path`. The folder is the one that holds
  the project file, fixed when the run starts; it may not be a filesystem
  root (`/`, `C:\`, `\\?\C:\`, a UNC share root, or a link to one), the home
  folder or one above it (`run ~/x.snxsch` is refused). What the project file lists
  (libraries, sheets) never adds a folder. A dangling link is refused. The
  resolved path is what the app receives, and it is resolved and compared
  again right before the command is handed over. A write target is never a
  symbolic link, and a command that writes (`save`, `export`,
  `library-write`) is checked for the files it writes without being told (the
  active document, documents with unsaved changes, the project file) before
  it runs.
- **What is not confined.** Only the paths a command names are checked and
  size-limited. Files the project itself refers to are read by the app's own
  loader without any check or size limit: a sheet entry with `../` or an
  absolute path, hierarchical child sheets, library files. Reading them is
  possible; writing to one that is outside the project folder or is a link is
  refused (the implicit write-target check above).
- **Residual race.** The checks run before the command and again just before
  it is handed to the app, but the app then opens or writes the path itself,
  and a save is asynchronous: the window is the whole time the save takes, and
  a path that did not exist at the check can be created as a link before the
  write. A process of the same user racing symlinks inside the project folder
  is out of scope.
- **Git.** A headless run never opens, creates or commits to a repository,
  whatever `enable_git` says and wherever `.git` points (a `gitdir:` file, a
  link, config includes). A save logs "commit skipped in a headless run";
  commit yourself after the run. An attached save is different: it runs in the
  person's Signex, as their own Save does, so it commits with the person's git
  identity exactly as their save would, including `git init` and the first
  commit of a pending library that asks for `enable_git`. Who made the change
  is not recorded in the commit (provenance is tracked in #2253).
- **Capabilities.** Each catalog command needs exactly one group: `read`,
  `edit`, `save`, `export`, `delete`, `library-write`, `network-read` or
  `run-cells`. A run holds `read,edit`; `--allow` adds groups. A refused
  command names the one it needs. `edit` is any command the catalog marks
  `mutates_doc`; the writers and exporters are pinned by a test. `delete` has
  no command yet: it exists so the first file-removing command cannot run
  unnamed. A row that writes the person's own config (the catalog's
  `writes_user_config` flag, #3686: `delete_layer_set`,
  `set_layer_tab_names`, `toggle_live_erc`, `project_save_checklist_template`,
  `reset_workspace_layout` and the `apply_layout_*` rows) keeps its group,
  yet the run's policy also asks `save` for it, as for any write: under
  `--allow read` or `--mode plan` it is refused with a reason that names the
  person's config. Only a run with no window (a command or a script on
  stdin) executes one, and only with `--save` or `--mode auto-edit --allow
  save`. An attached run (`--attach`) never does: whatever its grants, the
  open Signex refuses it on the agent channel as the person's own config.
  The window-only ones are refused as window only first. `run-cells` is `run_notebook_cells`, which runs
  the Design Notebook's Python cells (#2977): no run holds it unless it names
  it. `notebook export-pdf` runs no cell unless the run also holds
  `run-cells` (`--allow run-cells`), and then only cells the person allowed
  for that project folder in Signex (for those cells, the helper `.py`
  files under `notebook/` and the results Signex itself cached); otherwise
  it prints the results Signex cached and says why
  (`docs/NOTEBOOK_CELLS.md`, "Who can run cells"). What those cells give goes
  into the PDF only (#4205): the run writes neither the project's
  `.signex/notebook-cells.json` nor the person's own record of it, and the
  answer says so with `"cell_results_saved": false`. From an agent or an
  attached command line, whose results the window saves, the same `false`
  means that the save failed; Messages gives the reason. Whoever passes `--allow
  run-cells` is the person (Caner, 2026-11-28): the CLI is the person's own
  program or one they set up to act for them with a shell, and passing the
  flag is their say-so, as running any program is. Preferences ▸ Notebook ▸
  Agents may run cells is the window's switch for agents without a shell
  of their own, and the CLI does not read it.
- **Network reads (#3065).** A command whose catalog row declares the network
  (`needs_network`, a distributor price or stock search, a library server)
  needs `network-read` (`--allow network-read`), on top of `edit` or a write
  group when it also changes something, so a run stays offline unless it is
  asked not to. No runnable command declares it yet; the window-only rows
  that do (`open_library_browser`, `open_datasheet`) are refused as window
  only and keep `read` in `commands --json`. An attached run sends the grant,
  and the agent socket refuses such a command when the rights the request
  claims lack `network-read` or the person has not granted it on the project
  (#3686; the grant only narrows the person's, `docs/AGENT_SOCKET.md`). An `apply_edits` list never
  carries such a command: it runs as its own request with the grant. The
  row writes (`library_add_row`, `library_set_row`, `library_remove_row`) on
  a database-mode library write over HTTP to its server (#3425), so they
  need `network-read` as well as `library-write`, whatever their row says,
  and the server's origin must be trusted (`--trust-origin`); on a local
  library they need only `library-write`.
- **Honest results.** A command whose only effect was a window the headless
  driver dropped is `refused` ("needs a window"; the catalog already refuses
  the known ones, see `gui_only` below), and so is a dialog that could not be answered. Closing a
  document with unsaved changes closes its tab and parks the edits in memory,
  as in the GUI; the end-of-run log lists the sheet as unsaved.
- **No code execution, no network.** The run uses a throwaway config root,
  never the user's, and writes nothing in the user's config. A run never
  reads or writes the user's keyboard shortcuts: they are set only in
  Preferences ▸ Keyboard shortcuts (#3451). Three read-only carve-outs: a run
  that holds `run-cells` reads the Python-cell answers kept in the user's
  `prefs.json`, so its export runs only the cells the person allowed for
  that project folder (#2977). The second is used only on explicit request
  (#3625, decided by Hakan 2026-12-06 and 2026-12-07, replacing #3600's
  read at start): a headless run given
  `--rules user_default` or `--rules <name>` reads that one profile from the
  user's rule-profile library (`rule-profiles/`) once, before it boots (on a
  refusal it also lists the library's profile names). A run that names no
  profile reads none, so its checks give the same result on every machine
  (ADR-0006 N11). No command of the run writes, renames or deletes a
  profile, and `--rules` takes a profile name only, never a path, so no file
  outside the library is read as rules. The third (#4205): at its start a
  headless run reads the person's record of the one project it opened, which
  says whether that project's saved cell results are the ones Signex itself
  wrote on this computer (`cell-results/` in the app's data folder,
  `docs/NOTEBOOK_CELLS.md`, "Asking before cells run"). It reads it once and
  keeps the copy in memory; no command of the run writes the person's record.
  A record it cannot read counts as no trust: the saved results are not used,
  and the export's answer gives the reason in `"cell_results_unread"`. An
  attached run uses the open Signex's own record and saves results as the
  window does. Nothing else in the run reads the
  user's config.
  Launching a browser, viewer or file manager is refused by
  the app's headless ports. Every `library` command is `gui_only` but a
  reviewed few: `query_library` reads only the rows the app already holds,
  and the row writes of #2944 need `library-write`; on a library server they
  reach the network and need `network-read` and a trusted origin too
  ("Network reads" above).
- **Same enablement as the GUI.** `dispatch_command`'s enablement gate
  applies; a command the GUI would grey out is `refused` with its reason.
- **`gui_only` commands** (their whole effect is window UI, or they need a
  pointer and have no operand form) are `refused` with "`<id>` only works in
  a window"; `commands --json` lists them as `"headless": "gui_only"` with
  that reason. Seven of them take operands and still change only what a
  window shows, as `highlight_layer` does: a client attached to a window
  runs those, except `highlight_board_net` and `show_gerber_open_menu`,
  which name no document and are run only by the person at the window. The commands that show or hide a layer or a kind of object run
  without a window, because `select_all` leaves out what they hide. Every catalog command is one or the other (#2170): window
  only, or it runs (a document change, operands, or the `runs_headless`
  flag); `every_command_is_classified_for_headless_use` fails otherwise.
- **Input limits.** A line over `--max-line-bytes` (default 64 KiB), more than
  `--max-commands` (10000) lines, or a path argument to a file over
  `--max-file-bytes` (64 MiB) is refused. Malformed JSON, an unknown field or
  text that is not UTF-8 is a refused line, never a panic.
- **Audit.** Every command line, its status and its reason go to the Messages
  log and to standard error, tagged with the run id. (Attached, the app's
  Messages panel keeps the audit: see above.)
