# Net naming: when one net has several names

A net can carry more than one name, for example a local label `SDA` and a
global label `I2C_SDA` on the same wire, or two power ports `+3V3` and `VDD`
joined by a wire. Signex shows exactly one name for the net and keeps the others
as aliases.

## Which name wins

1. The kind of the name decides first: **Power** (power-port value or power
   label) beats **Global** label, which beats **Hierarchical** label, which
   beats a **local** net label.
2. If two names have the same kind, the one that sorts first wins (byte order of
   the text, so `+3V3` comes before `VDD`). Across sheets the comparison uses
   the full name, including the sheet path a hierarchical or local name gets
   (`A/TX` before `B/TX`).
3. If the winner has surrounding whitespace and a name of the same kind is
   the same text without it, the net shows that one (`" VCC "` shows as
   `VCC`, #3682). A net whose spellings are all padded keeps its padding.

The result does not depend on the order of wires, labels or child sheets in the
file, so the same design always gets the same name. The netlist exports and the
ERC net names use this rule. Net colour and highlight work from label text or
geometry, and the BOM has no net names, so they do not follow it.

An existing project can export different net names after this rule: Power now
beats Global, equal names tie-break on the full name, and hierarchical names
are qualified by the sheet that wins.

A label whose text is empty or only whitespace, or a power port whose value is,
is no name at all: it names no net and joins nothing, and a net with no other
name gets the auto `N$<id>` name (#3676). Names join without their
surrounding whitespace, so `" VCC "` and `VCC` are one net (inner spaces still
count), while the label keeps its text as written and the net shows the
spelling the rule above picks (#3682). Bus member names are matched exactly
and are not part of this rule.

## Aliases still join

Every name stays a member of the net. A sheet that uses any of the names still
connects to it, including across sheets: if the root sheet carries a net as both
`SDA_A` and `SDA_B`, a child sheet using `SDA_A` and another using `SDA_B` end up
on the same net, shown as `SDA_A`.

Which names join across sheets depends on the kind. Global and Power names join
everywhere. A Hierarchical name joins only through a matching sheet pin. A local
net label stays within its sheet.

## ERC: "Net has multiple names"

ERC reports a net with two or more different names, lists each name with its
position, and says which one is used. The default severity is Info; change or
switch it off in the ERC dialog like any other rule.

The check runs on the stitched project netlist, the same one the export uses,
so it sees names that meet only through a sheet pin. Example: the root puts a
Global `I2C_SDA` on the wire of sheet pin `SDA`, and the child `charger` has a
Hierarchical `SDA` with parts on it. Each sheet alone sees one name; the project
has two, and the export names the net `I2C_SDA`. The finding lists every name
with its label kind, its sheet (the chain of sheet-symbol names, or the file for
a root sheet) and its position, and says which name the netlist uses. It is
filed under the sheet of the name that wins, and the position is on that sheet.
A wire with several names but no component pin is reported too; no net is
exported for it, so the finding says which name it would get.

The check works sheet by sheet. A sheet's names are left out of the finding
when:

- its local, global or power **labels** disagree on that net. **Net label
  conflict** reports that sheet; "Net has multiple names" covers the rest: a
  hierarchical label or a power-port symbol whose name differs from the net's
  other names.
- a **No-ERC** directive sits on any of the net's names on that sheet. This
  silences that sheet's part of the finding, wherever the winning name is.

The finding is made from the remaining sheets, if they still carry two different
names. If the winning name is on a sheet that was left out, the finding is filed
under the remaining sheet whose name would win among them.

For every sheet the project roots reach, the project check owns the rule,
single-sheet nets included. A sheet's own per-sheet finding is dropped only
when a project finding that covers that sheet is reported; otherwise it stays.
The per-sheet check still runs for a sheet checked on its own, outside any
project, and applies the same two exceptions.

The naming rule lives in `signex-net` (`best_net_name_of`, and the stitcher in
`project/`). The per-sheet rule is `crates/signex-erc/src/rules/multiple_names.rs`
and the project rule is `crates/signex-erc/src/project_names.rs`.

## Custom ERC rules

In the ERC rule language, `net.name` is the winning name and `net.class` comes
from its prefix. `net.names` lists every name on the net and matches when any
one does; `==` ignores spaces, and `matches` on either field also tries each
name without its surrounding whitespace (#3682), so
`net.names matches "^I2C_"` still fires when `+3V3` wins. A saved rule that
matches `net.name` may need to use `net.names` after the naming change.

An unnamed net has `net.name == ""` but an empty `net.names`, so
`net.names == ""` is false there; test `net.name == ""` to find unnamed nets.

## Net scope (fixed)

How far a name reaches is fixed by the kind of label. There is no setting for
it in the project file, the preferences, the UI or the command line, and
existing designs keep the nets they have.

| Kind | Reach |
|---|---|
| Net label | Its own sheet only, where it joins every same-name net label, Port, power label and power port. It never crosses to another sheet by itself. |
| Port (global label) | Every sheet in the project, joined by name. |
| Sheet entry (hierarchical label) | Only through the matching pin on the parent's sheet symbol. Each placement of a child sheet keeps its own nets. |
| Power port and power label | Every sheet in the project, joined by name. |
| Harness port that is a Port (Global label) | Every sheet in the project, every placement of a sheet and every bundle of one sheet, joined by name, leaf by leaf on the entry path (`UART.TX` with `UART.TX`). Each leaf stays its own net, named `<Type>.<path>` unless a label names it (#4374). |
| Harness port that is a sheet entry (Hierarchical label) | Only through the matching typed entry on the parent's sheet symbol, as a sheet entry. |

In plain terms: a net label connects wires only on the sheet it is on. Two net
labels named `SDA` on two sheets are two separate nets. To carry a signal
across sheets, use a Port, or a sheet entry wired to a pin on the parent's
sheet symbol.

A net label and a power port of the same name on one sheet are one net
(#4046). A net label `GND` beside a `GND` power port on its sheet is on that
port's net, so it reaches every sheet's `GND` through the port. On a sheet with
no same-name Port, power label or power port, a net label `GND` stays that
sheet's own net, even when another sheet has a `GND` port. Up to 2026-12-18 a net label did not
join a same-name power port on its sheet: the two were separate nets and the
netlist suffixed one (`GND_3`). Designs that had that split now get one net,
and Update PCB lists the join as changes to review. `signex_net::label_joins_by_name`
holds the rule.

**Renaming a rail.** Renaming a power port renames what the netlist joins to it
by name, in one undo step, so the net does not split (#4071): every power port,
power label and Port of the name on the project's sheets, closed ones included,
and the net labels of the name on each sheet that has one of those. Names
compare without their surrounding whitespace. A net label on a sheet without
one is that sheet's own net and keeps its name. So do a sheet entry, the pin on
the parent's sheet symbol and the member names of a bus.

The rail is renamed in one state of the project (#4445): while a branch switch
or a reload of an open document runs, the rename waits, at most 30 seconds in
all, and is then refused in Messages with the reason and the document.

A rename can still change which pins are one net. It joins two nets when the
new name is in use: a Port, power label or power port of that name anywhere, or
a net label of that name on a sheet of the rail. It splits the net when part of
it hung on a name that stayed: a sheet pin bound to a Port of the old name, or a
bus member. The rename goes through either way, as one undo step, and Messages
warns: one line names the nets it joined, one the nets it split and the sheet
pins, sheet entries and net labels that still have the old name. (ERC alone
does not show the split: a pin that still matches a sheet entry of the child is
not reported.) The warnings compare the component pins of the project netlist
before and after the rename, so a net that only got another name is not
reported. A sheet that is missing or refused, or that a loose sheet places, is
not in the comparison, and a warning names it. A net without a component pin,
and anything under a Compile Mask, is not compared, and no warning says so.

A child sheet placed twice is two placements of one file. A sheet entry `X` in
it joins whatever the parent wires to `X` on each placement, so the two
placements never short together through it.

ERC warns when this looks like a mistake: **Local label name on other sheets**
(default severity Warning) fires when a net label's name is also a net label on
a different sheet and no Port or power name carries it. The message names the
label and the sheets and says to use a Port or a sheet entry. It checks the
sheet being checked and the sheets below it. The rule is
`crates/signex-erc/src/rules/local_label_other_sheets.rs`; the stitching rule
is ADR-0002 D8.

**Local label misses its global net** (Warning, #4051) fires when a net
label's name is a power port, power label or Port on another sheet, its own
sheet has none of them, and the project netlist does not put it on that net
(a sheet entry can). It is the case above where a name on another sheet keeps
the first rule quiet. Rule text: `docs/ERC_RULES.md`, "Local labels and
global names".
