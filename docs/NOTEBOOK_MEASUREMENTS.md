# Design Notebook measurements, timelines and attachments

Mockup row 199. A notebook records bench readings against the parts, pins
and nets of the design, shows the readings of one target over time, and
holds the scope captures, thermal images and simulation plots they were
taken with. The reading rules live in the UI-free crate `signex-notebook`
(`measurement`, `attachment`, `scope`, `record`, `report`); the commands are
`crates/signex-app/src/app/notebook_measurements/`. The file format is
`.snxnbk` (`docs/FORMAT_VERSIONS.md`); nothing here adds a header key.

## A reading

```text
#measurement(
  target: net("+3V3"),
  quantity: "ripple",
  value: 18.0, unit: "mV",
  limit: (max: 30),
  conditions: "VIN 12.0 V, 2.0 A, 25 °C",
  instrument: "LAB-0042",
  operator: "j.berg",
  timestamp: "2026-11-24T15:12",
  attach: "scope/ripple-2A-revB.csv",
)
```

| Field | Meaning |
|---|---|
| `id` | A `MEAS-` id (`MEAS-009`). |
| `target` | One reference or an array of them: `net(..)`, `component(..)`, `pin(..)`. |
| `quantity` | What was measured. The table's Quantity column; without it the target names. |
| `value`, `unit` | The reading, a number as written (`3.310` keeps its zero). |
| `limit` | `(max: 30)`, `(min: 90)` or `(min: 2.9, max: 3.4)`. |
| `nominal`, `tolerance` | The other way to give a limit: `nominal: 3.3, tolerance: 2%`, or an absolute tolerance in the reading's unit, `tolerance: 0.05`. |
| `computed` | The calculated value the timeline draws beside the readings. |
| `conditions`, `instrument`, `operator` | Printed under the table. |
| `timestamp` | `YYYY-MM-DD`, optionally `THH:MM`; `date` is read the same. |
| `rev`, `board` | The design revision and board serial, listed on the timeline. |
| `attach` | The attachment it was taken with, a path inside `notebook/attachments/`. |
| `supersedes` | The `MEAS-` id of the reading it corrects. |
| `requirements` | The requirement ids it shows were met. |
| `taken-with` | The part values it was taken with: `("L1": "3.3 µH")`. |

A field that cannot be read (a computed `value`, a `limit` that is not a
dictionary of numbers, a malformed date or id) is reported with its line,
and the reading is still listed without it.

**A block of readings.** A `#measurement` with a body is a block: each
`#measurement` in its body is one row of its table and takes the block's
id, targets, instrument, conditions, operator, time, revision, board,
requirements, unit and stored part values when it does not set its own. A
block with a `caption:` is a numbered table. A block with its own `value:`
is its own first row.

