# Timing diagrams in `.snxsch` (#3522)

A timing diagram is a sheet object holding WaveJSON source
([WAVEFORMS.md](../WAVEFORMS.md)). The sheet stores the source and where the
diagram sits; drawing it is the renderer's job. In memory it is a drawing,
`SchDrawing::TimingDiagram(SchTimingDiagram)`
(`signex-types/src/schematic/sch_timing.rs`), so it moves, turns, locks,
selects, copies and undoes through the same engine commands as the other
drawings.

## Stored fields

One `[[extras.sheet.timing_diagrams]]` row per diagram, in drawing order
(`format/timing_rows.rs`):

| Key | Type | Default (not written) | Meaning |
|---|---|---|---|
| `uuid` | uuid | (required) | The object's id |
| `name` | string | `""` | What ERC findings, the caption and export summaries call it; empty is unnamed, and names need not be unique. A blank name falls back to the WaveJSON `head` text, then "Timing diagram N" (N counts the sheet's diagrams in drawing order), all through `SchTimingDiagram::display_name` (Caner, 2026-12-05) |
| `position` | `{ x, y }` mm | (required) | Top-left corner of the drawn box |
| `rotation` | integer | `0` | Quarter turns clockwise on screen, 0 to 3 |
| `scale_percent` | integer | `100` | 10 to 1000; at 100 % the diagram's text em is the sheet's default text size |
| `size_mm` | `[w, h]` mm | `[0, 0]` | The drawn size at 100 % and upright: a cache, laid out again from `source` on read (below) |
| `locked` | bool | `false` | The object lock (`snxsch-object-lock.md`) |
| `source` | string | (required) | The WaveJSON, byte for byte |
| `bindings` | array of tables | empty | Lane bindings, below |

A binding is `{ lane, lane_name, net }`: the lane's index, its name when it
was bound, and the net's name. When the lane at that index now has another
name, the binding is kept and shown as stale (`LaneBinding::is_current`),
and "keep for <new name>" re-records `lane_name` at the same index; it
never moves to another lane on its own. Any key this build does not know, in
a row or a binding, is kept and written back.

The drawn box is `size_mm` scaled by `scale_percent`, its sides swapped on an
odd turn (`SchTimingDiagram::drawn_size`). A size that is not a finite
positive number counts as 0.

`size_mm` is a cache of the frame, not a source of truth (#3623, DECISIONS
2026-12-07). The frame depends on the source and the project's placed-text
size, so a stored size goes stale when that text size changes or a sheet
comes from another project or build. `signex_output::timing::timing_frame_mm`
is the one answer: the source laid out by `timing_size_mm` at the text em,
and the stored size only while the source does not read (the size of its
last good drawing, `timing_frame_or_stored`). `timing_size_mm` reads the
size from the layout (`signex_wavedrom::rendered_size`) and builds no SVG; a
register diagram, whose size comes from its drawn ink, is still drawn.
Where the frame is read:

- The app, after every update, sets each open sheet's stored sizes to that
  frame at the sheet's project text size (`app/timing/frames.rs`, before the
  drawings sync). The write goes through `Engine::refresh_timing_frames`: it
  is not an edit, so no undo step, no dirty mark, and neither the engine
  revision nor the connectivity revision moves. A save in flight, an
  agent's edit list and the lane-net cache, which all compare revisions,
  read the sheet as unchanged. The engine answers a fresh stamp instead, and
  every canvas showing the sheet takes a new snapshot under it, so the
  canvas, its cached hit index, the selection box and placement read the new
  box at once. A text size change moves every open sheet's diagrams in the
  same update; a closed sheet moves when it opens; an undo that brings an
  older size back is laid out again in the same update. Layouts are cached
  by source and text em (a source that does not read as none), so a source
  is laid out once per text size, not once per update or per diagram.
  Caches keyed on the engine revision alone (the Object List's centres, live
  ERC's lane points) take the new box at the sheet's next edit.
- The export lays the frame out at `PdfOptions::schematic_defaults`
  (`pdf/layout.rs`, `schematic_bbox`), so a closed sheet read from disk
  prints at the right frame without being opened.
- `query_timing_diagrams` answers the laid-out frame.

The file still stores the size, so a build that reads the row but cannot lay
the source out has a box, and a save writes the cache as it stands in
memory. The format is unchanged: no token, and a file round-trips byte for
byte (`format::timing_rows::tests::a_stored_size_round_trips_byte_for_byte_whatever_it_holds`).
A sheet opened and saved after a text size change writes the new size.

## Placement, turn and mirror

A diagram is always drawn above the circuit, like a text frame: it has no
Above/Behind choice, and the row has no placement key. A rotation turns it in
quarter turns about the selection centre (its centre follows, its sides
swap). A mirror of a selection holding a diagram is refused whole with
`EngineError::TimingDiagramMirrorRefused`, as its text would read backwards.
A move shifts `position` and keeps the turn.

The text is drawn in DejaVu Sans Mono from the bundled font in every theme
and on every OS, so widths match the crate's monospace metrics exactly; the
sheet's own font family is not used.

## Format token

`snxsch/1.12` while the sheet holds a diagram (`SNXSCH_FORMAT_TIMING_DIAGRAMS`,
`format/sch_token.rs`), refs-only or embedding, whatever else the sheet holds:
1.12 is 1.11 plus timing diagrams. A sheet without one keeps its token, byte
for byte, and removing the last diagram writes the lower token again. A
refs-only 1.12 sheet names its `body_table` as a 1.6 sheet does and is read
as one.

The rows are a key of `[extras.sheet]` and not a new `type` in `drawings`,
as images are (`SCHEMATIC_IMAGES.md`): a build that does not know them keeps
them as an unknown key and writes them back, where an unknown drawing type
would stop it reading the sheet. The token is still raised, so a build that
reads up to 1.10 or 1.11 opens such a sheet read-only and refuses its saves
instead of letting someone edit around an object it does not show.

## Load repair

A `rotation` outside 0 to 3 is taken modulo 4 and a `scale_percent` outside
10 to 1000 is clamped, each reported once in Messages
(`SheetLoadRepair::TimingValueRepaired`); the sheet opens marked modified.
A source over the renderer's input cap is kept as is and draws an error; it
is never cut.

## Drawing

One lowering serves the canvas, the SVG and the PDF export
(`DECISIONS.md`, 2026-12-05):

- `signex_output::timing::draw_timing` renders the WaveJSON in a
  `TimingPalette` through `timing_theme` and lowers the SVG with
  `signex_notebook::note::svg_drawing` (usvg with text shaping, a font
  database holding only the bundled DejaVu Sans Mono faces) to the rich
  notes' `NoteDrawing` paths in mm. Text becomes glyph outlines. A dashed
  stroke is cut into its dashes in the lowering, so no drawer needs a dash.
- The drawing sits on a frame filled with the paper and outlined in
  `--ink2`, with a caption band of 1.6 text ems at its foot. Only the
  canvas writes the caption, "WaveJSON · name · scale N %", the name from
  `SchTimingDiagram::display_name`.
- Units: at 100 % the text em is the sheet's default text size
  (`timing_unit_mm`). `TimingPlacement` scales the drawing about its
  top-left corner and turns it in quarter turns inside its turned box, whose
  top-left stays at `position`.
- Colours: waves and lane names in `--sch-wire` (the renderer has one
  colour for both), node and edge labels in `--ink`, ticks in `--ink3`,
  hatching in `--ink4`, cycle marks in `--line-strong`, edges in
  `--accent-text`, data fills as light greys of the ink on the paper. The
  canvas passes the live palette, so a theme switch draws again; the export
  passes the print palette of its `SchematicPalette`. The greyed variant has
  `--ink4` for every ink and keeps the fills.
- Canvas (`app/timing/`, `canvas/draw/timing.rs`): the drawing is made in a
  task, plain and greyed, and kept by a hash of the source, the palette and
  the text size. What a canvas shows, its caption and the last good
  source an export prints are kept per sheet file and diagram id, since a
  copied sheet holds the same ids. A dashed placeholder stands in until it
  lands; a source that does not draw keeps the last good drawing, greyed.
  Diagrams are on a
  layer of their own after the content and the images above the circuit,
  never in the content scene. A selected, unlocked diagram has one scale
  grip at its box's bottom right; the drop is one `UpdateSchDrawing`.
- Export (`svg/timing.rs`): after every other drawing, in the Timing
  diagrams PDF layer, unless `PdfOptions::include_timing_diagrams` is off. A
  broken diagram prints the greyed drawing of its last good source
  (`PdfOptions::timing_last_good`), or its empty frame, and is listed in
  `PdfOutput::broken_timing_diagrams` (`docs/PDF_EXPORT.md`).

The drawn box follows the drawing's own size once it has drawn. The stored
`size_mm`, which the hit test and the selection read, is at 100 % and
upright, so a scale or a turn needs no new size; placing a diagram and
setting its source store it from the drawing (the Place and Properties
commands, #3522 W5).

## Lanes and nets

Which net a lane stands for is decided in one place,
`signex_net::link_lanes` (`signex-net/src/lane_link.rs`), read by
Properties, the canvas cross-probe, ERC and `query_timing_diagrams`
(DECISIONS, 2026-12-05). It never reads the renderer: the caller passes
the lanes (index and name, spacers counted) and the net names in scope.

1. A binding for the lane's index wins, whatever net or bus member it
   names. When the lane at that index now has another name, the binding is
   kept on its net and the lane is shown stale; it never moves to another
   lane. Keep for <new name>, or picking a net again, records the new name
   at the same index, one undo step. A binding to a net not in scope (never
   there, or renamed or removed since) leaves the lane unmatched, `how`
   `none`, and `LaneLink::missing_net` names that net for ERC; the binding
   stays in the sheet and the lane's own name is not tried (#3575). That
   holds only while the scope is the whole design (`NetNames::is_complete`):
   with a project sheet left out, the binding stays `bound` and
   `LaneLink::unchecked` is set, as the net may be on that sheet.
2. Else the net of the lane's exact name.
3. Else the one net whose name matches ignoring case. The sheet's own nets
   are asked first, then the project's; two or more matches in the first
   scope that has any are a choice ("2 matches · choose"), never bound on
   their own.

An unnamed lane or a spacer has no link. The names in scope come from one
builder, `signex_net::sheet_lane_nets`, read by ERC and the app alike: every
net the sheet's netlist names (auto `N$k` names left out), every label and
power-port name, and every member of a bus label (`D[0..7]` gives `D0` to
`D7`, as the netlist names them). The project scope is the same builder
over the project's other sheets (`project_lane_nets`, together
`lane_net_scope`): the ERC run reads every project sheet, and so does the
app, an open sheet from its engine, kept per sheet by its revision so the
panel and the probe build no netlist twice, and a closed sheet from disk
(#3626). A diagram is never a netlist input: `build_netlist` ignores it
(`a_timing_diagram_adds_no_net`).

The app's closed sheets (`app/state/lane_nets.rs`, #3626; the data is
`app/core/schematic/lane_nets.rs`) are the pages
the `.snxprj` lists, the children its open sheets name and the children of
each closed sheet read, by folded key, less every sheet with an engine.
After every update the sync (`closed_nets_sync.rs`) reads, off the update
thread and one job per sheet, each closed sheet the scope of an open
diagram with a bound lane reaches and no read holds: its `sheet_lane_nets`,
its child references and the file's stamp taken just before the read. Only
a bound net is checked against the closed sheets, so a project whose open
diagrams bind no lane, or that has no closed sheet, reads nothing and the
disk poll does not run (maintainer, #3626); a lane matched by its name
alone sees the open sheets' nets only. `lane_net_names`, the one
scope Properties, the cross-probe, `query_timing_diagrams` and
`bind_timing_lane` all read, adds the nets of the closed sheets read. Each
project's walk is kept under a key of its inputs (`scope_key`: the
projects, the open sheets with their child references and revisions, the
closed reads), so an update that changes none of them, a pointer move,
walks nothing and starts nothing. A
read is dropped, and made again by the next update, when the sheet is
saved (`PortSaveMsg::Ended`), when the disk poll (every 2 s while a
read is kept) finds the file's stamp changed, when the sheet opens (its
engine counts instead), when no scope reaches it, and when a branch
switch's checkout begins. During the checkout nothing is read and the poll
does not tick; a read's or a stat's result that lands then is the app's
own task, so it is held, not refused with "Not done", and a read started
before the checkout is dropped when it lands (`TimingMsg::during_checkout`).
A file that is not there gives no nets, as in ERC, and the poll sees it
appear. The stat and the read go through the existing stamped reads, so
the change adds no IO site to the IO census
(`docs/architecture/io-census.md`): `sheet_sync::read_child` reads a sheet
with its stamp, `library::closed_sheets::changed_since_read` stats the
read ones. A sheet that does not read (or whose read panics, failing its
own job only) lands without a stamp and the poll leaves it out, since it would read as changed on every
tick; a save, a reopen, a change of scope or a checkout reads it again.

