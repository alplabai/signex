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
are not verified against JEDEC TO-236 (see "Held lands" below).

Every stock footprint carries a Description, and the single-use ones a
Default Designator (SOIC-8 and QFN-16 `U?`, SOT-23 `Q?`, the mounting hole
`H?`, the fiducial `FID?`); a chip land serves several kinds of part and
names none. The 74HC rows carry their part number as `value`; the generic
parts leave Value, Manufacturer and MPN empty for the designer.

## Held lands (#2479, #3285)

**Unverified against the standards, held (#3285): nothing in this section
ships.** The 74HC logic parts, the pin headers, the crystal and the screw
terminals still have no footprint, because a wrong land pattern can ruin a
fabricated board and none of these lands is checked against a published
drawing or the standards themselves (#3285, "Stock library: land patterns
held for a drawing and standards check").

The SOIC and pin-header land code is kept in
`crates/signex-app/examples/build_stock_library/` (`soic.rs`, `header.rs`,
with the shared outline rule in `land.rs`), and its ids are reserved as
`HELD_IDS` in `ids.rs`. The generator does not write them and no row binds
them; `stock_library_determinism.rs` builds them to check the pads against
the tables below. Releasing a land means moving its ids into `STOCK_IDS`,
binding its rows and taking them off `HELD_WITHOUT_FOOTPRINT` in
`stock_library_rows.rs`. The courtyard of each is the larger of body and
land plus 0.25 per side (the IPC-7351B level B excess), rounded up to
0.1 mm.

### SOIC-14 and SOIC-16 (held)

Outline from JEDEC MS-012 (variation AB, 14 leads; AC, 16 leads). Land from
the IPC-7351B gull-wing formula at level B (nominal), with fillets toe
Jt = 0.35, heel Jh = 0.35, side Js = 0.03, fabrication tolerance F = 0.1 and
placement tolerance P = 0.1:

| Input (mm) | Value |
|---|---|
| Pitch | 1.27 |
| Lead span L (outside, min to max) | 5.80 to 6.20, CL = 0.40 |
| Foot length T (min to max) | 0.40 to 1.27 |
| Inside span S: Smax = Lmax - 2 Tmin, Smin = Lmin - 2 Tmax | 5.40 and 3.26, CS = 2.14 |
| Lead width W (min to max) | 0.31 to 0.51, CW = 0.20 |
| Body width / length | 3.80 to 4.00 (3.9 drawn); 8.55 to 8.75 (14 leads, 8.65 drawn), 9.80 to 10.00 (16 leads, 9.90 drawn) |
| Height | 1.75 maximum |

| Result | Formula | mm |
|---|---|---|
| Outer Z | Lmin + 2 Jt + sqrt(CL^2 + F^2 + P^2) = 5.80 + 0.70 + 0.424 | 6.92 |
| Inner G | Smax - 2 Jh - sqrt(CS^2 + F^2 + P^2) = 5.40 - 0.70 - 2.145 | 2.56 |
| Pad width X | Wmin + 2 Js + sqrt(CW^2 + F^2 + P^2) = 0.31 + 0.06 + 0.245 | 0.61 |
| Pad length, row centre | (Z - G) / 2, (Z + G) / 2 | 2.18, 4.74 |

The stock SOIC-8 keeps its older 1.55 x 0.6 pads on rows 5.4 apart, which
this formula does not give for MS-012 (the foot length tolerance 0.40 to
1.27 makes the pad longer); SOIC-8 is not changed here. Once released, the
74HC rows would use SOIC-14.

### Pin headers 1x02 to 1x10, 2x05, 2x10 (held)

IPC-7251 through-hole rules at level B (nominal), for a 0.64 mm square pin
on a 2.54 mm pitch:

| Step | Rule | mm |
|---|---|---|
| Pin diagonal | 0.64 x sqrt(2) | 0.905 |
| Hole | diagonal + 0.20, drilled | 1.105, 1.10 |
| Pad | hole + 2 x 0.30 annular ring (pin 1 square) | 1.70 |

The drill rounds down, so the clearance is 1.10 - 0.905 = 0.195 mm, under
the 0.20 mm allowance. The number stays as it is and the land stays held;
the #3285 check decides whether to drill 1.11 or keep 1.10.

The housing outline (2.54 per row, 2.5 high) is only an envelope for the
courtyard and the 3D view; it is not copper. A dual row numbers pins 1 and 2
on the top row (odd left, even right), as the symbol does. `Conn_2x05` and
`Conn_2x10` have their own lands because a row needs a footprint; the 1x07
and 1x09 lands would have no row.

### Rows without a footprint

The rows test names them (`HELD_WITHOUT_FOOTPRINT` in
`stock_library_rows.rs`):

- `STOCK-Crystal`: the HC-49 SMD and 3225 crystal lands are not written.
- `STOCK-Screw_1x02`, `STOCK-Screw_1x03`: the 5.08 mm screw terminal lands
  are not written.
- the seven `STOCK-74HC*` rows and the nine `STOCK-Conn_*` rows: the lands
  above are held.
- The `SOT-23` land of #2468 stays as shipped. Its 0.8 x 0.9 pads, 0.95
  pitch and 2.0 mm row to row are not verified against JEDEC TO-236; held
  for a drawing check.

The files under `assets/stock-library/` are unchanged by this work.
