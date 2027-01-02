# PCB design-rule check (#2222)

`signex_drc::run(&PcbBoard, &DrcRules) -> DrcReport`: a read-only check of
a board in integer nm. Nothing in it edits the board, so it does not wait on
the document-hosting decision (#661).

The check lives in its own domain crate, `crates/signex-drc` (#2307), the
DRC twin of `signex-erc`. It measures with `pcb-geom` (index, shapes,
distances, copper layers, ratsnest); `pcb-geom` does not depend on it.

## What it reports

| Kind | Meaning |
|---|---|
| `Clearance` | Copper of two different nets that share a copper layer and are closer than the rule. `measured_nm` is the gap, rounded down, always under `required_nm`. |
| `Short` | Copper of two different nets that touches or overlaps on a shared layer (`Shape::overlaps`). Reported once, never also as a clearance. |
| `Unconnected` | One violation per link `ratsnest` still draws. `measured_nm` is the link length, `required_nm` is 0, `items` are the pads at its ends. |
| `Keepout` | A track, via, pad or footprint inside a board-sketch keepout that forbids it, on a copper layer the keepout lists (#2234). One per keepout and item; `items` is the item, `keepout` the keepout's uuid, both distances 0. See "Keepouts" below. |
| `TrackWidth` | A track narrower than a written rule's minimum or wider than its maximum (#2307 step 2b). `measured_nm` is its width, `required_nm` the limit broken. |
| `ViaDiameter` | A via whose diameter is under a written rule's minimum. |
| `ViaDrill` | A via whose drill is under a written rule's minimum. |
| `MatchedLength` | A member of a length-matching group over or short of its band (#4365, `signex_drc::length_groups`, the report the Length Matching tab reads). No items; `nets` the member twice, `measured_nm` its length, `required_nm` the target, `length_group` the group and member. |
| `MatchedLengthSkew` | A length-matching group whose longest and shortest routed member are further apart than its skew (#4365). `nets` are those two, `measured_nm` the spread, `required_nm` the skew, `length_group` the group. |
| `MatchedLengthUnrouted` | A member of a length-matching group with no routed length, or a net the board does not have (#4365). A warning by default, like `Unconnected`. No items; `nets` the member twice (0 when missing), `measured_nm` 0, `required_nm` the target, `length_group` the group and member. |

Each violation also names the written rule that set its limit (`rule`,
`user::<name>`), or none when the board setup or a net class did. New kinds
are declared after the old ones, so the old rows keep their order.

Each violation carries its items (sorted), the two nets, the shared layer
mask (`copper_layers` lists them), a location and the two distances. The
report is sorted, so a run is the same on every machine.

Copper of no net (`pcb_geom::no_net_copper`, #2515: pads, tracks, arcs and
vias of net 0, drawings and strings on copper, footprint copper drawings
that touch no pad of a net) is measured against every
net's copper for `Clearance` and `Short` (net 0 on its side) and against the
board edge; two items of no net are never a pair. `Unconnected` reads the
netted copper only, so copper of no net never closes a link.

Two pads of one net-tie footprint (component type Net Tie or Net Tie (in
BOM)) are never a pair either (#1277; Caner, 2026-11-25): they are the copper
bridge the tie is, an intended short, so they may overlap or sit closer than
the clearance. A tie's pad against any other copper, a pad of another tie
included, is checked as every pad is. See `docs/NET_TIES.md`.

### Footprint copper drawings

A footprint's own drawings on a copper layer (an antenna feed, a net tie's
bridge, a copper logo or text) are copper (#2912; Caner, 2026-11-25).
`pcb_geom::footprint_drawn_copper` places each in its footprint's frame,
as the pads are placed (mirrored on the bottom side, where a flip has moved
it to the other copper layer): its stroke, a solid rectangle, polygon or
circle also its area, a text the strokes of its glyphs. It is the one
derivation the check, the pour fill, the router (with via stitching,
teardrops and gloss) and the Gerber read.

- A drawing that touches one of its own footprint's pads takes that pad's
  net, so the contact is no short; it is then netted copper, in the
  ratsnest's list and the copper index. One that touches no pad of a net is
  copper of no net, measured as above.
- A drawing that touches pads of two nets takes the net of the first of
  them in the footprint's pad order. On a net tie that is the bridge: no
  piece of a tie's own copper, pad or drawing, is ever a pair with another
  piece of it. On any other part the drawing meets the second pad, and the
  check reports the short.
- Contact with another footprint's copper, a track, a via or anything else
  of another net is checked as for any copper.
- A finding names the drawing as `ItemRef::FootprintGraphic` (the
  footprint and the drawing's place in its `graphics`); its id is
  `<footprint>/graphic/<n>` and its label `footprint drawing <id>`; the
  id is the drawing's place, so reordering a footprint's drawings changes
  it (stable ids are follow-up #3674). Selecting it selects its footprint.
  A waiver fingerprints the footprint's placement, the drawing in its frame
  and the drawing's net.
- A drawing that does not convert (a kind this build does not know, missing
  points, a value the geometry cannot hold) gives no copper and is never
  left out silently: the report lists it in `DrcReport::skipped_drawings`,
  which keeps `is_clean()` false, and the check report and Messages warn
  `DRC: copper drawing <n> of footprint <designator> (<footprint>/graphic/<n>)
  was left out of the check: <why>`. The Gerber leaves it out too and its
  export warnings name it the same way (`docs/FABRICATION_OUTPUTS.md`).
- Keepouts do not test footprint copper drawings yet, as they do not test
  board drawings on copper (see "Keepouts").

Existing boards whose footprints hold copper drawings may show new findings:
the drawings were ignored before. A Signex library footprint cannot hold a
copper drawing yet.

A gap equal to the rule passes; one nm under fails. The comparison is exact
(`Separation::is_under` compares squared nm) for every pad shape:

| Pad shape | Read as | Effect on the check |
|---|---|---|
| Rect, round pad, oval, track, via | itself | integer segment thresholds use the unrounded projection, with a rounded marker |
| Round-rect | its inset rectangle swollen by the corner radius | exact, the same way |

A positive gap below 1 nm has a reported width of 0 nm. Contact is a
separate inclusive test using the ceiling of the squared distance. This
distinction also applies to adjacent pours and solder mask openings.
When several edges have the same squared floor, an exact contact takes
precedence over a fractional gap.

Pads read their real, rotated outline from `pcb_geom::pad_shape` (#680), so
the check measures the copper as drawn. Trapezoid and custom pads are not in
the format (#2242).

## Rules

`DrcRules::for_board(board, net_classes)`:

- the board-wide minimum is `PcbSetup.clearance` (mm, in the `.snxpcb`
  setup); **0 or absent means unset and the default 0.2 mm
  (`DEFAULT_CLEARANCE_MM`) applies**. No file format changed.
- when the default is used, the report says so (`DrcRules::from_default`): the
  Messages panel shows an info line at the top of the results and the log
  summary repeats it. Rules are to be asked for at board creation (#2232).
- a net class (`NetClass.clearance`, the project's net-class table) raises the
  rule for its nets: a pair of nets needs the largest of the board value and
  the two nets' class values. The class of a net is the first matching one,
  as everywhere else. A class value of 0 is unset.
- a value that is not a finite length is an error, not a silent default.

## Rule ids and severities (#2307 step 2a)

Each violation kind is a rule with a stable id, following ERC's `builtin::` /
`user::` convention (`ViolationKind::rule_id`). Ids are stored in profiles and
projects and are never renamed.

| Kind | Rule id | Built-in severity |
|---|---|---|
| `Short` | `builtin::short` | error |
| `Clearance` | `builtin::clearance` | error |
| `Unconnected` | `builtin::unconnected` | warning |
| `Keepout` | `builtin::keepout` | error |
| `TrackWidth` | `builtin::track_width` | error |
| `ViaDiameter` | `builtin::via_diameter` | error |
| `ViaDrill` | `builtin::via_drill` | error |

The last three are only ever found through a written rule, whose own id and
severity a violation carries (see "Rule language" below); their built-in ids
exist so a later check of the board setup's minimums can use them.

Severities follow the #1085 rule layers, a later layer overriding an earlier
one (the precedence between rules of the rule language is a different thing,
see "Precedence" below):

1. the built-in defaults above (`ViolationKind::default_severity`);
2. a profile's `drc.severity` (`.snxrules`, see
   [`snxrules-format.md`](snxrules-format.md));
3. the project's `rules.drc.severity` (`.snxprj`, see
   [`snxprj-format.md`](snxprj-format.md)).

`signex_drc::resolve_severities(profile, project)` applies them. A layer maps
a rule id to `error`, `warning`, `info` or `off`; `off` leaves the rule
without a severity and a later layer can set one again. An id or a severity
word this build does not know is listed in `DrcSeverities::unrecognised`,
kept in the file and not applied; the app logs one line per entry
(`DRC rules: ignoring unrecognised entry (...)`).

The resolved table travels in `DrcRules::severities` (the built-in layer
unless the caller resolved others), so `DrcReport::severity_of(violation)`
gives each violation its severity. A severity never filters or reorders
violations: the report finds the same violations whatever the layers say, and
the Messages panel and log lines do not show severity yet.

The app picks the layers the way ERC picks its rules: a project that stores a
`rules` section uses its own `rules.drc` alone (the project checks the same on
every machine); a board with no project, or a project without a `rules`
section, uses the machine's `User Default` profile as the profile layer. Every
path that makes a project start storing rules carries a `drc` section with it,
so the DRC layer never changes by itself: a new project copies the `drc`
section of the profile it is seeded from, and "Store ERC rules in this
project" and a first ERC waiver copy the machine's `User Default` `drc`
section along with its ERC rules.

### Rule profiles

Since step 2b-2 the `drc` section travels with the profile actions, as `erc`
does (maintainer decision
https://github.com/alplabai/signex/issues/2307#issuecomment-6824136804):

- the rule-set hash a project's `rules.profile.sha256` records covers `drc`
  when it is non-empty; without one the hash is the ERC hash, unchanged
  ([`snxrules-format.md`](snxrules-format.md#what-the-hash-covers));
- so a profile whose `drc` changed is reported as drifted, and a project whose
  own `drc` left the profile's is named `<profile> (modified)` in the ERC
  report header;
- "Update from profile" adopts the profile's `drc` with its `erc` in one undo
  step and lists the DRC changes in its confirmation;
- "Save as profile" writes the project's `drc` with its `erc`.

Where the code lives: the hash is `signex_types::project::rule_set_sha256`;
the DRC half of adopt and diff (`adopt_profile_drc`,
`diff_drc_against_profile`, `DrcRuleChange`) is `signex-drc`'s `profile`
module, beside the ERC half in `signex-erc`'s `project_rules::profile`; the
app's rule-profile handlers call both and show the lines in one list. Adopt
keeps a project severity id this build cannot place (neither a built-in DRC id
nor `user::`) and foreign keys only the project holds; `user::` severities
follow the rule text, which the profile's replaces.

## Rule language (#2307 step 2b)

Rules are written as text in the rule layers: a profile's `drc.dsl`
(`.snxrules`) and the project's `rules.drc.dsl` (`.snxprj`), never a loose
file. The user reference with examples is [`DRC_RULES.md`](../DRC_RULES.md).
`crates/signex-drc-dsl` parses, validates and compiles the text into
`signex_drc::UserRule`s, in the style of `signex-erc-dsl` (chumsky 0.12,
parse, then validate and compile, byte-span diagnostics); `signex-erc-dsl` is
not touched and a shared core can come later.

```text
program  := rule*
rule     := "disabled"? "rule" NAME "on" TARGET pair? when? require "then" severity STRING?
pair     := "between" OBJECT "and" OBJECT
when     := "when" cond ("and" cond)*
cond     := SUBJECT ("==" | "matches") (STRING | WORD)
require  := "require" limit ("and" limit)*
limit    := FIELD (">=" | "<=") NUMBER UNIT        (a space before UNIT only for a known unit)
severity := "error" | "warning" | "info"
```

| Target | Fields | Pair | v1 |
|---|---|---|---|
| `clearance` | `clearance >=` | `between` two of `track`, `pad`, `via`, `hole`, `edge` | checked between copper items (track, pad, via); a pair with `hole` or `edge` is valid but not checked yet: a warning says so and the rule is not applied |
| `track` | `width >=`, `width <=` | none | checked |
| `via` | `diameter >=`, `drill >=`, `pad_gap >=` | none | checked |
| `hole` | `diameter >=`, `diameter <=`, `annular >=`, `spacing >=` | none | checked (#2435): every via and pad hole |
| `edge` | `clearance >=` | none | checked: copper against the saved outline, copper of no net (#2515), solid zones and pour fills (#4257) included |
| `silk`, `mask`, `paste`, `courtyard` | see `DRC_RULES.md`, "The base rules" | none | checked; board-wide only (no `when`) |

| Condition | Scope | Net-scope rank |
|---|---|---|
| `net == "GND"` | one net, by name | 3 |
| `class == "Power"` | the nets of a net class (first matching class) | 2 |
| `net matches "USB_*"` | a net-name glob (`*`, `?`, as net classes) | 1 |
| none of the above | every net | 0 |
| `layer == outer` / `inner` / `TopCopper` | copper layers; a narrowing condition | (adds 1) |
| `class == "HV" and other_class == "LV"` | a clearance between a net of each class, either order, both sides (#2398, a class matrix cell); clearance rules only | 2 (adds 1) |

A rule takes at most one net, class or pattern condition and one layer
condition. Words the grammar keeps open on purpose: a region scope (v2) is one
more condition subject (`region == "BGA1"`, reported today as "not supported
yet"), mask and silkscreen are more pair objects, and more targets or fields
join the tables above, all without a grammar change.

Units are `mm`, `mil`, `um` (or `µm`) and `nm`, converted to integer nm with
`pcb_geom::mm_to_nm`. A unit may follow the number directly (`0.2mm`) or after
spaces (`0.2 mm`); after a space only these unit words count, so `0.2 and`
is a missing unit, not a unit called `and`. There is no expression
arithmetic (#1984, #1989). A limit of 0 is a warning where it checks nothing
(a gap or a minimum expansion of 0 still checks, `DRC_RULES.md`); a
clearance over 10 mm is a caution and one over 100 mm is refused, since a
clearance widens the search around every copper item it covers.

### Precedence

Specificity first, strictness only between equals (maintainer, 2026-11-13).
A rule's specificity is its net-scope rank, then the number of narrowing
conditions it adds (a layer condition, an object pair): `class == "HV" and
layer == inner` is more specific than `class == "HV"`, and a layer-only rule
is above a board-wide one. A layer condition and an object pair count the
same, so a layer-only and a pair-only rule are equally specific and the
stricter decides. The most specific written rule that covers an
object applies, even when it is looser than a less specific one: a rule for
one net beats its class. Among rules of equal specificity the strictest wins
(the largest minimum, the smallest maximum); identical ones go to the first
written.

Specificity is per object. A clearance has two sides: for each side's net, on
each shared copper layer, the most specific written rule covering that net
(and the pair's object kinds) gives the side's value, else the net's implicit
value; the pair needs the stricter of its two sides and the most of its
layers. **A pair needs the stricter of its two sides; a rule for one net can
loosen that net's own class value but never the other net's**, written or
implicit, exactly as the implicit tier has always combined two nets' class
values. Since a side with no written rule falls back to at least the setup
value, a rule for one net below the setup value loosens no pair. This
per-side reading of decision 6837552967 §1 is an implementation choice
pending the maintainer's confirmation. When both sides ask the same value,
the more severe side wins (a milder written rule never downgrades the other
side's finding); at equal severity a written rule is named over the
implicit value, so the finding carries its id and severity.

A written rule that wins for a net of a net class below what that net would
otherwise need (the larger of the setup and class values) is applied and
said, never silently clamped: one Messages warning per rule and class,
`DRC rule 'base' lowers net class 'HV' clearance 0.8 → 0.15 mm` (or `lowers
the board setup clearance for net class 'HV'` when the setup value is the
larger). It is checked for each object pair a rule names.

Written rules are resolved only on the board's own copper layers (the
stackup's copper; a board listing none is read as two layers, top and
bottom). A through via or through-hole pad reaches every layer bit, so its
layers are first clipped to the board's: a `layer == inner` rule touches
nothing on a two-layer board. A clearance is resolved per shared layer, and
a track or via limit per layer the object reaches, the strictest layer's
limit holding: a rule for the inner layers never lifts a board-wide via
minimum off the outer ones.

A rule whose net, class or pattern scope covers no net checks nothing and
is said: a class that does not exist is a warning (`DRC rule 'hv': there is
no net class 'Hv'; the rule checks nothing`), while a net or pattern the
board lacks, or a class without nets on it, is an info line, since a shared
profile may name nets a board does not have.

Today's values are the lowest, implicit rules, below every written rule: the
board setup clearance (or the 0.2 mm default) and the net-class clearances.
A side with no written rule takes the larger of the setup value and its
class's value, so a pair no written rule covers needs what it always did and
a board with no rule text gives the same results, in the same order, with
the same Messages lines.

The broad phase searches around each copper item as far as the widest
clearance any pair with that net can need: its implicit value and the
widest written rule covering the net. A pair whose other side asks for more
is found from that other item.

Track width and via size are checked only against a limit a written rule
sets. The board setup's `track_min_width`, `via_min_diameter` and
`via_min_drill`, and the net classes' routing widths and via sizes, are not
enforced: doing so would report on existing boards, a separate behaviour
change for the maintainer to decide.

### Ids, severities, layers and Messages

A written rule's id is `user::<name>` (ERC's convention); its severity is the
one after `then`, and a `drc.severity` entry for that id overrides it like a
built-in rule's, a later layer winning (`resolve_severities_with`). An entry
for a `user::` id no rule has stays unrecognised. As for built-in rules the
severity is recorded on the report only: it is not shown yet and `off` does
not hide a finding.

The app compiles the same layers it takes severities from (the project's
`rules.drc` when the project stores rules, else the machine's `User Default`),
inside the `spawn_blocking` job, never in `update`. `compile_layers` reads the
profile then the project text; a project rule replaces a profile rule of the
same name. A syntax error applies no rule of that text, an invalid rule (or a
second rule of one name) is dropped alone, and every such case is one
Messages warning naming the layer, line, column and what was not applied, for
example `DRC DSL (project): line 2, column 33: rule 'vias': unknown unit 'in'
(mm, mil, um or nm); the rule is skipped`. A run with rules logs `DRC DSL:
applying N rule(s)`, a `DRC: N track width, N via diameter, N via drill`
summary when any is found, and the rule id after each logged finding of a
written rule.

Rule text that was not applied is also said where the results are read, so
a typo never passes as a clean board: a short warning line of its own
(`DRC rules: N written rule(s) not applied`, `DRC rules: the rule text was
not applied (syntax error)`, kept apart from the summary so the Messages
length cap never cuts it off), and a warning line in the DRC panel above
the results. When a written rule sets a clearance, the default-clearance
note and the summary say the board value holds only where no written rule
applies (rule text with only width or via rules leaves them as they were). All of these appear only when rule
text is present, so a run without it logs and shows what it always did.

Known limit: the panel's summary counts clearance, shorts, unconnected links
and keepouts (#2300); track width and via size findings are listed as rows
but not counted there yet.

A rule whose minimum is above its maximum for the same field (`width >=
0.3mm and width <= 0.2mm`) can never be met and is refused like any other
invalid rule (#2335), so one track never gives two findings of one rule.

## How it stays fast

Candidate pairs come from an R-tree over the checked copper itself
(`pcb_geom::PieceIndex`): one bounding-box query per piece, grown by the
largest rule, then the exact test on the pairs it returns. Before #4139 they
came from `BoardIndex`, which holds what can be picked: a via or pad with
per-layer sizes is in it by its base size only, so two vias whose inner rings
are wider than that base could be too near and not be found.
`crates/signex-drc/tests/drc_corpus.rs` times a 10,000-track board in both a
clean and a 29,502-violation run and asserts a loose bound (10 s in debug CI;
a debug run takes about 0.35 s).

The slow parts of a check run on several cores (#4138): the pour fills (one
job per copper layer), the copper measured against the pours, and the
question which copper a pour joins; the keepout check, one job, runs beside
the last two. `pcb-geom` and `signex-drc` name the jobs
and start no thread (ADR-0006); the caller passes a `Workers`. The app's is
`io_ports::cores`, for the window and `signex-cli` alike: one check uses up to
the number chosen in Preferences ▸ General (`check_cores` in `prefs.json`),
from the next job on. Automatic, the default, is the machine's cores but one;
a stage takes no more of them than it has jobs. `SIGNEX_DRC_WORKERS`, when
set, beats the preference. A headless run never reads the user's preferences,
so there it is that variable or Automatic. Checks that run together, and the board view's fill
and ratsnest job (#4139), share its helper threads. A check borrows the helpers that are free and never waits for one.
`signex-batch` and `fix_drc` pass `OneWorker`. Results are put back in job
order before findings are kept, so the report is the same with any number of
workers. `SIGNEX_DRC_WORKERS=1` runs each of the app's checks, and the board
view's job, on one core.

An edit that moves copper the board already had compares two checks: the
board after it and the board before it. The app keeps the last two complete
checks of an edit's answer (`core::checks::edit_checks`, #4139), each with
the board and the compiled rules it was made from. A check is used again only
when the path, the rules and the whole board are equal, so the board before
an edit is usually not checked twice, also after an undo. An incomplete check
and the board of a dry run are not kept, and a board's checks go when its tab
closes or its file is renamed. `SIGNEX_DRC_REUSE=0` runs every check in full.

A check whose answer is stale stops early (#4300). When an edit's check
starts on a board, each check still running for an older edit of the same
board, taken at another revision of it, is told to stop; a dry run moves no
revision, so the check before it runs on. A check asks its `Workers` whether
to stop (`Workers::stopped`) after the pour fills, after the copper pairs and
between its rule groups, and gives up with `RunError::Stopped`, never a
partial report. The stop is the job's own (`command::check_stop`, kept with
its ticket in `agent::owed_copper`), not shared state. The stopped check lands
as it would have after running to its end: its answer says the board changed
(`"drc": null`, `board_changed`), nothing is kept and nothing is said in
Messages. Run DRC, `check_drc` and `fix_drc` are not stopped: their answers
are the report of the board as their run began.

### Checking an edit

A check the app cannot take whole starts from the newest kept one
(`signex_drc::run_after`, #4139). Its report is the one a check in full
gives, up to the rounding named below. Two parts are taken from the earlier check:

- **Pour fills.** Only the pours the edit can reach fill again, a pour cut by
  one of those included (`pcb_geom::zone_fills_after_on`, #3957). Such a pour
  is cut again only near the edit (`zone_fill::nearby`): the copper there is
  worked out twice, from what cut it before and from what cuts it now, and the
  ring edges that differ are replaced in the earlier fill (`zone_fill::splice`).
  A hatched pour, a change that takes in half of what cuts the pour, a change
  at a slanted edge of the pour or the board, and edges that do not close or
  meet another ring at a changed corner leave the pour to a fill in full. Both
  ways put a fill's pieces, holes and ring starts in one order, so the fills
  are equal, not just the same shape. One limit: the polygon library can round
  a corner to the next nm when copper elsewhere in the pour changes, so a
  corner far from the edit may stay 1 to 3 nm from where a fill in full puts
  it (once in 19,200 random edits, never on the corpus boards). A gap measured
  to such a corner differs by as much, so a finding exactly at its limit could
  then come or go.

  A pour is cut by the pours filled before it, each grown by the clearance.
  They grow ring by ring, and a ring the edit left alone is not grown again:
  a board's fills carry what their rings grew to (`GrownByLayer`), and only
  the rings those fills have, so it does not build up from edit to edit.
  A rounded corner is cut into 64 points a turn, so a grown edge lies between
  the clearance and the clearance plus its chord sag, 2 nm of margin and the
  library's rounding: at most 0.13 % past a clearance of 0.1 mm or more
  (0.25 µm at 0.2 mm). Within that band the edge can sit elsewhere than when
  the pour is grown whole, so an exported pour edge can too. It never comes
  nearer than the clearance. Two tests measure this edge to edge, not with the
  polygon library: `zone_fill/clearance_tests.rs` holds the grown edge to the
  band, and `signex-engine`'s `tests/routing/pour_clearance_corpus.rs` holds
  the finished pours to their clearance. A PR runs that one on the fixed
  boards with pours laid over their zones (`fixtures::poured_boards`; as stored
  they have none); its run on every corpus board is started by hand, in release
  with `--run-ignored all`. Measured once on those boards (2026-12-25), a
  grown edge lay at most 0.124 % past the clearance. Hairs under 4 nm wide that the library leaves in a grown ring are
  closed, or a pour with no minimum thickness could touch the copper there.
  The check in full and the exports work the copper out the same way.
- **Shorts and clearance between copper.** An item is changed when its net,
  layers or shape differ, or only one of the boards has it. A finding of two
  unchanged items is kept; every pair with a changed item is measured again.
  The search from a changed item reaches as far as the rule of any net asks,
  since the other item of the pair is not searched from.

The board view works out the same pour fills and ratsnest. When it has done
so for the very board to check, the check takes them
(`signex_drc::run_known`); the worker compares the whole boards first. That is
every edit of a headless run, which fills the view before it answers. There the
view also keeps what it had before its last change (`PcbRatsnest::drawn_before`),
for the board before an edit when no check of it is kept: the first edit after
opening, or one after a move that dragged no copper. A Repour, another board
in view or closing the tab drops it. In the
window the view's job usually still runs, and the check of the board after
makes its own.

Everything else (copper against pours, solid zones, unconnected nets,
keepouts, holes, edge, silkscreen, mask, courtyards, bodies) runs in full. So
does the whole check when there is no complete earlier one, when the compiled rules differ,
when a footprint became or stopped being a net tie, or when the edit changed
more than copper (an outline, a pour, a cutout). `CheckScope` says which.

The report does not depend on where the search started: pairs are measured
in the order of the copper list, and of two equally bad places the first in
that order is reported. Of equally near edges of a pour, the one whose nearest
place is leftmost is reported, then lowest in y (`pcb_geom::FillIndex`), so
copper elsewhere in the pour does not move the marker. Along one edge the
place is the one `Shape::separation` gives, as for other copper: beside a long
edge, the end a track was drawn from.

### Bench

A bench run by hand, never in CI and with no time limit on a shared runner
(#4300), measures one board file:

```text
bash scripts/bench_drc.sh <board.snxpcb> [out-file]
```

- `full_check`: a check of the whole board on the app's check workers, the
  median and the least of `SIGNEX_DRC_BENCH_RUNS` runs (default 10).
- `edit_answer`: the time from an edit command to its answer, its check
  included, over `SIGNEX_DRC_BENCH_EDITS` edits that reach copper (default
  60): footprint moves of up to 1 mm that drag copper and vias of the board's
  nets, alternating, from the seed `SIGNEX_DRC_BENCH_SEED` (default
  `0x4300`). Each edit is undone after its answer, so every edit starts from
  the board as read. A try that drags no copper or is refused is counted in
  `skipped`, not timed.
- `at_once_1`, `at_once_2`: the checks of the boards the first two edits
  left, each started from the check of the board as read, first alone, then
  both at the same time on the same workers, timed from a common start.
  `together_ms` against `alone_ms` is how long each waits for the other.

The board's own setup rules are used, with this machine's rule layers; no
project is read. `SIGNEX_DRC_WORKERS` sets the workers. The output is a
table and one line `DRC-BENCH-JSON` with the board name, `nproc`, `workers`,
the seed, and the runs, median and least of each measure. The code is
`crates/signex-app/src/app/command/drc_bench_tests.rs`; its smoke test runs
the same path once on a small board on every `cargo test`, timing nothing.

Proposed budgets, not enforced: a check of a whole board within TBD ms
(median), and the answer to an edit within TBD ms (median), on the corpus
board TBD, release build, measured with the command above at Automatic
workers.

## In the app

`run_drc` (command catalog, group PCB, enabled with a PCB document), the
Tools > Design Rule Check menu row (greyed with no PCB), the command palette
and the Run DRC button in the Messages panel send `Message::Pcb(PcbMsg::DrcRequested)`.
The run reads the net classes and rule layers of the board's own project
(`DocumentState::board_project`: the open project whose `pcb_file` is the
board), as `check_drc` does, whichever project is active; a board in no open
project is checked with this machine's layer and no net classes (#2332).
Such a run first logs `check_drc`'s loose-board warning ("The board is in
no open project: ...") to Messages, only when its result is applied (not
for a run a newer one superseded).
The board is copied and checked in `spawn_blocking`; a result is applied only
if no newer run began. The Messages panel lists the violations (first 500)
above the log, and clicking a row selects its items with the #2191
selection. The summary and the first 20 violations are also logged, which is
what a headless run reports. A logged violation is worded by
`signex_drc::findings` (`messages_line`, `describe`), the same words as a
`check_drc` finding, with lengths divided into mm so a round value reads
round (`0.2`, #2334). A part outside its room is named by the part and the
room, a part outside the board (`builtin::part_outside_board`) by the part,
and a height or 3D body finding by its parts, in both (#3058); a length
finding by its group and members (#4365). A
report is marked stale when the board's revision moved after it.

The DRC panel's four count tiles are clearance, short, unconnected and
keepout. Any other kind found (a part outside its room, a component height,
a 3D body clearance, a size rule) is counted in an "other" tile under the
four, one tile wide, which filters the list like the others (#3058). It is
drawn only when there is such a finding, so a board without one shows the
four of mockup row 88.

## Waivers

Decision: https://github.com/alplabai/signex/pull/2455#issuecomment-6955039336
(`docs/DECISIONS.md`, 2026-11-17). Code: `crates/signex-drc/src/waiver.rs`.

- **One store, the board file.** A waiver is a `DrcWaiver` in
  `BoardOptions::drc_waivers` (`[board_options] drc_waivers` in the
  `.snxpcb`, `docs/PCB_BOARD_OPTIONS.md`). The DRC panel's Waive and
  `waive_drc_violation` write it, as one `SetBoardOptions` undo step; Run
  DRC, the DRC panel, `get_drc_results` and `check_drc` read it.
- **Identity: `waiver_key`.** A hash of the rule id (and, for a written
  rule, the kind of limit broken), the items and the keepout; not the board
  path, the nets, the layers or the place. A length finding (#4365) adds its
  group's uuid and its member's name, and is not named by its place; a
  finding of any other kind hashes what it hashed before. A finding with no
  item, no keepout and no length group is named by where it is. It is the
  key the panel rows, the waive commands and `check_drc`'s
  `evidence.waiver_key` use.
- **Fingerprint: `fingerprint(v, board)`.** A hash of the geometry of every
  item the finding names and of its keepout, taken when the finding is
  waived and compared on every run. Every length, angle and ratio is
  quantised to stored nm (`mm_as_stored_nm`), so a save and a load never
  change it, and objects are written with sorted keys. Per item kind:
  - track: layer, net, ends, width;
  - via: position, diameter, drill, per-layer diameters (`layer_sizes`, as
    DRC measures with `diameter_on`) and the resolved copper span
    (`via_layers`: a through via reaches every layer);
  - footprint pad: the footprint's placement (id, position, stored turn,
    side) and the pad in its footprint's frame: type, shape, position, size,
    turn, corner ratio, drill, layers, per-layer sizes (`size_on`) and net;
  - footprint: its placement, footprint id, and, in its own frame, its pads
    and its copper and courtyard graphics (the courtyard is what
    `footprint_body` reads); silkscreen, fabrication and other graphics are
    left out, so a silk edit keeps the waiver. Nothing that went through
    sin/cos (such as the placed body of `footprint_body`) is hashed, so
    another platform's libm never lapses a waiver;
  - free pad: as a footprint pad, on the board;
  - zone, string, arc, dimension, drawing: the stored object;
  - footprint copper drawing (#2912): its footprint's placement, the
    drawing in the footprint's frame and the net it takes;
  - keepout: its boundary, layers and what it forbids;
  - a length finding (#4365), which names no item: its measured and
    required nm, so its waiver lapses when the length, the target or the
    skew changes.

  Nets are hashed by name, so renumbering the board's nets keeps a waiver.
  An item or keepout the board no longer has hashes as a fixed
  `missing:<id>` marker.
- **Matching (`waiver_state`).** Of the waivers with the finding's key, one
  whose fingerprint matches the current geometry wins (waived). Otherwise
  the last waiver with that key has lapsed: the finding is open again. So a
  newer waiver of the same finding is never shadowed by an older stale one,
  in either order. A waiver without a fingerprint (made before this change,
  by #2451, which 26.11.0 shipped) never matches: after the update it
  lapses once and is waived again. The fingerprint is only computed for a finding some waiver
  names.
- **Waiving needs current results.** Waive and `waive_drc_violation` are
  refused when the board, its net classes or the rules the check applies
  (the project's stored rules, else this machine's profile, #4259) changed
  since the last run ("run DRC again before waiving"), so a waiver never
  fingerprints geometry
  the run did not check. A `check_drc` of the open board is such a run
  (#4093): it lands in the same last-run slot as Run DRC (`PcbDrc`, begun
  and finished with a generation, so the newer of the two is kept). A Run
  DRC waits only for a Run DRC of the same board
  (`PcbDrc::is_run_drc_running_for`); over a check in flight it begins.
  Unwaiving is allowed on stale results. A run the
  board was edited during logs no lapsed-waiver line.
- **Lapsed.** The panel shows a lapsed finding as an open row, and a run
  logs one Messages line with the number of waived findings that are back.
  `check_drc` lists the lapsed waiver under `lapsed` and the finding in
  `findings`. Waiving it again replaces the old waiver: the writer keeps
  one waiver per key.
- **Report shape.** One adapter serves ERC and DRC:
  `signex_types::check::finding_waiver_json` writes `kind` (`finding`),
  `rule_id`, `fingerprint` and `reason`, plus each check's own fields. DRC's
  `waiver_json` adds `key`; ERC's `finding_waiver` adds `objects`, `author`,
  `date` and `message`.

## Zones

`Unconnected` is the ratsnest, so it joins copper through zones the way the
ratsnest does (#2215): a pad island joined only through a same-net zone is not
reported open. A polygon pour joins through its computed fill (#2216), so a
pad in a pour's hole or inside its clearance from another net is reported
open.

**Pour clearance is checked (#3616).** Each pour's fill (its pieces after
the island rules, on its layer, thermal spokes included) is copper of the
pour's net, and a `Clearance` or `Short` party named by the pour
(`ItemRef::Zone`, kind Polygons). It is checked against:

- every item of another net on its layer: tracks, arcs, pads and free pads
  at their size on that layer, vias (a bare barrel where Remove Unused Pad
  Shapes took the ring off, #3499), and the copper of no net (drawings and
  strings on copper); a pour of no net against every item;
- the fill of every other pour of another net on a shared layer.

The gap asked is the one the fill keeps, not the board's copper rules:
the pour's own clearance, else the setup's pour clearance, else its
clearance (`Zone::pour_clearance_mm`). Between two pours it is the
clearance of the pour that fills second (the lower in
`pcb_geom::pour_fill_order`), the one that keeps clear of the other; a pour
of no net filling second keeps clear of every pour. Written rules and net
classes do not change it. Copper of the pour's own net (its pads, and the
spokes that join them) is never a pair.

A fill touching other copper, or holding it wholly inside, is a `Short`;
one closer than the gap is a `Clearance`. The fills are indexed by their
ring edges (`pcb_geom::FillIndex`, an R-tree), so each item looks only at
the edges near it, and a point-in-fill test answers copper wholly inside.

`run` and `run_with_bodies` fill the pours of the board as it is
(`pcb_geom::zone_fills`), once per run: the same fills give `Unconnected`
its ratsnest (`ratsnest_with_fills`). A fill made here is never stored
(the board keeps only a pour's outline and settings), so the check never
meets a stale fill of its own: every run measures the fill the board gives
now, the one the canvas, Gerber and the other outputs draw. A correctly
filled board is clean by construction, and a finding there is a fill
fault.

The one stored fill is the source file's (#4540): a pour that holds it
(`Zone::has_source_fill`) takes that copper as it is, and every copper
check reads it as any fill. Nothing cut it to this board's rules, so the
check also holds it to the two rules a fill made here keeps by how it is
cut (#4575, `stored_fills`): inside a keepout that forbids pours or copper
it is a `Keepout` finding (see "Keepouts"), and over an unplated hole (a
pad's drill, `PadType::NpThru`, any net, or an unplated mounting hole of
the board sketch), or nearer to one than the pour's clearance, it is a
`Clearance` finding: the pour and the pad (a mounting hole names only the
pour), measured 0 where the copper meets the hole, required the pour's
clearance. A pour filled here is not tested for either: its fill is cut to
them. The unit tests hand the
crate-internal `pours::pour_violations` fills made by hand to show what such
a fault reports.

A pour's clearance is always a positive length (`Zone::pour_clearance_mm`
skips a negative, 0 or NaN value and takes the next in its chain).

A pour whose fill could not be computed has no copper, so the check
measures nothing for it, and the run says so (#4013). `zone_fills` gives it
no fill and a reason (`pcb_geom::Unfilled`, shown in Properties); the
reasons that are failures (`Unfilled::is_failure`) are:

| Reason | When |
|---|---|
| `Outline` | the outline has fewer than three corners the geometry can hold |
| `Clearance` | the clearance is beyond what the geometry holds (over 1 km) |
| `Hatch` | a hatched pour's hatch is finer than the fill draws (more than 2000 lines across) or its width or gap is not a length the geometry holds |

Each failed pour is listed in `DrcReport::failed_fills` (`pcb_geom::FailedFill`:
the pour and the reason), which keeps `is_clean()` false. The check report
(Validate, `check_drc`, `signex-batch`) carries one incomplete note per
pour, `DRC: pour <id> was not checked, its fill could not be computed:
<reason>`, Messages says the same line, and the DRC panel, the summary line
and the status bar count it among the items not checked. Two reasons are no
failure and leave the run as it was: `UntilRepour` (the user unfilled the
pour) and `NoCopperLayer` (the pour is on no copper layer and holds no
copper); a shelved pour is not filled at all. A pour whose fill computed
but holds no copper (it lies outside the board outline, or other copper
takes all of it) is no failure either. The fabrication outputs refuse a
board with a failed fill (`docs/FABRICATION_OUTPUTS.md`, "Refusals").

A pad whose shape cannot be built (`pcb_pad_shape::pad_shape_fault`, a
custom pad with no outline, say; only a board made in memory holds one) has
no copper either, so the checks measure nothing for it. The board index
refuses it as an item that did not convert; since #4288 the run names it by
its fault instead, once: it is listed in `DrcReport::unbuildable_pads` and
left out of `DrcReport::skipped`, and `is_clean()` stays false. The check
report carries one incomplete note per pad, `DRC: pad <number> of
<designator> (<fault>) was not checked, its shape cannot be built` (a free
pad by its id), Messages says the same line, and the panel, summary line
and status bar count it once among the items not checked.

A pocket whose depth the stack cannot place (`ZoneFills::unresolved_pockets`,
#3206) is no failed fill either, and leaves the run as it was. The fill
computes under a fail-safe rule: the pocket takes the copper of every
layer, so a pour holds less copper than it might and never copper where the
pocket cuts, and less copper can make no short. The check measures that
copper as the outputs write it. Only the canvas's Messages say such a
pocket today, once per board.

**Solid zones are checked (#4155).** A solid zone (Fill, Solid Region,
teardrop, or any other copper zone that is neither a pour nor a rule area)
is copper of its net, written whole to the Gerbers, and a `Clearance` or
`Short` party named by the zone (`ItemRef::Zone`): kind Fills or Regions as
the selection filter names it, kind Other for a teardrop and any other zone
the selection index does not hold, as the board extent names them. Picking
such a finding selects its other party only. Its area is its outline less
its usable holes (`pcb_geom::zone_area`), on its layer, under the non-zero
rule (`pcb_geom::normalised`): the outline taken alone, so a self-crossing
outline holds all it encloses whatever the winding of each lobe, less each
hole taken alone, the area the Gerbers write. These readers of a solid
zone's outline read the same area through `pcb_geom::drawn_or_normalised`
(#4266), which keeps a plain outline as drawn: the ratsnest (so a zone with
no area joins nothing), the net graph of loop removal and unused pad-ring
removal (`net_graph.rs`), the copper obstacles of gloss, teardrops and
via stitching (`copper_obstacles`), the stitch tool's zone area, the
selection index's inside test, the obstacle a pour grows round a solid zone
of another net (so the pour keeps its clearance from both lobes of a
figure-eight), and the board PDF's solid-zone fill (`signex-output`
`fill_area`). The schematic and PCB canvas still draw the outline as given.
A zone whose area holds no
copper (corners on one line) converts, so it is no finding and is not
listed as not checked; the Gerbers write no region for it. A solid zone whose
outline or a usable hole does not convert is an item not checked, listed
once whether or not the board index refused it too; one of fewer than
three corners has no area and is left out. It is checked against:

- every item of another net on its layer, as tracks and pads are paired:
  tracks, arcs, pads and free pads at their size on that layer (a
  through-hole pad on every layer), vias, and the copper of no net, at the
  clearance the copper rules ask between the two nets (net classes and
  written rules included, `DrcRules::required_between_sides`);
- every other solid zone of another net on a shared layer, at that same
  clearance;
- the fill of every pour on a shared layer that keeps clear of it, at the
  pour's clearance, the gap the fill keeps (a pour clears a solid zone of
  another net, and a pour of no net clears every solid zone).

Copper of the zone's own net is never a pair. A solid zone of no net is
paired as other copper of no net is: against every net's copper, never
against copper of no net. The copper is looked up in a
`pcb_geom::FillIndex` of the solid zones alone; the solid zones and the
pour fills on their layers go into a second one for the zone pairs, built
only when there are two solid zones or a fill. On a board without a solid
zone the check builds no index (`crates/signex-drc/src/solid_zones.rs`).

**Zones are held to the edge clearance (#4257).** Where a rule sets one
(`on edge`), the area of each solid zone and the fill of each pour, the same
the checks above read, are measured against the sides of the saved outline
through the `pcb_geom::FillIndex` the pour check built for the fills and one
of the solid zones alone (`crates/signex-drc/src/edge.rs`): one
finding per zone, at its closest point, at the limit of the zone's net and
layer. Copper across the outline is at 0 mm. The check fills each pour kept
the edge clearance of its net and layer (#4299,
`DrcRules::pour_edge_gaps`), the gap the canvas and the board outputs fill
with too, so a pour drawn up to the outline or past it is no finding; a
solid zone is drawn as it is and is. A view's fills (`Drawn`) are taken only
when they were made with the same gaps.

The islands a pour keeps that join nothing are not reported.

## Keepouts

The keepouts are the ones the board sketch baked (`PcbBoard::sketch`,
`docs/PCB_SKETCH.md`). Any net counts, net 0 included: a keepout keeps out
copper, not a net.

| Keepout forbids | Reported |
|---|---|
| `no_routing` | tracks on a listed layer |
| `no_vias` | vias reaching a listed layer |
| `no_copper` | tracks, vias and pads on a listed layer |
| `no_smd_pads` | surface (undrilled) pads on a listed layer (#4355) |
| `no_th_pads` | drilled pads on a listed layer (#4355) |
| `no_drilling` | vias and drilled pads, whatever their layers |
| `no_components` | a footprint whose body (`footprint_body`) meets the keepout, when the outer copper layer of its side is listed |
| `no_pours` (or `no_copper`) | a solid copper zone (a Fill, a Solid Region or a teardrop: neither a pour nor a rule area), any net, whose area overlaps the keepout's on a listed layer (#4356): the overlap of the two areas, holes open, below a thousandth of a square micrometre counted as none, so touching is no finding. The stored fill of a pour that holds its source file's fill (#4575) is tested in the same way, as nothing cut it. A pour filled here is not tested: it is cut by the keepout as it fills. |

Besides the sketch's, the check reads keepouts drawn on the board (a keepout
zone's own set, all copper without one) and the keepouts a placed footprint
owns, placed with it (#4355); a footprint's own keepout forbids its own pads
too, not its own body. A keepout on copper that forbids no kind, as a file
can hold it, keeps nothing out and is listed as not checked
(`KeepoutGap::KeepsNothing`, `drc-note-keepout-keeps-nothing`). One rule per kind is shared with the router and the stitching, teardrop
and gloss obstacles (`KeepoutKinds::forbids_*`).

An item meets a keepout when its copper touches the keepout polygon or lies
inside it (`Shape::overlaps_polygon`). A keepout that lists no copper layer
forbids nothing this check sees. A keepout whose outline does not convert
(a corner that is not a finite length within 1 km of the origin) is not
checked and is reported in `DrcReport::skipped_keepouts`; a footprint body
that does not convert where a `no_components` keepout needs it is in
`skipped`, once. Either keeps `is_clean()` false, and the DRC panel and
Messages say it (#2300). Each keepout is tested against every item,
with a bounding-box test first; an index lookup is a follow-up if boards with
many keepouts make it slow.

Not tested against keepouts yet: copper drawings and strings, both a
board's own (#2883) and a footprint's own (#2912). A `no_copper` keepout
does not report a footprint's copper drawing or a copper logo inside it;
a `no_components` keepout still reports the footprint by its body.

## Old mirrored stock lands

Eight stock lands were drawn mirrored before 0.0.2 (`docs/STOCK_LIBRARY.md`,
"Multi-pad lands are drawn as seen from the top (0.0.2)"). A board keeps the
pads it placed, so the run names each footprint that still has one
(`signex_drc::stale_stock_lands`, #4244): its `footprint_id` is the land's
name, or the land's name with the ` (2)`, ` (3)`, ... suffix a library copy
gets when the name is taken (`signex_library::unique_copy_name`), and its
pads are the 0.0.1 land's numbers, each once, at the same place to the
micrometre (`Point::um_key`, through `signex_types::pcb_pad_places::PadPlaces`,
the comparison Update PCB's "pads move" caption reads too, `docs/UPDATE_PCB.md`).
The places of the numbers are what make the
land mirrored, so pad size and pad rotation are not compared: a pad resized
or turned by hand is still named. The pads are compared in the footprint's
own frame, as the board stores them, so the part's rotation and side do not
matter. A land with a pad added, removed, moved or renumbered is not named,
nor is the redrawn 0.0.2 land or a copy given another name. The table of
old pad numbers and places is `signex-drc`'s `stale_stock_lands.rs`, copied
from the 0.0.1 files.

Each is listed in `DrcReport::stale_stock_lands` and is a caution
(`NoteLevel::Caution`), not a gap: `is_clean()` stays true, the check report
(Validate in the app and headless, `check_drc`) lists `DRC: footprint
<designator> has the mirrored stock land <land>, footprint version 0.0.1:
the part's pins land on the wrong pads. ...` in `warnings` without making
the run incomplete (it never sets `check_drc`'s `incomplete` by itself),
Validate counts it as a warning and passes, and Run DRC's Messages say the
same line as a warning, whole (`log_worded_warning`, past the 160-byte
cap), on a clean run too. The DRC panel shows a warning notice for each
such footprint in the same words (`drc-panel-stale-stock-land`) and no "No
violations." banner while one is there; the status bar's DRC popover shows
one line with their count that points to the DRC panel
(`board-status-drc-stale-stock-lands`) and no "No violations" line
(`DrcList` carries the footprints), and the Health Check tab's Design rules
card adds them to the violations it counts, never clean: the error icon
with any violation, the warning icon when they are the only findings. A
part from the Stock library is fixed by ticking its Update PCB row and
executing; a part without a library
reference is replaced by hand; a copy in the user's own library keeps the
mirrored pads and is redrawn there before the footprint is replaced
(`docs/STOCK_LIBRARY.md`). A routed board is rerouted after the
replacement and checked again. The three texts share one catalog entry,
`drc-note-stale-stock-land-detail`.

The fabrication outputs (`signex_output::fab::build_files`: File ▸
Fabrication Outputs, an Export Job, `signex-batch outjob`) still write
every file of such a board, and carry a `FabNote::StaleStockLand` for each
footprint, named on the board itself, not on each panel copy. The note comes
with every board output, also when only the assembly PDF, the assembly SVG
or the STEP model is asked for. An Export Job's Messages line of a note is
kept whole (`log_worded_warning`), as Run DRC's is.

## Not checked yet

Keepouts against copper drawings and strings, a board's and a footprint's
(see "Keepouts" above). Clearance between copper and holes
(the rule language parses it), region-scoped rules (v2) and the board
setup's minimum width and via sizes. The base rules of #2435 measure
approximately where `DRC_RULES.md` says so (a part's silkscreen texts, a
courtyard as a box). Each is its own follow-up.

A filled drawing (#4324), a board's or a footprint's, is measured by its
area (#4326): the silkscreen checks and the mask sliver check read the area
the Gerber fills (`docs/DRC_RULES.md`), so it is not a gap of this list.
A polygon of more than 32 corners is not cut into convex pieces (a logo
of tens of thousands of corners took seconds to cut on every check,
review of #4369). It is measured by the area its ring encloses,
`pcb_geom::normalised` (outlines with holes), which is the area the pieces
cover: it meets a shape that meets an edge of that area or lies inside it,
and its gap is that of the nearest edge (`signex_drc` `near::CutShapes`). A
bridge, spike or doubled-back edge encloses nothing and is measured by
neither. The two differ only where the cut gives up: a ring whose hole is
too thin to cut through is ear clipped as far as it goes, so its pieces
leave part of the area out, while the large path measures the whole area.
Of equally near places along an edge parallel to the other shape, the
reported place can differ from the pieces' (one of 1,419 findings on
open64 moved along such an edge, with the same gap). An outline that
encloses nothing is cut as before. Silkscreen to pad sweeps pads against
silkscreen only.

From the board sketch (#2234): `no_pours` keepouts (zones are not tested
against keepouts), board mounting holes in a `no_drilling` keepout, and
copper-to-cutout clearance: an edge rule (`on edge`) measures the saved
outline only.
