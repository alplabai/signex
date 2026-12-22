# ERC rules

Notes on built-in ERC rules whose behaviour needs more than a code comment.
The rule list itself is `RuleKind` in `crates/signex-erc/src/lib.rs`; every
rule's stable id, label and default severity live there and in `rule.rs` /
`project_rules.rs`.

## Sheet pin rules

Added for #1836. Both read the sheet symbols on the sheet being checked, so
they run whether or not the child file loaded. Each has a default severity
(Warning), can be overridden per project, appears in rule profiles and is
waivable like any other finding.

| Rule (key) | Default | What fires |
|---|---|---|
| `sheet_pin_unconnected` | Warning | A sheet symbol pin that joins nothing: no wire (end or interior), label, junction, No-Connect, power-port tip, bus end, or another sheet symbol's pin on the same point (the contacts `signex_net::SheetPinContacts` takes from the netlist). The child's port of that name floats. A bus-typed pin mid-bus is reported. |
| `harness_entry_mismatch` | Warning | A harness connector entry its type's definition does not list, a definition entry it lacks, or a leaf entry only one side of a harness carries, nested entries included (`sensor expects entry CS_ADC; this harness has CS`, `sensor has no entry CS2`). See `docs/SIGNAL_HARNESSES.md`. |
| `harness_type_conflict` | Warning | Connectors or harness-typed sheet entries of two types on one harness. |
| `sheet_pin_direction_conflict` | Warning | Two or more `output` sheet pins on one net of the sheet. Scope is that one sheet: wires, junctions, same-name Global / local labels and power ports join nets; buses, hierarchical ports and other sheets do not. |

`bad_hier_sheet_pin` also reports a hierarchical label in the child that no
pin of the parent's symbol exposes. That finding is filed under the child
sheet (its coordinates), and its message names the parent's sheet symbol; a
child placed by several symbols gets one finding per symbol.

Sync Sheet Pins gives a new pin the direction of its child label's shape, so
`sheet_pin_direction_conflict` only sees what the labels' shapes say.

## Repeated sheets

Added for #1279 (`docs/MULTI_CHANNEL.md`). A `Repeat(<net>)` sheet entry of
a repeated sheet symbol joins channel k to member k of the bus it meets.

| Rule (key) | Default | What fires |
|---|---|---|
| `repeat_entry_needs_bus` | Error | A `Repeat(<net>)` entry of a sheet symbol named `Repeat(CH, 1, N)` meets no bus on the sheet, or a bus whose names carry fewer than N members (a bus-named entry on the bus names it too). Message: "Repeat entry X needs a bus of N members on the parent sheet". |

`bad_hier_sheet_pin` matches a `Repeat(<net>)` entry with the child's port
`<net>`.

## Completeness rules

Added for #1286. They are the usual pre-fabrication checks: is every part
complete, and is every net plausibly wired. Each is an ordinary built-in rule:
it has a default severity, can be overridden per project (`.snxprj`
`rules.erc.severity`) and appears in rule profiles. A project whose stored rule
set predates these rules runs them at their defaults (`resolve` lists them as
`missing`).

