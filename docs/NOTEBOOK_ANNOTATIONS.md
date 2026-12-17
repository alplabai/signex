# Design Notebook annotations and the Annotations panel

A project's Design Notebook lives in its `notebook/` folder as `.snxnbk`
files: the notebook and the chapter files it includes. A notebook file is
Typst source with an optional TOML header. Inside it, **annotation blocks**
record notes, calculations, measurements, issues and decisions next to the
design, each a design review record with a typed id (mockup row 198). The
**Annotations** panel (mockup row 165, View ▸ Annotations) lists every
annotation block of every notebook file of the project, and the
`list_annotations` command answers with them. The notebook tab
(`docs/DESIGN_NOTEBOOK_TAB.md`) edits the notebook file,
`notebook/design.snxnbk`; a chapter file is written with any text editor.

The reading rules live in the UI-free crate `signex-notebook`
(`crates/signex-notebook`); the panel is `panels/annotations/` and its scan
and actions are `app/handlers/annotations/`.

## The file

```text
+++
# TOML front matter: the reference ids the notebook tab keeps.
+++
= Bring-up notes

#issue(id: "ISS-004", title: [U3 runs warm], status: "open",
  owner: "j.berg", date: "2026-11-17", target: component("U3"))[
  The case reaches 71 °C at 300 mA from #net("VBUS").
  Check the copper under #component("U3").
]
```

- **Front matter.** When the first line is `+++`, everything up to the next
  line that is `+++` is TOML front matter. It holds the reference ids (the
  part UUID beside its designator, decision of 2026-11-18) and belongs to the
  notebook tab; the panel skips it. A front matter with no closing `+++` is
  reported, and the whole file is then read as Typst.
