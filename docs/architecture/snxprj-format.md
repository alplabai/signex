# Why `.snxprj` is JSON

Signex has six native formats. Five (`.snxsch`, `.snxpcb`, `.snxlib`,
`.snxsym`, `.snxfpt`) are a TOML envelope plus TSV bulk blocks. `.snxprj`
(the project file) is **pretty-printed JSON** (`ProjectData` in
`crates/signex-types/src/project.rs`, written by `write_project`, read by
`parse_project`).

## Short answer

It was never a design decision to use JSON *instead of* TOML+TSV. The project
file got its JSON body two days **after** the TOML+TSV cutover had already
scoped itself to document formats, and nobody has revisited the split since.
What follows separates what the history shows from what is only a current
constraint.

## What the history shows

| Date | Commit | What happened |
|---|---|---|
| 2026-04-11 | `2edcbd25` | `.snxprj` is recognised as a project extension. It is an empty marker file; the parser infers everything from the directory. |
| 2026-04-29 | `4381e4c8` | The v0.9 Apache-clean cutover (#62) moves `.snxsch` / `.snxpcb` to TOML+TSV and adds the line "`.snxprj` is unchanged and uses its own pre-existing format. Stays as-is." The project file is left alone because the cutover was about document formats. |
| 2026-05-01 | `0222a07c` | "wire v0.9 project root menu + JSON .snxprj persistence". `.snxprj` gains a JSON body (`write_project` / `parse_project`) so File > New Project, Add Existing, Rename and Remove from Project can persist. Empty markers still load through the directory probe. |
| 2026-07-11 | `11da24ec` | The format god-file is split into `format/` (#222); the "stays as-is" line is carried forward verbatim. |

No commit message, ADR or doc gives a reason for choosing JSON over TOML for
the project body. The choice appears to be `serde_json` being the cheapest way
to persist `ProjectData` in a feature commit. Treat that as an inference from
the history, not a recorded rationale.

## Constraints that hold today

These are why leaving it as JSON is defensible now, not why it was chosen:

- **Small, flat pointer record.** `ProjectData` is a name, a root path, an
  optional PCB path, a list of sheet entries, a list of library references,
  variant names and the `enable_git` flag. It has no bulk rows, so the TSV
  block pattern (built to make wire/component/track tables diff and compress
  well) buys nothing here.
- **Atomic write is format-agnostic.** `write_project` goes through
  `atomic_io::atomic_write`, same as the other formats.
- **Legacy sniffing is trivial.** `parse_project` strips any number of leading
  UTF-8 BOMs (U+FEFF, via `trim_start_matches`) after a successful decode; a
  file that is not valid UTF-8 is `ProjectError::Corrupt`. Only an empty or
  whitespace-only file takes the directory probe. Any other non-blank text
  that does not start with `{`, and any JSON body that fails to parse, is
  `ProjectError::Corrupt`, so a bad file cannot be silently replaced by an
  empty project on the next save.

## Net classes (`net_classes`)

`ProjectData.net_classes` is an ordered list of `NetClass` rows
(`crates/signex-types/src/net_class.rs`). It is a top-level key, so a build
that predates it carries the whole table in the `UnknownJson` bag and writes
it back untouched. It is omitted when empty: a project with no classes saves
byte-identical to before.

```json
"net_classes": [
  {
    "name": "Power",
    "nets": ["GND"],
    "patterns": ["VCC*"],
    "style": { "color": "#DC1E1E", "line": "dotted", "wire_width_mm": 0.35 }
  }
]
```

- `nets` are exact, case-sensitive net names. `patterns` are globs over the
  net name: `*` is any run of characters (including none), `?` is exactly one;
  everything else is literal and the whole name must match.
- A net name is the project netlist's name for the net, not a label's own
  text: a local label `LOCAL` on a child sheet names the net `/LOCAL`. The Net
  Class picker on a selected net label stores that name. A class cannot be
  named `(none)`; the picker uses that entry for "no class".
- A net that matches several classes takes the **first matching class in
  table order**. There is no specificity ranking; reorder the table to change
  the winner.
- `style.color` is `#RRGGBB` or `#RRGGBBAA`; `style.line` is `solid`,
  `dashed` or `dotted`, absent meaning Default: inherit the project's
  `schematic_defaults.wire_line_style`, then solid (#2026). Builds before
  #2026 never wrote `solid`, so an absent key in an older file keeps its
  meaning and an explicit `solid` overrides a dashed project default;
  `style.wire_width_mm` is the wire width in millimetres. Each is optional, and an absent value leaves the
  wire's own look alone. A malformed colour makes the project refuse to open
  rather than silently dropping the value.
- **PCB extension point.** The same struct carries the PCB rule block
  (`clearance`, `trace_width`, `via_diameter`, `via_drill`, `diff_pair_gap`,
  `diff_pair_width`, all millimetres, `0.0` = unset and not written). A new
  rule is one more defaulted, `skip_serializing_if`-guarded field on
  `NetClass`; no second model and no format-version bump.
- **Editing.** The table is edited through `signex_engine::NetClassCommand`
  (`add`, `remove`, `rename`, `set_style`, `set_members`, `assign_net`,
  `move`), which is
  `serde`-serialisable, validated (unique non-empty names, positive finite
  width) and applied through `NetClassHistory` as one undo step each. The
  Properties panel only sends these commands; the `.snxprj` is written on an
  explicit project save.
- **Assigning from the schematic.** A selected net label's Properties has a
  Net Class picker. It sends `assign_net`, which makes the label's net a
  member of exactly one class by exact name (it leaves every other class's
  `nets` list and joins the chosen one), or of none. Patterns are not edited,
  so a class earlier in the table whose pattern still matches keeps winning;
  the Net Classes section says so when that happens.
- **Drawing.** The canvas (CPU and GPU scene paths), SVG, PDF and the print
  preview all draw a member net's wires with the class style, and hit-testing
  uses the drawn width. The per-element style comes from joining the table
  with each sheet's netlist after every update (`signex_net::element_class_styles`);
  the canvas never reads the project. Precedence, per property:
  - **colour**: the per-net colour override (the Active Bar net-colour tool) wins
    over the class colour, which wins over the theme's wire colour;
  - **width**: the wire's own `stroke_width`, else the class width, else the
    project default, else 0.254 mm (#2026; before it the class width won);
  - **line style**: the class line style when set, else the project default,
    else solid.

  A class colour also tints the junctions of its nets. Exports honour the
  persisted per-net colours (`[extras.sheet.net_colors]`) in the same order.

## Project-scoped rules (#1085)

`ProjectData.rules` is an optional `rules` object. It is added without bumping
the `snxprj/1` token: the key is optional with a default, a file without it
loads as `None` and is written back without a `rules` key, and an older build
that sees the key keeps it in its unknown-key bag. The section has its own
`schema` number (1; 2 while it holds a `min_slot`; 3 while it holds layout
rules), independent of the file token.

```json
"rules": {
  "schema": 1,
  "profile": { "name": "Signex Default", "source": "builtin", "version": "1.0", "sha256": "..." },
  "erc": {
    "severity":   { "pin_type_conflict": "error", "bus_unnamed": "warning" },
    "pin_matrix": { "output/power_out": "error" }
  }
}
```

- Rule ids are the stable strings from `RuleKind::key`, severities are
  `error` / `warning` / `info` / `off`, and pin-matrix keys are
  `"<row axis>/<column axis>"` using `PinAxis::key` (`input`, `output`,
  `bidir`, `power_in`, `power_out`, `not_connected`). Maps are `BTreeMap`s so a
  rule change is a small diff.
- When `rules` is present, ERC reads only it; a rule it does not list runs at
  its built-in default and is reported in the Messages panel. When it is
  absent, ERC uses the machine preferences as before. `signex_erc::project_rules`
  owns the id vocabulary.
- The section is written only by an explicit action: "Store ERC rules in this
  project" in the ERC dialog snapshots the machine preferences into it (every
  rule id, plus the pin matrix cells that differ from the factory matrix), and
  later edits in the dialog change the project's set instead of the
  preferences. Both are undoable steps that mark the `.snxprj` dirty; the file
  is written by the normal save. Edits keep keys this build does not know.
- `profile` records which portable profile the rules came from (name,
  `source` of `builtin` / `user` / `file`, the profile's `version` and the
  `sha256` of its rules, `erc` plus `drc` when it has one; see
  [`snxrules-format.md`](snxrules-format.md#what-the-hash-covers)). It is
  written by "Store ERC rules in this project" when the snapshot (ERC and the
  machine's DRC section) equals the shipped profile, by "Save as profile", and
  by "Update from profile". It is provenance only: ERC never reads a profile
  file, only the project's own `erc`.
- `drc` (#2307) holds the project's DRC rules, typed as `DrcRuleSet`:
  `severity` maps a DRC rule id (`builtin::short`, `builtin::clearance`,
  `builtin::unconnected`, `builtin::keepout`, `builtin::track_width`,
  `builtin::via_diameter`, `builtin::via_drill`, or a written rule's
  `user::<name>`) to `error` / `warning` / `info` / `off`, and `dsl` is the
  text of the DRC rule language ([`DRC_RULES.md`](../DRC_RULES.md)), read by
  each DRC run of the project and written back exactly as stored; `sets`
  holds the Rules tab's named rule sets (#2398; shape in the `drc` row of
  [`snxrules-format.md`](snxrules-format.md)), omitted when empty. Keys this build does not know stay in its
  own unknown-key bag, so a `drc` object written before the section was typed
  re-saves unchanged. It is added without a `schema` bump: an older build
  keeps the whole object in the section's unknown-key bag, and a file without
  it loads with an empty section and re-saves without a `drc` key. The DRC
  run reads it when `rules` is present. "Store ERC rules in this project" and
  a first ERC waiver also store the machine's `User Default` DRC severities
  here (the action keeps its ERC name), so DRC keeps the rules it used; with
  no machine DRC rules no `drc` key is written; with them the shipped profile
  (which has no `drc`) is not recorded as provenance. A non-empty `drc`
  enters the rule-set hash `profile.sha256` records (step 2b-2); without one
  the hash is the ERC hash, as before. Save as profile writes it, Update from
  profile replaces it with the profile's and lists the changes. See
  [`pcb-drc.md`](pcb-drc.md#rule-ids-and-severities-2307-step-2a) for the
  layers and [`snxrules-format.md`](snxrules-format.md#what-the-hash-covers)
  for the hash.
  ```json
  "drc": {
    "severity": { "builtin::unconnected": "error" },
    "dsl": "..."
  }
  ```
- `min_slot` (mockup row 179d) is the narrowest slot the project's fab tier
  or profile routes, across, in mm; the board sketch's min slot check reads
  it (`docs/PCB_SKETCH.md`, "Outline checks"). It is set with the rules by a
  fab tier (New Project, a tier seeded for a new board, the tier preset) or
  a fab profile naming one, in the same undo step. It is not part of the
  rule-set hash. While it is present the section is written at `schema` 2
  (`ProjectRules::written_schema`), and clearing it writes 1 again, so a
  section without it re-saves byte-identical. A build that reads only
  schema 1 keeps a schema 2 section verbatim and unapplied, so it never
  drops the value. A value that is not a positive number reads as absent
  and is kept as read, the section written back at the schema read, until a
  min slot is set (#4210).
  ```json
  "rules": { "schema": 2, "min_slot": 0.8 }
  ```
- `layout` (#3666) holds the net drawing policies and the sheet rules, typed
  as `LayoutRules`. While it holds anything the section is written at
  `schema` 3 (`ProjectRules::written_schema`), whatever else it holds;
  removing the last policy and sheet rule writes 2 or 1 again, so a section
  without it re-saves byte-identical. A build that reads up to schema 2
  keeps a schema 3 section verbatim and unapplied.
  - `net_policies`: `default` for every net, then `classes` (net class name)
    and `nets` (net name) override it; a net's own entry wins over its
    class's (`LayoutRules::policy_for`). A policy is `none` (not checked,
    the default), `direct` (wires), `label` (net labels), `power` (power
    ports) or `port` (sheet ports). There are rows for nets and net classes
    only, not for bus members. A `none` default and empty maps are not
    written.
  - `sheet`: rules for kinds of sheet. `applies` is `{"template": "<name>"}`,
    `{"size": "<size>"}` or `"other"`; a sheet takes its template's rule, else
    its size's, else the `other` rule, the first of each kind
    (`LayoutRules::sheet_rule_for`). `min_spacing_mm` is the least gap
    between two part bodies, in mm. Each keepout is an area no part may cover:
    `x`, `y`, `w`, `h` in mm from the top-left corner of the frame's inner
    border, y down, and a `name`.
  - On load every coordinate must be a finite number and every `w`, `h` and
    `min_spacing_mm` above 0; a value that is not makes the whole section
    unreadable as below (`LayoutRules::check` names the field, e.g.
    `rules.layout.sheet[0].keepouts[1].w`).
  ```json
  "rules": {
    "layout": {
      "net_policies": {
        "classes": { "Power": "power" },
        "default": "label",
        "nets": { "SDA": "direct", "USB_DP": "port" }
      },
      "sheet": [
        {
          "applies": { "template": "acme_a4" },
          "keepouts": [ { "h": 20.0, "name": "Legend", "w": 60.0, "x": 0.0, "y": 0.0 } ],
          "min_spacing_mm": 2.54
        },
        { "applies": { "size": "A4" }, "min_spacing_mm": 5.08 },
        { "applies": "other" }
      ]
    },
    "schema": 3
  }
  ```
- A section this build cannot interpret never stops the project from opening
  (#1180). A `schema` above 3, or a value whose shape changed (a severity that
  is an object, say), makes the whole section opaque: it is kept verbatim in
  the project's unknown-key bag, written back untouched, and not applied; ERC
  uses the machine preferences and says so once per open. A later build may
  therefore change a value's shape only together with a `schema` bump.
  Behaviour change in #2307: before it, `drc` was reserved and any value rode
  along verbatim while the ERC rules applied. Now `drc` is typed, so a `drc`
  of another shape (`"drc": "legacy"`, `null`, a list, a severity or `dsl`
  that is not a string) makes the whole section opaque the same way. The
  bytes are kept, but ERC falls back to the machine rules, and storing rules,
  rule edits and waivers are refused for that project.
- `schema`, `erc`, `drc` and every `profile` field are optional and omitted
  when absent or empty. An explicitly empty value (`"erc": {}`, `"drc": {}`,
  `"name": ""`) has
  the same meaning as an absent one and is dropped on re-save. A section
  that already held a `drc` object before #2307 re-saves with equal values,
  but `drc` may move among the section's keys.

## Modules (`layout`, #3666)

`ProjectData.layout` is an optional top-level `layout` object holding the
project's modules: which parts belong together on the sheet. Ownership only;
it says nothing about where the parts are drawn. It is added without bumping
the `snxprj/1` token: a build without the field keeps the key in its
unknown-key bag and writes it back, and a project with no modules writes no
`layout` key. It is not part of `rules`, so it is not in the rule-set hash or
a rule profile.

```json
"layout": {
  "modules": [
    { "core": "U1", "id": "psu", "members": ["U1", "C1", "C2"], "title": "Power supply" },
    { "id": "io", "members": ["J1"], "title": "Connectors" }
  ]
}
```

- `id` names the module and is unique in the project. `title` is free text,
  `core` is the designator of the part the others serve, and `members` are
  the designators of the module's parts. `title`, `core` and `members` are
  omitted when empty; keys this build does not know stay in each object's
  unknown-key bag.
- A part belongs to at most one module, and `core` is one of `members`. A
  module set that breaks either rule, or holds two modules with one id, does
  not stop the project from opening: the whole `layout` value is kept
  verbatim, written back untouched and not applied (`ProjectLayout::check`
  names the designator and both module ids). Modules set in the session
  replace a kept value on save.

## Annotation settings (#1232)

`ProjectData.annotation` is an optional top-level `annotation` object, added
without bumping the `snxprj/1` token. It is deliberately not a child of
`rules`: a present `rules` section means "this project stores its ERC rules".

```json
"annotation": { "designator_standard": "din40719_2" }
```

- `designator_standard` is one of `ieee315`, `din40719_2`, `iec81346_2`,
  `iec81346_2_full` (#1416); absent means the library symbol's own designator
  letters decide. Under `iec81346_2_full` a reference is stored without the
  product-aspect sign (`QAC1`); display and export add it (`-QAC1`). A build
  that does not know a value keeps the section unchanged and applies none. The
  section is
  omitted entirely when nothing is set, so an untouched project re-saves
  byte-identical.
- Placement derives the reference prefix from the part's component class under
  the standard of the project that owns the target sheet
  (`signex_types::designator::resolve_prefix`). `#` references (power ports,
  flags) and the `generic` class are never remapped.
- A library row can override the table prefix with the `designator_prefix` text
  parameter in its `ParamMap` (`ComponentRow::designator_prefix_override`);
  precedence is the edited reference, the row override, the class table, then
  the symbol designator. Re-prefix to standard (#1315) only rewrites
  `Symbol.reference` on the sheets; the `.snxprj` format does not change.
- Parsing is tolerant like `rules`: an unknown standard string (or any value
  this build cannot read) never stops the project opening. The section is kept
  verbatim in the unknown-key bag, written back untouched, not applied, and
  reported in the Messages panel when a part is placed. Choosing a standard in
  the Project tab replaces it.
- `numbering` (#1292) is how Annotate numbers new designators:
  `page_hundreds` (page N hands out N×100+1 to N×100+99) or `page_thousands`
  (N×1000+1 to N×1000+999). Absent is continuous, the next number after the
  highest in the project; continuous is never written, so choosing it on a
  project that had no scheme re-saves byte-identical. The page is the number
  the title block prints (`signex_net::sheet_numbering`); a file placed more
  than once numbers each placement from its own page. A run refuses, changing
  nothing, when two numbered pages share a number, a numbered sheet has no
  page, or a page's block is full; numbers never spill into the next page.
  An older build keeps the key inside the section, unread, so the token stays
  `snxprj/1`; it numbers continuously. A value this build does not know makes
  the section unreadable, kept and not applied, as an unknown standard does.
- `numbering: "sheet_prefix"` (#3458) heads each sheet's designators with the
  prefix stored for it in `sheet_prefixes`, joined with `_` (`PWR_R1`), each
  sheet prefix and class letters counting on their own; a sheet without one
  numbers on across the project.

  ```json
  "annotation": { "numbering": "sheet_prefix", "sheet_prefixes": { "power.snxsch": "PWR", "sub/mcu.snxsch": "MCU" } }
  ```

  `sheet_prefixes` maps a sheet file's project key (its path from the project
  folder, `signex_net::assemble::sheet_key_with` under the project's `CaseFold`) to
  its prefix: ASCII letters and digits, starting with a letter, at most 8,
  stored upper-case without the `_`. A sheet outside the project folder gets
  no prefix, so no absolute path is written; a renamed or moved sheet's
  entry follows it to its new key. The map is omitted when empty and kept
  while another scheme is picked. A stored value that is not a prefix (a
  hand edit) is kept and not used; a value of another shape makes the
  section unreadable. A file placed more than once has one prefix for all its
  placements, which share its counter. Only under this scheme, and only for a
  head that is a stored prefix, does a reset drop the sheet prefix with the
  number (`PWR_R5` becomes `R?`); under every other scheme a designator such
  as `PWR_R5` resets as before (`PWR?`). The project writes `snxprj/1.6`
  while the scheme is `sheet_prefix` or any prefix is stored (Caner,
  2026-12-02; `docs/FORMAT_VERSIONS.md`): a build that reads up to 1.5 opens
  it read-only instead of replacing the section and dropping the prefixes.

## Schematic defaults (`schematic_defaults`, #2026)

`ProjectData.schematic_defaults` is an optional top-level object, edited in
the Project tab's Schematic defaults section, added without bumping the
`snxprj/1` token.

```json
"schematic_defaults": { "wire_width_mm": 0.3, "bus_width_mm": 0.6, "text_size_pt": 12, "font_family": "Roboto" }
```

- Keys: `wire_width_mm`, `bus_width_mm`, `symbol_line_width_mm` (symbol lines,
  and so pins), `shape_stroke_mm`, `junction_diameter_mm`, `text_size_pt`,
  `font_family`, `wire_line_style` (`solid` / `dashed` / `dotted`),
  `shape_fill` (`none` / `outline` / `background`). Every key is optional; a missing key, or a number that is not
  above zero, falls back to the built-in table
  (`signex_types::schematic::SchematicDefaults::BUILT_IN`: 0.254, 0.45, the
  wire width, 0.254, 0.7 mm, 10 pt, Iosevka; a stored 0 draws at the
  default and an explicit width is floored at 0.15 mm, as #2091 set). An unset symbol line follows the
  project's wire width.
- Only unset values follow it: an item stored with width or size `0`. An
  explicit value in a sheet is never rewritten. A wire resolves explicit width
  > net class width > project > built-in; a bus stores no width and has no
  class, so project > built-in.
- The canvas and every export resolve through the same table, and so do the
  hit tolerance and selection boxes of wires and buses (symbol boxes do not,
  see the known gaps); placement tools start from the project's shape stroke
  and shape fill, and labels and notes placed by click from its text size and
  font.
- Line style: a wire stores none, so a wire whose net class sets none (the
  Net Classes panel's Default) strokes in the project's `wire_line_style`; a
  class's explicit Solid, Dashed or Dotted overrides it.
- Shape fill and font apply to placement only: a placed shape always stores
  its fill, and a placed label or note stores the project font (or no font,
  the sheet default, when the project names none). Stored values are never
  reinterpreted.
- Omitted when nothing is set. Read key by key: every readable key applies;
  a key this build does not know, or a known key whose value it cannot read
  (a newer build's line style name, say), is kept raw and written back on
  every save, edits of other keys included, until that same default is set
  here. A section that is not an object is kept verbatim and not applied.
- Editing in the Project tab: each default is its own undo step (typing in one
  field is one step); text that is not a usable number keeps the stored value
  and the typed text, and only empty text clears the default. The junction
  diameter range starts at 0.7 mm, its draw floor.
- Ranges: widths resolve clamped to 0.15–5 mm (bus 0.15–10 mm), text to
  1 pt–the size the `.snxsch` loader repairs past (100 mm). The Project tab
  stores a typed value clamped and says so under the field; a file value out
  of range resolves clamped and is not rewritten. Placement uses whole points
  (`SchematicDefaults::placed_text_pt`), the same on every placement path.
- Known gaps: text ghosts (labels, ports, off-sheet connectors, notes) are
  armed at a fixed 10 pt with no font while the click places at the project
  text size, and the designator and value text of a placed part stays at the
  built-in 1.27 mm; symbol hit and selection boxes and the PDF fit-to-page box use
  the symbol geometry and stored widths, not the resolved stroke, so with a
  thick project symbol line width the ink can reach past them (growing them
  needs a maintainer decision); an explicit `null` key is dropped on save; clearing a field
  also drops an unreadable value kept for that key (unlike the
  designator-standard rule, where clearing over an unreadable section keeps
  it); a polyline placed with Width untouched stores 0, not the shape default
  (`selection_workflow.rs`), so it follows a later default change while other
  shapes keep the value they were placed with.

## Schematic Refinement settings (`schematic_design`)

`ProjectData.schematic_design` (`SchematicDesignSettings`) is an optional
top-level object holding the project-wide Schematic Refinement settings,
added without bumping the `snxprj/1` token.

```json
"schematic_design": {
  "channel_naming": { "designator_format": "${Designator}_${Channel}", "net_format": "${Channel}_${Net}" },
  "diff_pair_classes": [
    { "gap_mm": 0.175, "impedance_ohm": 90.0, "impedance_tolerance_pct": 10.0, "name": "USB", "width_mm": 0.265 }
  ],
  "harness_definitions": [
    { "entries": [ { "name": "TX" }, { "name": "RX" } ], "name": "UART" },
    { "entries": [ { "name": "SWDIO" }, { "name": "SWCLK" }, { "harness": "UART", "name": "UART" } ], "name": "DEBUG" }
  ]
}
```

- `channel_naming` (#1267): how a repeated channel names its parts and nets.
  `${Channel}`, `${Designator}` and `${Net}` stand for the channel name and the
  name on the channel sheet. Defaults `${Channel}_${Designator}` and
  `${Net}_${Channel}`; omitted at the defaults.
- `harness_definitions` (#1279): each harness type (`name`, an optional
  `description`) and its `entries` in order. An entry with `harness` is a
  nested harness of that type; without it, a signal.
- `diff_pair_classes` (#1282): `name` plus optional `impedance_ohm`,
  `impedance_tolerance_pct`, `width_mm` and `gap_mm`; `pair_by_suffix` is
  written only when `false`. Keys a newer build wrote inside a class are kept
  (`unknown`, as for net classes). A Differential Pair or Net Parameters
  directive on a sheet names a class by `name`.
- Each list is omitted when empty, and the whole key when every setting is
  at its default, so a project that never set one re-saves byte-identical.
- Why no new token: the key is additive. A build that predates it keeps it in
  the unknown-key bag and writes it back unchanged
  (`project::schematic_design_tests`).
- A section this build cannot read (another shape, a wrong-typed value) opens
  the project, is not applied, and is written back verbatim. It is never
  replaced: channel naming, harness definitions and differential pair classes
  cannot be edited while it is unreadable, and those surfaces show a banner
  saying why (DECISIONS 2026-11-23, #2750, superseding replace-on-Set). A
  missing `channel_naming` field takes its default rather than making the
  section unreadable.
- Known gap: keys a newer build adds directly under `schematic_design`,
  inside `channel_naming` or inside a harness definition are not kept (only a
  diff-pair class has an unknown-key bag); a newer build that adds such keys
  should treat it as a format change.
- Corpus: `crates/signex-types/tests/corpus/project/schematic-design.snxprj`.

## Description (`description`) and the name (#1202)

`ProjectData.description` is an optional free-text string, edited in the
Project tab's General section. It is omitted when absent, and the editor stores
an empty description as absent, so a project without one saves byte-identical
to before.

`name` is written to the file but is not authoritative: `parse_project`
replaces it with the `.snxprj` file stem. The Project tab's Rename… therefore
renames the file, through the same flow as the project tree's Rename; saving
never renames anything
(`docs/superpowers/specs/2026-10-26-project-tab-shell-design.md`).

## Router tool diameter (`router_tool_diameter`)

`ProjectData.router_tool_diameter` is an optional top-level number, the
diameter in mm of the bit that cuts the board outline (mockup row 179d; see
`docs/DRC_RULES.md`, "Fab profiles"). It is a declared field, not a key kept
in the unknown-key bag. It is omitted when absent, so a project without one
saves byte-identical; a value that is not a positive number reads as absent
and is kept as read, written back on save until a diameter is set (#4210,
`docs/PROJECT_SETUP.md`, "Settings this version cannot read"). No format
token changes: a build that
predates the field keeps the key as an unknown key.

## Power rails (`rails`, #2943)

An optional top-level object, a power rail by net name with its nominal
`voltage` (volts, not 0), an optional `tolerance_percent` (0 to below
100) and an optional `current_limit_a` (amps above 0, #3052; written only
when set, wins over the `Rail Supply <net>` part parameter):
`"rails": {"+3V3": {"voltage": 3.3, "tolerance_percent": 5,
"current_limit_a": 1.5}}`. Unlike
`router_tool_diameter` it is not a declared field of `ProjectData`: the value
stays in the unknown-key bag as stored and is read through
`ProjectData::rails()` and written through `ProjectData::set_rail`, so every
rail nobody edited saves in the form it was written (`5` stays `5`), and a
project that sets none saves byte-identical. A value this build cannot read
is kept as written and not edited over. No format token changes: a build
that predates the key keeps it as an unknown key, and a build that has the
key but not `current_limit_a` reads the list as unreadable (a rail key it
does not know), keeps it as written and reports it, losing nothing. Rules: `docs/CLI.md`,
"Rail budgets".

## Extension data (`extensions`, #3074)

An optional top-level object, one opaque JSON value per installed extension,
keyed by the extension's name: `"extensions": {"sample": {"board": "A"}}`.
`ProjectData.extensions` (`ExtensionData`) holds each value as the exact text
it was read as (a `serde_json` raw value), not as a parsed value, and
`encode_project` splices that text back in at the key's sorted place, so a
value is written back byte for byte (`1.50` stays `1.50`, key order and
spacing stay) whether or not its extension is installed. A value stored
through `ProjectData::set_extension_data` (a New Project step or a Project
Options section) is written as compact JSON. The object is skipped while
empty. An `extensions` entry that is not an object is kept in the unknown-key
bag as read and refuses every store. So is an `extensions` key the file
repeats: the raw read fails, the entry is kept as its last parsed value (no
longer byte for byte: `1.50` is written `1.5`) and every store is refused
until it is fixed by hand. No format token changes: a build that
predates the key keeps it as an unknown key. Rules:
`docs/EXTENSION_API.md`, "Project data".

## Variant settings (`variant_settings`)

`ProjectData.variant_settings` (`VariantSettings`) is an optional top-level
object the Variant Manager tab edits (mockup row 32), added without bumping
the `snxprj/1` token. It sits beside `variant_definitions` and
`active_variant`, which keep their shape.

```json
"variant_settings": {
  "default": "Lite",
  "parts": [
    {
      "designator": "J3", "fitted": false, "variant": "Lite",
      "part": { "sheet": [], "units": ["0190a6f2-…"] }
    },
    { "designator": "R5", "parameters": { "Value": "47k" }, "variant": "Lite" }
  ]
}
```

- `default`: the default variant's name; absent is Base. It is not the
  active variant (what the editors show).
- `parts`: what one variant changes on one part. `fitted` (absent: as the
  sheets say) and `parameters`, by name: `Value`, `Footprint` or a field
  name. An entry that changes nothing is dropped. A variant's own fit and
  values decide over the part's fields on the sheets (`Fitted@V`,
  `DNP@V`, ...); Base is always the sheets.
- `part`: the placed part the entry was set on, in the board link's shape
  (`SymbolLink`: the sheet placement's uuid chain and the unit uuids). It
  decides over `designator`, so an entry stays on its part through a
  re-annotation or a designator edit and never lands on the part that takes
  the old designator. `designator` is the name the part had when the entry
  was last set; an entry without `part` (written by hand) names the part by
  it. The Variant Manager writes `part` on every cell edit.
- A channel's copy of a part on a repeated sheet is a part of its own: its
  `part.sheet` ends in the channel's placement uuid, so an entry is per
  channel (#2662, `docs/MULTI_CHANNEL.md`, "Per-channel variant state"). Its
  `designator` is the channel designator (`CH2_R5`). No key is added for it.
- A rename of a variant renames its entries and the default; a removal drops
  them (and the default falls back to Base). Both are refused, like every
  settings edit, while the section is unreadable.
- Keys a newer build writes inside the section or inside an entry are kept
  and written back (#788); an entry that holds such a key is not dropped
  when this build clears what it knows of it.
- Each list and the whole key are omitted when empty, so a project that
  never set one re-saves byte-identical.
- Why no new token: the key is additive. A build that predates it keeps it
  in the unknown-key bag and writes it back unchanged
  (`project::variant_settings_tests`).
- A section this build cannot read opens the project, is not applied, is
  written back verbatim and refuses every variant settings edit.
- `not_fitted_style` (#3393; Caner, 2026-12-01): how the project's sheets,
  board and printouts draw a part not fitted in the active variant, chosen
  in Variant Manager ▸ Settings.... One of `hidden`, `greyed`, `cross`,
  `grey_cross`, `outline`, `marked`, `delta` (`NotFittedStyle`). Absent is
  `grey_cross`, the default, and choosing the default removes the key, so a
  project that never left it re-saves byte-identical.
  ```json
  "variant_settings": { "not_fitted_style": "outline" }
  ```
  A value this build does not know (a style a newer build added, or any
  other JSON) does not make the section unreadable: it is kept as it is
  (`StoredNotFittedStyle::Newer`), written back on save, and the parts draw
  as Grey + cross; choosing a style here replaces it. The style alone does
  not raise the token: a project whose only variant setting is the style
  stays `snxprj/1` (a build that predates `variant_settings` keeps the whole
  section in its unknown-key bag, one that predates the style keeps the key
  in the section's bag; `project::not_fitted_style_tests`). With a default
  variant or a part entry beside it the file is `snxprj/1.1`, as before.

## Library symbol bodies (`lib_symbols`, #2212)

Decided by Caner on 2026-11-27: a project-level table holds one versioned body
per library symbol, every sheet points to it, and one Update changes every
placement. `ProjectData.lib_symbols` (`ProjectLibSymbols`) is that table:

```json
"lib_symbols": {
  "bodies": { "<library uuid>:<symbol uuid>#1a2b3c4d": { "id": "…", "pins": [] } },
  "current": { "<library uuid>:<symbol uuid>": "<library uuid>:<symbol uuid>#1a2b3c4d" }
}
```

- `bodies`: every version a sheet of the project draws with, keyed by its
  body ref (`docs/architecture/library-symbol-versions.md`, the one hash). A
  stored key is the identity sheets point at and is never re-keyed. A body is
  never removed: an older version stays for the placements still on it, and
  for undo.
- `current`: the version new placements and Update use, per library symbol.
  Absent for a library symbol that holds several versions no Update has
  brought together yet (migration). A save hoists one sheet, so a second
  version a later save hoists drops the current an earlier save set
  (#3301; Caner, 2026-11-29).
- The key is written only while a body is held, and the file is then
  `snxprj/1.3`; a project without one stays as it was, byte for byte. A
  value this build cannot read is kept as written, the file stays `1.3`, and
  nothing is added to it; its 1.6 sheets stay read-only. While a held body
  has a shape with an explicit No fill (#2511) the file is `snxprj/1.4`
  instead: a body graphic keeps no unknown keys, so a build that reads up
  to 1.3 would drop the No fill on save (Caner, 2026-11-29). A held body
  with a pin carrying `inside_mark` (a second inside-edge mark, #3229) makes
  the file `snxprj/1.5`, for the same reason: a library pin keeps no unknown
  keys. For the same
  reason a project file from a newer minor gives its 1.6 sheets no bodies:
  they stay read-only, since what this build read of a body may be short of
  the file (#3301).

**Sheets.** A sheet saved as part of its project (`format::BodyStorage::Project`)
writes `snxsch/1.6`: no body under `[extras.sheet.lib_symbols]` (the
empty table stays where `[extras.sheet]` is written at all), every symbol's
`body_ref`, and the manifest key `body_table`, the `.snxprj` relative to the
sheet's folder (`"Proj.snxprj"`, `"../Proj.snxprj"`). The writer is a pure
function of the sheet and that input, and refuses when the table lacks a body
the sheet holds. A sheet outside the project's folder, a standalone sheet and
a Save As embed their bodies (1.1-1.5); a sheet with no body keeps its
token, and a sheet with a part drawn as a missing body embeds, so a 1.6 sheet
never names a body its table did not hold. The reader follows `body_table`
only through `..` steps to a `*.snxprj` file name. When that file is gone or
does not hold every body the sheet names (Rename Project and Save Project As
give the project file a new name and leave closed sheets naming the old one),
the reader tries the other `*.snxprj` files in that folder, at most eight, in
name order: a body ref names one body, so any table holding every ref gives
the same bodies. A table that lacks one changes nothing: the sheet stays
read-only, its parts drawn as missing bodies, no part is moved to another
version, and ERC reports them (part without library body). When the sheet
opens inside an open project that owns it, or ERC navigates to it, that
project's table in memory gives the bodies instead, and ERC navigation says
in Messages when it does not hold them.

**Order of writes.** Migration and Update change the table in memory only. A
save of a project sheet first puts the sheet's bodies into the table and
writes refs only when every one of them is in the project file on disk (read
from it, or written by a project save that succeeded). Otherwise the sheet
embeds them and the project is marked unsaved, so the same Ctrl+S (which
saves the active project when it is unsaved) writes the table, and the next
save of the sheet leaves its bodies out. Both files go through the atomic
writer; a sheet file never names a body its project file lacks.

**Migration.** A 1.1-1.5 sheet's bodies join the table when the sheet is
saved: deduplicated by body ref, all or nothing per sheet. Two different
bodies under one ref are refused, naming both sheets (or the sheet and the
table), and the sheet keeps embedding its own. Nothing is written on open and
nothing is marked unsaved by opening.

**Update from library.** One off-thread library read; the worker also reads
the project's closed sheets (pages, root and the children of its open sheets,
down `child_sheets`, each file once). Every sheet of the project that draws
the library symbol with another body takes the new one, open sheets through
their engines and closed ones loaded into tabless engines and left unsaved
(`app/sheet_write.rs`, as Back Annotate), as one `LibraryUpdate` undo group.
A part on another sheet that shares a row with a part of the sheet the Update
ran on gets that row's version stamp. A read-only or unreadable closed sheet
is left as it was, with a Messages line. Before any closed sheet is loaded
from the worker's copy, its file is stated again off the UI thread
(`sheet_write::disk_changed`); one that changed since the read refuses the
whole Update with a Messages line, and nothing is changed. The new body
becomes `current` and the project is marked unsaved. "Only this one" stays
on its part and leaves `current` alone; its body joins the table when the
sheet is saved.

**Decided (DECISIONS 2026-11-27).** The table lives in the `.snxprj` under
`lib_symbols`, not in a file of its own. A migration that finds two versions
of one library symbol keeps both and sets no `current` (the library symbol
is mixed); the next Update brings every placement to one. A sheet opened
without its project, or with a project file that lacks a body it names, is
read-only with its parts drawn as missing bodies, and Save As out of the
project embeds the bodies.

**Open questions (implementation defaults, pending the maintainer).** Each
of these is how the code behaves now, not a decision:

- Migration is lazy: a closed 1.1-1.5 sheet's bodies reach the table only
  when that sheet is saved, so a collision names the saving sheet and the
  table, not two sheets. Hoisting every sheet on project open is the
  alternative.
- A save writes the sheet with its bodies embedded and the project file in
  the same Ctrl+S; only a later save leaves the bodies out. Writing the
  project file first and the refs-only sheet after it in one save is the
  alternative.
- No version is pruned.
- Undo of an Update puts the placements back but not `current`.
- Drift is computed per open sheet, the Library Updates modal speaks per
  sheet, the Personal-mode update at open changes the one sheet, and a new
  placement does not set `current`.

## Project fonts (`fonts`, #1178)

An optional top-level list of the font families the project carries in
`assets/fonts/` (mockup row 205), added without a new token:

```json
"fonts": [
  {
    "family": "Carrier Sans", "license": "OFL-1.1",
    "files": [
      { "path": "assets/fonts/9f2c….otf", "style": "Bold", "embedding": "installable" }
    ]
  }
]
```

- `path` is relative to the project folder and names the file by the
  SHA-256 of its bytes. Only a file directly in `assets/fonts/` with a
  `.ttf`, `.otf` or `.ttc` extension is ever read; any other stored path is
  ignored, since the project may come from someone else.
- `embedding` is the font's `OS/2.fsType` permission as read when it was
  added: `installable`, `editable` or `preview_and_print`. A `restricted`
  font is never added.
- `license` is what the person typed; absent when not set.
- Unlike the other sections, the list is not a declared `ProjectData`
  field: it stays in the unknown-key bag as JSON and is read and written
  through `ProjectData::project_fonts` and its edit methods. A value this
  build cannot read is therefore kept byte for byte and refuses every font
  edit, and keys a newer build writes inside an entry are kept. The key is
  omitted when no font is listed (`project::fonts_tests`).

## Board text font (`board_text_font`, #3379)

An optional top-level text naming the family new board text is placed in,
set from the Fonts section, added without a new token:

```json
"board_text_font": "Libertinus Mono"
```

- Any family, not only one of `fonts`; blank or absent means none. Written
  only when set, so a project that never set it re-saves byte-identical.
- Like `fonts`, it stays in the unknown-key bag and is read and written
  through `ProjectData::board_text_font` and `set_board_text_font`, so an
  older build keeps it. A value that is not a text reads as none, is kept
  byte for byte, and refuses the edit (`project::fonts_tests`).
- A board string stores its own family (`font` on the string, #4383), drawn
  from the project's `fonts`. The value is the project setting only: new
  strings still start in the built-in stroke font.

## To-Do tasks (`tasks`, #3505)

An optional top-level list, the To-Do panel's tasks in list order, written
only while the project has a task and then as `snxprj/1.7`
(`docs/FORMAT_VERSIONS.md`, "`snxprj/1.7` and older builds"):

```json
"tasks": [
  {"id": 1, "text": "Check the FB divider", "target": {
    "document": "power_in.snxsch",
    "object": "0193a4c2-5b7e-7c10-9a3d-1f2e3d4c5b6a",
    "label": "R4"}},
  {"id": 2, "text": "Annotate the mcu sheet", "done": true}
]
```

- `id` is a whole number, one above the highest in use when the task was
  added: no clock or random source is read, so the same edits write the same
  file. `done` is written only when true, `target` and its `label` only when
  set. When the highest id is `u64::MAX`, a new task takes the lowest free id
  from 1. A list that repeats an id (a merged file can) is read with every
  repeat after the first given a free id in list order, the same ids on
  every read, so an edit or a delete touches one task; the next edit writes
  those ids (#3549).
- `target.document` is the sheet or board, relative to the project folder
  with `/` separators; `target.object` is the object's uuid there, which a
  move or a rename never changes. A target whose document is open and no
  longer holds the object, or that the project no longer lists, shows as
  gone; the task stays. The document is matched against the project's sheet
  list, root sheet and board by path key under the project's volume rules
  (`./` and `a/..` resolved, case folded where the volume ignores it), not
  by raw text (#3549).
- Like `design_checklist`, the list stays in the unknown-key bag and is read
  and written through `ProjectData::project_tasks` and the task edits, so
  keys a newer build wrote on a task or its target are kept through every
  edit. A value this build cannot read is kept as written, still writes
  `snxprj/1.7`, and refuses every edit (`project::tasks_tests`).

## BOM Studio settings (`bom_overage`, `bom_build_quantity`, #3715)

BOM Studio's Build quantity and overages are saved with the project, so a
teammate opening it builds the same BOM (DECISIONS 2026-12-09; `signex-batch`
reads neither). No new token: a
project that keeps any of them is `snxprj/1.8`, as for BOM pick rules:

```json
"bom_build_quantity": 250,
"bom_overage": 350,
"bom_alternates": [
  {"line": "mpn:GRM21BR71E106KA73L", "overage": 500},
  {"line": "refs:R1,R2", "overage": 1000}
]
```

- `bom_overage` is the project's overage in hundredths of a percent (0 to
  10000; 200, 2 %, is the default) and `bom_build_quantity` the boards in
  the build (at least 1; 1 is the default). Each is written only when not
  the default. Like `board_text_font`, both stay in the unknown-key bag and
  are read and written through `ProjectData::bom_overage`,
  `bom_build_quantity` and their setters: a value this build cannot read
  reads as the default, is kept byte for byte, and refuses the edit.
- A line's own overage is the `overage` of its `bom_alternates` entry,
  written only while set, the same in every variant. A line with no library
  row and no MPN is keyed `refs:<designators>`; such an entry keeps only an
  overage, and alternates and picks under it are refused
  (`project::bom_settings_tests`).
- A development build before #3715 kept the three in `prefs.json`. No
  released build did, so they are not moved: those keys are ignored, and the
  values are set again in the project (Caner, 2026-12-09).

## Known gaps (open questions)

- **Unknown keys and the version token (#788, fixed).** `ProjectData`,
  `SheetEntry` and `LibraryEntry` each carry a `#[serde(flatten)]` bag
  (`project::UnknownJson`, raw `serde_json::Value`s, so `null` survives) that
  is written back on save. Every save stamps `"format": "snxprj/1"`. A file
  with no token predates it and loads as version 1. A file with any other
  token (a newer `snxprj/2`, or garbage) is refused with
  `ProjectError::UnsupportedFormat` (the shared policy in
  `docs/FORMAT_VERSIONS.md`) and is never rewritten: a newer version may
  change the meaning of existing keys, which the bag cannot preserve, so
  opening read-write would risk silent degradation. This matches the
  `.snxsch` / `.snxpcb` behaviour on a mismatched `format` token.
  A `.snxlib` keeps unknown keys by writing back the text it was read from
  with only the edited content changed (#1435). Class `key`s must be unique:
  a file with duplicates still opens (a warning goes to the Messages panel),
  but a save of it is refused with `DuplicateClassKey` until the file is
  edited so each key appears once. `.snxsym` and `.snxfpt` still
  carry a token but no unknown-key preservation.
- **`.snxfpt` pad table (#960).** Each footprint's `pads_tsv` block starts
  with 13 base columns (`number` .. `paste_margin`), always in that order.
  The remaining `Pad` fields (net, testpoint, locked, per-side mask/paste
  overrides, tented/paste-enabled flags, thermal relief, features, hole
  tolerances, and so on) are optional trailing columns. A column is written
  only when at least one pad in that footprint holds a non-default value for
  it, in a fixed canonical order, so a footprint of plain pads keeps the
  13-column header and re-saves byte-identically. Readers map columns by
  name: a missing column means the `Pad::default()` value, and an unknown or
  duplicated column is refused with `PadsTsvSchemaMismatch` (there is no
  unknown-column preservation for this table). The token stays `snxfpt/1`
  before the Community Preview, so a build older than #960 refuses a newer file that carries
  extended columns with `PadsTsvSchemaMismatch` rather than dropping them.
  Free-text cells (`net`, `template`, `template_library`) must be free of
  control characters and `'''`; a save with one is refused.
- **Should `.snxprj` be TOML?** Undecided. Moving it would give it the
  envelope, the version token and the unknown-key machinery for free, at the
  cost of a breaking file-format change and a migration path for existing
  projects. If it is ever done it needs its own breaking-change issue.