| Rule (key) | Default | What fires |
|---|---|---|
| `part_without_footprint` | Info | A part placed on the board (`on_board`) none of whose units has a footprint. |
| `part_without_value` | Info | A part none of whose units has a value. |
| `part_without_mpn` | Off | A part none of whose units carries an MPN field (`MPN`, `Manufacturer Part Number`, `Part Number`, the fields the BOM reads). |
| `part_without_library_body` | Error | A non-power part with a unit whose library body is not on the sheet (#2781). One finding per part, at the lowest such unit. |
| `unannotated_designator` | Warning | A part shown under a designator that is empty or ends in `?`. |
| `single_pin_net` | Warning | A net named by a local label that reaches exactly one part pin. |
| `net_with_no_driver` | Warning | A net with an input pin and no pin that can drive it. |
| `power_input_not_driven` | Warning | A net with a power input pin, no power port or flag, and no pin that can drive it. |
| `units_not_placed` | Warning | A multi-unit part with units placed on no sheet. |
| `off_grid` | Info | A pin tip or wire end off the 1.27 mm (50 mil) connection grid. |
| `labels_only_net` | Warning | A net with labels and wires but no pin. |

### Why these defaults

The defaults are chosen so an existing project does not suddenly drown in new
findings:

- Footprint and value are often filled in late, during capture they are
  expected gaps, so they are Info. Raise them to Warning or Error in the
  project's rule set before release.
- MPN is Off: many projects keep part numbers in a library or a BOM tool rather
  than on the symbol, and the BOM validator already reports it.
- Off-grid is Info: a design drawn on a 0.635 mm grid is legitimate, so the
  finding is advice, not a fault.
- The net rules and annotation are Warning. They point at wiring that is very
  likely wrong, and they skip every case they cannot judge (below), so they
  stay quiet on a sound design.

### A part with no library body

The body is what defines a part's pins and units, so ERC reports the gap as an
Error instead of guessing them: the part has no pins in the run, no pin or net
rule sees it, and the netlist leaves it out of every net. `units_not_placed`
skips it too. The checks that read only the part's own fields still run:
duplicate designator, unannotated, footprint, value, MPN and outside the sheet.
Power ports are exempt, since they draw a built-in body, and so are the `#PWR`
and `#FLG` markers. Any other `#` designator is reported: the BOM and the
netlist list such a symbol as a part, so the prefix must not hide a missing body.

### What the net rules skip

All four net rules read membership from the shared connectivity
(`merged_connectivity`, the same derivation the netlist uses). A sheet's run
cannot see the rest of a net that leaves the sheet, so a net is skipped when it
carries a Global, Hierarchical or Power label, touches a sheet pin or a bus
entry, or carries a power port or power flag. Pins on a no-connect marker are
not counted. A label whose text is blank, or a power port whose value is,
names no net (`net_label_name`, #3676), so it neither carries the net off the
sheet nor feeds it, and a blank local label does not make a net "named" for
`single_pin_net` (#3692). A power flag counts whatever its value.

"Can drive" is generous on purpose: only `Input`, `PowerInput` and
`DoNotConnect` pins cannot. `Passive`, `Unclassified`, `Clock` and the rest
are given the benefit of the doubt, since a resistor pull-up or an
unclassified library pin would otherwise flood the report.

`power_input_not_driven` uses the same "can drive" set, so a rail fed through
a `Passive` ferrite or 0R, or by a regulator whose output is typed `Output`,
is not reported. It does not overlap `missing_power_flag`: that rule looks at
power *ports* not cross-referenced by a label, and this one skips every net
that carries a power port or flag.

`single_pin_net` only looks at nets a local label names. A pin with a bare
wire stub to nowhere is already a `dangling_wire` finding, so it is not
reported twice.

These rules attach the net to their finding (as net-level findings do), so a
click highlights it and a waiver keys on its pins. The finding keeps its
own location, so a No-ERC directive on it still suppresses it.

### Designators of reused sheets

The part rules and `units_not_placed` read the designator each placement
shows: a symbol's instance entries (#829, what `designator_in` resolves to),
or its `reference` when it has none. A symbol whose base reference is `R?`
but whose placements are `R7` and `R107` is annotated. A sheet's own run does
not know which placements exist, so a symbol with entries is judged by them.

### Units across sheets

Units of one part are often on different sheets. A sheet checked on its own
reports every unit it does not hold; the app's ERC run replaces those findings
for the project's sheets with one pass over those sheets
(`project_units_not_placed`), so a unit placed on another sheet counts. An
open tab outside the project keeps its own findings, and a No-ERC directive
at the part still suppresses the project finding.

Unit numbers come from a file, so the rule never sizes a loop by them alone:
a library symbol claiming more than 256 units (`MAX_UNITS_PER_PART`) is
reported once as likely corrupt instead of being enumerated, and a message
lists at most eight missing units before "(+N more)".

## Differential pairs

Added for #2951. Pairs and their suffix styles: `docs/SCHEMATIC_DIRECTIVES.md`,
"Differential pairs".

| Rule (key) | Default | What fires |
|---|---|---|
| `diff_pair_partner_missing` | Warning | One half of a differential pair whose partner net is not on the sheet (`signex_net::lone_pair_members`): a net named as a positive half (`USB_D_P`, `USB_DP`, `CLK+`) with no `USB_D_N` / `USB_DN` or `USB_DM` / `CLK-` (`USB_D+` pairs with `USB_D-`; a lone `USB_DP` names both candidates, `its partner USB_DN or USB_DM`), or the half a Differential Pair directive (or a Net Parameters directive naming a diff-pair class) sits on when the other is missing. A negative name alone (`RESET_N`, `PWRDN`) is not reported: it is an active-low signal far more often than half a pair, so only a directive makes it a member. A power net is never a member by name. One finding per net, at the label that names it (its primary, so the finding is waivable and a Blanket or No-ERC there silences it), else at the directive, tagged `pair:<name>`: `Net USB_D_P is named as the positive half of differential pair USB_D, but its partner USB_D_N is not on this sheet`. The check is per sheet: a pair whose halves sit on two sheets is reported on the sheet with the positive half (and on a sheet whose directive marks the other). |

## Local labels and global names

Added for #4051. A local net label joins the same-name power ports, power
labels and Ports of its own sheet only (#4046, `docs/NET_NAMING.md`, "Net
scope (fixed)"). This rule reports the case that rule leaves silent.

| Rule (key) | Default | What fires |
|---|---|---|
| `local_label_misses_global_net` | Warning | A local net label whose name is a power port, power label or Port (global label) on another sheet of the project, while its own sheet has none of them, and whose net, by the stitched project netlist, is not that name's global net: `Net label 'GND' is local to its sheet, and this sheet has no 'GND' power port, power label or Port: it is a separate net from the 'GND' on 'b.snxsch'. Add a 'GND' power port or Port on this sheet, or rename the label`. Whether the label reaches the net another way, such as through a sheet entry, is read from the net model (`signex_net::build_project_netlist_indexed`), not from the names, so such a label is quiet. "Has" is read as the netlist reads the sheet: a port under a Compile Mask, or one whose tip only touches a port of another value (`touching_port_conflicts`), carries no name. One finding per sheet and name, on the first label without a No-ERC directive, filed under the label's sheet: a sheet placed twice is reported once. Only the project run reports it (a sheet checked on its own sees no other sheet); a No-ERC directive on the label, a Compile Mask or a Blanket that excludes the rule silences it. Group Labels. |

`local_label_name_on_other_sheets` is unchanged: it still compares local
labels with local labels, and a Port or power name anywhere in its scope
still keeps it quiet. Where that name sits only on another sheet, the new
rule reports the label instead.

Behaviour change: a design with such a label passed `signex-batch erc
--fail-on warning` before this rule and now exits 1.

## No-connect markers

Added for #4162. A no-connect marker on a pin says the pin is left open on
purpose. The marker makes the pin count as connected (`unused_pin` is quiet)
and keeps it out of its net's members (the net rules above do not count it),
so a pin that is also wired was reported by no rule. The shipped profile
`Signex Default` went to 1.11 for it.

| Rule (key) | Default | What fires |
|---|---|---|
| `no_connect_on_connected_pin` | Warning | A pin of a part (not a power port) under a no-connect marker, with a wire end, a junction or a label on the same point: the connection gate `build_netlist` uses, less the markers. One finding per such pin, at the pin, the part as its primary: `Pin R1.1 has a no-connect marker but is wired to net 'SIG' — remove the marker or the connection` (`an unnamed net` when no name reaches it). The finding carries the pin (`anchor_pin`, `pin` in the check evidence) and the net it is wired to with that net's other pins (`net`). A pin only crossed mid-wire, with no junction there, is not wired, and a marker that ends a wire away from any pin is no finding. A No-ERC directive on the pin, a Compile Mask or a Blanket that excludes the rule silences it. Group Pins. |

Behaviour change: a design with such a pin passed `signex-batch erc
--fail-on warning` before this rule and now exits 1.

## Blankets and Compile Masks

Added for #2420. ERC never sees what a Compile Mask covers, and drops a
finding located inside a Blanket that excludes its rule id (or `*`). A
net-level finding counts as located at its anchor pin. Rules and the file
format: `docs/SCHEMATIC_DIRECTIVES.md`.

| Rule (key) | Default | What fires |
|---|---|---|
| `net_class_conflict` | Warning | Two directives give one net different net classes: two Net Parameters directives, a Net Parameters directive and a Net Blanket, or two Net Blankets (#2656). The net keeps the class of the first in rank (Net Parameters before Net Blankets, each in sheet order, `signex_net::class_assignments`). One finding per overridden directive and net, located at that directive (a Net Blanket's centre), with the winning directive as its peer and the net as its tag: `Net SW takes class POWER from a Net Parameters directive; class SIGNAL of this Net Blanket is overridden`. A Blanket that excludes the rule silences it. Directives naming the same class agree. In a project run the directives of every sheet are ranked together over the stitched netlist, as the netlist ranks them (Net Parameters of every sheet before the Net Blankets, sheets in key order, `signex_net::project_net_class_conflicts`); the finding is filed under the overridden directive's sheet and, when the winner is on another sheet, names that sheet (`... from a Net Parameters directive on sheet <key>; ...`) and has no peer. That project answer replaces the sheet's own on every directive and net the project netlist classes, one finding per overridden directive and net (#2961); a net the project netlist does not carry and a sheet the roots never reach keep their own. |

A waiver on a finding about a directive lapses when the directive's kind,
class or place changes.

## Live ERC

Added for #1288 (Caner, 2026-11-25): live ERC is quiet, and opt-in: the
`live_erc` preference is off unless the user turns it on (Caner, 2026-12-03,
#3493; it was on by default until then). Once on, the nets an edit changes
are checked again after it, the canvas markers and the ERC counts follow, and
Run ERC (F8) stays the full check. With it off, no finding reaches the canvas
until the user runs ERC (`docs/RENDERING_RULES.md`, "ERC markers").

- **When.** Every sheet edit (an undo and a redo included) restarts a
  400 ms wait (`LIVE_ERC_DEBOUNCE`); when it ends with no newer edit, the
  check runs in the background, as Run ERC does. While a Run ERC or another
  live check is in flight the wait starts again, and a Run ERC started
  during a live check drops that check's result.
- **What it re-checks.** Each open sheet is compared with the copy the last
  live check read (`signex_erc::live::edit_scope`): the objects that came,
  went or changed, the points they sit on before and after, and every object
  and wire end of a net whose contents changed. A finding is re-checked when
  its primary or peer object, its point or its net's name is in that scope;
  on a sheet the edit did not change, only findings on a net whose name
  changed elsewhere are. A change the scope cannot place (the sheet's library
  symbols, harness objects or sheet variables, or its frame template, frame
  settings, paper or font, which move what the layout rules read) re-checks
  the whole sheet, and so does a sheet first seen in the update that edited
  it. A frame template listing that lands with a different set of templates
  (a template file edited, added or removed) re-checks every open sheet
  whole. Nothing watches the template folders: an edited template file is
  only seen when a listing runs, which is when the folders in view change
  (a project or library opened or closed) while the sheet in view uses a
  template, or when the Template menu opens. Until
  then live ERC keeps checking against the templates it last listed.
- **Quiet.** Every other finding stays as the last check left it: a live
  check never brings up findings on parts of the design nobody touched, and
  it writes no line in Messages (only a failed worker is said). It does not
  bring the ERC panel forward, does not show "Running…", and leaves the
  "checked" summary, the waiver counts and the stale banner to Run ERC: the
  banner still says the results come from before the last edit, since only
  the touched nets were checked again.
- **Where.** Only with a window; a headless run checks with `check_erc`.
  With live ERC off, a command client that fixed findings brings the
  window's ERC panel and canvas markers up to date with `run_erc
  document=<sheet>` (#4008, `docs/CLI.md`, "`run_erc`").
- **On and off.** `toggle_live_erc` flips the preference; `toggle_live_erc
  enabled=true` or `enabled=false` sets it (`docs/CLI.md`, "Checks on demand"). Preferences ▸
  Rule Profiles shows it as "Check nets as you edit" above the profile list
  (#3142); the switch saves at once, as the profile edits on that page do, and
  it and the command move the same preference. Turning it off drops a wait
  and a check in flight; the findings already shown stay.

## Waivers

Added for #1285. A designer can accept one finding with a reason instead of
switching its rule off or dropping a position-based No-ERC marker on it.

A waiver is stored in the project, in `rules.erc_waivers` of the `.snxprj`,
beside the per-net waivers (`rules.erc_net_waivers`, #1581) and outside
`rules.erc`, so waiving never changes the rule set's hash or its profile
provenance. Each entry holds:

| Field | Meaning |
|---|---|
| `rule_id` | Stable rule id, `builtin::...` or `user::...`. |
| `objects` | Sorted identity of the finding: the UUID of its primary object and `peer:<uuid>` of its peer (the role is kept, so A-against-B and B-against-A stay two findings); `pin:<number>@<x>,<y>` for a finding anchored at one pin (the tip in the symbol's own coordinates, in µm, so two pins sharing a number or name stay apart and moving the part changes nothing), `pin:<a>/<b>` for a pin pair; `tag:<x>` where a rule has several findings on the same objects (a part's placement designator, only for a symbol placed several times, so re-annotating a single placement lapses its waiver; `no-pins` / `not-loaded` on one sheet symbol; `symbol:<uuid>` on a child's unexposed hierarchical label, only when several sheet symbols place the same child file (one placement stays untagged), the child port a sheet pin disagrees with, `nets:<rails>` for a power-port short, which also carries the two ports' pin numbers); and for a net-level finding the net on its sheet, `net:<name>@<sheet id>`, or `pins:<R1.1,U2.3>@<sheet id>` for an unnamed net. A sheet-pin direction conflict is keyed by the extra output pin (primary) and the first output pin on the net (`peer:<uuid>`), with no tag. |
| `fingerprint` | SHA-256 over the rule id and the canonical JSON (keys sorted) of each involved object. |
| `reason` | Required; an entry without one is kept on disk but never honoured. |
| `author` | The git identity when the waiver was made; empty when git has none (mockup row 88). An empty author does not stop the waiver hiding its finding. |
| `date` | `YYYY-MM-DD` the waiver was made. |
| `message` | The finding's text when waived, so a lapsed waiver still says what it was about. |

The identity is `rule_id` + `objects`; positions are never part of it. The
sheet id is the sheet document's own UUID (`schematic_id`), not its path, so
one global net (VBUS, GND) reported on two sheets gives two findings, each
waived on its own; two placements of one sheet file share the id, so one
waiver covers the net in both. The pin number keeps two findings on two pins
of one part apart. A named net's parts are not part of the identity: a part
joining or leaving a waived net changes the fingerprint, so the waiver shows
as LAPSED, not as matching no finding (which would read as fixed). An unnamed
net has nothing but its pins to name it by, so there a membership change
leaves the old waiver matching no finding and the finding shows again. The
fingerprint is what makes a waiver lapse, and it covers only what the rule
depends on, so an unrelated edit never lapses a waiver:

| Finding | Fingerprint covers |
|---|---|
| Part rules (footprint, value, MPN, annotation, duplicate designator, units not placed) | Each part's designators, library id, unit, value, footprint, `on_board` and fields. Not its position, rotation or text placement. |
| Net-level findings (every finding that carries its net) | The net's name and pin set (designator, pin number, electrical type), plus any label or wire the finding names. Not the parts' other fields. |
| Everything else (off-grid, dangling wire, pin conflicts, ...) | The involved objects' connection geometry and names: for a part, the part fields above plus position, rotation, mirroring and body style; for a wire or bus its ends; for a label its text, type and position; for a sheet pin its name, direction and position. Cosmetics (stroke width, font, justification, colour, junction diameter) are left out, so restyling never lapses a waiver. |

Every number is hashed as the integer nanometres the file stores
(`mm_as_stored_nm`), never as the raw `f64`: a length such as 3.81 mm reads
back from disk as 3.8099999999999996, and a waiver must not lapse because the
sheet was saved and reopened. When the covered content changes, the finding
shows again and the panel marks the waiver "LAPSED". Waive again to accept
the new state.

If the first waiver goes into a project that stores no rule set, the project
gets one copied from the machine's preferences (so the waiver has a place to
live), and the Messages panel says so. Undo and redo of the rule set re-run
ERC so the results match.

Waived findings are never dropped silently: the ERC panel lists every stored
waiver with its reason, author, date and status (waiving N findings, lapsed,
matches no finding, or ignored as incomplete), each with a Restore button, and
the ERC report lists them in its waivers section.

Confirm checks the finding against the open sheet the row belongs to (the
Waive action carries that sheet and the fingerprint the row was drawn with).
If the newest run no longer reports the finding, an object it names is gone,
or the sheet changed since that run (the fingerprint differs), Confirm is
refused with a line in the Messages panel and the editor stays open: re-run
ERC and waive what is shown. A waiver therefore never accepts an edit the
user has not seen.

No two findings of one rule on one sheet share an identity (the two dangling
ends of one wire are tagged `start` / `end`, so a waived stub at one end
never hides a later dangle at the other), and identities do not
depend on the order of symbols in the document: which part of a pair is the
primary, and which pin a net finding is reported at, are chosen by UUID. A
guard test runs the
engine over every rule's fixture and over a sheet built to trip many rules at
once (two pin-type conflicts between one pair of parts on different nets, two
touching pin pairs, a part placed twice, two multi-pin power ports shorted
on two separate nets, two unnumbered pins sharing a name) and also re-runs
every case with the symbols reversed and fails on any shared identity (`waivers/violation/identity_guard.rs`).

A pin-anchored waiver names the pin by its number and its position in the
symbol, so switching the part's body style or a library update that moves or
renumbers the pin orphans the waiver: it shows as matching no finding, and
the finding itself is reported again.

Limits: a finding that names neither an object nor a net with a name or
pins, or whose objects are not on the sheet it is filed under, cannot be
waived. Two
placements of one sheet file share object UUIDs, so a waiver covers both.
Rule-specific No-ERC markers (an optional item of #1285) are not implemented.
Per-net waivers keep their existing shape and carry no reason; adding one
would change the stored format of `erc_net_waivers`.

## Image file missing

Added for #1116. `image_file_missing` (Warning, group
Parts) is one finding per image on the sheet whose file is gone, refused by
the image checks, or holds other content than the image placed; it points
at the image's centre and selects it. The rule reads no disk: the run reads
the files on its own thread and names the missing ones in
`ErcConfig::missing_images`; an image picked but not saved yet is not
missing. The shipped profile `Signex Default` went to 1.6 for it. See
`docs/SCHEMATIC_IMAGES.md`, "Missing files".

## Timing lanes

Added for #3522. Two rules about the lanes of a timing diagram on the sheet,
both Info, in group Parts beside the annotation rules, one finding per lane
at the centre of its band, selecting the diagram:

| Rule | Message | When |
|---|---|---|
| `timing_lane_unmatched` | "Lane {lane} of {diagram} matches no net"; for a lane bound to a missing net, "Lane {lane} of {diagram} is bound to {net}, which is not a net of this design" | A named lane stands for no net: no net has its name, or two or more match ignoring case and none is bound, or it is bound to a net no sheet of the design names (never there, or renamed or removed since; #3575) |
| `timing_lane_binding_stale` | "Lane {lane} of {diagram} was bound as {bound name}" | The lane was bound under another name and has been renamed since; Keep for <new name> clears it |

{diagram} is the diagram's name, else its head text, else "Timing diagram
N". Which net a lane stands for is `signex_net::link_lanes`'s answer, the one
Properties ▸ Lanes and nets shows; the project run passes every project
sheet's net names in `ErcConfig::project_net_names`, live ERC checks the
sheet's own. The lanes and their bands come from the renderer's layout, so
ERC needs no drawing; a source that does not read has no lanes and raises
neither rule. The shipped profile `Signex Default` went to 1.7 for them. See
`docs/architecture/snxsch-timing-diagram.md`, "Lanes and nets".

## Layout rules

Added for #3665 (Caner, 2026-12-07). Five rules about where things are drawn
on a sheet, all Warning by default so no existing project starts failing a CI
gate at `--fail-on error`. Four are in group Parts, beside
`symbol_outside_sheet`; `unnamed_label` is in group Labels. The shipped
profile `Signex Default` went to 1.8 for them.

They read the sheet's layout as drawn (`signex_erc::SheetLayout`): each
symbol's body box, each visible label, reference and value text box, and the
frame's inner border and title block. One helper measures it,
`signex_output::erc_layout::sheet_layout`, with the bundled fonts' own glyph
widths, so Run ERC, `check_erc` and `signex-batch erc` see the same boxes on
every machine. Live ERC runs the same check, layout measured, and takes the
findings on what an edit touched (see "Live ERC"): a change of a sheet's
template, frame settings, paper or font re-checks that whole sheet, and a
template file edit re-checks every open sheet when its listing lands (only
a listing sees the edit; see "Live ERC").
`unnamed_label` needs no layout.

Shared rules:

- **Touching is not overlapping.** Two boxes overlap only when they share
  area, more than 1 µm (the `pt_key` step) in both directions. Boxes that
  meet at an edge or a corner, or within float noise of one, do not. An
  object on the inner border line is inside it, and a wire that runs along
  or ends on the title block's edge does not cross it.
- **One finding per object or pair.** A pair is reported once, and every
  run lists the findings in the same order. In a pair of parts or of two
  texts, the one with the lower uuid (for texts, the lower owner uuid, then
  label, reference, value) comes first and is the finding's object; in a
  text over a body, the text always is, the body its peer. Parts are named by designator (a power port by its net name),
  labels by their text, in quotes.
- **No frame, no check.** A sheet whose layout has no inner border is not
  checked by `object_outside_border`, and one with no title block is not
  checked by `title_block_collision`: the sheet draws no border (Page
  Options turns it off) or no title block, or the run cannot read its
  template. There is no fallback to the paper edge. A sheet that names no
  template is checked on the standard frame it draws.
- **Batch and unfound templates.** `signex-batch erc` reads the project's
  `templates/frames` and the built-ins, not the open libraries Run ERC reads.
  A sheet naming any template id batch can't find (an open library's, a
  typo, a deleted file) is checked with no border and no title block, so
  those two rules skip it there while Run ERC checks it on the template it
  draws. Batch says so on stderr, once per sheet, naming the sheet and the
  template id, so a CI run never skips silently. Caner 2026-12-08. The run
  then exits 1 as incomplete, as Validate's ERC fails on that line (#4014,
  Hakan 2026-12-17; docs/BATCH_CLI.md, "Incomplete results").

| Rule | Message | When |
|---|---|---|
| `part_overlap` | "Parts '{a}' and '{b}' overlap" | Two symbol bodies share area. At the middle of the shared area; selects the first part, the second is its peer. |
| `text_overlap` | "{text} overlaps {other}", e.g. "Label 'SDA' overlaps the body of 'U3'", "Value of 'R1' overlaps label 'SDA'" | A label's, reference's or value's text box shares area with a symbol body, or with another label's, reference's or value's box. At the label's anchor, or the field's part's. |
| `object_outside_border` | "Part '{part}' extends outside the sheet border", "Wire from (x, y) to (x, y) mm extends outside the sheet border", "Label '{text}' extends outside the sheet border" | A symbol body, a wire or a label's text box is not wholly inside the inner border, even partly. A wire's finding sits at its end outside. |
| `title_block_collision` | "{object} overlaps the title block" | A symbol body, a wire, a label's text or a part's reference or value shares area with the title block. |
| `unnamed_label` | "{Net / Global / Hierarchical / Power} label at (x, y) mm has blank text" | A label whose text is empty or only whitespace. Connectivity uses the same test (`net_label_name`, #3676): such a label names no net and joins nothing. |

`text_overlap` scope: a part's own reference and value are not checked
against its own body, nor against each other; autoplace sets them on or beside
the body on purpose. Every other pair is checked: a label over any body, a
part's field over another part's body, and any two texts of different owners.
A value box is the value as the page shows it without the project's special
strings; a hidden field has no box.

### How `object_outside_border` differs from `symbol_outside_sheet`

`symbol_outside_sheet` (Info) tests one point, a symbol's anchor, against the
paper. `object_outside_border` (Warning) tests what is drawn, a symbol's body,
a wire or a label's text, against the frame's inner border. A part whose body
hangs over the border, or a label whose text runs off it, is only the second;
a symbol off the paper is both, two findings for one object. Both are kept as
they are.

The canvas's off-sheet cue (#3845) uses the same boxes and the same test
(`Aabb::holds_box`) on the frame the sheet draws on screen, so an object the
canvas outlines as outside the border is one Run ERC's
`object_outside_border` reports.

## Layout policy rules

Added for #3666 (Caner, 2026-12-08). Six rules that check the project's
layout rules (`rules.layout` in the `.snxprj`, see
[`snxprj-format.md`](architecture/snxprj-format.md#project-scoped-rules-1085)),
in their own group, Layout policy, all Warning by default. They check
nothing until the project sets a policy or a sheet rule: the default policy
is `none`, so a project without layout rules has no finding. The shipped
profile `Signex Default` went to 1.9 for them. The layout rules are part of
the project's rule set: they enter the rule-set hash a profile records and
the ERC report's (only when the project has any, so every hash recorded
before stays valid), Save as profile writes them, and a project seeded from a
profile takes them. Their `rule_source` is `project`, the only place they
live.

**Net drawing policies.** A net's policy is its own entry, else its class's,
else the default (`LayoutRules::policy_for`). The class is the one the
netlist gives the net (a directive), else the first class of the project's
net-class table holding one of its names. The net is looked up by its
exported name, then by every name a member gives it (a label, a power port,
a sheet pin), so a child net is found by its port name. The four rules read
the stitched project netlist and its member index, the nets the export
writes, and run in the project pass only: a sheet checked on its own, or a
run with no project root, checks no policy. Each finding is filed under the
sheet it is on, once per sheet however many times it is placed.

A *wire tree* is what wires and junctions join on one sheet, with no label
or name join (the physical half of `signex_net::SheetConnectivity`). A pin
is on the tree whose wire end or junction is at its tip, a label on the tree
whose wire it sits on.

| Rule | Message | When |
|---|---|---|
| `net_policy_direct` | "Net {net} is drawn as {n} separate wire trees on sheet {sheet}; its policy is Direct" | The net's wires on one sheet are more than one tree, so some are joined only by a name. At the second tree's first wire (sheet order). |
| `net_policy_label` | "Pin {pin} on net {net} has no {net} label; its policy is Label" | A pin's own tree holds no label of the net (net, global, hierarchical or power label) and no power port of it, or holds one that an earlier pin (by designator) already takes. At the pin. Caner 2026-12-08. |
| `net_policy_power` | "Net {net} reaches {pin} by a wire, not a power port; its policy is Power" | A pin's own tree holds no power port of the net (it is joined by a label or a wire), or holds one an earlier pin already takes, so the pin hangs off another pin's wire. At the pin. |
| `net_policy_port` | "Net {net} crosses to sheet {sheet} without a sheet port; its policy is Port" | The net reaches a sheet from its first sheet other than through sheet ports (a child's hierarchical label meeting a sheet pin of the sheet that places it): by a global label or a power port. On that sheet, at its first global label or power port. |

`{pin}` is `designator.number`; `{net}` is the exported net name. A pin
counts only once per tree: Label and Power ask for a label or a port *at
each pin*, so two pins wired together share one, and the second is a
finding. A power port's own pin is no part's pin.

**Sheet rules.** A project sheet takes the rule of its template, else of its
paper size (`A4`, `A3 portrait` is `A3`), else the `other` rule
(`LayoutRules::sheet_rule_for`); a loose sheet (an open tab outside the
project) takes none. They read the sheet's measured layout, as the layout
rules above do, so live ERC, `check_erc` and `signex-batch erc` see the same
bodies.

| Rule | Message | When |
|---|---|---|
| `sheet_min_spacing` | "Parts '{a}' and '{b}' are {gap} mm apart; the sheet rule asks {min} mm" | Two part bodies whose shortest distance (the gap between their boxes, diagonal at a corner) is under `min_spacing_mm`, with the 1 µm slack: bodies exactly the spacing apart pass, and touching bodies are 0.00 mm apart. Bodies that overlap are left to `part_overlap`; power ports are not parts. In the middle of the gap; selects the first part, the second is its peer. |
| `sheet_keepout` | "Part '{part}' lies in keepout '{name}'" | A symbol body (a power port's too) shares area with a keepout, placed at the inner border's top-left corner plus its `x`, `y`, y down. Touching is not overlapping. A sheet with no inner border is not checked. At the part. |

## Layout policy in the app {#layout-policy-in-the-app}

Added for #3666 (mockup rows m232-m235; Caner decided them 2026-12-08). Every
surface below edits through the path the agent commands take
(`project_tab/layout/`, `ui_edits.rs`): a press and a command leave the same
rules or modules, one undo step each. Code: `app/schematic_layout/`.

**The Layout page.** The Electrical Rules Check dialog has a switch at its
top: *Rules and pin matrix* (the rule list beside the matrix, as before) and
*Layout*, live while the sheet in view belongs to a project. Design ▸
Schematic Layout Rules… opens the dialog on Layout; Tools ▸ Electrical Rules
Check opens it on Rules and pin matrix. The page edits a draft of the
project's `rules.layout` with the same edits the commands make
(`LayoutRules::set_net_policy`, `set_min_spacing`, `add_keepout`,
`remove_keepout`); **Apply** stores the draft as one step of the project's
rule history, **Cancel** (or closing the dialog) drops it, **Reset to shipped
profile** puts the shipped profile's layout rules (none) in the draft, and
**Run ERC** applies, then runs.

- *Net drawing policies*: the Default policy (None (not checked), the shipped
  default, or Direct, Label, Power, Port), then one row per net class and per
  net that has a policy of its own, with its kind, its policy, the rule that
  checks it, and ✕, which takes the row out so the net follows the level
  above. Find filters the rows. Add net class… lists the project's classes
  and Add net… the nets the app holds in memory (the open sheets and the last
  project net index; no file is read), less the ones with a row; a new row
  starts at the default's policy, Direct while the default checks nothing.
  Rows are for nets and net classes only.
- *Sheet rules*: the Applies-to list (Template: id, Sheet size: A3, All
  other sheets; a template row wins over a size row), Add sheet size or
  template… (the open sheets' templates and sizes and A4 to A0), then the
  picked rule's minimum spacing between symbol bodies (text overlaps stay
  with `text_overlap`) and its keepouts, in mm from the top-left corner of
  the frame's inner border. A cell keeps what is typed until Apply; a value
  the rules cannot take is drawn refused and keeps Apply from storing, with a
  line in Messages. The preview draws the paper and inner border of an open
  sheet the rule applies to, with its keepouts dashed. Draw on a sheet
  applies the draft, closes the dialog and arms the keepout tool.

**Draw Keepout.** The tool (Design ▸ Schematic Layout Rules ▸ Draw Keepout,
the sheet menu's Sheet Rules ▸ Draw Keepout, the page's Draw on a sheet)
takes two clicks on the sheet in view; the rectangle becomes a keepout of
the sheet's template rule, else its size rule, named the first free "Keepout
N", stored to 0.01 mm from the inner border's corner, one undo step. A sheet
that draws no inner border takes none and says so.

**View ▸ Show Sheet Keepouts** draws the keepouts of the rule each sheet is
checked with as dashed boxes on the canvas. Keepouts are check data: they
are not printed or exported. The switch is off at launch and not saved; the
row shows a check mark while it is on, in the window's menu bar and the
native one. While the keepout tool is on, the status bar asks for the first
corner, then the opposite one.

**Drawing Policy on the canvas.** On a net (the project's net index, else a
selected label) the selection menu's Drawing Policy submenu sets Direct,
Label, Power or Port at once; Use net class takes the net's row out; Use
default gives the net a row at the default's policy (or takes it out while
the default is None); Edit Drawing Policy… opens the page on the net's row.
Each pick is one undo step. A net class row of the Net Classes panel has
the same Drawing Policy submenu on its right-click menu (Direct, Label,
Power, Port, Use default, which takes the class's row out), through the
path `set_net_drawing_policy target=class:<name>` takes.

**The Modules panel** (View ▸ Modules, mockup row m234) lists the project's
modules: title, core (or "no core") and part count, the members while the
module is unfolded (★ on the core, Make Core on the others), and how many
parts of the open sheets are in no module. Find filters by title or member.
Its + (and Design ▸ Modules ▸ New Module from Selection, and the sheet
menu's Module ▸ New Module from Selection) makes a module of the selected
parts with the part of most pins as core, and opens its title for typing.
Picking a module selects its parts on the sheet in view; the picked module's
foot holds Rename… (also a double-click on the title), Set Core from
Selection, Add Selected Parts, Remove Selected Parts, Select Members and
Delete Module. The sheet menu's Module submenu adds the selection to a
module or takes it out of whichever holds it. A part belongs to one module:
adding it to another moves it, and Messages says "C3 moved from module
Filter to module Buck". There is no canvas hull. A module's right-click
menu holds the foot's actions, and F2 renames the picked module while the
pointer is over the panel.

**Findings.** The six rules' findings sit under a Layout policy heading in
the ERC panel, after the other rules. A selected or hovered finding of a net
policy rule offers Edit Drawing Policy… (the page on its net's row); one of
`sheet_min_spacing` or `sheet_keepout` offers Edit Sheet Rules… (the page on
the rule its sheet is checked with). They are row actions beside Show and
Waive, and a finding's right-click menu lists the same actions: Show, Add
No-Connect, Waive net, Waive and the way to its rule, as the row offers
them. The three panel row menus share one overlay
(`view/context_menu/layout_row_menu.rs`); each row closes the menu, then
runs its button's message.

**Live ERC and profiles.** A change of the project's layout rules (a
command, Apply, a canvas pick, an undo or redo) has the next live check
take every open sheet whole, as a template change does. Update from profile
lists a profile's differing layout rules as one line and adopts them with
the ERC and DRC rules, so a project that took a profile carrying layout
rules reads the profile's name, not "(modified)".
