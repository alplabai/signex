# Export Jobs and PNG pages

An Export Job is a `.snxout` file in a project's folder that lists the
outputs one run writes: schematic PDF and PNG pages, the bill of materials
and the netlist, and the board's fabrication files (Gerber, NC drill, pick
and place, IPC-D-356, IPC-2581, ODB++), its STEP model and its assembly
drawings (#1299; mockup rows 114, 167 and 193b). Run profiles pick the
outputs, the one variant and where the files go; a run goes Validate,
Generate, Package, Summary, and the runs from the window are kept in the
file's history. The UI calls the document "Export Job" (DECISIONS
2026-11-19); the file kind and the command ids keep the name `output_job`.

## The file

TOML under the format token `snxout/1`, or `snxout/1.1` while a Gerber
output sets `gerber_clip_legend` or `gerber_legend_clearance`
(`docs/FORMAT_VERSIONS.md`). Keys this
build does not know are kept when the file is read and written again: at the
top level, in each output, profile, profile's triggers and history row.

```toml
format = "snxout/1"
folder = "out"                    # beside the job file; the default
variant = "Lite"                  # with no profile; default: the project's active one
default_profile = "Production release"

[[outputs]]
name = "Schematic"                # unique in the job; a run can name one output by it
kind = "schematic_pdf"
enabled = true                    # off: no run writes it, and no profile can tick it
file = "dcdc-buck.pdf"            # default: the kind's name, below

[[outputs]]
name = "Gerber"
kind = "gerber"                   # a board output: `file` is the stem its files start with
gerber_units = "inch"             # the Gerber settings, each left out for the writer's own (below)
gerber_format = "2:5"

[[outputs]]
name = "ODB++"
kind = "odb"
odb_folder = true                 # the job as its folder tree, not one archive

[[profiles]]
name = "Production release"
outputs = ["Schematic", "Gerber"] # the ticked outputs
variant = "Base"                  # the one variant the profile builds
folder = "out/release"            # default: the job's folder
validate = true                   # ERC, DRC and the BOM checks first
on_errors = "stop"                # stop | ask
on_warnings = "continue"          # continue | ask | stop
zip = true                        # a zip of the run beside its folder
group_folders = true              # Fabrication/, Assembly/, Documentation/, Reports/
release_folder = true             # <stem>-rev<R>-<YYYY-MM-DD>/ in the folder
clear_folder = false              # delete the files the run did not write
naming = "{project}-{rev}"        # the stem of the default file names

[profiles.triggers]
on_save = true                    # run when a watched file is saved
sources = ["dcdc-buck.snxpcb", "*.snxsch"]  # empty: the board and every schematic
wait_seconds = 30                 # after the last save; 0 to 3600
keep_up_to_date = false           # run only the outputs made from the saved file
before_close = "off"              # off | ask | always
on_tag = "v*"                     # kept; no release or tag event exists yet

[[history]]                       # newest first, at most 20
started = "2026-11-18 14:41:08"
profile = "Production release"
variant = "Base"
trigger = "manual"                # manual | selected | on_save | keep_up_to_date | before_close
result = "complete"               # complete | stopped
outputs = 11
files = 22
warnings = 3
errors = 0
seconds = 18
folder = "out/release/dcdc-buck-revB-2026-11-18"
zip = "dcdc-buck-revB-2026-11-18.zip"
viewable = ["Fabrication/dcdc-buck-copper-l1-top.gbr"]
```

| `kind` | Group | Writes | Default file |
|---|---|---|---|
| `schematic_pdf` | Documentation | every page of the project as one PDF | `<stem>.pdf` |
| `schematic_png` | Documentation | every page as its own PNG, `<file stem>-<n>.png` in print order | `<stem>.png` gives `<stem>-1.png`, ... |
| `bom` | Reports | the bill of materials; the file's extension picks CSV, HTML or XLSX | `<stem>-bom.csv` |
| `netlist` | Reports | the `.NET` netlist | `<stem>.NET` |
| `gerber` | Fabrication | the Gerber X2 layers and their job file | files start `<stem>` |
| `nc_drill` | Fabrication | the drill files | files start `<stem>` |
| `test_points` | Fabrication | the IPC-D-356 test netlist | files start `<stem>` |
| `ipc2581` | Fabrication | the IPC-2581 file | files start `<stem>` |
| `odb` | Fabrication | the ODB++ job, one archive or (`odb_folder`) its folder tree | files start `<stem>` |
| `pick_and_place` | Assembly | the pick-and-place file | files start `<stem>` |
| `assembly_pdf` | Assembly | both sides' assembly drawings as one PDF | `<stem>-assembly.pdf` |
| `step` | Documentation | the board and its parts as a STEP model | `<stem>-board.step` |

