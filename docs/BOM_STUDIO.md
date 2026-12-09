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

- the variant, the Build qty, the Overage or the currency changes (an undo of
  the project's Build qty or overages included), and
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

- **Variant**, **Build qty** and **Overage**. Build qty and Overage are the
  project's, saved in the `.snxprj` and shared through git (#3715): the
  top-level `bom_build_quantity` (1 is the default) and `bom_overage` in
  hundredths of a percent (2 % is the default); a default is not written.
  Build qty is also the export dialog's Boards quantity. An edit goes through
  the project's General history (`bom_tab/settings.rs`) and leaves the project
  unsaved; what is typed in one box in a row ("2", "25", "250") is one undo
  step, as typing in the Project tab's General fields is. Enter in the box,
  opening the BOM dialog, a save, an undo or any other project edit ends the
  run, so the next typing is a step of its own. An undo puts the boxes back.
  The lines are priced again at every key. Text that is no number is kept
  in its box, marked refused, and changes nothing. A line's own overage is the
  project's too; see "A line's own overage" below, and "Settings moved from
  the preferences" for what a build before #3715 kept.
- The **currency** select lists only the currencies the price cache holds.
  Nothing is converted: a quote in another currency is no price.
- The four tiles, Lines, Parts, Per board and Total for N, each a dash while
  there is no model.
- "Prices cached HH:MM", the time of the newest cached price, and **Refresh
  prices** beside it. It asks the distributors, off the update thread and
  through the one pricing fetcher of Refresh All Pricing
  (`signex_library::refresh_selected_pricing`), for the library rows the lines
  use: each line's own row, its approved alternates' rows, and the rows of its
  MPN. Which distributors may be asked, and with which credentials, is the
  Distributor APIs setting, as for Refresh All Pricing. The button reads
  "Refreshing…" and is inert while a run goes; a second press is ignored. Then
  the libraries are read again and the tab builds again, so the caption time
  and the footer's "Prices from … · cached …" move. A Fixed pick is never
  changed by a refresh; a cell that ran out of stock shows as a Short stock
  issue on its line. A failure (no network, missing credentials, a refused
  distributor) is a Messages line naming the distributor and the reason; what
  was fetched is kept, the rest keeps its old price and time, and the price
  cache is written by the library's atomic save only.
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
  some are ticked. The ticks show one selection bar over the table (see
  "The selection bar").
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
and greyed in Chosen supplier mode; in Compare suppliers mode it is ticked, and
that mode keeps its own ticks (`#`, Value, Qty, Chosen, Line total, every
supplier's group and Status by default).

## Pick rules, Compare suppliers and the Sourcing pane

Each line buys from one cell, an approved MPN at one distributor. Its rule is
Preferred MPN first (the default: the preferred MPN's cheapest distributor
with enough stock, else the next approved MPN's), Cheapest in stock (over every
approved MPN) or Fixed (a cell picked by hand). Lines that share an MPN and a
distributor add their needs against its stock. The rule, the fixed cell and
the approved list are stored in the project on the line's `bom_alternates`
entry (`pick`, `fixed`, `rows`; `docs/FORMAT_VERSIONS.md`, `snxprj/1.8`), and
a line may override rows and rule for one variant (`variants`): the Variant
select reads the override when there is one, and a pick made while a variant is
shown writes only that variant's override. A Fixed cell no longer offered stays
saved and the line shows "Fixed pick not offered"; an override of a variant the
project no longer has stays saved and the pane names it.

Every change (a rule, a pressed price or cell, a reorder or removal of an
approved MPN, Pick cheapest in stock for the ticked lines) is one step of the
project's General history, so Undo takes it back whole.

**Compare suppliers** (the segmented control in toolbar row two) draws each
supplier's Stock, price at the applied break and Supplier PN, calls Supplier
"Chosen" and folds the details column away. The cheapest in-stock price is
green, a price without enough stock has an amber stock figure and is never the
cheapest, the line's pick has the accent ring, and a press on a price picks it.

**The Sourcing pane** splits the tab under the table, full width: its header
carries the line, its need, "N MPNs × K distributors", the Overage (tagged
"project" or "line"; the box is editable, see below), the pick rule, + Add MPN
and the Price breaks toggle. + Add MPN opens the Add MPN card of the line, the
card the row menu opens, and is inert for a line that can keep no approved
list. A row per approved MPN, preferred first, has a grip (an alternate's grip
reorders the list), a Preferred radio (see below), the manufacturer and
lifecycle and a remove button; a column per distributor shows stock, the unit
price at the break, the extended cost, the order and the supplier PN, with the
saving note only when a bigger order costs less. Hover a cell, or turn on Price
breaks, for the 1, 10, 100 and 1000 breaks. The divider drags (the share is kept
in the tab), a double-click on it or the collapse button folds the pane, and
ticked lines stack one block each.

### The selection bar

Ticking lines shows one bar over the table (`edit::selection_bar`): "N lines
selected", **Find alternates**, **Pick cheapest in stock** and **Clear**. Find
alternates opens the review of the edits; Pick cheapest in stock fixes each
ticked line on the cell it would choose, as one undo step. Nothing shows while
no line is ticked.

### The Preferred radio

The radio of an alternate in the Sourcing pane makes it the line's preferred
part (`sourcing/prefer.rs`). By decision 1 a line's parts live in the
schematic, so this is an MPN edit of **every part of the line**, through the
edits' own commit path (`bom_write_line_field`, the Parameter Manager's
writer): one undo step across the sheets. A closed sheet or a held sheet
refuses it, as for any MPN edit.

The project's side follows as one General step (`ProjectBomCommand::Steps`,
made of `MoveList`, `AddAlternate`, `MoveAlternate` and `RemoveAlternate`): a
line named by its MPN moves its list to the new MPN's key, the old preferred
part joins the list at the place the new one had, and the new one leaves the
list. Undo takes the project's step, then the sheets', as for an MPN edit that
moves a list. Messages says what changed: "<new> is now the preferred MPN of
<value>." and "<old> joined the approved list where <new> was."