- **No sidecar files.** A plain `.typ` file is not read; only `.snxnbk`
  files in `notebook/` and its subfolders are (a chapter in
  `notebook/chapters/` is read too; a link to a folder is not followed). A
  headless or agent read (`list_annotations`, the reference and badge
  commands) takes a file, a sheet of the design and the board only inside
  the project, through no link out of it; a `notebook` folder linked out of
  the project is not listed at all (#3080).

## The annotation blocks

One Typst function per kind (mockup row 198, decided as drawn):

```text
#note(id: "NOTE-012", title: [..], ...)[ body ]
#calculation(id: "CALC-2.1", ...)[ body ]
#measurement(id: "MEAS-010", ...)
#issue(id: "ISS-004", ...)[ body ]
#decision(id: "DEC-002", ...)
#bug(id: "BUG-003", ...)[ body ]
#hazard(id: "HAZ-001", ...)[ body ]
#warning(id: "WARN-002", ...)[ body ]
```

Bug, Hazard and Warning (#3398, mockup rows 165 and 198) record a defect
in the design data (a wrong footprint, a swapped pin), a risk to people or
equipment (heat, high voltage, no fuse, creepage) and a margin or rule
concern that is not a fault yet (derating).

| Argument | Meaning |
|---|---|
| `id` | The typed id: the kind's prefix (`NOTE`, `CALC`, `MEAS`, `ISS`, `DEC`, `BUG`, `HAZ`, `WARN`), a dash and a number (`MEAS-009`) or dotted numbers within a section (`CALC-2.1`). Reviews and the command line cite the block by it. |
| `title` | The row's title, a string or content (`[Output voltage]`). Without it, the first text line of the body, cut at its first `:`, at most 60 characters. |
| `status` | One of the kind's statuses (below). |
| `date` | The day it was written (an Issue's raised date, a Decision's decided date), `YYYY-MM-DD`. Undated blocks sort last. |
| `target` | The parts, pins and nets the block concerns: one reference or an array, `target: (component("L1"), pin("U3", "3"))`. Listed first among its references. |

The other arguments are the record fields of the kind ("Review records"
below). The body is optional: it follows the closing `)` directly, or is
the one positional content argument. A block inside another block belongs
to the outer one's text.

The earlier one-function form is still read and still prints:

```text
#annotation(kind: "<kind>", status: "<status>", title: "<title>", date: "YYYY-MM-DD")[ body ]
```

Its `kind` is required, every value is a quoted string, the body is
required, and it has no id and no record fields.

### Statuses

| Kind | Statuses (token: shown as) |
|---|---|
| Note | none |
| Calculation | `current`: Up to date, `stale`: Out of date |
| Measurement | `planned`: Planned, `done`: Done |
| Issue | `open`: Open, `resolved`: Resolved |
| Decision | `proposed`: Proposed, `accepted`: Accepted, `superseded`: Superseded |
| Bug | `open`: Open, `fixed`: Fixed |
| Hazard | `open`: Open, `mitigated`: Mitigated |
| Warning | `open`: Open, `accepted`: Accepted |

### References

The body names the design with three Typst calls:

- `#component("U3")`: a part, by designator. `#component("R1").value` and
  `#component("R3").param("Vref")` read its parameters and still name R1 and
  R3.
- `#net("VBUS")`: a net, by name.
- `#pin("U1", "3")`: a pin of a part, read as `U1.3`. One dotted name,
  `#pin("U1.3")`, names the same pin (cut at its first dot); the editor
  writes the two-argument form.

Each reference is listed once per block, first mention first. A reference
whose arguments are not the quoted names it takes is reported and left out.

## Review records

Each block prints like a design review record (mockup row 198): the kind
label and the id, the title, a status badge, a field grid, the body and a
dashed footer line. The kind colour is in the left rule and the label
only, so a page of blocks reads in print; a block never splits across a
page break. The fields each kind takes (`signex_notebook::Record`):

| Kind | Fields |
|---|---|
| Note | `author` |
| Calculation | `target: (3.30, 2%)` (the nominal and its tolerance, a percentage or an absolute value) or `limit: (min: .., max: ..)`; `result`, `unit`, `requirement`, `inputs` (what it reads: see "Calculation inputs" below), `compute` (the expression that gives the result: see "Computed results") |
| Measurement | `rows: ((net("VBUS"), 5.00, 5%, 4.78), ...)` (what, nominal, tolerance, measured; or what, `(max: ..)`, measured), or one row of `target`, `value` and `limit`; `unit`, `conditions`, `instrument`, `operator`, `requirement` |
| Issue | `owner`, `severity` (`minor`, `major` or `critical`), `due` (a revision), `from` (the block that raised it), `requirement`, `closes` (what closes it, the footer) |
| Decision | `owner`, `review`, `requirement`, `chosen`, `alternatives: ((option, why it was dropped), ...)`, `supersedes`, `approver` |
| Bug | `owner`, `requirement` |
| Hazard | `owner`, `risk`, `mitigation` (both printed in the footer), `requirement` |
| Warning | `owner`, `rule` (the rule it breaks, printed in the footer), `requirement` |

A Bug, Hazard or Warning block prints a small icon before its kind label,
the kind's glyph on its colour, so it reads without colour: Bug teal,
Hazard safety yellow with a dark glyph, edge and label (never Issue's red),
Warning amber.

`requirement` is one id or an array of them. A field the kind does not
take, or a value it cannot use, is reported and ignored.

**Verdict.** A Measurement row, and a Calculation result with a target
band or limit, is Pass inside its limits, Warn inside them but under 1 %
of a limit from it, and Fail outside (mockup row 60b): VBUS 4.78 V against
5.00 V ±5 % is Warn. A Measurement's verdict is the worst of its rows; the
printed header shows it, the table each row's Target, Tol., Measured,
Error and Result. The printed rule is the package's `verdict`, kept equal
to `signex_notebook::verdict_of` by a test.

**Citations.** An Issue's `from`, a Decision's `supersedes` and a
Calculation's `inputs` name other blocks by id, in any file of the
notebook. Read the other way, a Measurement "opens" the Issues raised from
it (the printed footer "opens ISS-005"), and a Decision is superseded by
the one that names it.

**A failing Measurement opens an Issue** (mockup row 198, decided as
drawn). For a Measurement with an id and a Fail verdict that no Issue is
raised from, `signex_notebook::open_failing_measurements` writes an
`#issue` right after it: the next free `ISS-` id in the Measurement's own
section (`MEAS-3.2` opens `ISS-3.1`), `status: "open"`, today's date,
`from:` the Measurement and `target:` its failing rows. It does nothing
once the Issue is there.

The notebook tab runs it (#3097): when a compile of the text as it is now
lands, each failing Measurement of the file open in the editor that opens
no Issue yet gets one, titled from its first failing row, "VBUS below
limit" or "VIN ripple above limit" (else the Measurement's title), with no
owner or severity. It is one edit of the editor, so the file is unsaved,
Undo takes it back and Save writes it; Messages says which Issue was
opened. The block the cursor is in waits until the cursor leaves it and a
compile lands, so a value being typed opens nothing. A Measurement gets
its Issue once while the tab is held: one taken back with Undo, or
deleted, is not written again. A chapter's Measurements get theirs when the
chapter is the file in the editor; a read-only notebook gets none.

Writing the Issue does not move the cursor (#3389): the cursor and the
selection keep their place in the text around the change. The same holds
for every write the tab makes for the person rather than at the cursor: a
reference fix, a cell label before a run, measurement operands and Mark
still valid (`notebook_tab::edit::replace_in_editor`).

### Calculation inputs

A Calculation names what it reads in `inputs:` (#3098, mockup row 198),
one entry per symbol, and prints them as a table (Symbol, Quantity, Value,
Source) between its equations and its result line:

```text
#calculation(id: "CALC-2.1", title: [Output voltage], target: (3.30, 2%),
  result: 3.33, unit: "V",
  inputs: (
    ($R_1$, [Upper divider], (part: "R3")),
    ($R_2$, [Lower divider], (part: "R4", was: "31.6k")),
    ($V_"ref"$, [Reference], (part: "U1", param: "Vref")),
    ($I$, [Load], "MEAS-2.1"),
  ),
)[ $ V_"out" = V_"ref" (1 + R_1 / R_2) $ ]
```

- The source is a part's value, `(part: "R3")`, a part parameter,
  `(part: "U1", param: "Vref")`, a block id (`"MEAS-2.1"`, which the
  Calculation cites) or a requirement id (`"REQ-004"`). A bare id,
  `inputs: ("MEAS-011",)`, is an input with no symbol or quantity, the
  earlier form.
- The Value column is read at compile: a part's value from the open design
  (the part values the margin lane's stale marks use), a Measurement's
  reading with its unit. A part or parameter the design does not hold
  prints `missing`; with no design read (the command line) it prints `—`.
  Part parameters are not read from the design yet and print `missing`.
- Without `compute:` the result stays as typed. `was:` stores the part
  value the result was computed with; while the design holds another
  (`4.7 µH` and `4.7uH` are the same value), the row prints
  `33k (was 31.6k)` and the block prints as Out of date.
- The footer names what it is recomputed from, "Recomputed when R3 value,
  R4 value, U1 Vref, MEAS-2.1 changes", and in the preview the time of the
  compile, "computed 14:02". The PDF export prints no time, so the same
  notebook exports to the same file.

### Computed results

`compute:` gives the result from the inputs (#3219), recomputed at every
compile:

```text
#calculation(id: "CALC-2.1", unit: "V", target: (3.30, 2%),
  inputs: (
    ($R_1$, [Upper divider], (part: "R3")),
    ($R_2$, [Lower divider], (part: "R4")),
    ($V_"in"$, [Input], "MEAS-2.1"),
  ),
  compute: "V_in * R_2 / (R_1 + R_2)",
)[ ... ]
```

- The expression is the one Signex uses for every formula (`signex-expr`,
  see `docs/architecture/signex-expr.md`): units are checked, `3.3V /
  10mA` is `330Ω`, and `100k`, `4k7` and `4.7 µH` read as written. A
  part value with no unit is a plain number (`100k` is 100000, not
  100 kΩ), so a divider ratio works as written but `I * R` with `R` read
  from `4k7` gives amperes. A leading `=` is allowed.
- An input is read by its symbol without the dollars, spaces and quotes
  (`$V_"ref"$` is `V_ref`), and a part's value also by its designator
  (`R3`), a part parameter by `U1.Vref`. A Measurement input is its
  reading with its unit.
- The result is given in the block's `unit:`; with no `unit:` it must be a
  plain number. It replaces a typed `result:`, and the verdict and margin
  are taken from it. A computed result follows its inputs, so `was:` no
  longer marks the block out of date.
- The footer's "Recomputed when … changes" names only the inputs the
  expression reads.
- An error, an expression that does not read, a name that is no input, an
  input with no value (a part the design does not hold, a part parameter,
  no design read on the command line), a unit mismatch, or a result in
  another unit, prints in the block as "Result not computed: compute: …"
  with no number, and is a warning in Problems at the block's line, naming
  its id: `CALC-2.1: compute: gives 100000mm, not a value in V`. A block
  with `compute:` needs an `id:`; two blocks with one id print the error.

**Equation numbers.** Under `report`, equations are numbered within their
top-level section, `(2.1)`, `(2.2)`, then `(3.1)` after the next `=`
heading (#3098); an equation before the first section is `(1)`. Notebooks
numbered through the document before (`(1)`, `(2)`, ...) print the new
numbers.

**New blocks.** `signex_notebook::new_block_source` is what the
Calculation, Measurement and Block buttons insert: the next free id of the
kind (`next_block_id`), the kind's fields left blank and dated today.

## How a notebook is read

The scan walks the Typst source with just enough syntax to match brackets
correctly:

- Markup: `\` escapes the next character; `//` starts a line comment
  (except right after `http:` or `https:`); `/* */` comments nest;
  backticks enclose raw text; `$ ... $` is an equation; `[ ]` nest.
- After `#`, a name followed (with no space) by `( )` arguments, `[ ]`
  content and `.field` or `.method( )` steps is one call. Inside `( )` and
  `{ }` strings, comments, raw text and nested brackets are skipped, so a
  `]` in a string does not close a block.
- A block inside another block belongs to the outer one's text.

The **snippet** of a row is the block's body as plain text: comments,
markup markers (`*`, heading `=`, list `-` and `+`) and the equation `$`
are dropped, strings in an equation lose their quotes, and references read as
their names. It is cut at 200 characters.

### Problems

Nothing is passed over silently. Each problem becomes one line in the
Messages panel (source `SIGNEX-NOTEBOOK`) that starts with the file and the
line:

| Problem | What happens |
|---|---|
| Unknown or missing `kind` | The block is skipped. |
| A `kind` that is not a quoted string | The block is skipped. |
| No `[ ]` body right after the arguments of `#annotation` | The block is skipped. |
| An `id` that is not a typed id of the block's kind (`DEC-002` on a `#note`) | The block is listed without an id. |
| An `id` an earlier block of the file has | The block is listed with it. |
| A record field whose value the kind cannot use (a `severity` that is not minor, major or critical, a `from` that is not a block id) | The field is ignored. |
| A bracket, string, raw text, equation or comment that never closes inside a block | The block and the rest of the file are skipped. |
| The same outside any block | The rest of the file is not read. |
| A `status` the kind does not have | The block is listed without a status. |
| A `date` that is not `YYYY-MM-DD` | The block is listed undated. |
| An unknown argument, or a value that is not a quoted string | The argument is ignored. |
| A malformed reference | The reference is left out. |
| A file that cannot be read, or is not UTF-8 | The file has no rows. |

## What the panel reads

- **Scope:** the whole project of the active document (the drawn choice of
  the mock-up), every `.snxnbk` file in `<project>/notebook/` and its
  subfolders (the chapters a notebook includes, mockup row 195), sorted by
  path.
- **When:** the files are read off the UI thread when the panel is shown,
  when the project in view changes (a project is opened, or a switch to
  another project and back), and on the Refresh button. The project-change
  read runs with the panel closed too, since the schematic's annotation
  flags come from it, except for a project whose Close Project is still
  resolving its sheets. While a new read runs, the last list stays shown.
- **Parts:** the same read assembles the project's sheets (open sheets with
  their unsaved edits, the others from disk) and lists every designator and
  the sheet holding it. A `#component` or `#pin` whose part is not in the
  design is drawn amber, with the tooltip "Part deleted from the design".
  When a sheet of the design cannot be read or is missing, no part is called
  gone.

## The panel

It opens from View ▸ Panels ▸ Annotations and from Annotations on the
Design Notebook tab's toolbar (#3386), which runs the same menu message.

- **Tools:** a search field (title, typed id, snippet and reference names,
  any case),
  Refresh, one chip per kind (the kind's icon on its colour box, its name
  and its count over all annotations, #3398), and the
  Part, Status and Date fields. Part lists the parts the annotations name;
  Status lists the statuses they carry; Date offers Any date, Last 7 days
  (today and the six days before) and Last 30 days. A field with a value
  shows it with an x that clears it. New annotation (+) ends the row of
  fields; it writes a Note block at the notebook tab's cursor (decision
  2026-11-24, #3187). See "From the panel to the notebook" for when it is
  live.
- **List:** one header per file (its path and how many rows it shows), then
  its rows newest first, undated last. A row shows the kind's icon box, the
  typed id in mono and the title, the snippet, the reference chips, the
  status pill, the Pass / Warn / Fail pill of a Calculation or Measurement
  and the date (`MM-DD`).
- **A row click** expands it: its review record (the fields of its kind,
  such as Owner, Review, Chosen, Severity, Due, From, Instrument, Operator,
  a Measurement's "2 pass 1 warn", and the blocks citing it: Opens,
  Superseded by, Read by), its file and line, the block as written, a Jump
  button to its first part and Open in notebook beside it. Hovering a row
  (or expanding it) shows the action box: Jump to schematic, when the block
  names a part or a net, and Open in notebook.
- **A part chip** opens the sheet that holds the part, centres and zooms the
  view on it and selects it. **A net chip** highlights the net on every sheet and goes
  to its first member, as the Net Inspector does; that needs a sheet of the
  project in view.
- **Footer:** "N of M annotations" and the number of notebook files.
- **No notebook:** with no `notebook/` folder, or no `.snxnbk` file in it,
  the panel shows "No notebook in this project" at the top, with New
  Notebook and Import .typ… (mockup row 165). When the design has notes on
  its sheets or board, those are listed instead, under a compact row "No
  notebook · New Notebook · Import .typ…" with the same two actions
  (decision 2026-12-01).
- **Width (#3188):** the list scrolls with an embedded scrollbar, so no row
  runs under it. In a row the title ends in an ellipsis and the snippet
  wraps, breaking a long word too; the date, the file header's count and
  the + keep their width. Checked at the narrowest dock
  (`MIN_SIDE_DOCK_WIDTH`), the 240 px left and 320 px right defaults, in Light and Dark
  (`panels/annotations/view_tests.rs`).

## From the panel to the notebook

The panel acts on the notebook tab of the project it lists
(`app/handlers/annotations/notebook.rs`, #3187). The tab edits the notebook
file only; nothing is written to disk before the tab's Save.

| Action | What it does | Greyed, and its tooltip |
|---|---|---|
| New annotation (+) | Writes one Note block at the tab's cursor, as the tab's Block ▸ Note does: one edit, the file marked unsaved, the tab brought to the front. | While no notebook tab shows the notebook file: "New annotation · open a notebook first". While the file is read only (a newer Signex wrote it): "New annotation · the notebook file is read only". |
| New Notebook (empty card) | Opens the notebook tab on its empty state, where a template starts the notebook. | Never. |
| Import .typ… (empty card) | Opens the notebook tab and its import picker; the picker opens once the tab's read has found no notebook file. The picked files start an unsaved notebook. When the tab already holds a notebook (a template not saved yet, so the card still shows) or its file could not be read, nothing is imported and the Messages panel says why. | Never. |
| Open in notebook (a row) | Brings the notebook tab to the front with its cursor on the block's line, as a badge click does. | For a block of a chapter file, which the tab does not show (decision 2026-11-27): "… this block is in a chapter file, which the notebook tab does not show". While no notebook tab shows the notebook file: "… open the notebook tab first" (an implementation choice pending maintainer review; the badge's and the Properties button's Open in notebook open the tab instead). A greyed button takes its click, so the row does not fold and the tooltip stays. |

The line is the block's line as the last scan read the file on disk; after
unsaved edits above the block the cursor can land a few lines off until
Refresh reads the saved file.

## Notes on sheets and boards

The panel also lists the notes placed on the design itself (#2679, decision
2026-11-29), above the notebook's files:

- **What counts:** every text note on a sheet of the project (plain or rich;
  marked **Sheet note**) and every string on the board's **Notes** layer
  (marked **Board note**). A string on any other board layer (silkscreen,
  copper, fabrication) is part of the product, not a note about it, and is
  not listed. The UI-free rule is `signex_notebook::{sheet_notes,
  board_notes}`.
- **Groups:** one header per sheet, then the board, each with its file name
  and how many rows it shows; a sheet or board without notes has no header.
  A row shows the kind marker, the note's first line that is not blank and
  the lines after it on one line.
- **When:** the same read as the notebook files reads the sheets (open ones
  with their unsaved edits) and the project's board (the open board, else
  its file). While the panel is shown, a note added, edited or deleted on an
  open sheet or board shows at once; a closed one is read again on Refresh.
  A board file that cannot be read is a Messages line.
- **Filters:** the search field reads a note's whole text. A placed note
  names no part, has no status and is undated, so the Part, Status and Date
  filters leave it out; the kind chips are the notebook's kinds and do not
  apply to it.
- **A row click** goes to the note: a sheet note opens its sheet, selects
  the note and centres the view on it; a board note opens the board (or
  brings its tab forward), selects the string and centres the view on it.
  A note on a hidden layer is centred but not selected, and Messages says
  so; a note deleted since the read is a Messages line.
- **Footer:** "N of M annotations" counts the placed notes with the blocks.

Kind colours: Note the secondary ink, Calculation the info blue,
Measurement the success green, Issue the error red, Decision purple (Light
`#7A3EA8`, Dark `#D2A8F0`), Bug teal (`#0F6B70`, `#7FD3D9`), Hazard safety
yellow (`#E5B417`, `#F2C94C`) with a dark glyph and edge (`#15171A`,
`#111214`), Warning the warning amber;
`signex_widgets::theme_ext::annotation_kind_colour`. Every kind's icon is
an SVG in `crates/signex-app/assets/icons/annotations/`, shown on the kind
chips, the list rows, the badge card lines and the badges (#3398).

## Notebook badges

A part or net the notebook writes about carries Notebook badges, its
flags, on the schematic canvas (mockup rows 165 and 197). The badges are
on by default; View ▸ Notebook Badges (B in the
Signex Standard profile) hides or shows them on every sheet.

- One flag per block kind on each part and on each label of a net (Caner,
  2026-12-02, #3398): a part with an Issue, a Bug and a Decision carries
  three flags side by side, in the kind order of the panel's chips. A flag
  is a pole with a notched pennant holding its kind's glyph; when the part
  or net has more than one block of that kind, the count stands before the
  glyph. A block naming the part twice (`#component("U1")` and
  `#pin("U1", "3")`) counts once, and so do blocks under one id in several
  files; of those, the worst is the one the flag shows (#3021, #3082).
  Worst runs failing, open issue, Warn or unchecked measurement, passing
  measurement, the rest; a superseded measurement ranks last, since
  `supersedes:` is marked first. So copies mixing Warn and Pass keep the
  Measurement flag blue until every copy passes (decision 2026-12-01).
  Power ports carry none.
- Placement (#3210): a part's or label's row of flags is placed as one
  badge, just outside a corner of its box, tried in the order top-right,
  top-left, bottom-right, bottom-left. It takes the first corner where it
  covers no part (a part's box holds its pins and pin names), no net label
  and no row placed before it; parts are placed before labels, each in
  sheet order. With no free corner it stays at the top-right. The flags of
  a row stand a 5 px gap apart. The corners are chosen at the size the
  rows have when the sheet's paper is fitted into a 1000 x 700 px canvas,
  so they never change while panning or zooming, only when the sheet
  changes; zoomed in a row only gets smaller towards its corner, so two
  rows that do not overlap there never do. Hover and click find the flag
  where it is drawn.
- Each flag takes its own colour from its kind's blocks alone; no ranking
  across kinds picks one colour for the part. A flag is its kind's colour
  (the chip colours above), except: a Measurement flag is red when a
  reading fails and blue when no reading passes or fails; an Issue, Bug,
  Hazard or Warning flag is blue when none of its blocks is open. A
  measurement goes by its verdict, not its status: a Pass verdict counts
  as passing whether the block says `planned`, `done` or nothing; a Warn
  verdict, or a measurement with no limit to judge it against (unchecked,
  the earlier `#annotation(kind: "measurement")` form included), keeps the
  flag blue. A measurement that a later one `supersedes:` stays in the
  count and the card but no longer counts for the colour. An open
  Hazard's flag is safety yellow with its glyph, count and pennant edge
  dark and its pole in the sheet's symbol ink from the canvas palette, so
  it reads on a dark sheet.
- The glyph and count are in the count ink (white in Light, the background
  colour in Dark), drawn after the pennant so the fill never covers them.
  From a two-digit count on, the pennant widens so the count and the glyph
  stay clear of its notch; placement, hover and click use the widened
  pennant.
- Hovering a flag shows its part's or net's card: the part or net with
  its block count, what the worst status of all its blocks says (an open
  hazard, then a failing measurement, then an open issue, bug or warning),
  and one line per block (the kind's icon in its colour, kind, title,
  status, date). Clicking a flag with the Select tool opens the notebook
  at the first block of the flag's kind; the banner then steps through all
  the part's blocks from there.
- A part is matched by the designator the canvas draws for it, so a sheet
  reused under several placements badges each placement's own parts.
- The badges come from the last read, which runs whether or not the
  Annotations panel is open, and show only on the sheets of the project that
  read was of. A notebook file edited outside Signex shows once the project
  is read again (the panel shown, a project switch, or Refresh). While a
  read of another project runs, and with no project in view, there are
  none.
- They are sized from the caption text and keep their size on screen at any
  zoom. They are drawn in the selection layer, so they are editor-only and
  never reach a print or an export.

On a sheet the **status bar** says, after the tool, how many notebook blocks
name the one selected part ("Selected R7 · 3 notebook blocks", left out for
a part the notebook does not name) and, while the badges show, how many
parts and nets of the sheet carry one ("Notebook badges on · 12 parts and 3
nets carry notes on this sheet"; a net with several labels counts once; left
out when none does, as on a project with no notebook) (#3470). Both are for
a sheet of the project the notebook was read for; a sheet of another
project says nothing. The segment sits on the left side of the bar, which
clips in a narrow window, so it never moves the right side.

**Properties ▸ Design notes** lists the blocks of the selected part's badge,
with their count in the header, each with its id (its kind when it has
none), title, and on one line its result, status, owner and date with ` · `
between them ("3.332 V · Pass · Up to date"), and Open in notebook; a row
opens the notebook at its block (#3470). Like the status bar it is for a
sheet of the project the notebook was read for; a part of another
project's sheet lists none. The badge card's rows read the
same, without the owner. A block's result is what a calculation's
`result:` says or a measurement with one reading measured, with its unit
(`3.31 V`), and its Pass, Warn or Fail; a measurement with a verdict leaves
its status out. A calculation with `compute:` shows no result there: its
page prints the result computed from the design (#3219), which the badges
are not read with (what it should show is #4004). A command's answer
carries the block's `owner` and `result` when it has them.

## From the schematic to the notebook

A badge click and Open in notebook name a block by the line the last read
found it on (#3090, mockup row 197).

- The notebook tab opens or comes forward. When it holds the file's text
  the cursor lands on the block at once; while the file is still being
  read, the landing waits and is applied when the read lands, so the cursor
  never stops on line 1 first.
- The file may have changed since the read. The block on the line is taken
  while it is still the same block (the same id, or the same kind and title
  for a block without one); else the block with its id; else the block of
  its kind and title. When the file has none of these, the tab opens on its
  first body line and Messages names the block (decision Q5).
- The block is rung for two seconds: its lines are banded in the editor and
  a ring is drawn round it on the preview page, which moves to the block's
  page; the editor scrolls so the block is in view (decision Q11).
- After a badge click a banner over the tab says "Opened from the schematic
  at R7: block 1 of 2 (MEAS-009)", the id left out for a block without one
  (#3470), with Next block (when the badge has more than one
  block; after the last it goes back to the first) and Back to schematic,
  which brings the sheet the badge was clicked on forward. The banner closes
  on Back to schematic, on Esc and on the first edit (decision Q12).
- Alt+click on a badge (#3211, decision Q13) opens a small menu where it
  was clicked, over the badge's hover card: the part or net with its block
  count, then one row per block with its kind, name (title, else id, else
  kind) and, for a checked block, its verdict. Picking a row opens the
  notebook at that block with the same landing, ring and banner as a
  plain click; the banner counts from that block ("block 2 of 2"). Up and
  Down move through the rows (wrapping), Enter opens the row, Esc, a click
  on the canvas or a tab switch closes the menu. On a badge with one block
  Alt+click opens it as a plain click does; Alt+click anywhere else is a
  plain click.
- The badge's hover card shows only while a sheet is the tab in front; a
  badge click and every tab switch clear it (#3091, decision Q6).

## Cross-probe from the notebook

Cross-probe or Open sheet on a reference card while the notebook tab is in
front (the margin lane's card, the page's right-click menu) goes to the part
as from any card, and more (#3092, mockup row 197):

- Every other symbol, wire and label of the sheet is dimmed until the next
  click on the canvas, Esc, or leaving the sheet (decisions Q7, Q8). The
  amount is Preferences ▸ PCB ▸ Display ▸ Dim other nets, one setting for
  both editors (#3217): 0 % leaves the sheet as it is, 100 % hides the
  rest. Saving a new amount while the dim shows redraws the sheet at once.
  The net highlight and AutoFocus keep their fixed dim (alpha × 0.26);
  while a cross-probe dim shows together with one of them, everything
  dimmed is at the preference amount.
- A strip over the sheet says "From Design Notebook · <section> · Back to
  notebook (Alt+←)", the section being the one that holds the probed
  reference: the cursor's section when the reference is used there, else
  the section of its first use (#3470). It stays while the sheet is in
  front, after the dim ends.
- The notebook goes on the sheet back history, so Back to notebook and
  `sheet_navigation_back` (Alt+Left in both built-in profiles) return to
  it, and Forward goes to the sheet again (decision Q9). The tab comes back
  with the cursor on the line it was on, the preview held on the page it
  showed and scrolled where it was; the editor scrolls to the cursor
  (decision Q10). A notebook whose project has closed is dropped from the
  history as an unreadable sheet is.
- A cross-probe from a card while another tab is in front goes to the part
  only, without the dim, the strip or the history entry.

## References

The same read resolves every reference of every notebook file against the
project (`signex_notebook::resolve_references`), once every sheet of the
design reads; with a sheet missing no reference is checked.

- A part reference is found by the id the file's header stored for it, then
  by its name. A pin needs its part and the pin (by number, then by name).
  A net is found by name; it has no stored id.
- Every placement of a reused sheet carries the same id, so a rename is
  found only in the reference's own channel, read by the project's channel
  designator format (`CH2` of `CH2_R1` under `${Channel}_${Designator}`),
  else as the designator's suffix (`_B` of `R1_B`). A channel that is gone
  reads as not in the design. A part that only one placement carries reads
  as renamed (`U1A` to `U2`) unless both names have a channel and the two
  differ (#3021, #3082).
- A reference that no longer reads as the design does is **stale**, for one
  of three reasons, each with its fixes: **renamed** (the stored id finds
  the part under another designator: Update to the new name), **not in the
  design** (Remove reference, Keep as plain text), **no such pin on the
  part** (Pick another pin). Update all lists every stale reference and
  updates the renamed ones; the others wait for a choice. A rename made
  outside Annotate leaves the text stale until it is updated (decided as
  drawn, mockup row 196).
- A fix rewrites every use in the file and keeps the stored id under the
  new name. Remove reference refuses a use inside code (a block's
  `target:`), where Keep as plain text writes the name as a string; both
  refuse a use read as a value (`#component("R7").value`). A fix edits the
  notebook tab's text and is written on Save, like any notebook edit.
- A reference's **hover card** lists, for a part, its value, footprint,
  sheet, nets, variants and the blocks that use it; for a pin, its name,
  net, connected pins and last measurement; for a net, its parts, sheets and
  last measurement; for a stale reference, why, the part its stored id
  still finds ("Part: same part, id 6f1c…e2, 100k", the id shortened) and
  its fixes; beside the preview a stale card says how many of its uses the
  shown page prints ("In this page 2 of 4 uses") in place of the blocks
  that use it (#3470). Its buttons:
  Cross-probe, Open sheet, Timeline for a part; Cross-probe, Timeline, Copy
  reference for a pin; Cross-probe, Highlight net, Timeline for a net; a
  stale reference's fixes, Update all when a renamed one is among several
  stale, and Show in source. They wrap onto more rows in a narrow card.
  Show in source and Update all act in the notebook tab
  (`DESIGN_NOTEBOOK_TAB.md`, "Margin lane"); from the schematic they say so
  in Messages.
- A card's "Used in" and "Last measured" name a block by its title, else
  by its id (`MEAS-3.2`), else by its kind, so an untitled block leaves no
  empty entry (question 18). A block listed in a command's answer carries
  its `id` when it has one.
- A badge's hover card heads with the part, its value and the block count
  (`C15 · 22 µF · 2 blocks`; a net has no value), then each block as its
  id (its kind when it has none), title, result, status and date, as
  Design notes words them (#3470).
- Typing `@` in the editor opens the **reference picker**: the parts, then
  the nets, whose name starts with what follows the `@`, then those that
  contain it; `U3.` lists the pins of U3. Picking one inserts the Typst
  call; the `@` is never written.

## Commands

Each names the project with `document` (the project or one of its
documents), reads the project's notebook and design off the update thread,
then answers from that read as JSON.

| Command | Operands | Answers |
|---|---|---|
| `notebook_references` | `file?` | Each file's references: kind, name, state (`resolved`, `renamed` with `now`, `deleted`, `missing_pin` with `pins`), stored id, lines, uses and fixes; the totals and what Update all would change. |
| `notebook_reference_card` | `kind` (`component`, `pin`, `net`), `name` (`R7`, `U3.3`, `+3V3`), `file?` | The hover card: facts by kind, the blocks that use it, the last measurement, the actions. |
| `notebook_reference_picker` | `text?`, `limit?` | What `@` and `text` list, each with the call it inserts. |
| `notebook_badges` | `part?` or `net?` | Every badge with its tone and blocks, or the one badge of a part (Properties ▸ Design notes) or net; whether the badges are shown. |
| `notebook_fix_reference` | `fix` (`update`, `remove`, `keep_text`, `pick_pin`, `update_all`), `kind?`, `name?`, `to?`, `pin?`, `file?` | The file and how many uses changed; refused while the notebook tab does not hold the file. |

`toggle_notebook_badges` is View ▸ Notebook Badges; it works in a window
only.

## The `list_annotations` command

`list_annotations document=<project or one of its documents> [id=DEC-002]
[kind=decision] [part=U3]` reads the same files off the UI thread, with no
part lookup and no Messages line, and answers with JSON:

- `files`: per file (`notebook/chapters/power.snxnbk`) its `blocks` the
  operands keep, its `problems` by name (`{"line": 3, "text": ...,
  "problem": "bad_id", "kind": "note", "id": "DEC-9"}`) and its
  `read_error` (`{"io": ...}` or `"not_utf8"`);
- each block: `id`, `kind`, `title`, `status`, `date`, `line`,
  `references`, `snippet`, `record` (the fields above, a Measurement's
  `rows` with `limits`, `error_percent` and `verdict`) and `cited_by`
  (`[{"id": "ISS-005", "citation": "from"}]`);
- `links`: every citation (`by`, `to`, `citation`, `resolved`);
- `unopened_failures`: the failing Measurements no Issue is raised from;
- `count`, `notebook_found`, `unlisted` and `project`.

A bad `id` or `kind` is refused before anything is read.

## Not built yet

These parts of the mock-up are tracked as their own issues: calculation
results computed from their inputs (the result stays typed; a `compute:`
function is a follow-up, #3219), part parameters read from the design for
a Calculation's inputs, the reference
style, the margin-lane placement of the card and the design-backed `@`
picker in the editor (their content and views are built). Open in notebook
(the Properties button and a badge click) lands on a block of the notebook
file only; a block in a chapter file opens the tab without moving the
cursor. A badge does not yet move to a free corner when
it would cover a pin or a label. The header More button is left out until
its items are decided (decision 2026-11-24).
