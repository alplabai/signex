# Signal harnesses

A signal harness carries a named group of signals (`SPI_BUS`: SCK, MOSI, MISO,
CS) as one thick wire, so one harness wire replaces four. Issue #1280.

## Objects

| Object | Where it lives | What it is |
|---|---|---|
| Harness connector | sheet (`SheetHarness::connectors`) | A body with a flat side and a pointed tip. Signal wires end on its entries on the flat side; the harness wire leaves at the tip. It has a harness type (`SPI_BUS`), a width, an entry pitch, a quarter turn and a lock. |
| Harness entry | inside its connector | One named signal of the connector, at a slot on the flat side. Deleting one closes the gap. Dragging or moving one slides it to the nearest slot on the same side, the others closing up, and its signal wire follows it. |
| Harness wire | sheet (`SheetHarness::wires`) | One straight segment that carries a whole harness, drawn thicker than a bus in the harness colour. |
| Harness-typed sheet entry | sheet (`SheetHarness::entry_types`) | A sheet entry of a sheet symbol with a harness type: it carries a harness into the child sheet. Set in Properties > Harness type. |
| Harness definition | project (`.snxprj` `schematic_design.harness_definitions`) | A harness type and its entries, in order. An entry may itself be a harness (`UART` inside `DEBUG`). |

The tools are Place > Ports & Connectors > Signal Harness, Harness Connector
and Harness Entry, and the Active Bar's Harness group:

- **Signal Harness** draws harness wire segments click by click, bent like a
  bus.
- **Harness Connector** is two clicks: the corner of the body, then its width.
  A second click left of the first points the tip left. The connector takes
  the type last placed, else the project's first definition, else `HARNESS`,
  and starts with one entry per entry of its definition.
- **Harness Entry** is one click on a connector: the entry goes to the nearest
  slot and takes the next definition entry the connector lacks, else
  `ENTRY_n`.
- The **+** in the Entries header of a connector's Properties adds an entry
  after the last, named the same way.
