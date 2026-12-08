# signex-batch parity fixtures (#1304, U7)

Small projects the batch CLI tests read. They check that the GUI export
path and the CLI path write byte-identical BOM, netlist and PDF files, and that
`erc` exits with the right code.

The files are read-only inputs. A test that runs a command that writes beside
its input copies the folder to a temp dir first; nothing here is ever rewritten.

Each project is self-contained: the parts embed their library bodies in the
sheet (`[extras.sheet.lib_symbols]`), and the `.snxprj` lists no libraries,
except `bom_lib` and `board_models`, which each declare the one library they
hold. The BOM reads the
placed symbols (value, footprint, library id, fit state); the library state
only adds price, lifecycle and library-name columns, which are blank in every
project but `bom_lib`. No board file.

Parts are generic: `R1 10k`, `C1 100n`, a 1x02 header, and a one-pin driver for
the ERC pair. Every UUID is fixed. Every pin tip and wire end is on the
1.27 mm connection grid.

How they were made: written by hand from `docs` / the format code, with the
library bodies and symbol tables copied from
`crates/signex-app/assets/sample-project/linear-regulator.snxsch`, the `.snxprj`
shape from `crates/signex-types/src/project.rs`, the `variant_settings` shape
from `crates/signex-types/src/project/variant_settings_tests.rs` and the
`rules.erc_net_waivers` shape from `crates/signex-types/src/project/rules/tests.rs`.
They were not opened in the app and no test has run on them yet (see "Not
verified" at the end).

Tests that only need a file's text read it with `include_str!` /
`include_bytes!` (the engine tests do this with the sample sheet), so there is
no runtime file IO in test code.

## The fixtures

| Folder | Project file | Sheets | What it exercises |
|---|---|---|---|
| `flat/` | `flat.snxprj` | `main.snxsch` | The plain path. Two unwaived ERC warnings (the open pin, and the `OUT` label drawn over J2's body), no error. |
| `hier/` | `hier.snxprj` | `top.snxsch`, `stage.snxsch` | One child file placed twice (`StageA`, `StageB`). Per-placement designators: BOM, netlist and page numbering must agree. |
| `variant/` | `variant.snxprj` | `main.snxsch` | One assembly variant `Lite`: R2 does not fit, R1 changes value. |
| `erc_error/` | `erc_error.snxprj` | `main.snxsch` | The smallest project with one unwaived ERC error. Exit code 1. |
| `erc_waived/` | `erc_waived.snxprj` | `main.snxsch` | The same sheet, the error waived in the project. Exit code 0. |
| `erc_image/` | `erc_image.snxprj` | `main.snxsch` | One placed image, `assets/images/logo.svg`, whose file is not there (the folder holds no `assets/`). One missing-image Warning (#3641). |
| `erc_layout/` | `erc_layout.snxprj` | `main.snxsch`, `builtin.snxsch` | The layout rules (#3665), one finding of each kind. `main` draws with the project's frame template `templates/frames/acme_a4.snxsht`, `builtin` with the built-in `iso_a4_landscape`. The project turns every other rule off, so the report holds only these. |
| `erc_policy/` | `erc_policy.snxprj` | `top.snxsch`, `child.snxsch` | The layout policy rules (#3666), one finding of each kind: the four net drawing policies and the sheet rule's spacing and keepout. Both pages draw with the built-in `iso_a4_landscape`; `top` places `child` once. The project turns every other rule off. |
| `bom_lib/` | `bom_lib.snxprj` | `main.snxsch` | Parts placed from a library the project declares (`libs/Conformance/Conformance.snxlib`): the BOM's price, lifecycle and library-name columns (#3639). No wires. |
| `board/` | `board.snxprj` | the `flat` sheet (not copied; the app parity test reads `flat/main.snxsch`) | The flat project with a saved board (#3646): `board.snxpcb` has a 40 x 20 mm outline, nets VIN / GND / OUT matching the sheet, J1, C1, R1, J2 with pads, one track and one via. R1 is a mechanical footprint linked to the sheet's R1, so the board leaves it out of the BOM. `crowded.snxpcb` is the same outline with two tracks of different nets 0.05 mm apart (a DRC clearance error); the parity test puts it in place of `board.snxpcb`. The folder holds the project and the two boards only. |
| `board_models/` | `board_models.snxprj` | the `flat` sheet (not copied, as for `board/`) | The DRC of a rule that measures part bodies (#3663). `board.snxpcb` is `board/board.snxpcb` with a `lib_ref` column: C1 came from footprint `01940000-0000-7000-8000-000000000b21` (`Tall`) of the library `libs/Bodies/Bodies.snxlib` (id `01940000-0000-7000-8000-000000000b01`), which the project declares (project-local). That footprint embeds (`snxfpt/1.4`, `[[models]]`) a 413-byte STEP of one triangle, (-0.5, -0.4, 0), (0.5, -0.4, 0), (0, 0.4, 6) mm, so C1's model is 6 mm tall. The project stores one DRC rule, `rule tall on component require height <= 5mm then error`, so C1 is one height error (`C1 is 6 mm tall, needs at most 5 mm`); no other part has a library footprint or a stored height. The library holds no table, symbol or other footprint. `outjob/board_models.snxout` runs a Gerber over it with Validate stopping on errors; the app parity test (`batch_parity/board_jobs.rs`) and `signex-io-fs`'s `model_tests.rs` read it. |
| `outjob/` (board jobs) | none (job files only) | none | `board.snxout` (Gerber, NC drill, test points, IPC-2581, ODB++, pick and place, BOM; Validate on with ERC and DRC; group folders, release folder, zip) runs over `board`; `drc_stop.snxout` (Gerber and BOM, `on_errors = "stop"`) runs over `board` with `crowded.snxpcb`, so DRC stops the run; `board_models.snxout` (Gerber, Validate stopping on errors) runs over `board_models`, so its body rule stops the run. App-versus-CLI parity in `batch_parity/board_jobs.rs`: the app side has the board tab open. |
| `outjob/` | none (job files only) | none | Export Jobs for `outjob` (#3636), run over the `flat` project (`release.snxout`: PDF, PNG, BOM and netlist, Validate on, group folders, a release folder and a zip) and over `erc_error` (`stop.snxout`: Validate stops the run). The `outjob` parity test and the CI step read them. |

The ERC pair needs two folders because the waiver lives in the `.snxprj`; the
sheet is the same bytes in both (`e2c00000-...` uuids in both).

### What each sheet draws

`flat/main.snxsch` (A4, one page):

```
J1.1 --VIN-- C1.1 --- R1.1      R1.2 ---OUT--- J2.1
J1.2 --GND-- C1.2               J2.2  (left open on purpose)
```

`hier/top.snxsch` places `stage.snxsch` twice. Each placement has sheet pins
`IN` (input), `OUT` (output), `GND` (bidirectional). J1.1 (VIN) wires to both
`IN` pins; `GND` joins by a global label `GND` on J1.2 and on both `GND` pins;
StageA.OUT goes to J2.1 and StageB.OUT to J2.2.
`stage.snxsch` is `IN -- R1 -- node(OUT) -- C1 -- GND`, with hierarchical labels
`IN`, `OUT`, `GND`. Its symbols carry one `instances` entry per placement
(`/<StageA uuid>` and `/<StageB uuid>`), so StageA's parts are R1/C1 and StageB's
are R2/C2. Without those entries the netlist export refuses ("a sheet file is
placed more than once and its designators are shared").

`variant/main.snxsch`: `J1.1 -- R1 -- node(OUT) -- {R2, C1} -- GND`.
Nets: VIN = J1.1, R1.1; OUT = R1.2, R2.1, C1.1; GND = J1.2, R2.2, C1.2.
`variant.snxprj` is `snxprj/1.1` and holds:
`variant_definitions = ["Lite"]`, `active_variant = null`, no default variant.
`Lite`: R2 `fitted = false`; R1 parameter `Value = 47k`. Base is the sheet as
drawn. Tests must pass the variant by name (`Lite`) or none; the project
itself selects nothing.

`erc_error/main.snxsch` and `erc_waived/main.snxsch`: U1 and U2 are two
`Device:Driver` parts, each with one `output` pin, joined by one wire named
`SIG` (global label). Output against output is the error cell of the pin
matrix.

`erc_layout/` (A4, two pages, every part a pinless `Test:Box`, body 10.16 x
5.08 mm about its anchor). `acme_a4` has a 20 mm margin and a 120 x 30 mm
title block, so on A4 its inner border is (20, 20)-(277, 190) mm and its title
block (157, 160)-(277, 190); `iso_a4_landscape` has the standard 10 mm margin
and 110 x 28 mm block, (10, 10)-(287, 200) and (177, 172)-(287, 200).

| Sheet | Object | Where | Seeds |
|---|---|---|---|
| `main` | U1, U2 | (60.96, 60.96), (66.04, 63.5) | part overlap: the bodies share (60.96, 60.96)-(66.04, 63.5) |
| `main` | net label `SDA`, U3 | label (101.6, 60.96), U3 (104.14, 60.96) | text overlap: the label's text lies on U3's body |
| `main` | U4 | (20.32, 101.6) | outside the border: its body spans x 15.24-25.4 across the border at x 20 |
| `main` | U5 | (165.1, 165.1) | title-block collision: its body lies in the block |
| `main` | net label with empty text | (127, 127) | unnamed label |
| `builtin` | wire | (5.08, 50.8)-(30.48, 50.8) | outside the border: it starts left of x 10 |
| `builtin` | wire | (200.66, 165.1)-(200.66, 180.34) | title-block collision: it runs into the block at y 172 |

`erc_policy/` (A4, two pages, `iso_a4_landscape`, so the inner border is
(10, 10)-(287, 200) mm). `Test:Box` is the pinless box of `erc_layout`;
`Device:Driver` the one-output part of `erc_error` (body 5.08 mm square, pin
tip 5.08 mm right of the anchor, left when mirrored); `power:VCC` a power
port with no body, its pin tip at its anchor. The project's
`rules.layout` sets `SDA` direct, `LBL` label, `VCC` power and `XS` port, and
one sheet rule for every sheet (`other`): parts at least 5.08 mm apart and
the keepout `Legend`, 40 x 20 mm at the inner border's top-left corner, so
(10, 10)-(50, 30).

| Sheet | Objects | Seeds |
|---|---|---|
| `top` | U1 (box) at (30.48, 20.32) | keepout: its body lies in `Legend` |
| `top` | U10, U11 (boxes) at (60.96, 101.6), (73.66, 101.6) | spacing: the bodies are 2.54 mm apart |
| `top` | U30, U31 at (50.8, 63.5), (88.9, 63.5), each wired to a local `SDA` label | direct: `SDA` is two wire trees joined by name |
| `top` | U20, U21 (mirrored) at (50.8, 127), (71.12, 127), one wire between their pins, local `LBL` on it | label: U20 is the first pin of the labelled tree, U21 has no label of its own |
| `top` | U40, U41 (mirrored) at (50.8, 152.4), (71.12, 152.4), one wire between their pins, a stub up to `VCC` at (55.88, 147.32) | power: U41 reaches the port through U40's wire |
| `top`, `child` | U50 at (101.6, 152.4) and U60 at (50.8, 63.5), each with a global `XS` on its pin | port: `XS` reaches `child` by its global name; the sheet symbol has no pin |

`bom_lib/main.snxsch` places four parts. `libs/Conformance/` is a copy of the
format conformance library (`docs/fixtures/library-format/library/`), minus its
footprints and STEP file: the `.snxlib` and `symbols/conformance-symbols.snxsym`.
Its library id is `01940000-0000-7000-8000-000000000001`, its name `Conformance`.

| Part | Placed as | Row (library table) | Row's state | Cached price |
|---|---|---|---|---|
| R1 `10k`, `R_0603` | symbol `...0011` (`Resistor`), `row_id ...0041` | `R-10K-0603` (`resistors`) | Released | `ExampleDistributor` `ED-123`, EUR, stock 5000, 0.1 at 1, 0.02 at 100, 0.0085 at 1000, fetched 2026-01-03 10:00 UTC |
| R2 `1k`, `R_0805` | symbol `...0011`, `row_id ...0042` | `R-1K-0805` (`resistors`) | Draft | none |
| U1 `NAND`, `SOIC-14` | symbol `...0012` (`Dual NAND`), `row_id ...0043` | `U-NAND-DUAL` (`logic`) | In review | none |
| R3 `22k`, `R_0402` | `Device:R`, no library link, `mpn` `ex-r0603-10k` | none: matched by MPN to `R-10K-0603` | (Active, by the MPN) | (the same quote, by the MPN) |

Expected cells (BOM columns Designator, LibRef, Unit Price, Currency, Lifecycle):
R1: `Conformance/Resistor`, 0.1 (quantity 1), `EUR`, `Active`; R2:
`Conformance/Resistor`, blank price and currency, `Draft`; U1:
`Conformance/Dual NAND`, blank price and currency, `In review`; R3:
`Device:R` (no library, so no name), 0.1, `EUR`, `Active`. The Price Age cell
is the age of the 2026-01-03 10:00 UTC fetch at the run's clock (three days at
2026-01-06 10:00 UTC). The default BOM (six columns) shows only the LibRef
names; the other cells are checked through the writer with those columns on
(`signex-batch` `library_columns::tests`, the app's `batch_parity/library.rs`).

## Expected ERC (per fixture)

Counts are the project run's `ErcSummary` (`signex_erc::run_project`): findings
no waiver hid (`unwaived`) and findings a waiver hid (`waived`). Default
rule set and severities; the fixtures set none (`rules.erc` is absent), but
`erc_layout`, which turns every rule but the five layout rules off and leaves
those at their default, Warning, and `erc_policy`, which does the same for the
six layout policy rules.

| Fixture | unwaived error / warning / info | waived error / warning / info | Finding |
|---|---|---|---|
| `flat` | 0 / 2 / 0 | 0 / 0 / 0 | `builtin::unused_pin`, Warning, "Pin on J2 is not connected", J2 pin 2 at (106.68, 104.14) mm; and `builtin::text_overlap`, Warning, "Label 'OUT' overlaps the body of 'J2'", at the label (106.68, 99.06) mm: the global label sits on J2's pin tip and its text runs right, over the pin and into the body (x 109.22-114.3). Nothing waives them. |
| `hier` | 0 / 0 / 0 | 0 / 0 / 0 | none |
| `variant` | 0 / 0 / 0 | 0 / 0 / 0 | none |
| `erc_error` | 1 / 0 / 0 | 0 / 0 / 0 | `builtin::pin_type_conflict`, Error, net `SIG`, U1 and U2 (one finding for the net, not one per pin). |
| `erc_waived` | 0 / 0 / 0 | 1 / 0 / 0 | the same finding, hidden by the net waiver `(builtin::pin_type_conflict, SIG)` in `rules.erc_net_waivers`. |
| `erc_image` | 0 / 1 / 0 | 0 / 0 / 0 | `builtin::image_file_missing`, Warning, "Image file missing: assets/images/logo.svg. The image keeps its place and draws a placeholder.", at the image's centre (35.4, 30.4) mm. The sheet has nothing else to find. |
| `erc_layout` | 0 / 7 / 0 | 0 / 0 / 0 | All Warning. `main`: `builtin::part_overlap` "Parts 'U1' and 'U2' overlap" at (63.5, 62.23); `builtin::text_overlap` "Label 'SDA' overlaps the body of 'U3'" at (101.6, 60.96); `builtin::object_outside_border` "Part 'U4' extends outside the sheet border" at (20.32, 101.6); `builtin::title_block_collision` "Part 'U5' overlaps the title block" at (165.1, 165.1); `builtin::unnamed_label` "Net label at (127.000, 127.000) mm has blank text" at (127, 127). `builtin`: `builtin::object_outside_border` "Wire from (5.080, 50.800) to (30.480, 50.800) mm extends outside the sheet border" at (5.08, 50.8); `builtin::title_block_collision` "Wire from (200.660, 165.100) to (200.660, 180.340) mm overlaps the title block" at (200.66, 172.72). |
| `erc_policy` | 0 / 6 / 0 | 0 / 0 / 0 | All Warning. `top`: `builtin::net_policy_direct` "Net SDA is drawn as 2 separate wire trees on sheet top.snxsch; its policy is Direct" at U31's wire (97.79, 63.5); `builtin::net_policy_label` "Pin U21.1 on net LBL has no LBL label; its policy is Label" at (66.04, 127); `builtin::net_policy_power` "Net VCC reaches U41.1 by a wire, not a power port; its policy is Power" at (66.04, 152.4); `builtin::sheet_min_spacing` "Parts 'U10' and 'U11' are 2.54 mm apart; the sheet rule asks 5.08 mm" at (67.31, 101.6); `builtin::sheet_keepout` "Part 'U1' lies in keepout 'Legend'" at (30.48, 20.32). `child`: `builtin::net_policy_port` "Net XS crosses to sheet child.snxsch without a sheet port; its policy is Port" at U60's `XS` label (55.88, 63.5). |

Exit codes the `erc` subcommand must give (plan U5): 0 clean, 1 unwaived finding
at or above `--fail-on` (default `error`), 2 usage or unreadable project.

| Fixture | default (`--fail-on error`) | `--fail-on warning` |
|---|---|---|
| `flat` | 0 | 1 |
| `hier` | 0 | 0 |
| `variant` | 0 | 0 |
| `erc_error` | 1 | 1 |
| `erc_waived` | 0 | 0 |
| `erc_image` | 0 | 1 |
| `erc_layout` | 0 | 1 |
| `erc_policy` | 0 | 1 |

Why a net waiver and not a per-finding waiver (`rules.erc_waivers`): that one
needs a content fingerprint of the involved objects, which cannot be written by
hand. The net waiver is keyed by rule id and net name only. A No-ERC directive
on the pin tips would also silence the error, but a directive is not counted as
waived (the engine drops the finding), so it cannot show a waived count.

Which rules were read to get these numbers: `rules/mod.rs` (unused pin, dangling
wire, orphan label, hier port, bad sheet pin, duplicate designator),
`rules/pin_type_conflict.rs`, `rules/net_completeness.rs`, `rules/sheet_pins.rs`,
`project_names.rs` and `project_run/mod.rs`. The hierarchical project uses the
same text for the root's global label and the child's hierarchical label on
each shared net (`VIN`, `GND`), so the project-wide "net has multiple names"
rule (Info) has only one distinct name per net and stays quiet. The two `OUT`
nets carry only the child's label.

## Expected BOM

Default export options: grouped, columns Name, Description, Designator,
Footprint, LibRef, Qty; not-fitted and DNP parts left out. Name is the value
because no `Name` field is set; Description is empty. Rows are in natural order
of their first designator.

`flat` (Base):

| Designators | Value | Footprint | LibRef | Qty |
|---|---|---|---|---|
| C1 | 100n | C_0603 | Device:C | 1 |
| J1, J2 | Header 1x02 | PinHeader_1x02_P2.54mm | Connector:Conn_01x02 | 2 |
| R1 | 10k | R_0603 | Device:R | 1 |

`hier` (Base; the child's parts are listed once per placement under the
designator that placement resolves to):

| Designators | Value | Footprint | LibRef | Qty |
|---|---|---|---|---|
| C1, C2 | 100n | C_0603 | Device:C | 2 |
| J1, J2 | Header 1x02 | PinHeader_1x02_P2.54mm | Connector:Conn_01x02 | 2 |
| R1, R2 | 10k | R_0603 | Device:R | 2 |

`variant`, Base (no variant):

| Designators | Value | Footprint | LibRef | Qty |
|---|---|---|---|---|
| C1 | 100n | C_0603 | Device:C | 1 |
| J1 | Header 1x02 | PinHeader_1x02_P2.54mm | Connector:Conn_01x02 | 1 |
| R1, R2 | 10k | R_0603 | Device:R | 2 |

`variant`, `Lite` (R2 left out, R1 value replaced, so R1 no longer groups with R2):

| Designators | Value | Footprint | LibRef | Qty |
|---|---|---|---|---|
| C1 | 100n | C_0603 | Device:C | 1 |
| J1 | Header 1x02 | PinHeader_1x02_P2.54mm | Connector:Conn_01x02 | 1 |
| R1 | 47k | R_0603 | Device:R | 1 |

`variant`, `Lite` with not-fitted parts included: the table above plus
`R2 | 10k | R_0603 | Device:R`, one part, not fitted (fitted 0, not fitted 1).

`erc_error` and `erc_waived`: one row, `U1, U2 | driver | SOT-23 | Device:Driver | 2`.

## Expected nets (netlist)

Terminals are `designator-pin`. Names are the exported net names.

`flat`:

| Net | Terminals |
|---|---|
| VIN | C1-1, J1-1, R1-1 |
| GND | C1-2, J1-2 |
| OUT | J2-1, R1-2 |

J2-2 is on no net (it is the open pin the ERC warning is about).

`hier`:

| Net | Terminals |
|---|---|
| VIN | J1-1, R1-1, R2-1 |
| GND | J1-2, C1-2, C2-2 |
| StageA's OUT net | J2-1, R1-2, C1-1 |
| StageB's OUT net | J2-2, R2-2, C2-1 |

`VIN` and `GND` win as Global names over the children's Hierarchical `IN` and
`GND`. The two `OUT` nets are named by the child's Hierarchical `OUT`, prefixed
by the sheet-symbol name (`StageA`, `StageB`); the exact exported text is not
pinned here (see "Not verified").

`variant` (the variant does not change connectivity):

| Net | Terminals |
|---|---|
| VIN | J1-1, R1-1 |
| OUT | C1-1, R1-2, R2-1 |
| GND | C1-2, J1-2, R2-2 |

`erc_error`, `erc_waived`: one net `SIG`: U1-1, U2-1.

## Pages (PDF)

`flat`, `variant`, `erc_error`, `erc_waived`: 1 page. `hier`: 3 pages in hierarchy
order, `top`, then `stage` as StageA, then `stage` as StageB (a sheet reached N
times prints N page copies, `docs/HIERARCHY.md`). Title blocks carry a fixed
date (`2026-01-01`). The PDF writer puts no date of its own in the file, so two
runs with the same clock give the same bytes and need no normalising. The
xlsx BOM does carry one (`created` and `modified` in `docProps/core.xml`);
the parity tests blank exactly those two before they compare.

## Where the tests are

- Parity (GUI export handlers against the batch library, byte for byte):
  `crates/signex-app/src/app/handlers/menu/export/tests/batch_parity/`.
- Exit codes of the built binary: `crates/signex-batch/tests/exit_codes.rs`.

## Not verified

Nothing here was built or run (no cargo in this unit). The expectations come
from reading the code.

- **Info counts.** The tables say 0 info findings everywhere. The rules that
  could add one are `part_without_footprint`, `part_without_value`, `off_grid`,
  `symbol_outside_sheet` and `net_multiple_names`; each fixture was built to
  stay clear of them, but only a run confirms the zeros. Tests that gate on
  info should wait for the first real run.
- **`hier` OUT net names and page count.** Taken from the naming rule and the
  page-copy rule, not observed.
- **`Device:Driver` has no body hash.** It is keyed by its library id and its
  symbols name no `body_ref`, which the loader reads as "draw by library id".
  The other bodies keep the sample project's hashed keys.
- **`bom_lib`.** Written by hand from the conformance library and the
  `library_link` fixtures of `signex-types`; the body keys' 8-hex suffixes
  (`#0a1b2c3d`, `#1b2c3d4e`) are placeholders. The sheet has no wire; only a
  run confirms its other findings. The expected BOM cells above come from
  reading the code, not from a run.
- **`erc_image`.** Written by hand from `docs/SCHEMATIC_IMAGES.md`, "File
  format"; its hash is a placeholder (the file is absent, so any hash reads as
  missing). The sheet has no part, wire or label, so the one finding is the
  image's; only a run confirms there is no other.
- **`erc_layout` and the `flat` text overlap.** Written by hand; the text
  boxes come from the bundled faces' glyph widths and the label placement
  in `signex_output::svg`, read, not run. `SDA` lies well inside U3's body;
  `flat`'s `OUT` reaches about 0.7 mm into J2's body.
- **`board`.** Both boards were written by hand from the corpus boards in
  `crates/signex-types/tests/corpus/pcb/` (not by the format writer; nothing
  was run). Pads are in the footprint's frame and carry copper layers only.
  That `board.snxpcb` passes DRC with no error (so `board.snxout` is not
  stopped at Validate) and that `crowded.snxpcb` fails it are read from the
  rules, not observed; the `board/` run also gives unconnected-net warnings.
- **`board_models`.** Written by hand (#3663): the board is `board/`'s with a
  `lib_ref` cell, the library manifest follows `bom_lib`'s, and the footprint
  follows the conformance library's `R_0805` with a `[[models]]` entry whose
  `data` is the raw-deflate + base64 of the STEP text (made outside Signex;
  its SHA-256, size and inflated bytes were checked, but it was not deflated
  by Signex's own level-6 writer, which the format does not require). That
  the importer reads the triangle 6 mm tall, and that C1's height is the only
  DRC error, are read from the code, not observed.
