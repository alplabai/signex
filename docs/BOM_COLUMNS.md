# BOM columns and templates

The columns a bill of materials lists, the computed ones among them, and the
BOM template file that keeps a set of columns (#1988).

## Computed columns

A computed column has a name, its header, and an `=` expression over the
line's fields and the project variables, evaluated with the one expression
engine (`signex-expr`, see `docs/architecture/signex-expr.md`):

```text
Power   = {VCC}^2 / {Value}
Cost    = {Quantity} * {UnitPrice}
Half    = {Rated Power} / 2
```

A field is written in braces, as the BOM dialog inserts it (#3463). A braced
field may hold any text but `{` and `}`, so a user field with a space in its
name is read too, and `{pi}` reads a field named `pi`, not the constant. A
bare name (`= VCC^2 / Value`) is still read the same way, so an expression
saved before braces keeps its meaning; the two may be mixed. The saved text
is the expression as typed; nothing is rewritten. An unmatched or empty
brace is refused, as an expression that does not parse is.

A name in the expression is looked up in this order, the first that knows it
wins; a name matches exactly, then ignoring ASCII case:

1. The line's own columns: `Quantity` and `Qty` (the line's quantity),
   `FittedQty`, and on a line with a cached price `UnitPrice`, `BuyQty`,
   `ExtendedPrice` and `Stock`.
2. The part's fields: its user fields (`MPN`, `Rated`, ...), `Value`,
   `Footprint`, `Name`, `Description`, `LibRef` and `Designator`. `Value` is
   the value the sheet shows, so an `=` value is read evaluated (#1986).
3. The variables of the sheet the part is placed on (#1987).
4. The project variables (the `.snxprj` `parameters`, with the sheet's
   title block over them, as `${NAME}` reads them).

The cell shows the result with its derived unit (`2.5mW`, `330Ω`) and is
written as that text in CSV, XLSX and HTML.

A grouped line is evaluated once for each of its parts, each with the
variables of its own sheet. When every part gives the same result the cell
shows it; when they differ the cell says so: "Members differ" in the dialog,
`(members differ)` in an exported file. Two equal resistors on sheets with
different `VCC` are one line whose power differs.

A cell whose expression fails (an unknown name, a unit mismatch, an unpriced
line read for `UnitPrice`) is empty. The BOM dialog writes one Messages line
for each such cell when the column is ticked and when the BOM is exported,
naming the line by its designators, the column, the part it failed for on a
line of several parts, and the error:

```text
BOM line 3 (R1, R2): column Power for R2: unknown parameter 'VCC'
```

`bom_lines` (`docs/CLI.md`, "BOM lines") lists the same failures as its
`issues` instead.

## Lifecycle column

The Lifecycle column (#1297) shows the library state of a line's part. It is
not in the default columns; a template or the export's column list adds it
(template key `lifecycle`). The words are fixed English, like the other
headers of an exported file:

| Library state  | BOM word  |
|----------------|-----------|
| Released       | Active    |
| Deprecated     | NRND      |
| Obsolete       | EOL       |
| Draft          | Draft     |
| In review      | In review |
| no library row | Unknown   |

A part is matched to its library row by the `(library_id, row_id)` it was
placed from, else by MPN, the way its price is. A grouped line whose parts
disagree shows the worst, in this order: EOL, NRND, Unknown, Draft and In
review, Active. A part whose library is not open, or out of scope for the
run, reads Unknown.

## BOM templates

A BOM template keeps a set of columns in order, computed ones included: the
column preset of BOM Studio (mockup row 113). It is TOML with the token
`snxbomt/1` (`signex_types::bom_template`; the policy row is in
`docs/FORMAT_VERSIONS.md`):

```toml
format = "snxbomt/1"

[[columns]]
column = "designator"

[[columns]]
field = "MPN"

[[columns]]
name = "Power"
expression = "= VCC^2 / Value"
```

Each column is one of:

- `column`: a standard column by key: `name`, `designator`, `lib_ref`,
  `reference`, `qty`, `value`, `footprint`, `description`, `unit_price`,
  `buy_qty`, `extended_price`, `currency`, `stock`, `distributor`,
  `price_age`, `alternates` (a line's alternate parts, #2938), `lifecycle`
  (a line's library state, #1297);
- `field`: a part field by name;
- `name` with `expression`: a computed column.

A template with no token or a newer one, an unknown key, a column that is
none or several of these, a blank key or field name, a computed column
without a name, an expression that does not start with `=` or does not
parse, or two computed columns of one name is refused, naming the column
(from 1). Signex writes a template one way only, so a template it wrote,
read and written again is byte-identical.

## Implementation notes

These are the implementation's choices, open for the maintainer to confirm
(none is a recorded decision yet):

- The line's own columns are looked up before the part's fields, so a part
  field named `Quantity` does not change what `Quantity` means.
- A grouped line reads the line's `Quantity`, not 1 per part.
- A part whose units sit on several sheets reads the variables of the sheet
  of its first unit.
- On a grouped line, the first part that fails makes the cell an error, even
  when the other parts evaluate.
- A computed column does not read another computed column.
- The template file is its own format (`snxbomt/1`), saved as a
  `.snxbomt` file wherever the user picks (the panel starts in the project
  folder).

## In the BOM dialog

The Columns tab of the BOM dialog (#3164) adds a computed column with
Add computed column…: an inline form with a Name, an Expression (the leading
`=` may be left out), an Insert field list of the first line's fields and
values (a click adds `{Field}` at the end), and a preview of the first line that lists each line whose cell
cannot be worked out, with the reason. A computed column is listed with an
`fx` tag that opens it for editing; its row menu removes it. An unticked
computed column stays listed until it is removed.

The footer's Template menu names the template in use and offers Load…
(replaces the columns, after a confirm when the ticked columns differ from
the template in use), Save as… (writes the ticked columns) and Reset to the
default columns. Decisions: `docs/DECISIONS.md`, 2026-12-01, #3164, and
2026-12-02, #3463 (fields in braces).

The General tab's Prices section has a Boards field (#3463): Buy Qty and
Ext. Price, and so the footer total and a computed column's `BuyQty` and
`ExtendedPrice`, are priced for that many boards, each line buying its
fitted quantity times the boards; Qty stays per board. The quantity is the
project's Build quantity (`bom_build_quantity` in the `.snxprj`, #3715), the
one BOM Studio shows, so the dialog opened again for the project prices the
same build and a teammate gets it through git. A new quantity is one undo
step of the project's General history and leaves the project unsaved; what
is typed in a row is one step, until Enter or the dialog opens again. 1 is
not stored and a loose sheet keeps nothing.
