# Importing pin assignments

**File ▸ Import ▸ Pin Assignments…** (#1303) reads the pin assignments of an
MCU or an FPGA from a file and places each signal name as a net label on the
matching pin of one part of the project. The command palette runs the same
command, `import_pin_assignments`; it has no default key and is `gui_only`
(a file-operand form for agents and the CLI is a follow-up). It is greyed
without a schematic in view.

The format code is `signex_output::pin_assign`; the dialog, the file read and
the preview are `crates/signex-app/src/app/pin_import/`.

## The three formats

The file's extension picks the reader.

| Extension | Format | Pin it names | Net it gives |
|---|---|---|---|
| `.ioc` | the MCU configurator's `Key=Value` text | a port pin name (`PA5`) | `GPIO_Label` if set, else the `Signal` |
| `.xdc` | the FPGA constraint script | a package pin (`A12`) | the port name |
| `.csv`, `.tsv`, `.txt` | a generic table | by its pin column | by its net column |

**`.ioc`.** Blank lines and lines starting with `#` or `!` are comments. Only
`<PIN>.Signal=<S>` and `<PIN>.GPIO_Label=<L>` are read; every other key is
ignored. The pin is the part of the key before the `.`, and before a `-` in
it (`PC14-OSC32_IN` is `PC14`). A pin whose signal is only a generic GPIO
setup (`GPIO_Input`, `GPIO_Output`, `GPIO_Analog`, `GPXTI…`) and has no label
carries no name worth importing and is skipped.

**XDC.** Read: `set_property PACKAGE_PIN <pin> [get_ports <port>]` and
`set_property -dict { PACKAGE_PIN <pin> … } [get_ports <port>]`. The port may
be written `{name}`, `name`, `"name"` or `{bus[3]}`; bus bits stay as written
(`d[3]`). A trailing `\` continues the line; a `#` that starts a word begins a
comment. Every other command, and a `set_property` without `PACKAGE_PIN`
(`IOSTANDARD`, `PULLUP`, …), is ignored.

**Generic table.** The first non-empty row is the header. It needs a pin
column and a net column; titles match with case and the spaces around them
ignored, and other columns are ignored.

- Pin column: `pin number`, `ball` and `package pin` match the symbol pin's
  number; `pin name` matches its name; a bare `pin` is tried against the
  number first, then the name. The first such column in the file is used.
- Net column: `net`, `signal`, `net name` or `label` (the first in the file).
- The separator is a comma; when the header row has no comma, a tab, or else a
  semicolon. Fields follow RFC 4180 (a quoted field keeps its separators, line
  breaks and doubled quotes). A byte-order mark is dropped.
- A row with an empty pin or net cell is skipped and counted in the preview.

## How a pin is matched

The file names no part, so the preview asks for the reference designator
(`U1`); it starts with the part whose pins the most assignments name. Every
placed symbol with that reference is searched, on every open sheet and in
every unit (the pins each unit shows, as the canvas draws them).

- **`.ioc`, by pin name.** The symbol pin's name exactly, or its first
  `/`-separated alternate (`PA5/ADC1_IN5` is `PA5`), or that alternate's part
  before a `-` (`PC14-OSC32_IN` is `PC14`). There is no ball table: a symbol
  whose pin names differ shows as unmatched.
- **XDC, by package pin.** The symbol pin's number, in any case (`a12` matches
  `A12`).
- **Table.** As its pin column says (above).

One assignment gives a row to every pin it matches: a repeated sheet, or
several ground pins. An assignment that no pin of the part takes is listed as
unmatched, with its line; pins of the part that no assignment names are left
alone.

A pin whose number lists several pads (`1,10`, `A6, B6`, #4424) is matched by
number through each listed pad, and its row names that pad: `A6` and `B6`
each match the pin `A6, B6`, while the text `A6, B6` itself matches no pad.
A name match names the pin by its number as written. The pads share the
pin's tip, so the pin takes one label: of the rows for different pads of one
placed pin, the first keeps its state, and a later one is Already labelled
when it names the same net, else a Conflict with the first row's net, which
replaces nothing and stays unticked.

## The preview

Nothing changes until Apply. The preview, its own window, shows the counts
(pins matched, new, already labelled, in conflict; assignments not on the
part; lines skipped in the file) and one row per matched pin: sheet, pin,
net, and what the pin carries now. A row's state:

| State | Meaning | Default tick |
|---|---|---|
| New label | no label on the pin's tip and the tip is on no named net | ticked |
| Already labelled | the tip already carries this name | not tickable: nothing to do |
| Conflict | the tip carries a different name: "Replaces label X" (a label on the tip) or "Joins net X" (the tip is on a named net, with no label on it) | unticked |

Changing the reference plans again and puts the ticks back to their defaults.
The plan is worked out from the live sheets each time it is drawn, so a
sheet edited while the preview is open shows in it. A label on a pin that is
wired to nothing names only a stub; that is the intent.

## What Apply does

Each ticked row becomes one local Net label at the pin's tip, named as the
file names the net, reading outward from the pin. Apply is **one undo step
across all the sheets**, through the Parameter Manager's multi-sheet write,
recorded as its own undo group, "Pin import".

A ticked conflict **replaces** what is on the tip:

- **Replaces label X.** The name comes from labels exactly on the pin's tip.
  Apply deletes them and places the file's label in the same step, so the tip
  holds one label, and one Undo brings the old one back.
- **Joins net X.** The tip is on a named net but no label sits on it (a label
  further along the wire, or a power port). Nothing is deleted: the new label
  is added, and the net's own name stays where it is.

## Whole project means the open sheets

The part is searched on every sheet of the active project that is open. A
sheet of the project that is not open is not read; the preview counts them
("2 sheets of the project are not open and are left out") so the part is not
silently missing a sheet. Open them and import again.

## Refusals

Nothing is guessed. A refusal is a Messages line naming the file and the
reason, and nothing is applied.

- The file is larger than 8 MB, is not a regular file, is not UTF-8 text, or
  holds no pin assignments.
- The extension is not `.ioc`, `.xdc`, `.csv`, `.tsv` or `.txt`.
- A table has no pin column or no net column; the message lists the accepted
  titles.
- One pin is given two different nets (the message names both lines).
- An XDC line cannot be read: a `PACKAGE_PIN` without exactly one port, or
  unbalanced braces, brackets or quotes (the message names the line).
- At Apply, a sheet of the import that is not open, is held, or is read-only
  refuses the whole import, and the preview stays open. A locked label to be
  replaced refuses it the same way.
- A reference that no placed symbol has shows "No placed symbol has the
  reference …" and Apply does nothing; so does Apply with no row ticked.
- Cancelling the file dialog opens nothing.
