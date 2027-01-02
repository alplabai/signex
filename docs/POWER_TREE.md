# Power tree (#1313)

The power tree is the second view of a block diagram (mockup row 171): sources,
converters, rails and loads, with the current each part draws and a budget per
block. It is generated from the schematic every time it is asked for; nothing
of it is stored. The domain code is `signex_net::power_tree`; the command is
`query_power_tree` ([CLI.md](CLI.md), "Power tree"). The block diagram tab
draws it ([BLOCK_DIAGRAM.md](BLOCK_DIAGRAM.md), "Power tree view") from the
same computation (`app::power_tree::PowerTreePlan`).

Over a sheet of the project that was not read the two differ: the query is
refused and names the sheet, and the tab and its export draw the tree of the
others with a warning that names it.

## Rails

A rail is a net, by name, that is one of:

- named by a power port or a Power label (the same test the compiled design
  uses, `NetMember::names_power_net`);
- listed in the project's rail list (`.snxprj` `rails`, #2943);
- named by a fitted part's `Rail Supply <net>` or `Rail Load <net>` parameter.

A ground is no rail. A net is a ground when one of its words (split at any
character that is not a letter or a digit) is `GND` or starts or ends with
it (`AGND`, `PGND`, `GND_ISO`), or is `VSS`, `EARTH` or `0V`. Grounds are
listed apart in the answer.

## Parts

Only parts fitted in the variant read count (`signex_output::part_is_fitted`).
A part's units are one part; its parameters are its units' fields, the first
unit's value winning. A part is on a rail when one of its pins is on the rail's
net or one of its rail parameters names the rail. On a rail, a part is:

- a **source** when it has `Rail Supply <net>`: the most current it can
  supply, which is the rail's limit when it is the rail's only source and the
  project's rail list sets no limit for the rail (see "Limits");