While a closed sheet is not read yet, or does not read, the scope is not
the whole design (#3575 S4): a lane bound to a net no sheet read names
stays bound in Properties, the cross-probe and `query_timing_diagrams`,
which say "Not checked: 1 project sheet is closed"
(`timing-lanes-not-checked`; the query in each lane's `not_checked`, with
`closed_project_sheets` on the answer, the count of sheets not read), and
`bind_timing_lane` binds such a net instead of refusing it. Closing a
sheet therefore never flips a binding on a partial scope; once every
closed sheet is read the scope is the design ERC reads, so a binding to a
net no sheet names is unmatched and `bind_timing_lane` refuses it, whether
its sheet is open or not (`tests_lanes_scope`, `tests_lanes_closed`).

Cross-probe (`app/timing/probe.rs`, Q-S10): the drawing keeps each lane's
band in mm (`TimingDrawing::lanes`), so the pointer is mapped back through
`TimingPlacement::from_sheet` and tested only against diagrams whose box
holds it. Hovering a lane previews its net, drawn as the net highlight is
and gone when the pointer leaves, with a line "SCK lane ↔ net SCK · 2 pins
(U2 PA5, U5 CLK)". Clicking a lane of a selected diagram highlights the net
on every sheet, and with Cross Select Mode on the board's net of the same
name. The other way, the highlighted net and the nets of the selection
light the lanes that stand for them: the canvas strokes a halo on those
bands and dims the other named lanes with the paper, over the drawing it
already has; nothing is drawn again. The marks, the lane under the pointer
and an open net list are kept by sheet file and diagram id, as the
drawings are: a copied sheet holds the same ids. Every Lanes and nets press
goes through Properties (`TimingPanelMsg::Lane`), which writes a pending
Source draft before a binding.

ERC (`signex-erc/src/timing.rs`): `timing_lane_unmatched`, "Lane {lane} of
{diagram} matches no net", for a named lane with no net or an ambiguous
one, and "Lane {lane} of {diagram} is bound to {net}, which is not a net of
this design" for a lane bound to a missing net (#3575);
`timing_lane_binding_stale`, "Lane {lane} of {diagram} was bound
as {bound name}". Both Info, in the Parts group beside the annotation
rules, at the lane band's centre; {diagram} is `display_name` with the
head text the parse read. The bands come from the renderer's layout scaled
by the stored size, so ERC needs no drawing; `ErcConfig::project_net_names`
carries the project scope.

## Properties

Place ▸ Timing Diagram (`place_timing_diagram`, menu bar and canvas
right-click, after Text Frame) puts the timing skeleton on the cursor,
anchored at its top-left corner; one click places it as one
`PlaceSchDrawing` (`app/timing/place.rs`). Properties ▸ Timing Diagram
(`panels/element_properties/timing.rs`) sets Name, Position, Rotation,
Scale, Template, Source and Locked; every row but Source is one
`UpdateSchDrawing` through `Signex::edit_timing_diagram`
(`app/timing/edit.rs`), planned as `set_timing_diagram` is
(`DocumentState::plan_timing_edit`, `app/state/commands/timing_diagrams.rs`).

Every edit stores `size_mm` from the source it ends with in the same
command (`timing_frame_mm`): `signex_output::timing::timing_size_mm` lays
the source out without lowering it and gives exactly the frame
`draw_timing` draws, so the selection box is the drawn box. A source that
does not read keeps the stored size, which is the size of its last good
drawing, the one the canvas shows greyed; a new diagram whose source does
not read takes the skeleton's size, so it still has a box to pick. The size
is computed in `update`: it is the parse and layout half of a render,
bounded by the renderer's input cap and limits, and runs once per commit,
never per keystroke. A stored size that no edit set (a text size change, a
file from another build, an undo) is laid out again outside the history,
in the update after it appears ("Stored fields", #3623).

The Source field types a draft (`app/timing/draft.rs`). The canvas draws
the draft in place of the stored source, so there is no thumbnail. One
editing session lands as one `UpdateSchDrawing`, written on Ctrl+Enter or
Esc in the field, on another row of the panel, when the diagram is no
longer the selected one (a pick, a tab switch), and before every save,
undo, redo, close, project close or switch, export and quit, through the
draft commit those paths already run (`commit_title_block_drafts_where`).
An undo first writes the draft and then takes it back, so a redo brings it
again. A Delete or a Cut of the active sheet's selection writes it first
too, so a Delete's undo brings the typed text back; the clipboard carries
no drawing, so a Cut leaves the diagram, holding the typed text. An
undocked window's Properties keeps drafts of its own: they are written by
the same moments, and when the window closes or its tab is reattached they
are owed to their sheets and written at once. A draft that does not read
is written all the same: the text is the user's. A commit the engine
refuses (a lock set meanwhile, a read-only sheet) keeps the draft, back in
the Properties it came from, and says so in Messages; a draft whose
diagram or sheet is gone is said in Messages and dropped.

The person's draft comes before another edit of its sheet: an operand edit
of a diagram (`place_timing_diagram`, `set_timing_diagram`, from the
window, the CLI or an agent), a delete by ids and an agent's save first
write the typed text as its own undo step, outside any agent step, then
apply; a `set_timing_diagram` that is then refused leaves it written. So an
agent's source is what the sheet keeps, and an undo gives back the
person's typed text; an open draft never overwrites a later edit. An
agent's `apply_edits` list writes every draft, on every sheet, after its
revision checks and before its transactions open, each as its own step,
so a list that refuses leaves the typed text written (#3577). A discard of the sheet drops its draft with its other edits.

A draft is never dropped silently (#3578, #3579). Every draft a close or a
discard drops is said in Messages, naming its sheet. An agent's close of a
sheet holding a draft, pending or refused, in any Properties, is refused
at the channel's gate and in the close itself, as for a title-block draft
(#2546). The person's close of a sheet whose draft its sheet refused (the
tab's close button, Close, Close All, Close All Others, Close to the Right,
the project tree's Close All Documents, Close Document in an undocked
window, Close Project) and a quit first try every draft again and then ask
on one card listing each refused draft and why (`app/timing/held.rs`). A
tab close offers Keep open (the default: those sheets stay open with their
drafts, the other tabs close), Discard draft (dropped, said in Messages,
then everything closes) and Cancel (nothing closes). Close Project and a
quit offer Discard draft and Cancel only; Save All cannot write a refused
draft, so it does not count one, and the quit card offers no Save. A
headless end says each refused draft in Messages and the CLI exits 1
(`docs/CLI.md`). A lock from Properties (`ToggleItemLocked`) writes the
active sheet's draft first, as its own step.

The same card asks before a branch switch starts (it closes and reopens the
projects under the repository) and before Remove from Project, whose dialog
waits; both offer Discard draft and Cancel. Remove lands the target's
pending drafts first, so its unsaved prompt sees them. Close Project asks
for the sheets its tabs hold and the sheets it lists, and asks again once
its sheet read lands, for a draft refused meanwhile. A typed or headless
`close_active_document` lands the sheet's drafts and refuses, naming the
refused one, since nobody can answer a card there. Discard draft drops only
the drafts the card listed; one typed since stays and is written by the
close. The card never replaces a card waiting on its own choice (File
Changed on Disk): the close waits and Messages says so, and once that card
is answered (any choice, or its dismiss) the close, quit, branch switch or
Remove comes back through its own entry, tries the drafts again and asks
about what is still refused; a close with nothing left held goes on. A
held-drafts card up makes a new one wait the same way. The waiting
requests queue in order, each once, and come back one at a time: the next
after the card the one before raised is answered, right after the message
that answered it. A branch switch's checkout holds the rest until it ends;
a held-drafts card another card was set over comes back once that one is
answered (Cancel, Esc or closing its window drops it); a waiting Remove
goes on only on the dialog for its own target; Close Project asked again
after its sheet read does not run its before-close Export Jobs again. The
card names a
sheet by its path in its project. A refusal is said once per message
however many commits run, and a headless end says each draft once.
iced's text editor sends no blur, so a click elsewhere that changes no
selection leaves the draft drawn and owed until one of the moments above.

## Tests

`signex-net` `lane_link_tests::*`; `signex-erc` `timing_tests::*`;
`signex-app` `app::timing::tests_cross_probe::*`,
`app::timing::tests_lanes::*`,
`panels::element_properties::timing_lanes_tests::*`;
`signex-types` `format::timing_rows::tests::*`,
`format::body_storage_tests::a_project_sheet_with_a_timing_diagram_writes_1_12_with_refs_only`,
`schematic::sch_timing_tests::*`; `signex-engine` `timing_diagram_tests::*`;
`signex-notebook` `note::tests_svg_drawing::*`, `note::dash::tests::*`;
`signex-output` `timing::tests::*`, `svg::timing_tests::*`; `signex-app`
`app::timing::tests::*`, `app::timing::tests_place::*`,
`app::timing::tests_draft::*`, `app::timing::tests_draft_close::*`,
`app::timing::tests_draft_quit::*`, `app::timing::tests_draft_answer::*`,
`app::timing::tests_draft_cancel::*`, `app::timing::tests_draft_review::*`,
`app::timing::tests_draft_nits::*`, `app::timing::tests_draft_wait::*`,
`app::timing::tests_draft_requeue::*`,
`app::agent::tests::timing_draft_close::*`, `canvas::draw::timing_tests::*`,
`canvas::timing_grip::tests::*`.

The stored frame as a cache (#3623): `signex-app` `app::timing::tests_frame::*`;
`signex-engine` `timing_frames::tests::*`; `signex-output`
`pdf::layout::tests::a_timing_frame_is_laid_out_at_the_text_size_not_the_stored_size`,
`timing::tests::the_frame_is_laid_out_and_the_stored_size_is_the_fallback`;
`signex-types`
`format::timing_rows::tests::a_stored_size_round_trips_byte_for_byte_whatever_it_holds`;
`signex-wavedrom` `rendered_size::*` (one ignored timing run).