- **Harness definitions** (the connector's Definition link) lists the
  project's types with their entry counts and uses: connectors and
  harness-typed sheet entries of the open sheets. A type the open sheets use
  that the project does not define (a connector of the fallback `HARNESS`)
  is listed after them, its entries as its first connector shows them,
  marked "not defined" and not editable (#3043).

Every placement and every Properties edit is one undo step. Moving, turning,
mirroring, locking, deleting, copying and pasting work on connectors (with
their entries) and harness wires as on any object. A pasted connector and its
entries get new ids.

The commands `add_harness_wire`, `add_harness_connector` and
`add_harness_entry` make the same objects from coordinates
([CLI.md](CLI.md), "Edits of the click tools").

## Connectivity

Per sheet, a **bundle** joins, by the 1 µm point key:

- harness wires end to end, and a harness wire ending on another one (a T
  needs no dot: a bundle is typed, never two nets crossing);
- connector tips, harness-typed sheet entries and Hierarchical or Global
  labels lying on a harness wire. Such a label is a **harness port**, named
  by its text.

Within a bundle, the nets wired to the entry named `E` on every connector are
one net. An entry whose point a harness wire or a connector tip touches
**nests** that other bundle: its entries join as `E.F`. When the nested
bundle has no entries of its own (no connector on it), `E` stays a plain
entry and joins by its own name (#3760).

Across the hierarchy, a harness-typed sheet entry `N` on a sheet symbol joins
the bundle it touches with the child sheet's bundle that carries the harness
port `N`, entry by entry by path.

A harness port that is a **Global** label (a Port) also joins every other
Global harness port with the same name (#4374), across the whole project and
including two placements of one child sheet: the scope a Global label has.
No setting selects it. The join key is the port name alone, after the same
trimming a net name gets; the type of the harness is not part of it. Members
join leaf by leaf on the dotted path (`UART.TX` with `UART.TX`), each leaf its
own net, named `<Type>.<path>` unless a label names it. Only the entries both
sides have are joined: a leaf one port's harness has and its peers lack stays
on its own sheet, and two types under one name join on the entries they
share. A Hierarchical harness port keeps joining only through its parent's
typed sheet entry, and a Global port and a Hierarchical one of one name do not
join each other. A Global port also still binds to a parent's typed entry as
before. A Global port with no connector and no typed sheet entry on its
harness joins nothing; ERC says so. A Global port that passes a harness on to
a child through a typed sheet entry (a carrying sheet, below) takes part in
the name group as well: the sides the carry meets join the same-named Global
ports of the project, path by path.
A Global port on a nested bundle joins only that nested bundle's leaves,
with paths relative to it, here and across sheets.
Two Global ports of one name on one sheet join their leaves in the sheet's own
derive too (the full and the incremental one), so a sheet's netlist, the net
flood, sheet-level ERC and a one-sheet project's netlist agree.

A child that only passes a harness on to a grandchild **carries** it (#2657):
a bundle with a harness port and a harness-typed sheet entry and no connector
has no nets of its own, so the sides it meets (the parent's entry, the
grandchild's port, or further carrying sheets) are joined to each other by
path, nested paths included. The carry is inferred from those objects; nothing
is stored for it. A bundle with no connector and no port that joins two or
more harness-typed sheet entries of one type carries too (#4061): the
children behind those entries are joined entry by entry by path, so a harness
wire straight from one sheet symbol's typed entry to another's connects the
two child sheets. Typed entries of different types on one bundle are not
joined; ERC's `harness_type_conflict` names both types. Any other bundle with
no connector carries nothing, and nothing reports it yet: two harness ports
joined by a harness wire on a sheet without a connector, a connector entry
whose nested harness goes straight to a typed sheet entry, and two typed
entries that only touch are open in #4061.

A sheet without harness objects takes none of these steps: its netlist is the
same as before harnesses existed.

The incremental net derive a drag uses (`NetBase`) makes the same entry
joins, from the same rule (`harness::entry_joins`), and derives a harness edit
from its base rather than in full (#2657): `docs/INCREMENTAL_NETS.md`,
"Signal harnesses".

## Net names

A harness net no label names is called `<Type>.<Entry>` (`SPI_BUS.SCK`), a
nested one `<Type>.<Entry>.<Entry>` (`DEBUG.UART.TX`). A net label (or any
other name the naming rule ranks, see `docs/NET_NAMING.md`) outranks it.

## ERC

| Rule | Severity | Finds |
|---|---|---|
| `harness_entry_mismatch` | Warning | An entry the far side of the harness carries and this connector lacks (`sensor expects entry CS_ADC; this harness has CS`), an entry only this connector carries (`sensor has no entry CS2`), compared by full path so nested entries count (`sensor has no entry UART.RX`) and reported on the parent sheet, a definition entry the connector lacks, or a connector entry its definition does not list. Located on the entry. |
| `harness_type_conflict` | Warning | Connectors or typed sheet entries of two types on one harness, or Global harness ports of one name whose harnesses are of two types (`Global harness port UART joins harnesses of types SERIAL and UART`), reported on each such port. |
| `harness_port_unjoined` | Warning | A Global harness port whose harness has no connector of its own and no typed sheet entry, so it joins nothing (`Global harness port UART has no connector of its own or typed sheet entry on its harness; it joins nothing`). At the port. |
| `harness_port_joined` | Info | A Global harness port joined by name with other Global harness ports of the project, on other sheets, in other placements of its sheet or on other bundles of one sheet (`Global harness port UART is joined by name with 1 other Global harness port, on 'a.snxsch', 'b.snxsch'`). At the port. Listed for one release, since such ports did not join before #4374; removed in the release after the next (#4375). |

`harness_entry_mismatch` also compares each Global port's harness with the
harnesses of all its same-named peers: an entry a peer carries and this
connector lacks (`Global port UART expects entry CTS; this harness has RX`,
or `lacks it`) and an entry only this connector carries (`Global port UART
has no entry CTS`), on the entry, as for a far side. A peer that only passes
the harness on counts with the connectors its carry reaches, so an entry that
stops at a carrying sheet is named as for a direct peer. Which harnesses a
port meets comes from the netlist's own joins
(`signex_net::global_harness_peer_paths`), not from a second list. These
findings offer no rename. The project run reports the three findings across
sheets; a sheet checked alone has no peer.

The sheet's ERC nets take the harness joins from the netlist too
(`HarnessEntryJoins`): same-path entries of one bundle and of same-named
Global ports on the sheet are one net, so `pin_type_conflict` and
`net_has_multiple_names` see a net a harness joins as the netlist does. A
net that touches a harness entry still counts as leaving the sheet, so the
rules that look for a driver or a second pin on it (`net_with_no_driver`,
`power_input_not_driven`, `net_carries_only_labels`, `single_pin_net`) are
as before.

When the child only passes the harness on, the parent compares against the
leaves of the connectors the carry reaches below it. When the carry reaches no
connector, the signals stop at the child and each entry of the parent's
connector is reported as one the child has no entry for.

Waivers and No-ERC directives work as for every rule. A port on a harness
wire is not a disconnected port, a typed sheet entry on a harness wire is not
an unconnected sheet pin, and a wire into a harness entry neither dangles nor
ends its net on the sheet. The built-in rule profile moved to version 1.2 with
these two rules.

The connector's Properties show a far-side mismatch that pairs two plain
entries as a warn banner with two buttons: **Rename** renames this side's entry
(one undo step) and **Go to** opens the child sheet. An unpaired or nested
difference appears in the ERC results only, because renaming a nested entry
would move every signal under it. The canvas marks the entry with the ERC warning
marker; for a paired mismatch it also outlines the entry's tab in the marker's
colour (heavier, over a faint fill), outlines the connector's body and redraws
the entry's name bold in that colour, and writes what the far side expects
(`expects CS_ADC`) under the marker, in the marker's colour, at the caption size
at every zoom. The canvas also draws a "!" badge on the harness-typed sheet
entry the harness leaves through (the outline, the bold name and the badge
decided by Caner, 2026-11-25), in the marker's colour just above that entry's
tab, one per entry. For the badge, every far-side finding names that sheet
entry as its peer. Because the sheet entry is now one of the finding's objects, a
waiver made on a far-side finding before this lapses once. The outlines, the
name, the badge and the caption are editor-only, like the marker: no print or
export draws them. The Properties drawing of the connector draws the mismatched entry in
the warn colour with the same `expects CS_ADC` in place of its net (the Entries
list, shown above the drawing in this state, still names the net).

## Colour

Harnesses have one project colour, the `harness` token of the canvas palette
(Graphite Light `#6B4FA0`, Dark `#B79CF0`), with the `harness_soft` fill
(`#EFEAF8`, `#261F36`). PDF and SVG exports print harnesses the same way.

## Files and older builds

Harness objects are saved in a sheet's `[extras.sheet]` and need the
`snxsch/1.3` format; the definitions are saved in the `.snxprj`. A build that
reads only an older format opens a sheet with harnesses read-only, so it never
drops them on save. See `docs/architecture/snxsch-refinement-objects.md` and
`docs/FORMAT_VERSIONS.md`.

## Test fixture

`signex-net` `harness_fixture.rs` builds a three-sheet project as mockup row
152 draws it, and its netlist is pinned by a golden netlist:

- `mcu.snxsch` (root): U3's SPI pins go into an `SPI_BUS` connector whose
  harness wire runs to the `sensor` sheet symbol's harness-typed entry
  `SPI_BUS`. U3's SWD pins go into a `DEBUG` connector; its `UART` entry
  nests a `UART` connector wired to U3's TX / RX; the `DEBUG` harness runs to
  the `connectors` sheet symbol's typed entry `DEBUG`.
- `sensor.snxsch`: a Hierarchical port `SPI_BUS` on a harness wire to an
  `SPI_BUS` connector wired to U1.
- `connectors.snxsch`: a port `DEBUG` on a harness wire to a `DEBUG`
  connector wired to J2, with a nested `UART` connector wired to J2.

Wires end exactly on the entry points and tips the model computes, so the
fixture holds whatever the connector geometry is.

The carry fixture (`carry_fixture_netlist`, golden
`testdata/harness_carry_netlist.golden.tsv`) sends the nested `DEBUG`
harness from `mcu.snxsch` through `bridge.snxsch`, which holds only a port
`DEBUG` on a harness wire to the `connectors` sheet symbol's typed entry
`DEBUG`. Its netlist equals the direct fixture's.