`<stem>` is the `.snxprj` file's name without its extension, or the profile's
`naming` pattern with `{project}`, `{rev}` (the project's `rev` parameter)
and `{variant}` filled in.

A job cannot run (and is not saved) when a `folder` leaves the job's folder
(an absolute path, a drive, `..`, an empty step) or a `file` is not a plain
file name (a name ending in a dot or a space is not one: Windows drops
them, so `ProjectA.snxprj.` would write the project file), when two outputs share a name or a file (names compare exactly,
files without case; two board outputs of one kind share a stem), when a
`dpi` is out of range, when a `gerber_layers` list is empty or holds a word
that is not a layer id, when two profiles share a name (without case), when
`default_profile` names no profile, or when a wait is longer than an hour.
An output of a `kind` this build does not know is kept in the file; a run of
every output leaves it out and says so, and a run of that output alone is
refused.

## Gerber settings

A Gerber output takes seven settings (#1299, #4426). Each one left out of the
file is the Fabrication Outputs writer's own, and the defaults write the
bytes that writer writes, so a job saved before the settings existed writes
the same files. The legend clip's two are the exception: left out, each is
the board's own (`[board_options.legend_clip]`, `docs/PCB_BOARD_OPTIONS.md`),
off with no clearance unless the board sets it, so File ▸ Fabrication
Outputs and an Export Job write the same cut. The Export Job tab's form of a
Gerber output shows a field for each but the clearance; picking a default
stores the setting as left out. The clip's tick stores on or off, either
of which wins over the board's; a job never ticked keeps the board's. The
tick shows the job's own value, unticked while it is the board's.

| Key | Values | Default |
|---|---|---|
| `gerber_units` | `mm`, `inch` (`%MOMM`, `%MOIN`) | `mm` |
| `gerber_format` | integer and decimal digits, `I:D`, integer 1 to 6, decimal 4 to 6 (`%FSLAXIDYID`) | `4:6` |
| `gerber_zeros` | `leading` (leading zeros left out, a plain integer), `trailing` (`%FST`, trailing zeros left out, every integer digit written), `none` (every digit written) | `leading` |
| `gerber_layers` | a list of layer ids; left out, every layer | every layer |
| `gerber_apertures` | `standard` (a standard circle, rectangle or obround where a pad has one, a macro for the rest), `macros` (every aperture a macro) | `standard` |
| `gerber_clip_legend` | `true`: each legend image is cut at its own side's solder mask openings (the form's "Clip legend at mask openings"); `false`: not, whatever the board sets | the board's (off) |
| `gerber_legend_clearance` | how far past each opening the cut reaches, whole nm, 0 to 10 mm (`10000000`); outside that the job is refused | the board's (0) |

With the clip on, a legend image ends with its side's solder mask
image written again in clear polarity (`%LPC*%`, then `%LPD*%`), so no ink
is printed where the mask opens: a pad's opening, a hole's opening, a mask
region. The cuts are plain legend graphics: they carry no net, pin or pad
opening attribute. A mask region with holes is cut in pieces around the
mask kept in its holes; one that cannot be split (a degenerate or
self-touching outline) is cut whole, holes included, rather than not at
all. The legend's own marks are written as without the setting, and the
other images are not changed. With a clearance, each cut is grown by it on
every side: a round opening is cut that much wider in radius, a rectangle
becomes a rectangle with corners rounded to the clearance, a region or a
polygon pad's opening is offset outward from all it encloses, as the Gerber
writer reads a drawn outline, so an outline that crosses itself keeps its
smaller lobe. A region or polygon whose offset
gives nothing (a degenerate outline) is cut at its own size, with no
clearance, rather than not at all. The setting is the Gerber output's
only: the ODB++, IPC-2581 and PDF outputs keep the whole legend.

A layer id is the file's suffix without the copper layer's number:
`copper-top`, `copper-bottom`, `copper-inner2` (and on), `legend-top`,
`legend-bottom`, `soldermask-top`, `soldermask-bottom`, `paste-top`,
`paste-bottom`, `profile`, `depthrout-top`, `depthrout-bottom` (the
pockets cut from that side to a depth, #2595) and `vscore`; `copper` takes
every copper layer. A list that leaves out a depthrout id writes no image of
that side's pockets.
An id the board has no layer for (a typo such as `soldermask-tp`, or
`copper-inner2` on a two-layer board) stops the run and is named (#3247);
an id of a layer with nothing drawn on it writes no image. The drill files
and the other board outputs do not follow these settings. In inches a
coordinate is rounded to the format's last digit and an aperture to a
millionth of an inch; the job file (`.gbrjob`) lists the images written.
With `trailing` or `none`, every integer digit of the format is written, so
a board whose coordinates (the outline, and every mark as it is written,
inside the outline or not) need more integer digits than the format holds
is refused with the digits it needs (#3247); `leading` writes the plain
integer and takes any size. A `gerber_units`, `gerber_format`, `gerber_zeros` or
`gerber_apertures` value outside the table makes the job file unreadable:
it is refused with the reason and never written over.

## Profiles

A run runs the profile it names, else the job's default profile. A job with
no profile runs every enabled output into its `folder`, in its `variant`,
with no Validate and no Package options, as the first pass did. Run Selected
runs the shown profile's ticked outputs without Validate and without the zip.
A run of one output by name ignores the ticks.

The variant is the profile's; every output follows it. The board writer
takes no variant yet, so for a variant other than the base one the board
outputs that list parts (pick and place, the assembly PDF, IPC-2581, ODB++,
STEP) are refused and the run writes nothing; Gerber, drill and IPC-D-356
are variant-free.

## Runs

- The job must be in the folder of an open project, and a schematic of that
  project must be open (the root sheet when it is, else the first open one).
  A board output needs the project's board (`pcb_file`) open; it is made
  from a copy of the board as it is in memory.
- One run of a job goes at a time. A run that still waits to start counts: a
  second one is refused meanwhile, and a run on save tries again later.
- A run waits while a branch switch over the project folder or a reload of one
  of its open documents runs, and starts again when one comes before its first
  file, at most 30 seconds in all (#4445). A run that waited or starts again
  reads its job file again too, since the file can differ between the branches.
  When the file is gone, or no longer has the profile or output asked for, the
  run writes nothing and says why. For a run started from the job's tab, the
  tab's unsaved edits count. A run that a save or a close started does not
  go on when the profile in the file read again no longer has that trigger, or
  no longer watches the saved file: it writes nothing. A run a person or
  a command started needs no trigger. When a run that was about to
  start by itself is refused, Messages names the job, the profile and the
  reason. One refused during the checkout itself is counted in the one line
  for that checkout, which names no job.
- **Validate** (a profile with `validate`): ERC over the project, DRC over
  its board when the run makes a board output, and the BOM checks of a BOM
  output, run off the UI thread with the checks `check_erc` and `check_drc`
  run. Each entry of a check report's `warnings` (what the check could not
  do, such as a sheet it did not read) is an error of Validate, with its
  line, and that check is failing (#3887): a check that did not cover the
  whole design does not pass. Errors: `stop` stops the run; `ask` asks the
  person (Continue anyway or Stop). Warnings: `continue`, `ask` or `stop`.
  A run nobody is there to ask (a trigger, the CLI, an agent) stops where
  it would ask. The board outputs' job file states this DRC's counts and
  rules; a run without Validate states the board's last check, or not
  checked (`docs/FABRICATION_OUTPUTS.md`, "Design rule check status").
- **Generate**: each output is made off the UI thread in turn, so the flow
  lights node by node. Nothing is written yet. An output that cannot be made
  stops the run.
- **Package**: every file is written crash-safely, into the release folder
  when the profile has one (`-2`, `-3`, ... when a run the same day made one
  already; named on the day of the host clock), in group subfolders when
  asked. A job file comes with a cloned project, so what it names is
  checked before anything is written (#3247): the folder, every subfolder a
  file goes in (group and ODB++ folders) and the zip's folder must resolve,
  links followed, inside the project folder and in none of its dot folders
  (`.git`, `.signex`) or folders of its own files (`assets`, `notebook`,
  `library`, `libraries`, `reuse-blocks`), so a folder that links into
  `.git` is refused as `.git` is; no part of an output's file name, the
  name itself included, may be a dot name or a Signex document (`.snx*`),
  so no run replaces a `.git` gitfile, the project, a sheet, a board or the
  job file; a file already on disk is judged by its real name too (links
  and the volume's aliases resolved, such as the Windows 8.3 short name
  `GIT~1` of `.git`), before anything is written and again just before it
  is replaced; the release folder's name (from the revision and the naming
  pattern) must be one plain name; two files on one name are refused, the
  zip that goes inside the folder counted; and the folder, and the folder
  the zip goes beside, may not be named as a Signex document or lie below
  one, nor be a place of a library Signex knows (#4315).
  Clear the folder then deletes the files there (and one level down) that
  an earlier run of the same job wrote and this run did not (#3275); a file
  no run of the job wrote is never deleted. Clear finds its files after the
  run's files are written; the zip is written, the job's list is written
  without any record in the cleared folder (listing again only this run's
  files), and only then does Clear delete: what can fail runs before what
  cannot be undone. So the list never names a file a run deleted or a
  listed file already gone when Clear looked, a run that stops while Clear
  deletes reports the files deleted before the stop, and a file the person
  later puts at such a name is never removed by Clear. Clear deletes only
  the files its find named and, on Unix, only when a look just before the
  delete still gives the file it found; a file put there before that
  look is left and not reported. On Windows the find gives no file
  identity, so a file put at a found name between find and delete is
  deleted there; on Unix a file replaced between that look and the
  removal is deleted, and so is a new file given the freed file's number,
  which some file systems do often (FAT and exFAT on macOS, ext4). Files
  left in the cleared folder once the list is written (not reached by a
  run that stopped, skipped as replaced, or deeper than the one level
  Clear walks) are no longer the job's: they keep their data and a later
  Clear does not remove them. A list that cannot be
  written stops the run before Clear deletes anything, and Messages says
  why; a zip that fails stops the run before Clear deletes. Each run adds
  the files it wrote (and its zip) to the job's list when the list is
  written, so a run that stopped before that adds nothing. The list is kept
  in the person's own data
  folder (`<data>/signex/output-job-written/`, one file per job named after
  the job file's real path), never in the project, so a cloned project
  cannot name files for Clear to delete; a file no longer on disk drops off
  the list. A headless run with an isolated config root keeps its lists in
  `<config root>/output-job-written/` instead, so it never reads or changes
  the lists of the person's own runs. Without a list (a renamed job file, no data folder) Clear
  deletes nothing, and a list that cannot be read, or cannot be kept when
  Clear has nothing to delete, is a warning of the run. It never deletes a Signex document (`.snx*`) or a
  dot file or folder, does nothing when the folder is the job's own
  (`folder = ""`), and refuses the run when the folder, links followed, is
  the project folder, is the job file's own folder through a link, lies in
  a dot folder or in `assets`, `notebook`, `library`, `libraries` or
  `reuse-blocks`, or holds a `.git` or a `.snxprj`. A run on save meets the
  same checks. The zip holds the same files under the same names, with a
  fixed date, beside the folder; the zip of the job's own folder goes inside
  it, never beside the project.
  Every run, however it starts (the window, a save, a project's close, the
  command line, an agent), writes its package through the project's folder
  Signex bound when the project opened, and also follows these rules: when that
  folder is not bound, the run writes nothing and Messages says why; an
  output whose name is a link is not written, and the link and the file it
  leads to are left as they are; a folder inside the output folder that is
  a link leading anywhere else, even elsewhere in the project, is refused
  and nothing is written. The files of one run are not written as one
  all-or-nothing step: a problem found before writing writes nothing, and
  a run that stops while writing keeps the files it already wrote, says in
  Messages which ones and why it stopped, and lists them, with any files
  Clear deleted, in its report. Such a run's outputs stay out of date, and
  the files it wrote are added to the job's list only when it stopped while
  Clear deleted, after the list was written. A run still going when its
  project closes goes on and writes its package; Signex lets go of the
  project's folder when the last such run ends.
- **Reading the job**: only a regular file is read (a link, a device or a
  pipe is refused unopened, and on Unix the open itself follows no link and
  never blocks, the opened handle judged again), and never past 1 MiB. A run's history record
  and a command's edit of a job file each read, change and write it under
  one lock, so neither loses the other's change. The history record keeps
  the rest of the file as it is, comments too, with the job's tab open or
  closed. A tab with unsaved edits holds the record until Save writes it
  with them.
- **Summary**: the tab shows outputs, files, warnings, errors and time, where
  the files went, Open folder, Copy path and View in Gerber Viewer. A run
  from the window (a person's, or a trigger's) is kept in the job's history;
  a run started by the CLI or an agent leaves the file as it is and is
  answered when it ends.
- Stop ends the run going now; nothing of it is written. A package already
  writing finishes.
- The pages print on the first page's paper in the default print palette, so
  two runs on the same project write the same bytes on any machine. A
  netlist with a hole in it stops the run.
- The pages draw the placed images and print the port cross references, as
  File ▸ Export ▸ PDF does (#3650). An image file that is missing, leaves the
  project folder, fails the image checks or holds other content is left out,
  prints as an empty box and is a warning of the run; the output is still
  written.

## The Export Job tab

`View ▸ Panels ▸ Export Jobs` (the panel list row, or `open_output_job`)
opens the project's `.snxout` in a document tab (the first by name), or
focuses it; with none, it opens a new unsaved one named after the project.
A double-click on a `.snxout` row in Projects opens it. The tab is titled
`<file> — Export Job` (mockup row 167) and is a document: an edit marks it
unsaved (the dot, Save All and the quit gate see it), Ctrl+S writes it, and a
closed tab with unsaved edits keeps them for Save All. Run profile and Run
Selected on a job with unsaved edits save it first and run what was saved.

With Autosave recovery copies on, unsaved edits are also kept in a recovery
copy, offered after a crash when the job is opened again. Restore puts the
copy in the tab, unsaved: it starts no run, and the triggers in it count once
the job is saved, since automation reads the saved file. Runs recorded since
the copy was written stay in the history. A job that was never saved has no
file to open: its copy is offered when the next new job takes its name in the
same project, and is not put over a new job edited since.

- **Settings**: the outputs by group, each with its tick (in the shown
  profile; disabled while the output is switched off) and its Enabled
  switch; Add Output by group; the picked output's form (file or stem, PNG
  resolution, the ODB++ folder form, what the writer fixes, Remove); the
  profile's container and pipeline; the last run.
- **Toolbar**: the profile (its popover: pick, Save as profile…, Rename…,
  Duplicate, Delete…, Set as default) with an Auto badge, the one variant,
  the pages, the outputs chip (generating, out of date, stopped, up to date),
  Run Selected, Run profile and Stop.
- **Automation**: the triggers below, the command line for CI with Copy, and
  the recent auto runs.
- **Run**: the run as a flow (Validate, the outputs by group, Package), each
  node lit by its state and its log on a click; the question Validate asks,
  or the stopped banner with Show the findings, Run again and Ask instead of
  stopping next time.
- **Summary**: as above, with the Outputs card (a View link on the rows the
  Gerber Viewer reads) and the history; a history row opens its summary.

## Automation

- **Run on save**: when a file the profile watches is saved, the profile runs
  after its wait from the saved `.snxout`; a newer save restarts the wait. A
  run of the job going then waits a few seconds more.
- **Keep outputs up to date**: a board save runs the profile's ticked board
  outputs, a schematic save its schematic ones.
- **Before closing the project**: when ticked outputs are out of date (a
  source was saved since their last run this session), `always` starts the
  run before the project closes, from what it captures then; `ask` names them
  in a notice and the close goes on. The project closes at once, so a job
  file not read since the last branch switch is not run then, and Messages
  says so.
- **Release or git tag**: the pattern is kept and shown; Signex makes no
  release or tag yet, so nothing starts it.

Auto runs work in the background and never ask; a headless run starts none.
A job file a save cannot read (a newer format, a value this Signex does not
know) runs no profile, and Messages says why, once until the reason changes
(#3247).

## Automation / command line

`signex-batch outjob <project.snxprj> <job.snxout> [--out DIR] [--format
text|json]` runs a job with no app and no window, for a build pipeline
([BATCH_CLI.md](BATCH_CLI.md), "outjob"). It is the app's headless Run
(`run_output_job`): the same plan, the same output code, the same Validate
decision and the same Package name rules, so a run writes the files the app
writes for the same project and job.

- **Kinds it writes**: `schematic_pdf`, `schematic_png`, `bom`, `netlist`
  and the board kinds `gerber`, `nc_drill`, `test_points`, `ipc2581`, `odb`
  and `pick_and_place`, made from the project's saved board by the writer the
  app's job calls. Validate is ERC, DRC when the run makes a board output
  (the project's stored rules, else the built-in defaults) and the BOM
  checks. A DRC rule that measures part bodies reads the 3D models from the
  libraries the project declares and measures them as the app does; a model
  that cannot be read is the app's note, and that part's stored height is
  used (#3663).
- **Kinds it refuses, by name, before anything is written**: `step` and
  `assembly_pdf`, which need the app's 3D and print code. A part-listing
  board output is refused
  for a variant other than the base one, as in the app; a board output of a
  project with no board is refused naming the output.
- **A board saved by a newer Signex** is written from as it reads, and
  standard error says so.
- **`clear_folder` is refused** (exit 2): Clear needs the app's list of files
  earlier runs wrote, which a command line run has no copy of, so it deletes
  nothing.
- **Empty or new folder only**: it writes into a folder that does not exist
  or holds nothing, inside the project folder, and never replaces a file or a
  zip. The app's Package may fill a folder that has files; this run does not.
- **No history, no job write**: the job file is only read, and no run record
  is kept, as for any run the CLI or an agent starts.
- **Summary**: `--format json` prints the `JobReport` the app answers
  `run_output_job` with (job, folder, variant, outputs, skipped, warnings,
  profile, checks, zip). Exit 0 written; 1 a refusal that wrote nothing
  (a kind it does not write, Validate stopping, an output that cannot be
  made); 2 a job, project or target that cannot be used, or a write that
  fails. A write that fails after some files are written leaves the folder
  partly written: the files are listed on standard error, and `--format json`
  adds `stopped` (`at` and `reason`) to the report (BATCH_CLI.md, "A write that
  stops part way").
- **BOM**: the app job's options: the variant, the parts the project's board
  leaves out (read from the saved board), and no alternates.
- **Dates**: the release folder's date and the zip are as in the app, except
  that the date is UTC (the app reads the host clock); `SOURCE_DATE_EPOCH`
  pins it.

The app's tests run each case through both and compare the files byte for byte
(`batch_parity/outjob.rs`, `batch_parity/package.rs`; the refusal table runs
the batch over a real folder through the file-system adapter).

## View in Gerber Viewer

Mockup row 193b: the summary's View in Gerber Viewer (and `view_output_job_run`)
opens exactly the files the run wrote that the viewer reads, with a banner
naming the run (profile, variant, time), Back to run summary and Close.
Opening the same run again focuses the tab. Files moved since leave the
viewer empty with a line saying where they were. A stopped run wrote
nothing, so it has none to view.

## Commands

| Id | Without operands | With operands |
|---|---|---|
| `run_output_job` | picks a `.snxout` in the active project's folder, then runs it | `path=<job.snxout> [name=<output>] [profile=<p>] [selected=true]` |
| `open_output_job` | the project's job in its tab (View ▸ Panels ▸ Export Jobs) | `path=<job.snxout>` |
| `new_output_job` | a new unsaved job in its tab | `path=<job.snxout>`: writes an empty job; refused over a file |
| `read_output_job` | — | `path=`: the job as JSON, `unsaved`, and this session's `run` |
| `add_job_output` | — | `path= kind= [name=] [profile=]` |
| `set_job_output` | — | `path= name= [enabled=] [file=] [dpi=] [odb_folder=] [remove=]` |
| `set_job_profile` | — | `path= profile= [from=] [to=] [remove=] [default=] [variant=] [outputs=a,b] [validate=] [on_errors=] [on_warnings=] [folder=] [naming=] [zip=] [group_folders=] [release_folder=] [clear_folder=]` |
| `set_job_triggers` | — | `path= profile= [on_save=] [sources=a,b] [wait=] [keep_up_to_date=] [before_close=] [tag=]` |
| `stop_output_job` | — | `path=` |
| `view_output_job_run` | — | `path= [run=<history row>]` |
| `set_job_gerber_units` | — | `path= name=<Gerber output> units=<mm or inch>` |
| `set_job_gerber_format` | — | `path= name= format=<I:D>` |
| `set_job_gerber_zeros` | — | `path= name= zeros=<leading, trailing or none>` |
| `set_job_gerber_layers` | — | `path= name= layers=<all, or ids comma separated>` |
| `set_job_gerber_apertures` | — | `path= name= apertures=<standard or macros>` |
| `set_job_gerber_legend_clip` | — | `path= name= clip=<true or false> [clearance=<mm, 0 to 10, or board>]`: stores the clip, on or off, and the clearance when given; `clearance=board` makes it the board's again |
| `export_sheet_png` | picks a folder for the pages of the schematic in view, at 300 dpi | `document=<sheet> path=<folder> [dpi=<n>]` |

The edits of a job open in a tab change its draft and answer `saved: false`;
any other job file is read, changed and written, and answered `saved: true`.
`run_output_job` and `export_sheet_png` need `--allow export`; the commands
that write the job file (`new_output_job`, `add_job_output`,
`set_job_output`, `set_job_profile`, `set_job_triggers` and the six
`set_job_gerber_*`) need `--save`. A `set_job_gerber_*` command answers with
the output and its seven settings (`output`, `units`, `format`, `zeros`,
`layers`, `apertures`, `legend_clip`, `legend_clearance_mm`; the last two
`null` while the board's) and is refused for an output that is not a Gerber
output.
`run_output_job` and `export_sheet_png` commit the project's pending
Properties drafts first, as `export_schematic_pdf` does (#3247).
`export_sheet_png` refuses a `path` inside a `.git` folder or a folder whose
name ends in `.snx` and anything (any letter case, `.snxlib` included, and
also `out.snx_backup`: the #4254 rule of a file's name, #4313), before any
folder is made; the document is
left as it is.
Since #4287 it also refuses a folder below such a name (`board.snxpcb/out`,
`parts.snxlib/out`, after a `..` is taken out) and a place of a library the
app knows (its own folder, unless it is an open project's folder, or a
folder inside the folders a library delete takes, `classes/`, `symbols/`,
`footprints/`, `sims/`, `3dmodels/` and `assets/datasheets/`, or the library
writer's `step/`; #4313), as `export_assembly_svg` does (`BOARD_OUTPUT.md`), and
the sheet PNG folder picker refuses the same folders, `.git` included,
before anything is written. A library the app does not know is not caught
yet, and a link into a library is not followed (#4306).
`run_output_job` answers, once the run ends, with:

```json
{"job": "/p/fab.snxout", "folder": "/p/out/release", "variant": "Base",
 "profile": "Production release", "checks": {"errors": 0, "warnings": 3},
 "outputs": [{"name": "Gerber", "files": ["Fabrication/dcdc-buck-copper-l1-top.gbr"]}],
 "zip": "release.zip", "skipped": [], "warnings": []}
```

`profile`, `checks`, `zip` and `removed` are left out when they do not
apply. `job` is empty for `export_sheet_png`, whose one output is named
`PNG`. The tab's Automation page copies the command line for CI:

```sh
printf '%s\n' '{"id":"open_document","args":{"path":"dcdc-buck.snxsch"}}' \
  '{"id":"run_output_job","args":{"path":"fab.snxout","profile":"Production release"}}' \
  | signex-cli run dcdc-buck.snxprj --headless --allow export
```

It runs `--headless`: the agent channel of a running Signex takes no file
path, so a command that names the job by `path` runs without a window.

`signex-batch outjob` runs the job's schematic and board outputs with no app at all and
prints the same report; see "Automation / command line" above.

A page larger than 4096 pixels a side at the asked resolution is drawn at a
lower one, and the run says so in its warnings.