- a **converter** when it is a source fed from another rail it is on;
- **passive** when it is a capacitor without a rail parameter: its
  designator class (the letters that head its designator, `C` of `C12`, in
  any case) is `C` and it has no `Rail Load <net>` or `Rail Supply <net>`
  for any rail. A decoupling capacitor draws no current, so it is no load:
  it is listed apart (`passive`), says nothing unknown and keeps the rail's
  budget complete (#3183). A capacitor with a rail parameter is a load or a
  source like any part; `CN1` (class `CN`) is no capacitor;
- a **load** otherwise. A load's current is its `Rail Load <net>`. A converter
  without one draws what its outputs deliver over its efficiency:
  `sum(output volts x output amps) / Efficiency / input volts`. That is worked
  out only when the converter has one input rail, an `Efficiency`, a voltage
  on every rail involved, and is the only source of each output whose whole
  draw is known. A loop of converters stops with the current not known.

The parameter names `Rail Load <net>` and `Rail Supply <net>` are the ones the
rail requirement kinds read (#2943).

Currents read as a number with an optional `A`, `mA`, `uA` or `µA`, finite and
not negative. `Efficiency` reads as `88 %` or as a fraction (`0.88`), above 0
and at most 1; a bare number above 1 is refused rather than read as a
percentage.

## Voltages

A rail's voltage is the project's (its rail list), else the voltage its net
name spells in its last word that spells one: `3V3`, `+3V3`, `1V8`, `5V0`,
`12V`, `3.3V`, `-12V` (`VOUT_3V3` is 3.3 V, `VIN_12V` is 12 V). Words are split
at `_`, `/` and spaces. The answer says which (`voltage_from`). A listed
voltage wins over the name, also when they differ (a rail `+3V3` listed at
3.0 V is 3.0 V); the list is read by `ProjectData::rails`, as the rail budget
reads it (#3052). A list that cannot be read adds a warning and leaves every
rail to its name.

## Limits

A rail's limit is the `current_limit_a` the project's rail list sets for it
(amps above 0, #3052), else its one source's `Rail Supply <net>`. A listed
limit wins also when a source says otherwise, and it needs no source: a rail
with a listed limit has no `no_source` or `several_sources` problem, and an
unread `Rail Supply` parameter on it is not reported. The answer says which
limit it used (`limit_from`). The rail budget reads the same field through
`ProjectData::rails`, so it and the tree agree. A source's own `limit_a` and
the sheet `feeds` stay what the parts say.

## Problems

Missing data is never a guess and never a pass. Each rail lists what keeps its
budget from being told, as `{"kind": ...}`:

| Kind | Meaning |
|---|---|
| `no_voltage` | The project lists no voltage and the name spells none. |
| `no_source` | No fitted part supplies the rail. |
| `several_sources` | More than one part supplies it (`count`); it has no one limit. |
| `unknown_load` | A part on it (`designator`) says nothing of its current. |
| `unread_parameter` | A parameter (`designator`, `parameter`, `text`) is no current or no efficiency. |
| `unknown_input` | A converter's (`designator`) input current cannot be worked out. |

A rail whose loads do not all state their current (`complete: false`) has a
`total_a` that is only what the loads that tell draw. The block diagram tab
and the PDF pages never show it as a plain total, and never show its
headroom as a plain share (#3183): the total reads "at least 0.21 A · 2
loads not known", a limit's use "at least 0.21 A of 3.00 A · 7 % or more",
the headroom "at most 93 % free". Its bar takes the neutral tone while it is
under 50 % of the limit, so it never reads as a pass; amber and red still
show, because the draw is at least that much. A load's share of such a rail
is not shown.

Any rail's problems, complete or not, are listed under it: on its card and
under the "Problems" caption of the side panel in the tab, and on the PDF's
Power tree page as lines across the table under the rail's row. The PDF
words them as the tab does; `several_sources` takes the catalog's form for
two or more, the only counts it is said of.

A passive capacitor is no load in the Max load scenario either: a source
whose rail holds only capacitors feeds no load, so it is not counted among
the active sources of the totals line ("sources 1 of 2 active").

## One chain

The block diagram tab and the PDF's Power tree page draw the tree as one
chain per root rail (#3184, mockup row 171):
`signex_net::power_tree::power_chains`. Each rail comes with the sources
drawn beside it (`sources_beside`: every source but a converter drawn under
its own input, so a rail fed by a converter and a connector shows the
connector), then its loads, then each converter whose first input it is; a
converter is drawn once, with its voltages, what it draws from its input,
its first output's draw against its limit and its in / out / loss line when
that is known, followed by the rails it feeds and their own loads and
converters. A converter is not drawn as a load of its input rails, nor as a
source beside its outputs. A converter with several input rails sits under
the first by name and names the others on its card. Each rail and each
converter is in the chains once: a rail no root
reaches (a loop of converters) starts a chain of its own, after the roots.

## Budget levels

A use of a limit (a rail's total against its one source's limit) has a level,
as mockup row 171 draws it: `fine` under 50 %, `close` from 50 % to 90 %, `over`
above 90 %. A load's share of its rail is a number (`share_of_rail`) with no
level.

## Budget per block

The budget per sheet adds up, per rail, what the sheet's parts draw (`draws`)
and supply (`feeds`). Two occurrences of a sheet add up. A generated block
diagram has one block per sheet, linked by the sheet's document id
(`SheetLink::sheet`), so a block's budget is its sheet's
(`signex_net::power_tree::block_budgets`); a block no sheet backs has none.
`power_w` is the sheet's draws times their rails' voltages, when every draw is
known.

## The answer

```json
{
  "project": "/abs/dcdc-buck.snxprj",
  "variant": null,
  "roots": ["VIN_12V"],
  "grounds": ["GND"],
  "rails": [{
    "net": "VOUT_3V3", "voltage": 3.3, "tolerance_percent": null,
    "voltage_from": "net_name",
    "sources": [{"part": {...}, "limit_a": 3.0, "converter": true}],
    "loads": [{"part": {...}, "current_a": 0.14, "current_from": "parameter",
               "share_of_rail": 0.22}],
    "passive": [{...}],
    "total_a": 0.64, "complete": true, "limit_a": 3.0, "limit_from": "parameter",
    "headroom_a": 2.36,
    "level": "fine", "fed_from": ["VIN_12V"], "problems": []
  }],
  "converters": [{"part": {...}, "inputs": ["VIN_12V"], "outputs": ["VOUT_3V3"],
                  "efficiency": 0.88, "output_w": 2.11, "input_w": 2.4,
                  "loss_w": 0.29}],
  "sheet_budgets": [{"sheet": "<sheet id>", "sheet_path": "dcdc.snxsch",
              "draws": [{"net": "VIN_12V", "current_a": 0.2, "complete": true,
                         "parts": ["U1"]}],
              "feeds": [{"net": "VOUT_3V3", "limit_a": 3.0, "parts": ["U1"]}],
              "power_w": 2.4}],
  "warnings": []
}
```

A `part` is `{"designator", "value", "sheet", "sheet_path", "symbol"}`: `sheet`
is the sheet's document id and `symbol` the part's first placed unit, where a
click on the part goes. `current_from` is `parameter` or `converter`.
`voltage_from` is `project` or `net_name`; `limit_from` is `project`,
`parameter` or `null` when the rail has no limit. Numbers not known are `null`.
`passive` lists the rail's capacitors that are no load, as `part`s
(#3183); they are in neither `loads` nor `problems`.

## Scenario

There is one scenario, Max load: every fitted load at the current it
states. `scenario_summary` gives the block diagram tab's totals line: the
sources that are not converters, how many of them feed a load (the others
are alternate sources not in the scenario), and the rail with the least
headroom against its limit.

## Open seam

Manual overrides stored in the block diagram file and several load scenarios
are not built (mockup row 171, "Needs a decision").