**Rows.** A `#measurement` written with `rows:` (the review-record form of
mockup row 198, `rows: ((net("+5V"), 5.00, 5%, 4.98), (net("VIN"),
(max: 13), 12.1))`) gives one reading per row (#3096): the row's target, or
its quantity when the first cell is text, its nominal and tolerance or its
limit, and its measured value as written. Each takes the block's id and
fields, and the rows are numbered in the order written, after the block's
own `value:` reading when it has one. The rows are read by the same reader
as the block's record (`record::rows_of`), so the timeline, the lane
counts, the badges and the commands see what the page prints. A block with
`rows: ()` and no value (a planned measurement) is one reading with no
value yet. On the timeline a reading that is one of several in its block
is named with its row: `MEAS-3.1 · row 2`.

**Saved readings are read-only.** A correction is a new reading with
`supersedes:`; `measurement::changed_saved_readings` lists the saved
readings an edit would change, found again by file, id and row (moving a
reading is no change).

## The verdict

The bounds are the limit's; the reference value is the nominal, the one
limit given, or the middle of a range.

- Outside a bound: **Fail**.
- Inside, but closer to a bound than 1 % of the reference value: **Warn**
  ("Warn = inside tolerance, under 1 % from the limit", mockup row 60).
- Otherwise **Pass**.

The Error column is `(value − reference) / |reference|`, in percent to two
significant digits with its sign (`+0.30 %`, `−40 %`); there is none
against a reference of 0. The printed table and the commands give the same
results: the package's `_check` and `measurement::check` follow this rule,
and `tests_measure_print` holds the printed Error column to the crate's.

## The timeline

The timeline of a net, a part or a pin lists its readings newest first,
undated last, with revision, board, conditions and operator, against the
newest reading's limit and computed value. A part's timeline holds the
readings of its pins too. It can show every quantity or one. A failing
reading is a fail; a reading whose stored part values have changed, or
whose attachment's have, is stale. The list exports as CSV
(`measurement::CSV_HEADER`).

In the notebook tab's margin lane the timeline shows one quantity at a
time (#3390, `measurement::shown_quantity`): the one picked in its
header, else the quantity of the measurement named by the card it was
opened from, else the newest reading's. With more than one quantity on
the target the header offers them in a pick list; a quantity no reading
has any more falls back to the newest. Export CSV writes the quantity
shown, as `notebook_timeline quantity=` does. A new target opened in the
lane starts again from its card or its newest reading.

The lane's chart (mockup row 199, `notebook_measurements/views/chart.rs`)
joins the dated readings oldest to newest against the limit (dashed,
captioned above the chart) and the computed value, whose label
(`computed 16.7`) sits on its line at the right end of the plot: under
the line, over it, or ending left of the newest dot, the first of these
inside the plot and clear of every dot (Caner 2026-12-17).
The point values keep clear of that label. Its value axis carries round values (a 1, 2 or 5 step)
with a faint dotted grid line across the plot at each, and its time axis
the date of each reading day; dates too close to read apart drop out, the
newest stays. Each point has its value beside it, as written without the
unit and without trailing fractional zeros (`41.0` reads `41`, `16.70`
reads `16.7`): above and right of the point, else the first clear spot of
above-left, below-right and below-left inside the plot. The newest value
is placed first and always shows, moved inside the plot when no spot is
clear; another with no clear spot is left out.

## Attachments

```text
#attachment("scope/ripple-2A-revB.csv",
  caption: [Output ripple on +3V3 at 2 A],
  target: (net("+3V3"), component("C15")),
  taken-with: ("L1": "4.7 µH", "C15": "22 µF"),
  taken: "2026-11-24T15:12",
  channels: ((name: "CH1", label: "+3V3", coupling: "AC", scale: "5 mV", bandwidth: "20 MHz"),),
  time-scale: "1 µs",
  cursors: (y1: "9 mV", y2: "-9 mV", x1: "1 µs", x2: "3 µs"),
  trigger: (time: 0),
)
```

The file is a path inside `notebook/attachments/` (a path that climbs out
of it is reported and skipped). It prints as a numbered figure with a
source line naming the file, when it was taken and the part values it was
taken with. A CSV is drawn as a plot; a picture (`png`, `jpg`, `svg`, ...)
is shown as is; a missing or unreadable file prints a note in its place,
never a compile error.

**Copied into the project.** A file dropped on the page, picked from
Figure or named on the command line is copied into
`notebook/attachments/<folder>/` (`scope`, `images`, `sim` or `files` by
its kind, or a folder asked for), under a plain name numbered while it is
taken (`ripple-2.csv`). The inserted call stores the current value of
every part its targets name (`attachment::attachment_call`).

**Stale.** An attachment, or a reading, is stale once a part it stored a
value for has another value in the schematic, or is gone. `4.7 µH`,
`4.7uH` and `4.7 μH` are the same value. While the design is not read
nothing is stale. The figure prints a Stale mark and a note naming the
change ("Stale: taken with L1 = 3.3 µH; L1 is now 4.7 µH."). Mark still
valid stores the current values in the call (`attachment::mark_still_valid`).
The values are read per placement (`R1_A`, `R1_B` for a sheet placed
twice). A design that cannot be stitched gives no values, not each sheet's
bare designators, so Mark still valid refuses rather than store a value
without its instance (#3082).

## Scope captures

A scope CSV is read as: optional lines of instrument metadata, a line of
column names (`Time (s),CH1 (V)`), an optional line of units (`s,V`,
`Second,Volt`), then one line per sample, the time first. Commas,
semicolons or tabs separate the cells; with semicolons a decimal comma is
read. Blank lines and lines starting with `#` are skipped. A ragged line or
a cell that is not a number is an error with its line.

The plot is 10 × 8 divisions. A scale not given is the 1-2-5 step that
fits the samples (an AC channel is drawn around its mean, filling six
divisions; a DC channel around zero). The legend names the channel, its
label, coupling, scale and bandwidth limit (`CH1 +3V3 AC · 5 mV/div · 20
MHz BW`); the readout gives ΔY (peak to peak), ΔX and the frequency from
the cursors; the trigger is marked when it is on screen (at time 0 when
none is given). A trace of more than 800 points keeps the lowest and
highest sample of each run, so a spike is never dropped.

### Printing

The plot is an SVG of lines only, drawn as vectors in the PDF; its labels
are laid out by the package in the page's fonts. A Typst package reads
only inside its own root, so Signex serves the package what it prints
(`signex-notebook` `derived`): `derived/attachments.json` (every
attachment's kind, presence, stale changes, image path or plot), each
attachment image, and each plot. The PDF is always white, so the plot and
the table use fixed print colours, not the app theme. Two exports of the
same notebook are the same bytes.

## Commands

Each names the project with `document=<the project file, or any document
of it>`, reads `notebook/design.snxnbk`, its chapters and the attachments
they name off the UI thread, and is answered once that lands. Every answer
also carries `notebook` (the notebook file) and `load_problems` (a chapter
that could not be read). A project with no readable notebook file is
refused with the reason.

| Command | Operands | Answer |
|---|---|---|
| `notebook_measurements` | `document` | `readings` (each reading with `quantity_label`, `target_text`, `tolerance_text`, `measured_text`, `error_text`, `error`, `verdict`, `changes`, `superseded_by`), `summary` (readings, pass, warn, fail, unchecked, stale readings, attachments, stale and missing attachments), `problems` |
| `notebook_timeline` | `document`, one of `net`, `part`, `pin` (`U3.3`), `quantity` | `timeline` (target, quantity, unit, limit, computed, `entries` newest first, readings, fails, stale), `quantities` of the target, `csv` |
| `notebook_attachments` | `document` | `attachments` (each with `present`, `changes`, `plot`, `error`, `readings`), `summary`, `problems` |
| `export_notebook_timeline` | as `notebook_timeline`, and `path` | writes the CSV; `path`, `readings` |
| `mark_notebook_attachment_valid` | `document`, `file` (an attachment) or `id` (a reading) | writes the notebook file; `file`, `line` |
| `attach_notebook_file` | `document`, `path`, `kind` (the folder), `text` (the caption), `net`, `part`, `pin` | copies the file and adds its figure at the end of the notebook file; `file`, `copied_to`, `call` |

The reads are queries (the read capability, on the agent channel too).
`export_notebook_timeline` needs the export capability;
`mark_notebook_attachment_valid` and `attach_notebook_file` write the
project and need the save capability. On the command line a path operand
of a command that writes is confined to the allowed roots, so a file
attached from outside the project needs `--allow-path`. A headless or agent
run reads the notebook files only inside the project (regular files,
through no link out of it) and writes the attached copy only there: an
`attachments` folder linked out of the project is refused (#3080). The
design's sheets that give the part values are read the same way: with a
sheet linked out of the project the design is not read whole, so nothing is
stale and Mark still valid is refused. The notebook file Mark still valid
or Attach file writes is confined too (both writes are checked before the
copy lands), a write target that climbs with `..` past its existing folders
or ends at a link that leads nowhere is refused, and the file attached must
be a regular file within the headless size cap (a FIFO would hang the run).
With the tab open, a confined run uses the tab's text only when the notebook
file is inside the project, and takes an open sheet only when its file is.
The notebook tab's preview reads an attachment only inside the project, as
the PDF export does, so one linked out shows as missing.

## Not built yet

- The timeline panel and the attachment card in the notebook's margin
  lane, and the toolbar's Measurement (Ctrl+Shift+M) and Figure buttons,
  wait for the Notebook tab; their views are
  `notebook_measurements::views`.
- Holding saved readings read-only in the editor waits for the Notebook
  tab's save; `changed_saved_readings` is what it asks.
