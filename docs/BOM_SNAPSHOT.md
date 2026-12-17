# BOM Studio snapshot (`.snxbom`)

A `.snxbom` file keeps BOM Studio as it was when the person saved it: the
lines, the offers they were priced from, the picks and the column layout
(mockup row 113, "Save as .snxbom … keeps the lines, offers and edits for
later"). It is a record to open later, **not where edits live**: an edit goes
to the schematic's part parameters, and a snapshot reopened shows what was
true when it was taken (DECISIONS 2026-12-06, Caner).

The token is `snxbom/1`; the version row is in
[FORMAT_VERSIONS.md](FORMAT_VERSIONS.md). The file is JSON, indented two
spaces, ending in a newline. It is a different file from the `.snxbomt`
column template ([BOM_COLUMNS.md](BOM_COLUMNS.md)): a template is a column
preset, a snapshot is a state.

Code: `signex_types::bom_snapshot`.

## API

```rust
pub fn encode(snapshot: &Snapshot) -> String;
pub fn decode(text: &str) -> Result<Snapshot, SnapshotError>;
```

Both are pure: no clock, no file. The time taken is a field the caller sets.
The save writes `encode(..).as_bytes()` through
`signex_types::atomic_io::atomic_write`; the open reads the file and calls
`decode`. `SNXBOM_EXTENSION` is `"snxbom"`.

## Format

```json
{
  "format": "snxbom/1",
  "project": { "name": "Power Board", "path": "power.snxprj" },
  "variant": "Industrial",
  "build_qty": 100,
  "overage_basis_points": 200,
  "currency": "EUR",
  "taken_at": "2026-12-06T09:30:00Z",
  "price_cache_at": "2026-12-06T08:15:00Z",
  "layout": { "columns": ["index", "designators", "mpn"], "visible": ["index", "mpn"],
              "sort_column": "designators", "sort_descending": false,
              "filter": "all", "text": "", "mode": "chosen" },
  "lines": [ { "id": "100n|C_0603", "value": "100n", "footprint": "C_0603",
               "designators": ["C1", "C2"], "per_board": 2,
               "overage_basis_points": 500,
               "approved": [ { "mpn": "GRM188R71H104KA93D", "preferred": true } ],
               "pick": { "rule": "preferred_first" },
               "offer": { "distributor": "Mouser", "supplier_pn": "81-GRM188R71H104KA3D",
                          "unit_price_micros": 1200, "break_qty": 100,
                          "stock": 50000, "age": "2 h" },
               "issues": [] } ]
}
```

(The file itself puts each key on its own line; the byte-exact sample is
`crates/signex-types/tests/fixtures/bom_snapshot/golden.snxbom`.)

| Key | Meaning |
|---|---|
| `format` | `snxbom/1`. Required. |
| `project.name`, `project.path` | The project and its file, the path relative to the snapshot's folder where it can be, with forward slashes. |
| `variant` | The variant shown; left out for none. |
| `build_qty` | Boards in the build, at least 1. |
| `overage_basis_points` | The project's overage in hundredths of a percent (`200` is 2 %). A line's `overage_basis_points` replaces it. |
| `currency`, `price_cache_at` | The pricing currency and when the price cache was filled; left out when not known. |
| `taken_at` | When the snapshot was taken, RFC 3339 text given by the caller. |
| `layout` | `columns` in order, the `visible` subset, the sort (`sort_column`, `sort_descending`), the chip `filter` (`all`, `issues`, `no_price`, `dnp`), the search `text` and the `mode` (`chosen`, `compare`). |
| `lines[].id` | The line's key, unique in the file. |
| `lines[].approved` | The approved MPNs in order; at most one has `preferred = true` (the key is written only when true). |
| `lines[].pick` | `{ "rule": "preferred_first" }`, `{ "rule": "cheapest_in_stock" }` or `{ "rule": "fixed", "mpn": …, "distributor": … }`. |
| `lines[].offer` | The offer the line was priced from; left out when it had none. `unit_price_micros` is whole millionths of the currency unit (`1200` is 0.0012); `break_qty` the price break it is at; `supplier_pn`, `stock` and `age` are left out when unknown. |
| `lines[].issues` | `no_mpn`, `no_footprint`, `no_price`, `short_stock`. |

## Rules

- A newer token (`snxbom/2`, `snxbom/1.1`) or none is refused with a version
  error before the rest is read, so a newer file is refused for its token.
- A missing required field is `SnapshotError::MissingField` naming it.
  A wrong type or an unknown word in an enum, a `build_qty` of 0, a repeated
  line id and two preferred MPNs on one line are `SnapshotError::Invalid`.
- Keys this build does not know are kept at the top level, in each line and in
  each offer (`UnknownJson`) and written back, so reading and writing again
  keeps them.
- One way to write it: a snapshot `encode` wrote, read and written again is
  byte-identical.
