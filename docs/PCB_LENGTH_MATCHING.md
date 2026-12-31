# Length Matching

A board's length-matching groups (#2797, mockup row 107): named sets of
nets that should route to one target length within a tolerance, and
optionally within a skew of each other (#4365). They show
as a document tab and as a compact dock panel; one model, two pure views
(DECISIONS 2026-11-18, "Tab + compact panel pair").

## Opening it

- Length Matching... (`length_matching`) on the board in view opens the
  tab after the board's tab, or focuses it. It has no default key and no
  menu row yet (Design ▸ Length Matching... waits on the menu golden).
- The dock panel (Panels ▸ Length Matching, beside the board) has Open as
  tab in its header; the tab's toolbar has Show as panel.

The tab is a page of its board, like the Polygon Manager: it shows the
board's dirty dot, and Save and Undo act on the board.

## The groups

Each group has a name, a target and a tolerance (mm), a skew (mm, see
Skew), or both, a topology (Star, Chain, Fly-by or T) and its members,
nets by name. A net sits in at most one group: adding a net that is in
another group moves it.

A member's length is `pcb_geom::net_matched_length_mm`: its net's routed
length (every track and copper arc, the length the Track panel and the Net
Length report show) plus its via barrels (#3462). A via counts the barrel
between the outermost copper layers the net's tracks and copper arcs end on
inside its pad
(of the layers it reaches: all of them for a through via, every layer
between its named ends for a blind or micro via, `pcb_geom::via_layers`),
from copper centre to copper centre in the board's layer stack (the stored
one, or the one the Layer Stack tab shows when none is stored); a via left
on one layer adds nothing. A stack whose copper or dielectric rows have no
thickness cannot place the barrels: a member with a via then counts none,
and the design rule check says it could not check that member (see Design
rule check). The length is not yet measured pad to pad along the
topology's path. Each member reads:

| Status | When |
|---|---|
| in band | within target ± tolerance, compared in whole nanometres |
| over | longer than the band: a reroute must shorten it |
| short | shorter than the band: tuning can lengthen it |
| unrouted | the net has no routed copper |
| missing | the board has no net of that name (kept, so a renamed net does not drop out silently) |

Over and short count as out of band. A member that is one half of a
differential pair carries the pair's name.

## Skew

A group may also set a skew (#4365): how far apart its longest and
shortest routed member may be, whatever their lengths. The spread is
longest minus shortest over the members with a routed length (in band,
over or short); unrouted and missing members are left out of it and
reported on their own. A spread equal to the skew passes: the two are
compared in whole nanometres, as the band test compares.

When a group sets both, both are checked: each member against target ±
tolerance, and the spread against the skew. A group may set a skew and no
target (#4365 item 1): it is held to its skew only, every routed member
reads in band, and no member has a Δ. A group without a skew checks no
spread. A group sets a target and a tolerance together, or neither; one
with neither needs a skew.

The tab shows a skew group's spread against its skew as a pill in the
group header, "skew 0.343 / 0.25 mm", red when over and green when
within; while fewer than two members are routed it reads "skew max
0.25 mm". The Out of band filter keeps a group over its skew. A group
over its skew never reads "all in band": its status pill reads "over
skew", the toolbar counts it ("1 group over skew") beside the out-of-band
members, and the dock panel's group header shows the same pill and the
spread against the skew (#4381 review). A skew-only group draws its bars
around the middle of its routed members, half the skew each side, so a
member's bar reads outside exactly when the spread is over the skew.

The skew is a rule value of the group header's dashed rule box, after the
tolerance and before the topology, typed like target and tolerance (#4366):
Enter commits it as one undo step, an empty field clears it, and a negative
or not finite value is refused with "the skew cannot be negative", the board
file's own wording, leaving the board as it was. The header also reads the
group's current spread, "spread 0.51 mm", for a group with no skew (a
group with one shows it in the skew pill); it is a dash while fewer than
two members are routed. The command sets the same
value with the `set_length_group` operand `skew` (see Commands). The
rule box's skew and the spread readout depart from frame #107, which has
neither (DECISIONS, 2026-12-27). A skew-only group's Target and Tolerance
read empty; typing a target makes it a banded group again, and an empty
Target committed on a group with a skew drops its band. An empty Tolerance
is refused as not a number, as before.

## Design rule check

Run DRC and `check_drc` report every length group (#4365), through the
same report the tab reads (`signex_drc::length_groups`), so a length is
measured once:

- `builtin::matched_length`: one finding per member over or short of its
  band, with the numbers the tab shows: "DDR_DQ6 in length group DDR_DQ
  is over: 28.91 mm, +0.41 mm from its target 28.5 ± 0.25 mm".
- `builtin::matched_length_skew`: one finding per group whose spread is
  over its skew, naming the longest and shortest member, the spread and
  the skew: "length group DDR_DQ spreads 0.343 mm from DDR_DQ6 (28.743 mm)
  to DDR_DQ0 (28.4 mm), needs at most 0.25 mm (group skew)". A group with
  no skew of its own is held to a written `matched_length` rule's skew
  when the rule covers all its member nets (#4388); its finding then ends
  "(rule ddr_skew)" and is under that rule (`user::ddr_skew`). The tab,
  the panel and the command answers read the same pick
  (`signex_drc::length_groups::applied_skew`, #4454): such a group shows
  its spread against the rule's skew with "from rule ddr_skew" beside the
  pill. The group's Skew field stays empty; the rule is edited in the
  Rules tab, and a skew typed in the group's field takes over.
- `builtin::matched_length_unrouted`: one finding per member with no
  routed length or a net the board does not have, as the tab reports it:
  "DDR_DQ7 in length group DDR_DQ is unrouted", "length group DDR_DQ
  names GONE, which the board does not have".

Over, short and over-skew are errors by default; unrouted and missing are
warnings, like an unconnected link, so a part-routed board does not fail
the check twice for the same fact. Each is set like any built-in rule
([DRC_RULES.md](DRC_RULES.md)) and can be waived. A finding is keyed by
its group and member, so a reroute keeps its key; its waiver lapses when
the length, the target or the skew changes.

A member with a via on a stack that cannot place its barrels (for example
a copper or dielectric row with no thickness, a negative mask thickness, a
copper row that names no copper layer, or no copper row) is measured
without them, so it is not compared: it gets no length finding and is
left out of the spread a skew is checked against. The run then names it,
"DRC: DDR_DQ6 in length group DDR_DQ was not checked: the layer stack
cannot place its vias" (`drc-note-length-not-measured`,
`DrcReport::unmeasured_lengths`), and is not complete: `check_drc`
answers `incomplete`, the DRC panel counts the member among the items not
checked, so it never reads "No violations.", and the summary line names
the members not measured (#4381 review). The Length Matching panel and
tab show such a member as "not measured" in place of its band status.

## The tab

- **Toolbar.** The All | Out of band segmented control, Show as panel, and
  the status "N groups · M members" with "K out of band", "J groups
  over skew" and "L not measured", or "all in band" when none.
- **New group.** Name, Target, Tolerance and Skew, then Add Group. Add
  Group takes a name with a target and a tolerance, a skew, or all three;
  an empty field is left out. The new group is picked for editing. The
  Skew field departs from frame #107 (#4365 item 1; maintainer decision
  2026-12-28).
- **Groups.** Each group's header names it and its member count, holds
  its target, tolerance and topology in a dashed box tagged "rule" (typed
  in place: typing picks the group, Enter applies; the topology list shows
  the drawing of the topology beside it), names the rule it stands for
  (`Rule: MatchedLengths_<name>`) with an **Open in Rules** link (the
  project's Rules manager on High Speed, the rule selected when the rule
  text writes it), and a pill for the members out of band. A press on the
  header band outside its fields, list and links picks the group.
- **Members.** Under the heads Member / Length (mm) / Δ target, with the
  bar axis labelled target − 4 × tol, target and target + 4 × tol, each
  member has its drag grip, length, Δ, bar and an ok / over / short pill
  (unrouted and missing say so). An out-of-band member gets a red callout
  saying by how much to shorten or lengthen it, with **Show on board** (the
  board tab in front, the net highlighted). A row press picks the member
  and highlights its net on the board.
- **Drag.** A member dragged by its grip and let go over another group
  moves there (one undo step); let go anywhere else, nothing moves. While
  it is dragged its row is dimmed and the other groups' headers are lit as
  drop targets. The drag ends on a left release anywhere, in the tab, over
  another panel or outside the window, and when the pointer leaves the
  tab; a later click on a group then moves nothing (#3519).
- **Topology legend.** Under the groups, the four topology drawings (the
  ones a group uses lit) and how a member's length is measured.
- **Editing.** Under the picked group: Name (on Enter), Add net (a net of
  the board), Remove for a picked member, and Delete group. Delete group
  asks first ("Delete group X?"; its nets stay) and offers **Also delete
  rule MatchedLengths_X** when the project's rule text has that rule;
  Cancel has the default-focus ring, and Esc or a press on the scrim
  cancels. Each board edit is one board undo step labelled Length
  Matching; the rule's removal is the project's own edit, so undoing the
  group's delete does not bring the rule back.

## The dock panel

Open as tab, the filter (All groups, Out of band only, or one group by
name), then the same groups; a header click folds a group. The panel and
the tab share the filter; the tab, whose control has no one-group
segment, reads a one-group pick as All. The net of a
route being drawn on the board carries a "routing" pill, in the tab too.
Both views draw it, and the tab's "rule" tag, on the neutral chip
(#3245, #3519).
The footer reads "Same groups and rules as the tab. Click a row to
highlight it." The panel reads the board each time the panel context is
rebuilt, so the bars follow each committed piece of the route.

## Commands

| Command | Operands | Answer |
|---|---|---|
| `length_matching` | `document` | `{document, groups: [group]}` |
| `set_length_group` | `document`, `name`, `rename?`, `target?`, `tolerance?` (mm; either empty drops the band of a group that keeps a skew), `skew?` (mm; empty clears), `topology?` (`star`, `chain`, `fly_by`, `t`), `members?` (comma separated) | `{document, groups: [the group]}` |
| `remove_length_group` | `document`, `name` | `{document, groups: [the rest], removed}` |

A group in an answer is `{name, rule, target_mm, tolerance_mm, topology,
skew_mm, applied_skew_mm, skew_source, skew_rule, spread_mm, out_of_band,
unrouted, members: [{net, length_mm, delta_mm, status}]}`; `status` is
`in_band`, `over`, `short`, `unrouted`, `missing` or `not_measured` (a
member with a via the layer stack cannot place: its `delta_mm` is
`null`). `skew_mm` is the group's own skew, `null` for a group with no skew.
`applied_skew_mm` is the skew the check holds the group to (#4454), and
`skew_source` says where it comes from: `group` for the group's own, or
`rule` for a written rule's, with `skew_rule` its name. All three are
`null` for a group held to no skew, and `skew_rule` is `null` unless the
source is `rule`. `target_mm` and `tolerance_mm` are `null` for a
skew-only group;
`spread_mm` is the longest minus the shortest measured member, the same
spread the skew is checked against, and `null` while fewer than two members
are routed. `set_length_group` makes the group when the board has none of
that name; then `target` and `tolerance` are both needed, or a `skew`
(#4365 item 1). `target=` with nothing after it, alone or with `tolerance=`
empty, drops the band of a group that keeps a skew. An emptied band field
beside a value for the other (`target= tolerance=0.5`, `target=10
tolerance=`) or `tolerance=` empty alone is refused, naming the operand, so
no value given is dropped unseen. A group left with neither a band nor a
skew is refused ("a length-matching group needs a target and a tolerance,
or a skew"). `skew=0.25` sets
the skew, `skew=` clears it and an edit without `skew` keeps it; a skew
below zero or not a number the board can store is refused with "the skew
cannot be negative", the board file's own wording. Each edit is one undo step
on the named board. Without operands (the palette) the two edits say to
use the tab.

## File format

The groups are board options: `[[board_options.length_groups]]` in the
`.snxpcb`, with `uuid`, `name`, `target` and `tolerance` (integer nm),
`topology` (the word above) and `members` (net names). A board with a group
writes `snxpcb/1.12` ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)); a board
without one keeps its token, byte for byte. A group's `skew` (integer nm,
#4365) is written only when set, and then the board writes `snxpcb/1.24`;
a board whose groups set none keeps its token and bytes. A skew-only group
(#4365 item 1) leaves out `target` and `tolerance`; it has a skew, so its
board is a 1.24 board, and a group with a target keeps both keys, byte for
byte. A group whose name is empty, whose target is not above zero, that
has a target without a tolerance or a tolerance without a target, that has
neither and no skew, whose tolerance or skew is negative or whose topology
is unknown refuses the file. A build that reads up to 1.23 opens a 1.24
board read-only, except one with a skew-only group: that build reads a
group without `target` as an error and refuses the file, so the group is
never dropped.

## Not done yet

- The maintainer's 2026-11-18 decision makes target, tolerance and
  topology the values of a High Speed rule in the Rules manager. The rule
  language has a `matched_length` kind for the skew only (#4388,
  `matched_length_max_skew`): it holds a group that sets no skew of its
  own, and the group's own skew wins
  ([DRC_RULES.md](DRC_RULES.md#the-base-rules)). The target and the
  tolerance have no rule yet (`matched_length_tolerance` reads "Not
  checked yet"), so the group holds them and names its rule; moving them
  into the rule waits on that. "Also delete rule" removes a rule of that
  name only when the rule text already writes one.
- A rule's skew is used by the design rule check only: the tab's skew
  column and the `set_length_group` answer show the group's own skew, and
  show none for a group a rule holds.
- xSignals (a member through a series part) and From xSignals… are not
  built: a member that is an xSignal needs its own place in the board file,
  which waits on a format decision (#3462).
- A member's length is not yet measured along the topology's path to each
  load, and the routed net's bar moves as copper is committed, not under
  the cursor.
