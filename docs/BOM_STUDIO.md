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
- **Export** is drawn and inert. Its popover is a later unit.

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
"project" or "line"), the pick rule, Add MPN (inert until the edits of BOM
Studio send it) and the Price breaks toggle. A row per approved MPN, preferred
first, has a grip (an alternate's grip reorders the list), the manufacturer and
lifecycle and a remove button; a column per distributor shows stock, the unit
price at the break, the extended cost, the order and the supplier PN, with the
saving note only when a bigger order costs less. Hover a cell, or turn on Price
breaks, for the 1, 10, 100 and 1000 breaks. The divider drags (the share is kept
in the tab), a double-click on it or the collapse button folds the pane, and
ticked lines stack one block each.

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

## Not built yet

Inline edits (MPN, Supplier, the line's own overage), alternates management
(Add MPN, making an alternate the preferred part, + Distributor), Refresh
prices, Export's popover and
`.snxbom`. The controls for them are left out of the tab, except Export and
Search suppliers…, which are drawn disabled to keep the layout.

Known limits: the heading row scrolls away with the rows (it is not sticky);
the sheet of a part is read from the printed sheets only, so a part of a
child sheet reached only through the hierarchy shows no sheet.
