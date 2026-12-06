# BOM Studio

The BOM Studio tab (#2793, mockup row 113) shows a project's bill of
materials as a table you can read, sort, filter and cost for a build. It is a
page tab, `<project> — BOM`, one per project, in the shared document-tab
shell. This page describes what is built; the later parts are listed at the
end.

It opens from Tools ▸ Reports ▸ Bill of Materials…, from the BOM Studio row
of the panel commands and from the Variant Manager's Open in BOM Studio, which
picks the variant. The BOM dialog stays at File ▸ Export ▸ BOM….

## Where the code is

| What | Where |
|---|---|
| The lines, need, stats, filter, sort, columns | `signex-bom/src/studio/` (pure data, no UI) |
| Tab state (per project, in `document_view.bom_studio_tabs`) | `signex-app/src/app/bom_tab/state.rs` |
| Messages (`ExportMsg::BomStudio`) | `bom_tab/msg.rs`, routed in `bom_tab/update.rs` |
| The build off the update thread | `bom_tab/build.rs` |
| Keys | `bom_tab/keys.rs` |
| The view | `bom_tab/view.rs` and `bom_tab/view/` |
| Pinned columns | `kit/table/pinned.rs` |
| Catalog | `locales/en-US/bom_studio.ftl` |

## Data

The model is built off the update thread. The update thread gathers what the
BOM export gathers: the project's sheets, the library's part names, the cached
prices (`price_book_in`), the alternates and the parts the board leaves out.
The roll-up (`rollup_with_validation`) and `StudioModel::build` then run on the
worker port (`io_ports::worker::run_job`). The answer is a
`BomStudioMsg::Built` that carries the request's generation; an answer for an
earlier request is dropped.

The tab asks again when

- the variant, the Build qty, the Overage or the currency changes, and
- the sheets changed since the last build: `finish_update` compares
  `DocumentState::sheet_content_epoch` with the one the tab was built for and
  asks only for the tab that is shown, and never while a build runs.

A project with no sheet open, or whose channel naming cannot be read, builds
nothing; the tab says why.

The variant select lists Base and the project's variants. A tab starts on the
project's active variant, or the variant it was opened with. The build uses the
BOM dialog's options with not-fitted parts included, so the DNP chip counts
them.

## The top bar

Row one is the shell's toolbar:

- **Variant**, **Build qty** and **Overage**. Build qty is the export dialog's
  Boards quantity: both read and write the `bom_boards` key of `prefs.json`
  per project (`bom_boards.rs`). Overage is kept beside it under `bom_overage`
  as hundredths of a percent per project (`bom_overage.rs`); 2 % is the default
  and is not stored. Both writes go through the ordered prefs write, off the UI
  thread. Text that is no number is kept in its box, marked refused, and
  changes nothing.
- The **currency** select lists only the currencies the price cache holds.
  Nothing is converted: a quote in another currency is no price.
- The four tiles, Lines, Parts, Per board and Total for N, each a dash while
  there is no model.
- "Prices cached HH:MM", the time of the newest cached price.
- **Export** opens a popover; see "Export and .snxbom" below.

Row two is the filter box (Ctrl+F focuses it), the chips All, Issues, No price
and DNP with their counts, the grouping (Value + Footprint, the only one), and
**Columns n / m**.

## The table

`#` and Value are pinned at the left (with the tick column) and Status at the
right. The columns between them scroll sideways inside what is left. The
pinned sections never move; where they meet the scrolled columns there is a
hairline edge with a soft shadow, so nothing scrolled shows through next to a
pinned column. The three sections are built from the same lines at one row
height, so they line up. The kit part is `kit::table::pinned_table`.

- A heading sorts by its column; a second press turns the sort around. The
  sorted column's arrow is the accent colour.
- The tick column's heading selects every shown line, with a dash when only
  some are ticked. The selection bar these ticks are for is a later unit.
- The ▸ of a line with several parts shows its parts as rows
  `designator · sheet`. The sheet is read from the project's printed sheets.
- An issue line has an amber Status pill (the first issue: No MPN, No
  footprint, No price, Short stock) and a flat amber tint across its row; the
  others read OK. A line with alternates shows `+N` after its MPN.
- The prices in the table are the line's quote at the build quantity; a missing
  value is a dash.

The footer says "N of M lines · filter X · grouped by Value + Footprint ·
sorted by Y ▲" and, at the right, "Prices from <distributors> · cached <date
time>".

## Columns

The chooser lists the 16 fixed columns, one row per distributor in the price
cache, and Status: the mockup's 19 with three distributors; 13 are shown by
default. Tick a column to show it, drag its grip onto another row of the same
group to reorder it. `#`, Value and Status are pinned and cannot be moved.
Reset to default restores the 13 and the order. A distributor's group is listed
and greyed: its data arrives with Compare suppliers.

Save as column preset… asks for a file and writes the shown columns as a BOM
template (`snxbomt/1`, `docs/BOM_COLUMNS.md`) through the BOM dialog's template
write. A column a BOM file has no column for (`#`, Supplier PN, Status) is left
out of the template.

## Details column

320 px. For the selected line (the first shown while none is, as the mockup
does): its value and designators, its status, "Line N · q per board · Q for ×B",
**Cross-probe to schematic**, the Parameters (Value, Footprint, Description,
MPN, Manufacturer and the line's sheets), and for a line with no MPN a note
and a disabled Search suppliers…. With no line: "No line selected".

Cross-probe opens the sheet of the line's first part (`open_sheet` with
`AfterOpen::Reveal`) and selects that part. `Reveal` takes one object, so the
other parts of the line are not selected.

## Keys

| Key | Does |
|---|---|
| Up, Down | the selected line moves |
| Enter, Space | the selected line's parts show or hide |
| Ctrl+F (Cmd+F) | the filter box takes the keyboard |
| Esc | clears the filter box, then the chip |

They act only while the tab is shown and no dialog or menu is over it. A text
box that has the keyboard takes the keys it types with first.

## Empty states

- No project open: "No project open", its text and Open Project…, the File
  menu's open-project action.
- A project whose lines are being read, or could not be: a line saying so.
- A table with no line: "Nothing to show" for a project with no part, the
  DNP chip's own sentence, or "No lines match the filter."

## Export and .snxbom

The Export popover has **CSV…**, **XLSX…** and **Save as .snxbom…**, a note,
and three radios for the approved MPNs in a CSV or XLSX: Preferred MPN only,
Alternates as extra columns (the default, "MPN 2, Manufacturer 2, MPN 3…")
and Alternates as extra rows (one row per further MPN under its line, with the
line's # and Value, in the MPN and Manufacturer columns).

- **CSV and XLSX** write the shown columns in the table's order, for the lines
  the filter and sort show (`bom_tab/export/rows.rs`). Every cell is text as the
  table writes it, a price to three places and a total to two with the
  currency in the heading; a dash is an empty cell; Status lists every issue.
  The signex-output writers do the quoting and the formula guard. The file is
  made when the item is pressed, then saved through the export write (atomic,
  off the UI thread).
- **Save as .snxbom…** writes the snapshot of the whole model, with the layout,
  sort and filter as they are (`export/snapshot.rs`). The price becomes
  `unit_price_micros` in `export/money.rs`: the product with a million, rounded
  half to even; a negative or non-finite price leaves the offer out. The
  time taken is read from the clock port in update. The project path is made
  relative to the file's folder where it can be.
- **Open .snxbom…** (the No project open card, or a double-click on a
  `.snxbom` row of Projects) reads the file off the UI thread and decodes it. A tab titled
  `<file> — BOM (snapshot)` shows it: no build, and Variant, Build qty,
  Overage and the currency change nothing. A refused file (a newer or missing
  token, bad JSON, a missing field, a read error) is said in Messages with its
  full path and the typed reason, and nothing opens.

A line's approved MPNs are its preferred MPN, then the alternates the project
lists for it (library row keys, `bom_alternates`), each looked up in the open
libraries and replaced by the row's MPN and manufacturer
(`export/approved.rs`). A row whose library is not open keeps its key in the
MPN's place, and Messages says how many could not be named. A snapshot keeps
the list (MPNs only, as the format has no manufacturer) and a reopened
snapshot tab exports from it. The price break an offer was priced at is not
kept: the order quantity stands in, and the line total and order quantity
come back the same on open.

## Not built yet

Compare suppliers and the per-supplier columns' data, pick rules, the
Sourcing matrix and its pane, inline edits (MPN, Supplier, the line's own
overage), alternates management and Refresh prices. The controls for them are
left out of the tab, except Search suppliers…, which is drawn disabled to keep
the layout.

Known limits: the heading row scrolls away with the rows (it is not sticky);
the sheet of a part is read from the printed sheets only, so a part of a
child sheet reached only through the hierarchy shows no sheet.
