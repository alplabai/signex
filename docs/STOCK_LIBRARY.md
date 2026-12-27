# The bundled stock library

`assets/stock-library/` is the library every Signex install ships: the
resistors, capacitors, connectors, 74HC logic and so on that the
Components panel lists under **Stock**. Installers copy it next to the
program (`<exe dir>\library\Stock.snxlib` on Windows,
`../share/signex/library/` on Linux, `../Resources/library/` on macOS).

## Users: read-only

An installed Signex always mounts the stock library read-only. Opening a
stock symbol or footprint for editing goes to **Copy to Library** (#813):
the copy lands in a library of the user's own and the stock file is never
written.

## Maintainers: edit it in Signex (#1892)

The committed files are the source of truth. To change what ships:

1. Run a build from a source checkout with `SIGNEX_EDIT_STOCK=1`, e.g.
   `SIGNEX_EDIT_STOCK=1 target/release/signex` (PowerShell:
   `$env:SIGNEX_EDIT_STOCK = "1"; target\release\signex.exe`).
   Signex mounts `assets/stock-library/Stock.snxlib` writable and logs a
   warning saying so. The variable is ignored for an installed copy: only
   a path ending in `assets/stock-library/Stock.snxlib` qualifies, so an
   update can never overwrite maintainer edits.
2. Edit the stock symbols, footprints and component rows in the normal
   editors and save. Saves write straight into the checkout.
3. Commit the changed files under `assets/stock-library/` on a branch and
   open a PR, with a `changelog.d/` fragment.

Recovery actions that write outside a save (git re-init, binding repair)
stay refused on the stock library in this mode.

## What the tests protect

Designs reference stock parts by `library_id` + primitive / row uuid, so
`crates/signex-app/tests/integration/stock_library_determinism.rs` and
`stock_library_rows.rs` check the committed files, not the generator
(`committed_footprints_equal_the_generator_output` covers only the 14 chip
footprints, `Chip-*` plain and `-Polarised`; the rest can be edited in the
app with `SIGNEX_EDIT_STOCK=1`):

- the library id stays `019df45d-af5e-7a00-8c3b-dd3bf89b40ae`;
- every pinned footprint, symbol and row id is still present (adding parts
  is fine, removing a shipped one fails);
- the library opens through the real adapter, every symbol round-trips
  byte-identically, pins sit on the schematic grid, and the 74HC and
  connector shape rules hold for any part, old or new.

Never copy the folder to make a "second stock library": two mounted
libraries may not share an id (#1894), so the copy is refused.
Giving a copy its own library id lets it open, but it then breaks design
references: a design names a row by library id, so a part placed from the
copy points at the copy's id, and a stock reference never resolves to the
copy's rows. A copy with a new id is a different library, not stock.

## The seed generator

`crates/signex-app/examples/build_stock_library/` wrote the first version
of these files and still pins their ids (`ids.rs`, `rows.rs`). Rerunning
it would discard every edit made in Signex, so it refuses to write while
`Stock.snxlib` exists unless you pass `--force`:

```text
cargo run --example build_stock_library -p signex-app -- --force
```

The generator reproduces the committed library (#3472): on a clean
checkout `--force` changes no file. It writes a file only when its content
differs. A footprint that differs from the committed file only in its
`format = "snxfpt/…"` line is left as committed: 16 stock footprints keep
the older token `snxfpt/1`, which reads the same content as `snxfpt/1.1`.
A footprint whose content changes is written whole, with the lowest token
its new content needs (`FootprintFile::format_token`), so a change that
needs a newer token moves that one file to it. The output lists each
footprint as `wrote` or `kept`.

### Adding a part

A new part touches only its own files and rows:

1. Edit the generator, not the committed files: a footprint in its land
   module (`chip.rs`, `soic.rs`, `header.rs`, `screw.rs`, `crystal.rs`, or a
   new one registered in `main.rs`), a symbol in
   `examples/build_stock_library/symbols/` (`passive.rs`, `connector.rs`,
   `logic.rs`). Give it a pinned id row in `ids.rs` (footprints, symbols) and
   a component row in `rows.rs`. Set the pin text in the builder: the
   helpers `name_hidden` and `labels_hidden` hide the name, or both name and
   number; a pin with neither is drawn with both.
2. Run the command above. The parts you did not touch come out byte for byte
   as committed, so `git status` lists only the new files and the
   manifest.
3. Commit the generated files with the generator change, and add a
   `changelog.d/` fragment.

If an edit made in Signex (`SIGNEX_EDIT_STOCK=1`) changes a part, carry the
same change into the generator in the same PR, or the next `--force` would
undo it.

`stock_library_determinism.rs` pins this, in three tests:
`reseeding_the_committed_library_changes_no_file` runs the generator over a
copy of `assets/stock-library/` and fails if any file changes;
`generator_output_pins_the_committed_library` writes into an empty folder and
compares every file with the committed one byte for byte, except that a
footprint's format line may read `snxfpt/1.1` where the committed file says
`snxfpt/1`; `a_changed_footprint_is_rewritten_and_the_rest_are_kept` checks
that only a footprint whose content changed is rewritten.

The four power ports (GND, VCC, +3V3, +5V) take their stem and head
geometry from `power_port_lib_symbol` in `signex-types`, so a stock port
and a built-in one are the same size (#2091, #2101). Their committed files
were edited in place to match the generator, which keeps any other edit
made in Signex. Since 2026-11-21 every port has the 1.27 mm stem GND always
had: VCC, +3V3 and +5V went from 2.54 mm to 1.27 mm (pin length and head
moved one grid step closer to the pin tip), edited in place the same way,
and GND is byte-identical. The resistor (R) and inductor (L) were reshaped
in #2101, with their pins kept at ±3.81 mm.

No symbol version was bumped for it, for the reason given under Chip
passives below: drift is decided by content hash, not by version. A sheet
that embedded a copy of VCC, +3V3, +5V, R or L from the Stock library reads
it as drifted, which is correct since the library changed, and shows the
library update notice for it. R and L are the most used parts, so most
sheets show the notice. GND does not drift. A placed port keeps connecting:
its tip stays at the origin and the sheet's own entry wins.

## Chip passives

R, C, L, Ferrite and Fuse default to `Chip-0805`; D, D_Schottky, D_Zener
and LED default to `Chip-0805-Polarised` (pad 1 = cathode, silkscreen
bar). Each row also lists the sizes 0201, 0402, 0603, 1206, 1210 and 2512
(the matching `-Polarised` ones for the diodes) as alternate footprints,
so the footprint picker offers them without a pin-map override: pads 1 and
2 match the symbol pins.

IPC-7351 itself gives fillet goals, not fixed per-size lands, so the
reference is "IPC-7351 Density Level B (manufacturer tables)". Sources:

- 0201 to 1210: KEMET, "Surface Mount Multilayer Ceramic Chip Capacitors
  (SMD MLCCs) - C0G Dielectric, 10-250 VDC (Commercial Grade)", C1003_C0G,
  3/30/2016, p.10, "Table 3 - Chip Capacitor Land Pattern Design
  Recommendations per IPC-7351", Density Level B.
- 2512: Vishay D/CRCW e3 thick-film chip resistors, Doc 20035,
  "Recommended Solder Pad Dimensions", reflow (no IPC-labelled nominal 2512
  land was found).
- Courtyard: KEMET V1 x V2 (rounded up to 0.1 mm) for 0201 to 1210; 2512
  follows the same rule (pad extent plus 0.25 per side, rounded up to 0.1).
- 3D body height: the thickest KEMET Table 2A code of the size (0201 to
  1210), Vishay D/CRCW H for 2512.

The per-size numbers are in
`crates/signex-app/examples/build_stock_library/chip.rs`. `Chip-0805`
follows the same table (1.15 x 1.45 mm pads, 1.80 mm centres) since #1938.
No footprint or row version was bumped for it: new placements and
footprint loads by name get the new 0805 land, but a part already placed
keeps its footprint and an existing PCB keeps its copper, and Library
Updates shows no entry. (Stock is Personal mode, so a version bump would
be applied silently on open and dirty every design using a stock part.)

## Polarised capacitor, transistors and Values (#2468)

`C_Polarized` defaults to `Chip-0805-Polarised` with the polarised sizes as
alternates: its pin 1 is the positive plate, which the land's pad 1 marks
(the band a polarised chip capacitor carries). Q_NPN, Q_PNP, Q_NMOS and
Q_PMOS pair with the new `SOT-23` land, whose pins 1, 2, 3 are the B, E, C
and G, S, D of the stock symbols. The land is from the onsemi SOT-23 (Case
318-08) package drawing's mounting footprint: 0.8 x 0.9 mm pads, 0.95 mm
pitch, 2.0 mm row to row; body 2.9 x 1.3 mm, 1.11 mm high; the courtyard
holds body and land plus 0.25 per side. Numbers in
`crates/signex-app/examples/build_stock_library/sot23.rs`. These numbers
are not verified against JEDEC TO-236, and the land is flagged for review
(see "Datasheet-derived lands" below).

Every stock footprint carries a Description, and the single-use ones a
Default Designator (SOIC-8, SOIC-14, SOIC-16 and QFN-16 `U?`, SOT-23 `Q?`,
the headers and screw terminals `J?`, the crystals `Y?`, the mounting hole
`H?`, the fiducial `FID?`); a chip land serves several kinds of part and
names none. The 74HC rows carry their part number as `value`; the generic
parts leave Value, Manufacturer and MPN empty for the designer.

## Datasheet-derived lands (#2479, #3285)

Ruling (Caner, 2026-12-02): the lands that were held for a drawing and
standards check are built from public maker data sheets only, and each is
marked datasheet-derived with its part, maker, document and revision. Every
stock row now has a footprint; `stock_library_rows.rs` checks it.

Each land below is drawn for one concrete current part, from the component
maker's own published PDF. The source is recorded three times:

- on the row: its document (the Datasheet field) is the PDF's URL,
  labelled `Land: <maker> <part>, <document>, <revision> (<how>)`, where
  `<how>` is "maker's recommended land" or "derived from the maker's
  drawing"; the crystal row also lists the 3225 source as a second
  document. The row has no other datasheet field for a land source, so the
  label carries it;
- in the row's Description and the footprint's Description, which end with
  the same label;
- in the generator, as a `LandSource` per land (`land::source` in
  `crates/signex-app/examples/build_stock_library/land.rs`).

Where the data sheet gives a recommended land, the copper is that land
unchanged. Where it gives only a hole (the headers and screw terminals),
the copper is derived from the drawing with one rule:

- hole: the maker's recommended PCB hole;
- pad: the largest hole (nominal plus its tolerance, or the nominal when no
  tolerance is given) plus a 0.30 mm annular ring per side, rounded up to
  0.05 mm; pad 1 square, the rest round.

For every land the courtyard is the larger of body and land plus 0.25 mm
per side, rounded up to a whole 0.1 mm (the chip land rule), the fab
outline is the body, and the mask opening is 0.05 mm per side (SMD paste
0). Dimensions are the data sheets' published values, in mm. The numbers
are in `soic.rs`, `header.rs`, `screw.rs` and `crystal.rs` under
`crates/signex-app/examples/build_stock_library/`, and
`stock_library_determinism.rs` checks them.

### SOIC-14 (74HC00, 74HC02, 74HC04, 74HC08, 74HC14, 74HC32, 74HC86)

- Part: SN74HC00, D package (SOIC-14). Maker: Texas Instruments.
- Document: SCLS181H, package drawing D0014A (4220718/A). Revision:
  Rev. H, August 2021.
- URL: <https://www.ti.com/lit/ds/symlink/sn74hc00.pdf>
- Maker's recommended land ("Example board layout").

| Dimension | mm |
|---|---|
| Pad (along x across the lead) | 1.55 x 0.6 |
| Pitch | 1.27 |
| Row to row, pad centres | 5.4 |
| Body | 8.55 to 8.75 x 3.8 to 4.0 (8.65 x 3.9 drawn) |
| Lead span | 5.8 to 6.2 |
| Height | 1.75 maximum |

The seven 74HC rows all bind this land.

### SOIC-16

- Part: MC74HC595A, SOIC-16. Maker: onsemi.
- Document: MC74HC595A/D, case 751B issue M (98ASB42566B, dated
  18 Oct 2024). Revision: Rev. 27, February 2025.
- URL: <https://www.onsemi.com/download/data-sheet/pdf/mc74hc595a-d.pdf>
- Maker's recommended land ("Recommended mounting footprint").

| Dimension | mm |
|---|---|
| Pad (along x across the lead) | 1.12 x 0.58 |
| Pitch | 1.27 |
| Across the outer pad edges | 6.40 |
| Row to row, pad centres | 6.40 - 1.12 = 5.28 |
| Body | 9.90 x 3.90 (basic) |
| Lead span | 6.00 (basic) |
| Height | 1.75 maximum |

No stock row has 16 pins yet; the land ships for a part a user adds. A TI
74HC SOIC-16 was not used because the TI 74HC data sheets show the 16-lead
D package without a land.

### Pin headers 1x02 to 1x10 (single row)

- Part: M20-999 series, 2.54 mm single-row vertical pin header. Maker:
  Harwin.
- Document: customer information sheet M20-999XXXX (DRG-00479).
  Revision: issue 23, 17.12.18.
- URL: <https://content.harwin.com/m/0df15f6e0f9f48e2/original/DRG-00479-Technical-Drawing-Datasheet-M20-999-pdf.pdf>
- Derived from the maker's drawing (the sheet gives the hole, not a pad).

### Pin headers 2x05, 2x10 (dual row)

- Part: M20-998 series, 2.54 mm dual-row vertical pin header. Maker:
  Harwin.
- Document: customer information sheet M20-998XXXX (DRG-00478).
  Revision: issue 24, 17.12.18.
- URL: <https://content.harwin.com/asset/1590d228-db5c-4836-ab0c-0f146730b624/DRG-00478-Technical-Drawing-Datasheet-M20-998-pdf.pdf>
- Derived from the maker's drawing (the sheet gives the hole, not a pad).

Both header series:

| Dimension | mm |
|---|---|
| Recommended PCB hole | 1.02 +/- 0.05 (drilled 1.02) |
| Pin | 0.64 +/- 0.02 square; largest diagonal 0.66 x sqrt(2) = 0.93, inside the smallest hole 0.97 |
| Pad | 1.07 + 2 x 0.30 = 1.67, rounded up to 1.70 |
| Pitch | 2.54 (and 2.54 between rows) |
| Housing | 2.54 per contact along the row, 2.54 deep per row (5.08 for two rows), 2.54 high |

The footprint frame is +Y down, seen from the top (`LIBRARY_FORMAT.md`
§4). A single row runs along the Y axis with pin 1 at the +Y end, the
bottom seen from the top, marked by its square pad. A dual row numbers pins
1 and 2 on the top row seen from the top (odd left, even right), as the
`Conn_2xN` symbols do, so pin 3 is under pin 1. The 1x07 and 1x09 lands
have no row.

### Screw terminals 1x02, 1x03 (5.08 mm)

- Part: TB007-508 series terminal block (TB007-508-02, TB007-508-03).
  Maker: Same Sky (formerly CUI Devices).
- Document: TB007-508 data sheet. Revision: rev. 1.04, 09/12/2024.
- URL: <https://www.sameskydevices.com/product/resource/tb007-508.pdf>
- Derived from the maker's drawing (the PCB layout gives the hole, not a
  pad).

| Dimension | mm |
|---|---|
| PCB layout hole | 1.60 (no tolerance given; drilled 1.60) |
| Pin | 1.00 x 0.80 (diagonal 1.28) |
| Pad | 1.60 + 2 x 0.30 = 2.20 |
| Pitch | 5.08 |
| Body | 5.08 per way long (10.16, 15.24), 10.25 deep, 14.00 high |
| Pin row | 4.90 from the rear face, 5.35 from the wire-entry face |

The origin is the body centre, so the pin row sits 0.225 mm off it, toward
+Y and the rear face. In the footprint frame +Y is down, seen from the top
(`LIBRARY_FORMAT.md` §4): the wire entry faces -Y, the top edge seen from
the top, and pin 1, the square pad, is at -X, on the left seen from the
top and so on the right seen from the wire side. The maker's sheet does
not number the poles, so pin 1 is our convention; the pads are unchanged
in 0.0.2. The 0.60 mm interlock tab on one end of the body is left out of
the courtyard.

### Crystal, HC-49/US SMD (the crystal's default)

- Part: ABLS, HC-49/US (AT49) SMD crystal. Maker: Abracon.
- Document: ABLS series data sheet, drawing 450669. Revision: rev. AD,
  issued Sept. 7, 2022.
- URL: <https://abracon.com/Resonators/ABLS.pdf>
- Maker's recommended land ("Recommended land pattern").

| Dimension | mm |
|---|---|
| Pad | 5.6 x 2.1 |
| Pad centres | 9.5 apart |
| Body | 11.4 +/- 0.2 x 4.7 +/- 0.15 |
| Lead span | 12.7 +/- 0.6 |
| Height | 4.2 maximum |

Pad 1 is on the left, pad 2 on the right; the two pads are the crystal's
pins 1 and 2.

### Crystal, 3.2 x 2.5 mm four-pad (the crystal's alternate)

- Part: ABM8, 3.2 x 2.5 mm ceramic SMD crystal. Maker: Abracon.
- Document: ABM8 series data sheet. Revision: revised 07-29-20.
- URL: <https://abracon.com/Resonators/ABM8.pdf>
- Maker's recommended land ("Recommended land pattern").

| Dimension | mm |
|---|---|
| Pad | 1.3 x 1.05 |
| Gap between pads | 1.0 across X, 0.7 across Y |
| Pad centres | +/-1.15 (X), +/-0.875 (Y) |
| Body | 3.2 +/- 0.2 x 2.5 +/- 0.2 |
| Height | 0.80 maximum |

Seen from the top, pad 1 is bottom left, 2 bottom right, 3 top right and 4
top left, counter-clockwise; in the file (+Y down) pads 1 and 2 are at
+0.875 and pads 3 and 4 at -0.875. The crystal sits between pads 1 and 3,
on one diagonal; pads 2 and 4 are the lid
(GND). `STOCK-Crystal` offers this land as an alternate footprint whose
binding maps the symbol's pin 2 to pad 3 (pin 1 stays on pad 1), so pads 2
and 4 carry no symbol pin; tie them to ground on the board as the maker
shows.

Compared with a second maker's top-view drawing (Kyocera CX3225GB): pad 1
bottom left, counter-clockwise, the crystal on pads 1 and 3, as this land
has it; the turning direction is pinned by
`regression::stock_land_orientation`. That drawing marks pads 2 and 4 not
connected, so tying them to ground suits both parts. Its pad (1.3 x 1.05)
and X pitch (2.3) equal this land's; its Y pitch is 1.85 against this
land's 1.75 (Abracon's), which is left as it is. `STOCK-Crystal` stays at
its version, since this land is its alternate and not its default: a board
part placed on it is still offered in Update PCB as another library version.

### Flagged for review: SOT-23 and SOIC-8 (Caner, 2026-12-02)

The two older lands are not changed here and are flagged for later review:

- `SOT-23` (#2468): pads 0.8 x 0.9, 0.95 pitch, 2.0 mm row to row, from the
  onsemi SOT-23 (Case 318-08) mounting footprint. Not verified against
  JEDEC TO-236.
- `SOIC-8`: pads 1.55 x 0.6 on rows 5.4 apart. No source part is recorded
  for it. Its numbers match the TI D0014A example land the SOIC-14 above
  uses, but it has not been checked against an 8-lead part's data sheet.

Neither row names a land source until that review. Their pad numbering is
corrected in 0.0.2 (see "Multi-pad lands are drawn as seen from the top");
the pad sizes above are unchanged and stay flagged.

### Regenerating

The ids of SOIC-14/16 and the headers were reserved while the lands were
held and keep their values; the screw terminal and crystal ids are new. The
committed files under `assets/stock-library/` (the new `.snxfpt` files and
the rows in `Stock.snxlib`) come from the generator with `--force`.

## Multi-pad lands are drawn as seen from the top (0.0.2)

The footprint frame is +Y down, seen from the top (`LIBRARY_FORMAT.md` §4).
SOIC-8, SOIC-14, SOIC-16, QFN-16, SOT-23, Crystal-3225-4Pad and the two
dual-row headers had been drawn with +Y up, so their pads reached the board
and the Gerber mirrored. They are redrawn with the same ids and pad sizes:
the IC rings, SOT-23 and the 3225 crystal number counter-clockwise seen
from the top, and the dual-row headers start at the top left. These eight
footprints, and the rows they are the default of, are at version 0.0.2;
every other land stays at 0.0.1. Stock is applied in Personal mode, so a
design that uses one of those rows shows as changed once it is opened with
the new library; nothing is written until it is saved. A board keeps the
pads it placed: Update PCB lists a linked part on one of these lands as
another library version, unticked, and replaces it only when that row is
ticked. The row says under its detail how many of its pads move ("8 pads
move with this version", for SOIC-8 from 0.0.1 to 0.0.2): the copper
changes, so a routed board needs rerouting and a new DRC run after it is
executed (`docs/UPDATE_PCB.md`, "Another library version whose pads
move"). A part placed without a library reference is matched by name and
gets no row: its footprint has to be replaced by hand.

Releases that carry the mirrored lands: every tag from v1.0.0-rc.1 to
v26.12.1 that has the file holds the 0.0.1 pad table of the old land.
SOIC-8 and QFN-16 are in all of them (v1.0.0-rc.1, v26.11.0-rc.1,
v26.11.0, v26.11.1, v26.12.0, v26.12.1), SOT-23 from v26.11.1, and
SOIC-14, SOIC-16, Crystal-3225-4Pad and the two dual-row headers from
v26.12.0. v0.13.0 to v0.15.0 have SOIC-8 and QFN-16 with an empty pad
table; the sketch was already mirrored (it puts pad 1 at -X, +1.5 pitch,
the place the 0.0.1 pad table of v1.0.0-rc.1 gives it). The others are not
in those tags, nor is any of the eight in an earlier tag. 0.0.1 and 0.0.2
are the footprints' versions, not Signex releases.

A copy of one of these lands in your own library (copied from Stock
before this release) keeps the mirrored pads: this update changes only
the Stock library. Update PCB finds the copy at the same version and shows
no row for a part placed from it, and placing or replacing from the copy
brings the mirrored land back. Redraw it there, then replace the footprint
on the board. Update PCB offers the copy's new version once the part's
library row is at it (`OtherVersion`):

- In Personal mode the save bumps the footprint's version and moves the
  rows bound to it (`signex-library` `cascade.rs`).
- In Team and Enterprise mode the save does not bump: bump the version
  yourself (release or bump dialog), and the cascade then moves the
  unreleased rows. A released row stays at its old pin and is reported,
  and Update PCB offers nothing for its parts until that row moves.

A second, longer choice: copy the land from Stock into another library and
link the parts there. A library row binds its footprint by library and
footprint uuid (`PrimitiveRef`, `component.rs`), and a copy gives every
footprint a new uuid (`FootprintFile::copy_for_library`), so the board's
footprint still names the old uuid and Update PCB offers the footprint
change (`ChangeReason::Footprint`, `signex-engine` `pcb/eco/diff.rs`).
Re-bind… and the footprint pickers clear the row's `footprint_version` pin
when they change its footprint (#4247, `ComponentRow::bind_footprint`, the
rule the row edit command uses too), so a part linked to the new copy is
placed with it and not refused for the old copy's version; picking the
footprint the row already has keeps its pin.

Copy to Library into a library that already holds a copy reuses that copy
only when its footprint is not older than the stock footprint (#4249). A
copy made before the fix (0.0.1) is older than the fixed stock footprint
(0.0.2), so a new copy is made beside it at 0.0.2, Messages names the old
copy and both versions, and the old copy is left as it is. A copy edited
past the stock version is reused. The check reads only the copy's own
version, and every footprint save bumps the patch version: an old mirrored
copy (0.0.1) that was saved once reads 0.0.2, counts as not older, and is
reused while still mirrored. Copy Again on its editor bar (#4248) is the
way out: it always makes a fresh copy. The old copy cannot be deleted in the app when it
is its file's only footprint (the footprint editor refuses to delete the
last footprint in a file: `app/handlers/dock/sch_library/footprint/library.rs`).

DRC names each board footprint that still has one of the eight old lands
(#4244): its name is the land's, or the land's with the suffix a copy gets
when the name is taken (`SOIC-8 (2)`), and its pads are the 0.0.1 land's
numbers at the 0.0.1 places, whatever its rotation or side. A pad resized
or turned by hand is still named, since the places of the numbers are what
make the land mirrored; a pad moved, added, removed or renumbered is not,
nor is a copy given another name. The note is a caution, so the run stays
clean and Validate passes. It reads: "DRC: footprint U1 has the mirrored
stock land SOIC-8, footprint version 0.0.1: the part's pins land on the
wrong pads. For a part from the Stock library, tick its row in Update PCB
and execute. A part without a library reference: replace its footprint by
hand. A copy in your own library is still mirrored: redraw it there, then
replace the footprint. A routed board needs rerouting after the
replacement, then a new DRC run." Run DRC's Messages keep the whole line,
and so do an Export Job's. The DRC panel shows the same words as a warning
notice for each such footprint and never says "No violations" while one is
there; the status bar's DRC popover counts the old land patterns and
points to the DRC panel; the Health Check tab counts each
as a finding and does not show the board clean. File ▸ Fabrication
Outputs, an Export Job and `signex-batch outjob` still write every file, and list the
same words as a note for each such footprint, also when only the assembly
drawings or the STEP model are written. DRC
does not find a copy given another name, or a land whose pads were moved by
hand: check those by eye.
See `docs/architecture/pcb-drc.md`, "Old mirrored stock lands".

`regression::stock_land_orientation` checks every stock land with more than
two pads against its declared kind (ring, two-row zigzag or single row), and
places SOIC-8, SOT-23 and PinHeader-2x05 through File ▸ Fabrication Outputs.
