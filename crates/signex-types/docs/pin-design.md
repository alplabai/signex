# Pin design rationale

Documents why `signex-types::schematic::PinDirection` and
`PinShapeStyle` look the way they do, and how the variant set differs
from Standard's `ELECTRICAL_PINTYPE` / `GRAPHIC_PINSHAPE`.

The previous Signex versions exposed `PinElectricalType` (12 variants,
identical canonical strings to Standard's enum) and `PinShape` (9
variants, same set as Standard's). Those types were strong derivations
of Standard's `pin_type.h` headers and were removed in the issue #62
Apache-clean remediation.

## `PinDirection` — 14 variants

| Variant | Purpose | Origin |
|---|---|---|
| `Input` | Drives signal in | Generic |
| `Output` | Drives signal out | Generic |
| `Bidirectional` | Drives in/out depending on context | Generic |
| `ThreeStatable` | Can be high-Z | Generic (renamed from `TriState`) |
| `Passive` | Resistor/cap/inductor terminal | Generic |
| `PowerInput` | Power supply input | Generic (renamed from `PowerIn`) |
| `PowerOutput` | Power supply output | Generic (renamed from `PowerOut`) |
| `GroundReference` | Distinguishes ground from generic power | **Signex-original** |
| `OpenDrainLow` | Open-drain active-low output | Generic (renamed from `OpenCollector`) |
| `OpenDrainHigh` | Open-drain active-high output | Generic (renamed from `OpenEmitter`) |
| `Differential` | Differential pair member | **Signex-original** (HSD-friendly) |
| `Clock` | Clock pin (modeled as direction, not shape) | **Signex-original** |
| `DoNotConnect` | Manufacturer-marked NC | Generic (renamed from `NotConnected`) |
| `Unclassified` | Default for new pins | Generic (collapses `Free` + `Unspecified`) |

### Differences from other EDA tools

Same direction concepts apply across all major EDA tools — pin types
existed long before any one of them — but the Signex curation is:

- **14 vs 12 variants.** Three Signex-original additions
  (`GroundReference`, `Differential`, `Clock`) and one
  collapsed variant (`Unclassified` covers two prior concepts).
- **`OpenDrainLow` / `OpenDrainHigh`** uses the modern industry term
  (open drain) and the polarity is part of the variant name. Other
  EDA tools historically split this as `OpenCollector` / `OpenEmitter`,
  which conflates the technology (BJT vs MOSFET) with the polarity
  (active-low vs active-high). Signex picks the polarity-tagged
  semantics.
- **`Clock` is a direction, not a shape.** Other EDA tools express
  clock-ness via the pin shape (`ClockTriangle`, `EdgeClockHigh`,
  `ClockLow`). Signex models it at the directional level — a clock
  is a kind of input/output, not just a graphic decoration. The
  shape decoration follows from `PinShapeStyle`, but the semantic
  identity ("this pin is a clock") is in `PinDirection`.
- **`GroundReference` and `Differential`** are Signex-original
  additions. Ground is technically a kind of power input, but
  treating it distinctly enables ERC checks (e.g. "every chip has at
  least one `GroundReference` pin connected") and BOM/datasheet
  conventions (ground symbols use a different glyph). Differential
  pairs are common in modern HSD design (USB, LVDS, MIPI, PCIe);
  marking them at the pin level lets ERC verify pair integrity.

## `PinShapeStyle` — 7 variants

| Variant | Purpose | Origin |
|---|---|---|
| `Plain` | No decoration | Generic (renamed from `Line` / `NonLogic`) |
| `InvertedBubble` | Active-low marker (small circle) | Generic |
| `ClockTriangle` | Clock indicator | Generic |
| `InvertedClockBubble` | Inverted-clock indicator | Generic |
| `HysteresisInput` | Schmitt trigger input | **Signex-original** |
| `HysteresisOutput` | Schmitt trigger output | **Signex-original** |
| `Schmitt` | Generic Schmitt symbol | **Signex-original** |

### Drawing the edge marks

A placed symbol draws these decorations, from the shared lowering
(`schematic/pin_marks.rs`) that the canvas, SVG and PDF all read (#3130):

- **Bubble** (`InvertedBubble`, `InvertedClockBubble`): a hollow circle of
  radius `PIN_BUBBLE_RADIUS_MM` (0.4 mm) just outside the body, touching the
  pin's body end. The pin stub stops at the bubble.
- **Clock wedge** (`ClockTriangle`, `InvertedClockBubble`): an open stroke
  `PIN_CLOCK_HALF_WIDTH_MM` (0.6 mm) either side of the pin on the body edge,
  meeting `PIN_CLOCK_DEPTH_MM` (0.8 mm) inside the body.

`InvertedClockBubble` is the two glyphs together, as the Symbol Editor draws
a dot on the outside edge and a clock on the inside edge; there is no
combined glyph. All marks stroke at the pin's width in the pin colour.

- **Hysteresis loop** (`Schmitt`, `HysteresisInput`, `HysteresisOutput`, one
  glyph for all three, #3229): two open strokes inside the body, each a
  low-to-high step `PIN_HYSTERESIS_HALF_HEIGHT_MM` (0.4 mm) either side of the
  pin, offset along the pin so together they bound a loop.

### Combined pin marks

The flat style holds the bubble and one inside-edge mark (the clock or the
loop). Everything else a symbol's pin can show, #3229, rides on the pin's
second inside-edge mark, `Pin::inside_mark: Option<PinInsideMark>`:

- `Schmitt`: the loop, when the style already holds a clock or a bubble
  (clock + Schmitt, Schmitt + dot). A Schmitt trigger alone stays
  `PinShapeStyle::Schmitt`.
- `Analog`, `Digital`, `ShiftRight`, `ShiftLeft`, `Pi`, `Sigma`,
  `OpenCollector`, `OpenEmitter`, `HiZ`: the glyph kinds of the inside edge,
  beside any outside style (none, bubble, clock, both).

The conversion from a symbol file (`to_lib_symbol.rs`, `pin_marks_from`)
reads both edge slots: the bubble is the outside dot or chevron; the clock
and the Schmitt trigger count from either slot; an inside-edge glyph kind
becomes the mark. A glyph takes the inside slot, so it never meets a second
mark that needs the mark's place. A dot or chevron in the inside slot and a
glyph in the outside slot have no placed mark and are not carried.

**Why a key and not new `PinShapeStyle` values.** A `PinShapeStyle` word an
older build does not know fails the parse of the whole body, so the sheet
would be refused, not opened read-only. A new key is skipped by that build,
which draws the pin from `shape_style` (the bubble and the clock or loop it
always held). The key is written only when set, and the file's format token
says it: `snxsch/1.9` for an embedded body, `snxprj/1.5` for a project's body
table, both minor bumps that older builds open read-only
(`docs/FORMAT_VERSIONS.md`). A file with no such pin keeps its token and its
bytes.

**Drawing.** `pin_marks` lowers the style and the mark to one list. Inside
marks stack along the pin from the body edge, nearest first: the clock wedge
(0 to 0.8 mm), then the loop or the glyph, each in a slot 1.0 mm (after the
wedge) or 1.4 mm (after a loop) from the one before, so two inside marks do
not overlap. A glyph is a few open strokes in a square of half-side
`PIN_GLYPH_HALF_MM` (0.4 mm), centred 0.8 mm into its slot and upright in
library space, so it reads the same on every pin side. The strokes are Signex's
own: a sine wave (`Analog`), a square wave (`Digital`), an arrow
(`ShiftRight`, `ShiftLeft`), a bar on two legs (`Pi`), a sigma stroke
(`Sigma`), a diamond with a bar under it (`OpenCollector`) or over it
(`OpenEmitter`) and a downward triangle (`HiZ`). The canvas, SVG, PDF, the
selection outline and the project thumbnails read the same `PinMark::Glyph`.

### Differences from other EDA tools

- **7 vs 9 variants.** Drops the per-direction "low" shape modifiers
  (`InputLow`, `OutputLow`, `ClockLow`) — those are redundant with
  `PinDirection::OpenDrainLow` / `OpenDrainHigh`. Drops
  `EdgeClockHigh` (falling-edge clock variant) as too niche; modern
  designs typically encode edge sensitivity as a netlist annotation
  rather than on the symbol pin.
- **`HysteresisInput` / `HysteresisOutput` / `Schmitt`** are
  Signex-original additions for symbols that include explicit
  hysteresis marking. Mostly visible on Schmitt-trigger inverters
  and comparators.

## Round-trip with foreign formats

When Signex Community reads a foreign file (e.g. via the
`signex-standard-import` companion tool), a translation layer maps the
foreign tool's enum to Signex's curated set. Some information loss
is acceptable in that direction — for example, `Free` and
`Unspecified` from Standard both collapse to `Unclassified` in Signex.

Going the other way (Signex → foreign format), Signex-original
variants (`GroundReference`, `Differential`, `Clock`,
`HysteresisInput/Output`, `Schmitt`) collapse to the closest foreign
equivalent — typically `power_in`, `passive`, or `unspecified`. The
Signex-native `.snxsch` format preserves all 14 variants losslessly;
foreign formats are best-effort.

## Stored tokens

The `.snxsym` pin column (and the symbol file's JSON form) store
`PinDirection::as_token`, one table for the whole workspace. The first ten
tokens are the text the library's former 10-variant enum wrote, so those
files re-save byte-identical and older builds read them:

| Token | Variant |
|---|---|
| `Input` | `Input` |
| `Output` | `Output` |
| `Bidirectional` | `Bidirectional` |
| `Power` | `PowerInput` |
| `Passive` | `Passive` |
| `OpenCollector` | `OpenDrainLow` |
| `OpenEmitter` | `OpenDrainHigh` |
| `NotConnected` | `DoNotConnect` |
| `Tristate` | `ThreeStatable` |
| `Unspecified` | `Unclassified` |
| `PowerOutput` | `PowerOutput` |
| `GroundReference` | `GroundReference` |
| `Differential` | `Differential` |
| `Clock` | `Clock` |

The last four are new in the file. A build from before they existed fails
to load a symbol file that holds one (unknown enum token); it does not
substitute a type. A new variant needs a new token and a row here.

## Adding new variants

`PinDirection` and `PinShapeStyle` are not `#[non_exhaustive]` —
match arms must cover all variants. Adding a variant is a workspace-
wide change that surfaces every consumer that needs to handle the
new case. This is intentional: pin types affect ERC, rendering,
BOM substitution, and netlist output, and all of those should be
exercised before a new variant ships.

When adding a new variant:

1. Add it here with a one-line rationale.
2. Add the variant to the enum.
3. Build the workspace; the compiler will list every match arm
   needing extension.
4. Add ERC, render, output, and serde fixtures.
5. Confirm the variant survives a round-trip through `.snxsch`.
