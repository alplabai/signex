# signex-batch: ERC and exports for CI, without a window

`signex-batch` is a command-line program that checks and exports a project
with no window and no GUI libraries (#1304). A CI job builds it, runs ERC, and
writes the BOM, the schematic PDF and the netlist. It reads the same project
files the app reads and calls the same domain code, so a file it writes matches
the one the app writes for the same project (the known differences are listed
below).

It is not `signex-cli`. `signex-cli` runs catalog commands against a project by
id, for agents and scripts ([CLI.md](CLI.md)). `signex-batch` is a fixed set of
four reports and exports for a build pipeline, and `outjob`, which runs the
schematic outputs of an Export Job.

```
cargo build --release -p signex-batch      # target/release/signex-batch
```

## Usage

```
signex-batch erc <project.snxprj> [--format text|json] [--out FILE] [--fail-on error|warning]
signex-batch bom <project.snxprj> [--format csv|html|xlsx] [--variant NAME] [--out FILE]
signex-batch pdf <project.snxprj> --out FILE [--pages PAGES] [--variant NAME]
signex-batch netlist <project.snxprj> [--format net|listing] [--out FILE]
signex-batch outjob <project.snxprj> <job.snxout> [--out DIR] [--format text|json]
signex-batch --help
```

An option may come before or after the project, and may be written
`--option=value`. A repeated option, an unknown option, a missing value or a
second project (a third file for `outjob`) is a usage error (exit 2).

Text goes to standard output unless `--out FILE` is given. `--out` writes
exactly that one file, all at once (a reader sees the old file or the new
one), and nothing else. A binary result (a PDF, or a BOM as `xlsx`) never goes
to standard output, so those need `--out`. Notes and refusals go to standard
error, one line each.

| Command | Option | Values | Default |
|---|---|---|---|
| `erc` | `--format` | `text`, `json` | `text` |
| `erc` | `--out` | a file | standard output |
| `erc` | `--fail-on` | `error`, `warning` | `error` |
| `bom` | `--format` | `csv`, `html`, `xlsx` | `csv` |
| `bom` | `--variant` | a variant name, or `Base` | the project's active variant, else `Base` |
| `bom` | `--out` | a file | standard output; required for `xlsx` |
| `pdf` | `--out` | a file | required |
| `pdf` | `--pages` | `all`, `current`, or numbers and ranges such as `1-2,4` | `all` |
| `pdf` | `--variant` | a variant name, or `Base` | the project's active variant, else `Base` |
| `netlist` | `--format` | `net`, `listing` | `net` |
| `netlist` | `--out` | a file | standard output |
| `netlist` | `--variant` | refused | none |

An unknown variant name exits 2 and names the variants the project defines.
`netlist` refuses `--variant` (exit 2) because connectivity does not change
with a variant, and the app's netlist export has none.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The operation completed successfully and the required scope is complete. |
| 1 | An engineering check failed, the result is incomplete, or an export was refused. |
| 2 | Usage, input or file-system error. |

In detail:

- **1, a check failed:** `erc` found unwaived errors, or warnings with
  `--fail-on warning`.
- **1, incomplete:** an `erc`, `bom` or `pdf` result, or an `outjob` output,
  left part of the requested scope out (see "Incomplete results"). The
  partial report, BOM, PDF or PNG pages are still written and standard error
  says what is missing. Neither `--fail-on` nor a waiver turns an incomplete
  result into exit 0: they decide which findings fail the run, not whether
  the run covered the design. In an `outjob`, a whole output does not mask an
  incomplete one, and an enabled, ticked output of a kind this Signex does not
  know is incomplete too (the others are still made).
- **1, refused:** an export was refused and nothing was written; a file
  already at `--out` is left as it was (for `pdf`: a numbered `--pages`
  selection while a sheet of the project was not read; for `outjob`: `step`
  or `assembly_pdf`, Validate stopping, an output that cannot be made).
- **2:** a usage error, a project that cannot be read, or a file that cannot
  be written (for `outjob`: a job that cannot be read or has no enabled output,
  `clear_folder`, or a target folder the run will not write to). A partial
  result that cannot be written exits 2, not 1: the write failure wins.

CI scripts can test these numbers; they are part of the contract.

An export is refused (exit 1) in the same cases the app refuses it: the
project's saved channel naming cannot be read by this version, a child sheet
file is placed more than once and its parts share a designator (netlist), or
the netlist is incomplete because a child sheet or page is missing or the
hierarchy has a cycle (netlist). The app offers "Export anyway" for an
incomplete netlist; a batch run has nobody to ask and always refuses. The PDF
prints the pages that exist, says what is missing and exits 1 as incomplete;
it is refused only when no sheet is printed. A page that nothing prints is
refused for `--pages`.

A sheet that is there but cannot be used (not UTF-8, not parseable, over the
size cap, or a name that does not end in `.snxsch`) exits 2 instead of passing: a check of part of a project must not
read as a pass. The same exit 2 covers a missing project file, a file that is
not a `.snxprj`, and a project whose root sheet is missing. A page or a child
sheet that is merely absent does not stop the run; for `erc`, `bom`, `pdf`
and `outjob` it makes the result incomplete (below).

### Incomplete results

An `erc`, `bom` or `pdf` run, or an `outjob` output, that leaves part of the
requested scope out of its result still writes the report, the BOM or the
pages, says each gap on standard error as before, and exits 1 even when
nothing else failed (#4014). The last line of standard error says so:

    ERC: incomplete result, exit 1: the ERC did not check the whole design; the lines above say what it left out
    BOM: incomplete result, exit 1: a sheet of the project was not read
    PDF: incomplete result, exit 1: a sheet of the project was not read
    Export Job: incomplete result, exit 1: Doc: a sheet of the project was not read

The gap comes from what the run read (the sheets it did not read, the scope's
netlist), never from the text of a warning, and a direct command and an
`outjob` output of the same kind compute it the same way. A write that fails
still exits 2.

`erc` has a gap when the run leaves a check out:

- a child sheet or declared page that is not there, a declared page that
  leaves the project folder, or a child reference that escapes its folder;
- an issue the ERC run's sheet graph reports (two sheet files the project
  cannot tell apart), said in the Export Job Validate's words (`Netlist: ...`);
- user rules that did not run: an `erc.dsl` that cannot be read, is not
  UTF-8, is a link out of the project or does not compile; a stored rule set
  this build cannot read (the built-in defaults ran); a stored rule entry this
  build does not know;
- saved channel naming it cannot read (the project-wide net-name checks are
  left out);
- a sheet that draws on a frame template batch cannot find (that sheet's
  border and title-block checks are left out, see "ERC layout rules");
- a frame batch cannot be sure of: the app finds a template by the id inside
  its file, and a project file can replace a built-in of the same id, so while
  any project template file cannot be read (whatever its name) or the frame
  folder cannot be listed, every sheet that names a template may be checked
  on a frame that is not the design's. Such a sheet is still checked, and
  standard error says so: `ERC: sheet <path> uses frame template '<id>'; batch
  could not read every project template, so its border and title-block
  findings may be against the wrong frame`. The run fails closed on these.

A second template file with an id an earlier file has, both read, is said on
standard error and is no gap: the first is used, as in the app. Here `erc` is
narrower than an Export Job's Validate, which counts every ERC note as an
error (docs/DECISIONS.md, 2026-12-12, #3887); Validate is unchanged.

`bom` gaps, each named on the last line:

| Gap | When |
|---|---|
| `a sheet of the project was not read` | A child sheet or declared page is not there, a declared page leaves the project folder, or a child reference escapes its folder: its parts are not in the BOM. |
| `the netlist the BOM is built from is incomplete` | The project netlist has a hole (a missing child or page, a cycle, two sheet files the project cannot tell apart): the BOM's parts come from it, so a sheet's parts can be missing. The `Export: the project netlist is incomplete …` line says the same. |
| `parts on child sheets are missing` | The project hierarchy could not be derived. |
| `a computed cell was written empty` | A computed cell failed. `bom` writes the default columns, none computed, so this comes up only once a computed column can be asked for. |

Not gaps, so they keep their exit code: findings, waived findings, BOM
validation findings, not-fitted and DNP parts, a sheet that waits for symbol
bodies (it was read; the BOM's rows come from the placed parts, and Validate
does not count it either), and a library `bom` cannot read (its parts stay in
the BOM with their quantities; only price, lifecycle and library name are
blank, as in the app with that library closed).

`pdf` has one gap, `a sheet of the project was not read`: a child sheet or
declared page that is not there, a declared page outside the project folder,
or a child reference that escapes its folder, so its pages are not printed.
It is judged on the pages asked for (Hakan, 2026-12-18): `--pages all`
prints the pages that exist and exits 1; `--pages current` prints the root
alone, which a missing child cannot be part of, so it exits 0; a page list
or range is refused (see `pdf`). A placed image left out, a timing diagram
that did not draw and a glyph with no font are warnings, not gaps.

An `outjob` output has the gaps of its direct command: a `schematic_pdf` or
`schematic_png` output those of `pdf` (an Export Job prints every page), a
`bom` output those of `bom` (the job's BOM writes no computed column). A
netlist with a hole is refused as before, and a board output is made from the
saved board, not the sheets. An enabled, ticked output of a kind this Signex
does not know is a gap too (`<name>: kind '<kind>' is not written by this
Signex`, see "outjob"). The run exits 1 when any output has a gap, even when
the others are whole; the last line names each output and its gaps. An output the profile does not tick, a disabled output and the job's
variant are not asked for and are no gap. With Validate on, an unread sheet
is an ERC error (#3887), so the run stops at Validate as before.

## `erc`

Runs the project ERC, the run Tools ▸ Run ERC makes, over every sheet of the
project, and writes the report. The exit code decides pass or fail:
`--fail-on error` (the default) fails on an unwaived error, `--fail-on warning`
also on an unwaived warning. Findings a project waiver hides do not count.
Neither the threshold nor a waiver passes an incomplete run: it exits 1 (see
"Incomplete results").

Which rules run:

- The project's stored rules (severities and pin matrix) when it has them,
  else the built-in default rule set. The machine's preferences are never read,
  so the CLI and the app can differ when a machine's local preferences differ
  from the project's. A stored entry this build does not know is named on
  standard error, and the run exits 1 as incomplete; so does a stored rule
  set this build cannot read.
- To check with one of your own rule profiles instead, use
  `signex-cli check_erc rules=<name>` (or `rules=user_default`); see
  [CLI.md](CLI.md), "Rule profiles". `signex-batch` has no `--rules` yet: it
  would need a profile-store port (#3629) and would take the same names and
  refusals.
- The project's own rules from `erc.dsl` (or `signex.erc.dsl`) in the project
  folder, first found. A file that cannot be read or compiled is said on
  standard error and the run goes on without those rules, and exits 1 as
  incomplete (see "Incomplete results"). A rule file that is
  a link leading out of the project is not read: `ERC DSL: <path> leads out of
  the project; not read` (#3649).
- The project's waivers, per finding and per net.
- `image_file_missing` (a Warning by default): a placed image whose file is
  not there, leaves the project folder, fails the image checks or holds other
  content than was placed. The files are read from the project folder, and
  which reads are made is the code Run ERC uses.
- The layout rules (#3665), each a Warning by default: `part_overlap`,
  `text_overlap`, `object_outside_border`, `title_block_collision` and
  `unnamed_label`. Each sheet's layout is measured by the helper Run ERC
  uses, with the bundled fonts, so the findings match the app's. The border
  and title block come from the sheet's frame template, read from the
  project's `templates/frames` or the built-ins; a sheet naming any template
  id batch can't find (an open library's, a typo, a deleted file) is checked
  with no border or title block, so `object_outside_border` and
  `title_block_collision` skip it, standard error names the sheet and the
  id, and the run exits 1 as incomplete (see "Differences from the app"). The rules are in
  [ERC_RULES.md](ERC_RULES.md), "Layout rules".
- The layout policy rules (#3666), each a Warning by default:
  `net_policy_direct`, `net_policy_label`, `net_policy_power`,
  `net_policy_port`, `sheet_min_spacing` and `sheet_keepout`. They check the
  project's `rules.layout` and nothing without it. The rules are in
  [ERC_RULES.md](ERC_RULES.md), "Layout policy rules".
- `local_label_misses_global_net` (#4051, a Warning by default): a local net
  label that misses the same-name power port, power label or Port of another
  sheet. It reads the stitched project netlist, so it runs with a project
  root only. The rule is in [ERC_RULES.md](ERC_RULES.md), "Local labels and
  global names".

A child sheet reference that escapes the project folder is not followed and is
named on standard error; the run exits 1 as incomplete.

`--format text` writes one line per finding with the rule set in the header.
`--format json` writes the report below. The shape is the one Tools ▸ Reports ▸
ERC Report writes; the full schema is in [ERC_REPORT.md](ERC_REPORT.md).

### The JSON report

```json
{
  "schema_version": 1,
  "generator": "signex",
  "rule_set": {
    "profile": null,
    "sha256": "...",
    "rule_source": "built_in_defaults",
    "rule_source_note": "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
  },
  "summary": { "errors": 0, "warnings": 1, "info": 0, "total": 1, "waived": 0 },
  "groups": [
    {
      "severity": "Warning",
      "sheets": [
        {
          "sheet": "main",
          "sheet_path": "main.snxsch",
          "violations": [
            { "rule": "...", "message": "...", "x_mm": 106.68, "y_mm": 104.14 }
          ]
        }
      ]
    }
  ],
  "waivers": []
}
```

- `schema_version` and `generator`: the shape version (changes only when a
  field is removed, renamed or changes meaning) and the writer.
- `rule_set`: the profile the project was seeded from (`null` when it records
  none) and the SHA-256 of the rules actually applied, so a result can be
  reproduced. A project that stores no rules reports the built-in defaults.
  `rule_source` says which: `"project"` when the project stores its rules,
  `"built_in_defaults"` when it stores none. The command line reads no profile
  store and has no `--rules` yet (it needs the profile-store port, #3629), so
  it never reports `"user_default"` or `"named_profile"`. The tokens and the
  texts below are `signex_erc::rule_source`'s, the same ones `signex-cli` and
  the app use (#3633, #3648). `rule_source_note` is written with
  `"built_in_defaults"` only, and reads `no rule profile was named (--rules
  user_default or --rules <name>), so none was read; built-in defaults used`,
  as `signex-cli` says for a run that named no profile. A project whose stored
  rule set this build cannot read runs the built-in defaults too, and says so
  on stderr: `This project's rule set cannot be read by this version of
  Signex; it is kept unchanged, and the built-in defaults are used (no rule
  profile was named with --rules).`
- `summary`: counts of the unwaived findings by severity, their `total`, and
  `waived`, the findings the listed waivers hid.
- `groups`: severity groups in the order Error, Warning, Info (a group with no
  finding is left out), each with its sheets in first-seen order. `sheet_path`
  is relative to the project folder, so the report carries no local folder
  layout; `sheet` is the sheet's name.
- `violations`: `rule`, `message`, and the location in millimetres on the
  sheet's page (`x_mm`, `y_mm`).
- `waivers`: every stored waiver with `kind` (`per_finding` or `per_net`),
  `rule_id`, `subject`, `reason`, `author`, `date`, `status` (`active`,
  `lapsed`, `unmatched`, `incomplete`), `waived_count` and `severity`.
- `results_stale` is never present: a batch run reports its own fresh run.

## `bom`

Writes the bill of materials the app's BOM export writes with the dialog's
defaults: grouped, the six default columns (Name, Description, Designator,
Footprint, LibRef, Qty), not-fitted and DNP parts left out. `--variant` is the
dialog's variant pick. The alternates column is filled from the project's own
alternates.

Validation findings and failed computed cells are said on standard error.
Validation findings do not change the exit code; a failed computed cell is
written empty and the run exits 1, as does a BOM short of a sheet's parts
(see "Incomplete results").

## `pdf`

Writes the schematic PDF the Export PDF dialog opens on: the first sheet's
paper, the net-class styles, the project's schematic defaults, off-sheet cross
references, each sheet's frame template, the printed variant and placed images.
A sheet placed N times prints N pages. `--pages current` is the root sheet.

A page number in `--pages` is the sheet number a page prints: placements
counted in walk order, or the manual number its sheet symbol gives. While a
sheet of the project is not read (absent, a declared page outside the
folder, an escaping child reference), the numbers after it can move, so a
page list or range cannot be checked against the design. Such a run is
refused: exit 1, nothing written, a file already at `--out` left as it was,
and standard error ends with `PDF export refused: page numbers cannot be
verified because a sheet of the project was not read (<sheets>); nothing was
written. Print --pages all or --pages current, or restore the sheet`. On a
whole project a numbered selection prints as before. Selecting pages by
sheet identity rather than number is #4037, not part of #4014.

What the app takes from its own state is fixed here, so a run does not depend
on a machine: the default theme's palette, 300 DPI, no remembered page setup,
no watermark and no layer choice. A timing diagram that does not read prints
greyed, and a glyph no bundled font covers prints as an empty box; both are
said on standard error. A PDF short of a sheet is written and exits 1 (see
"Incomplete results").

A text in a project font prints in the face of the file the project lists
for it, as in the app, when the app's fonts tab would accept that file
(#4480; [PROJECT_TAB.md](PROJECT_TAB.md), "Fonts"). Three things differ
from the app:

- A run asks no installed fonts, so a project font may take any name but a
  bundled family's; the app refuses an installed family's name too.
- A listed file reached through a link that leaves the project folder is not
  read, and that is said; the app follows the link.
- A file over 32 MiB is read up to one byte past 32 MiB to learn so, and that
  read counts as one file and 32 MiB toward the 64-file and 64 MiB caps, so a
  second such file reaches the byte cap; the app knows the size unread and
  counts neither.

A listed file that is refused, missing (the fonts tab marks it so), or past
the 64-file or 64 MiB cap, is said once on standard error in the app's
Messages words, and a family the PDF could not draw from its file is warned
of as the app warns of it; neither changes the exit code. The pages of an
Export Job (`outjob`) read the fonts the same way, once per run.

## `netlist`

Writes the project netlist as the app's netlist export does. `net` (the
default) is the net file; `listing` is the human-readable list of nets with
their terminals.

## `outjob`

Runs the Export Job `<job.snxout>` the way the app's Run does with nobody to
ask (a command or an agent's run; [OUTPUT_JOBS.md](OUTPUT_JOBS.md)). The job
file must be in the project's folder. It is read through the port under the
size an Export Job reads, and never written: the run keeps no history record.

- **Plan.** The job's default profile (or, with none, every enabled output),
  its variant, and the profile's naming, folder, Validate policy and
  packaging, from `OutputJob::run_plan_listing_unknown`, the app's
  `run_plan` but for one case (below). An enabled, ticked output of a kind
  this Signex does not know is skipped and listed in the report, as the app
  does, and is a gap of the run (#4014, Hakan 2026-12-18): standard error
  says `Export Job: output '<name>' is of kind '<kind>', which this Signex
  does not write; it was left out`, the JSON report lists it in `skipped`
  and, with its kind, in `skipped_kinds` (`[{"name": ..., "kind": ...}]`,
  absent when empty), the other outputs are made, and the run exits 1. A job
  whose enabled outputs are all of such kinds makes no folder, writes
  nothing and exits 1 (the app's `run_plan` refuses it as a job with no
  enabled output; the app is unchanged). A job with no enabled output at
  all, or a profile that ticks none, stays exit 2. A disabled output or one
  the profile does not tick, of any kind, does not change the result.
- **Outputs.** `schematic_pdf`, `schematic_png`, `bom` and `netlist`, made by
  `signex_output::job` over the scope the other subcommands use, so a BOM or
  netlist is the one `bom` or `netlist` writes (a BOM's format follows its
  file's extension). A PDF or PNG is drawn with the options the app's job run
  uses, not the `pdf` subcommand's: the print palette and 96 dpi, where `pdf`
  takes the default theme's palette and 300 dpi. The job's `dpi` is the PNG's.
  As in the Export dialog, the pages draw the placed images (read from the
  project folder through the port, by the checks `pdf` uses) and print the
  port cross references of the sheet numbering. An image whose file is not
  there, leaves the project folder, fails the image checks or holds other
  content is left out, prints as an empty box and is a warning of the run, in
  the app's words, `<output>: PDF export: <file> was not embedded (<reason>);
  its image prints as an empty box.`; the files are still written (#3650).
  Both build the page options in one function,
  `signex_output::job::job_pdf_options`, so a scope with no sheet is refused
  with one message, `the project has no page to print`.
  A BOM has the options of the app job's BOM: the variant, no alternates, and
  the parts the project's board leaves out (`signex_output::bom::board_left_out`
  over the saved board).
- **Board outputs.** `gerber`, `nc_drill`, `test_points`, `ipc2581`, `odb`
  and `pick_and_place`, made by `signex_output::fab::build_files`, the writer
  the app's job calls, from the board the project's `pcb_file` names (read
  through the port, inside the project folder). The files start with the
  output's `file`, are placed like any output (groups too), and an ODB++
  output with `odb_folder` writes its tree below `<file>-odb/`. The
  designator standard is the project's, a board with a panel is written whole,
  and the Gerber settings are the output's. An output that lists parts
  (`pick_and_place`, `ipc2581`, `odb`) is refused for a variant other than the
  base one, with the app's words (`<output>: the board writer does not apply
  variants yet, so it cannot write variant <name>`). A project with no board
  refuses a board output (`<output>: the project <name> names no board`); a
  board the project declares and cannot read (missing, outside the folder,
  not a board) ends the run with exit 2 and `cannot read the board: ...`,
  also when only a BOM needs it. What the writer leaves out (zones not
  filled, parts without a designator, items skipped, ...) is a warning of the
  run, `<output>: <note>`, in en-US as the app words it: the text is the one
  `I18n::message` renders, with Fluent's bidi isolation marks (U+2068, U+2069)
  around the arguments, which the app's job report carries too, so the
  report's warnings are the same bytes on both sides. A board saved by a newer
  Signex is written from as it reads, and standard error says so (`<board>
  was saved by a newer Signex (<format>): its outputs are made from what this
  build reads, and may lack what it does not know`). `step` and `assembly_pdf`
  are not written: they need the app's 3D and print code.
- **Validate.** ERC (the project's stored rules, else the built-in defaults;
  the `erc` subcommand's run), DRC when the run makes a board output (as the
  app does) and the BOM checks of the BOM outputs, read by `validate_decision`
  as a run that cannot ask: `ask` stops. As in the app, each warning of a
  check report (a sheet the walk did not read, `ERC: sheet <path> was not
  found`, two sheet files the project cannot tell apart, a note the check
  gives) is an error of that check (#3887); the lines for unread, missing
  and indistinguishable sheets are the app's own words (#3920), except
  a DRC note that a rule lowers a clearance or asks below the fab floor,
  which is a warning; a written rule scoped to a net the board lacks, or to
  a net class with no net on this board, is only a note on standard error
  (#3919). A rule for a net class that does not exist stays an error.
  Validate's lines on standard error list at most 25 check warnings, then
  one line per check saying how many more and how many of those are errors,
  so at least 23 of the 50 lines stay for the findings (#3921). A
  sheet that waits for symbol bodies was read, so it stays a note on
  standard error and is not an error, as in the app. A stopped run prints `stopped at validate: ...` on standard error, exits 1
  and writes nothing. The DRC is the
  hermetic run of `signex_drc_dsl::hermetic`: the project's stored rules, else
  the built-in defaults (never this machine's), the project's net classes and
  the board's own waivers. A DRC rule that measures part bodies (a component
  height or a body clearance) measures the 3D models of the footprints the
  parts came from, read from the libraries the project declares (read-only,
  through the library port; a library that lives on a library server is not
  read) and built into bodies by the code the app uses
  (`signex_library::footprint_model::body_models`, #3663), so the app
  with those libraries open and the command line measure the same bodies. A
  model that cannot be read is the app's own note, on standard error and in
  the DRC report's warnings: `DRC: the 3D model of <source> could not be read
  (<why>); its stored height is used`, and that part is measured by its
  stored height. A project-local library outside the project folder is not
  read, and standard error says so. The models are read only when a body rule
  is active. With Validate off, DRC does not run and no model is read. A DRC
  that cannot start is the app's `DRC: the check could not run: ...` error.
  What the DRC run says beside its findings (a written rule that checks
  nothing, rule text not applied, the default clearance, an item it could not
  check) goes to standard error in the words of the app's Run DRC Messages
  lines, the same catalog messages rendered in en-US (#3675).
- **Package.** The files go into the job's folder (the profile's `folder`
  when it has one), or `--out DIR`, below the project folder; into a release
  folder named `<name>-rev<R>-<date>` (the first free of it, `-2`, ... `-99`)
  and a subfolder per group when the profile says so, and a zip of the run
  when it says so (beside the release folder, or inside the folder when that is
  not below the job's). The date is UTC. Every name and folder is checked, and
  the zip built, before the first file is written; a write that then fails
  (a full disk, a folder made read-only) stops the run with exit 2, and what
  was already written stays: the run deletes nothing. See "A write that stops
  part way" below.

What it refuses, with nothing written:

| Refused | Exit | Why |
|---|---|---|
| An enabled output of kind `step` or `assembly_pdf` | 1 | `output 'Model' (step) is not written by signex-batch yet: it needs the app's 3D and print code`. |
| A board output of a project with no board, or a part-listing board output for a variant other than the base one | 1 | The app's refusals, naming the output. |
| A board the project declares and cannot hand over | 2 | `cannot read the board: ...`. |
| A profile with `clear_folder` | 2 | `clear_folder needs the app's written-list`: the run deletes nothing. |
| A target folder that already holds files | 2 | It writes only into an empty or new folder, and never replaces a file or a zip. |
| A target outside the project folder, through a link or not; the project file or a sheet as `--out`; a folder of the project's own content (a dot folder, `assets`, `notebook`, `library`, `libraries`, `reuse-blocks`, below one too) | 2 | The rules of the app's Package (#3247). |
| A file name the app keeps (a dot name, a `.snx*` document) or two files on one name | 2 | The same. |
| A release name with every suffix to `-99` taken | 2 | A run never writes into an earlier run's folder. |
| A Validate that finds what the profile stops on (`ask` too), an output that cannot be made, a netlist with a hole | 1 | As in the app. |

`--format json` prints the `JobReport` the app answers `run_output_job` with
(job, folder, variant, outputs with their files, skipped, warnings, profile,
checks, zip), plus `skipped_kinds` when an output of an unknown kind was
skipped (batch fills it; the app's answer leaves it out); `text` prints the
same as lines. Notes go to standard error.
A run whose outputs are all written and one of them is incomplete exits 1,
with the report on standard output and the `Export Job: incomplete result,
exit 1: ...` line last on standard error (see "Incomplete results").

### Runs at the same time

Concurrent `outjob` runs on one checkout cannot replace each other's outputs
(#3695). A release folder is created exclusively: the run that finds its name
just taken by another takes the next one. Every file and the zip are written
create-new: the run that comes second to a name leaves the file there as it is
and exits 2 with `<file> is already there; signex-batch replaces no file`. So
parallel jobs that share a checkout need release folders, or a different
`--out` each, for all of them to succeed. Without either, jobs whose files
have different names can also end up in one folder, mixed.

### A write that stops part way

When a write fails after at least one file was written, the run exits 2 (as
any write that fails does) and the folder is left partly written. Standard
error says so: the reason (`cannot write <file>: <why>`, or the `is already
there` refusal above), the files written before it stopped, and `the folder
<folder> is left partly written`. With
`--format json`, standard output carries the `JobReport` of what was written
(`outputs` lists exactly those files, `zip` is absent as the zip is written
last) plus a `stopped` object, `{"at": "package", "reason": "..."}`: the same
words as the app's `stopped at package: ...`. The app answers a stopped run
with text only; the `stopped` object is the one addition to `JobReport` here.
`text` prints nothing on standard output. A failure before the first file is
written (a name refused, a folder that cannot be made) is the refusal above, with no
report.

## Dates and times

`${CurrentDate}` and `${CurrentTime}` in a title block, a frame or a BOM print
in UTC (`YYYY-MM-DD` and `HH:MM`), where the app prints its local clock. Set
`SOURCE_DATE_EPOCH` (seconds since 1970-01-01 UTC) to pin them, so two runs
write the same files. `${ModifiedDate}` stays empty: a batch run reads no file
times.

## Differences from the app

- **BOM library columns.** Unit price, lifecycle and the library name of a part
  are filled from the libraries the project declares in its `libraries` list,
  by the code the app fills them with (#3639). Prices are the ones the library
  files already cache: the command never asks a distributor for a price and
  never reaches a library server (no network), so a price is only as fresh as
  the last refresh saved into the library, and its age is read against the
  run's clock (`SOURCE_DATE_EPOCH` pins it). Three things differ from the app:
  the app also reads libraries the user opened that the project does not
  declare, the command reads only the declared ones; a library that lives on a
  library server (mode = database) is skipped with a note on standard error and
  its parts stay blank; and a project-local library that leaves the project
  folder (by `..` or a link) is skipped with a note, as a page that does is
  (#3638). The command reads no preference and no per-user cache. The `bom`
  subcommand fills alternates from the project's own alternates; `outjob`'s BOM
  has none, as the app's job BOM has none.
- **BOM board exclusions.** A part the board leaves out of the BOM (for
  example a mechanical footprint) is read from the board file the project
  declares, as the app reads it from the open board. A known difference (to
  confirm): the app's job leaves every part in when the board is not open in
  a tab, while `outjob` always reads the saved board and applies its
  exclusions, and ends with exit 2 when the declared board cannot be read.
- **ERC rules.** The project's stored rules, else the built-in defaults, never
  this machine's preferences (see `erc` above).
- **PDF.** The default theme, 300 DPI, no remembered page setup, watermark or
  layers. An image it cannot embed is named on standard error. Frame
  templates are the built-in ones and the project's `templates/frames`;
  templates in open libraries are not read.
- **ERC layout rules.** Frame templates are the built-in ones and the
  project's `templates/frames`. A sheet naming any template id batch can't
  find (an open library's, a typo, a deleted file) gets no border and no
  title block, so `object_outside_border` and `title_block_collision` skip
  that sheet, where Run ERC checks it on the template it draws (#3665).
  Standard error says so once per such sheet, naming the sheet and the
  template id, and the run exits 1 as incomplete (#4014). The other layout
  rules check it as the app does. To confirm
  with Caner.
- **Symbol bodies.** A sheet that keeps its symbol bodies in the project's
  table reads them from that project's own table only. A sheet that still
  waits for bodies the project does not hold is said on standard error and its
  parts read as missing bodies. The sheet was read, so this is not a gap and
  keeps the exit code (see "Incomplete results").
- **Case folding.** The project's volume is not probed for case rules; the
  host's default applies, as the app does until its probe answers.
- **Outjobs.** `outjob` runs the schematic and board outputs of an Export Job
  from the saved board file, where the app uses the board as it is in memory;
  the STEP model and the assembly PDF are refused, and `clear_folder` is
  refused. A DRC rule that measures part bodies reads the 3D models from the
  libraries the project declares, where the app reads its open libraries. It
  writes only into
  an empty or new folder, and its release folder date is UTC (see `outjob`
  above). Each file and the zip are written only where nothing is, so
  concurrent runs on one checkout cannot replace each other's outputs (see
  "Runs at the same time"). Like the app, it refuses a folder (its own,
  `--out`, or the one a zip goes beside) named as a Signex document or below
  one, or in a library's place, but it knows only the libraries the project
  file lists, not the app's open, global, installed or stock ones (#4315).
- **Declared pages.** A declared page or `schematic_root` that is an absolute
  path or leaves the project folder (`../x.snxsch`) is not read, as a child
  sheet reference that escapes the folder is not (#3638). A refused root ends
  the run with exit 2, and so does a refused first page when no
  `schematic_root` is declared (the first page is then the root); another
  refused page is said on standard error, naming the
  entry and the project, and the run goes on without it, as for a page that is
  not there. The app still opens such pages: it supports sheets outside the
  project folder, so the command line can leave one out that the app reads.
  `--out` still refuses to replace such a page, though it is never read: it
  is matched by its path, as a sheet of the project.

## Parity tests

The app's tests (`signex-app`, `menu/export/tests/batch_parity`) check that
the files the app's export handlers write and the files `signex-batch` writes
are the same bytes: the BOM (csv, html, xlsx), the netlist (`.net` and
listing) and the PDF, over the fixtures in `crates/signex-batch/tests/fixtures`.
They live in the app because the app side needs its document state and
handlers; `signex-batch` is only a dev-dependency there and never depends on
the app. Where the command line differs from the app on purpose, the app side
is given the command line's inputs, so the comparison covers the shared code:

- **Clock.** The app prints local time and the command line UTC; both are
  pinned to noon on the same day, which prints the same date and `12:00` in
  every zone. The app's library clock, which ages prices, is the command
  line's instant (noon UTC), so ages agree in every zone too.
- **BOM library columns.** Price, lifecycle and library name come from the
  libraries the project declares. The app side mounts the fixture project's
  declared library (read-only, from the fixture's folder) and runs its own drift
  pass for the names; the command line reads the same library through its
  library port. The `bom_lib` fixture checks the BOM files, and the price and
  lifecycle books and the names, are equal; a fixture that declares no library
  has blank columns on both sides. The command line has no column choice, so
  the price and lifecycle cells are compared by writing both sides' books
  through the one writer with those columns shown. The fixtures declare no
  board, so no part is left out by one.
- **PDF.** The default theme's palette, "Cross out not-fitted parts" on, and
  Medium quality (300 dpi), as the Export button sets it.
- **Project fonts.** The app's font read runs on a worker against the disk,
  so the app side is given its landed result: the font file the flat
  fixture's project lists for a note in that family, accepted by the fonts
  tab, with its faces read and checked. The command line reads the same file
  through its port and judges it itself; the PDFs are equal, and a file the
  fonts tab refuses is drawn from by neither (#4480,
  `batch_parity/project_font.rs`).
- **Netlist listing.** The app writes `.net` only, so the listing is compared
  on the export handler's own scope.
- **xlsx.** The workbook writer stamps the wall clock into
  `docProps/core.xml`, so workbooks are compared part by part with only the
  `created` and `modified` stamps blanked. A PDF carries no date of its own
  and is compared as written.
- **ERC rule source.** The command line's JSON has `rule_set.rule_source` and
  `rule_set.rule_source_note`; the app's own ERC export records neither (a
  decision of 2026-12-07 to confirm, #3648), so the comparison removes those
  two keys from the command line's report.

The folders and names an Export Job may write are covered by a table in
`batch_parity/package.rs`: each case (`.git`, the project-owned folders in any
case, dot names, `.snx*` file names, a folder outside the project, a link out of
it or into an owned folder, release suffixes `-2` to `-99` and all taken, a
folder named as a document or below one, one only named like one, a listed
library's kind folder, its own folder, a folder beside it and a zip beside a
folder in it) runs through the app's folder check and Package and through
`outjob`, and both must accept or both refuse. The name rules are shared code;
the probes that read the disk are written twice, which is what the table pins.

`batch_parity/outjob.rs` runs a whole job (`fixtures/outjob/release.snxout`:
PDF, PNG, BOM and netlist, Validate on, group folders, a release folder, a
zip) through the app's `run_output_job` over a temporary copy of the flat
project and through `outjob` over the same files in memory, both clocks at
noon on the same day. The files must be the same set and byte-identical, the
zip included, and the JSON summaries equal with `job` and `folder` cut down to
their path below the project folder (the two sides hold the project in
different folders). A second case runs a job over `erc_error` that Validate
stops: the app answers `stopped at validate` and the command exits 1 with the
same words, and neither writes anything.

Not covered yet, because the fixtures use none: rich notes, timing diagrams,
net classes and frame templates outside the built-ins. A placed image in ERC
is covered (`erc_image`, #3641), and so is ERC on a project frame template
and a built-in one (`erc_layout`, #3665: one finding of each layout rule, the
same report on both sides), and so are the layout policy rules
(`erc_policy`, #3666: one finding of each, on a top sheet and its child); a placed image in a job's PDF and PNG, a missing
one and the port cross references are covered over `JobImage`,
`JobImageMissing` and `JobPorts` (#3650).

## Example: GitHub Actions

```yaml
name: signex-batch
on: [pull_request]

jobs:
  exports:
    runs-on: ubuntu-latest
    env:
      # Pin the dates the exports print.
      SOURCE_DATE_EPOCH: "1767225600"
    steps:
      - uses: actions/checkout@v5

      - name: Build signex-batch
        run: cargo build --release -p signex-batch

      # Exit 1 fails the job on an unwaived ERC error or an incomplete result.
      - name: ERC
        run: |
          mkdir -p out
          target/release/signex-batch erc project/board.snxprj \
            --fail-on error --format json --out out/erc.json

      - name: BOM, PDF and netlist
        run: |
          batch=target/release/signex-batch
          $batch bom project/board.snxprj --out out/bom.csv
          $batch pdf project/board.snxprj --out out/schematic.pdf
          $batch netlist project/board.snxprj --out out/netlist.net

      - uses: actions/upload-artifact@v4
        if: ${{ !cancelled() }}
        with:
          name: signex-exports
          path: out
```

The ERC step runs first so a failing project still leaves its report: the
upload step runs on failure too.