The list holds library rows, so the old preferred part must be a row of an open
library, and so must the new one. A swap that cannot name them, a line whose own
part is the library row the line is keyed by (it cannot list itself) and a
swap with a closed or held sheet are refused before anything changes, with a
Messages line saying why. The radio of the preferred part does nothing.

### A line's own overage

The pane's Overage box is the line's: a percentage from 0 to 100 gives the line
an overage of its own (tagged "line"), and an empty box gives it the
project's again (tagged "project"). The model reads it through
`StudioSettings.line_overage`, and the lines are priced again at once.

The project keeps it, like Build qty (#3715): the `overage` of the line's
`bom_alternates` entry, in hundredths of a percent, written only while set.
It is the same in every variant. The entry is keyed by the line id the table
uses (the library row, or `mpn:<MPN>`); a line with neither is
`refs:<designators>`, and such an entry keeps only an overage (alternates and
picks are still refused for it). An overage follows its line through an MPN
edit like the approved list. What is typed in the box in a row is one undo
step, as for the project's Overage above, and leaves the project unsaved. Text that is no number stays in the box and changes nothing.

### Settings moved from the preferences

A build before #3715 kept Build qty and the overages in `prefs.json` per
project file (`bom_boards`, and `bom_overage` as the bare number or
`{"project": 250, "lines": {"<line id>": 500}}`). When a BOM Studio tab opens
(or the BOM dialog, for Build qty), each value is copied into the project
where the project holds none yet, line by line, as one undo step
(`bom_tab/prefs_move.rs`); the project shows unsaved changes. A read-only
project (read from a newer format) takes no move. What the project cannot
take stays in `prefs.json`: a line key no line can have, a value out of range
or one this build cannot read (`"much"`). Nothing else writes these keys. After
a save whose file holds the settings as the project does then, the project's
entry is cut down to those leftovers (dropped when none are left); every other
entry stays as read. A later open or session finds only leftovers and makes
no step, so a moved value the person cleared does not come back. A move that
an undo took back by that save is not cut: the next open moves it again (a
redo before the save keeps it). A value the move left alone because the
project held its own stays in the entry when the saved file no longer holds
one (the edit was undone): the next open moves it. `prefs.json` is rewritten
off the UI thread and the in-memory entry follows only once the write
landed; a failed write is said in Messages and the next save tries again.
One such write per key runs at a time: a save made while one runs is
checked when it answers, against what that save wrote: a held value that
file lost goes back into the preferences even when the project changed
since, and only the cut waits for a save that matches it. A discard loses
nothing: the next session
moves the values again, skipping what the project already holds. A loose
sheet keeps nothing.

The approved-list warnings name only real lists: an `mpn:` entry that holds
only a line's overage is not reported as a list left without a line. Enter in
a line's Overage box that was not typed in changes nothing.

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
| Enter, Esc in a cell | commit or cancel the cell being typed in |
| Esc on the row menu or the Add MPN card | closes it |

They act only while the tab is shown and no dialog or menu is over it. A text
box that has the keyboard takes the keys it types with first.

## In-place edits

Code: `crates/signex-app/src/app/bom_tab/edit/`.

- **MPN and Supplier cells.** A pencil shows on the hovered line and on the
  selected one; an empty MPN cell reads "Add MPN" and starts the edit too. The
  field says "Type an MPN" (or "Type a supplier"); Enter commits, Esc cancels.
  A commit sets the `MPN` (or `Supplier`) parameter of **every part of the
  line**, through the Parameter Manager's writer
  (`apply_parameter_commands`): one undo step across the sheets, the sheets
  marked unsaved, written when they are saved. The key written is the one a
  part already carries (`MPN`, `Manufacturer Part Number`, `Part Number`), else
  `MPN` / `Supplier`. A Supplier parameter shows before the priced distributor.
- **Refusals change nothing.** A part on a sheet that is not open refuses the
  whole line with the Parameter Manager's Messages line naming the sheets (open
  them and edit again), the same choice that dialog makes. A held sheet
  refuses with the extension's lease reason. The cell stays open with what was
  typed.
- **Approved MPNs** are the project's `bom_alternates` of the line (item 8),
  edited as one step of the project's General history
  (`ProjectBomCommand::AddAlternates`). A line can keep a list only when its id
  is a line key (`<library id>/<row id>` or `mpn:<MPN>`); a line named by its
  parts refuses with a Messages line. The per-variant override of mockup row 113
  is not stored yet.
- **Row menu** (right press): Add MPN…, Show approved MPNs, Find alternates,
  Cross-probe to schematic, Copy MPN. Each is greyed when it has nothing to act
  on (`menu_live`). It opens at the pointer.
- **Add MPN** card: an MPN / Parametric switch, "Suggested equivalents match:"
  with the line's value, footprint and rating, and the equivalents to tick.
  They come from `search_parts` over the open libraries' cache, minus the
  line's own part and what it lists. Add selected appends the ticked ones in the
  card's order, as one step.
- **Find alternates** (the selection bar, or the row menu for one line) takes
  the details column: one proposal per ticked line with Accept and Reject, and
  Accept all. Accept all is one step.
- **The list follows the MPN.** A line named `mpn:<MPN>` takes the new MPN as
  its key, so an MPN edit moves its approved list to the new key as a General
  step right after the sheet edit (two undo steps: sheets, then project) and
  says so in Messages ("the approved list moved with the MPN: old → new"). A new
  key that already has a list keeps it; the missing rows join after it, in
  order, with no duplicate.
- **Lists with no line.** The sheet and project undo stacks are separate, so
  undoing one side can leave a list under an `mpn:` key no line has. Each such
  list shows at the top of the details column as "Approved list for <MPN> has no
  line" (and as a Messages line once per build) with **Move to line…**, which
  offers the selected line first and a few others and moves the list there as
  one General step, merged as above. Undoing that step strands it again, in
  view.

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

+ Distributor in the matrix heading and Search suppliers… in the details column
are drawn and inert to keep the layout. Add MPN and Find alternates write the
line's own approved list, not a variant's override; the Preferred radio, like
the pick rules, writes the override of the variant shown.

Known limits: the heading row scrolls away with the rows (it is not sticky);
the sheet of a part is read from the printed sheets only, so a part of a
child sheet reached only through the hierarchy shows no sheet.
