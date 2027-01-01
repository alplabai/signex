# The Export Job tab (#1299, mockup rows 114, 167 and 193b): a `.snxout` as a
# document tab, its run profiles, automation, the run flow, the summary and the
# history, and the Gerber Viewer banner of a run. Rules: docs/OUTPUT_JOBS.md.

# The tab's title; { $file } is the job's file name.
output-job-tab-title = { $file } — Export Job
output-job-reading = Reading the Export Job…
output-job-read-failed = The Export Job could not be read: { $why }
# Why a save of the job's draft wrote nothing: the file changed outside the
# app since it was read or saved, or a newer save of it was written first.
output-job-save-changed = the file changed on disk since it was opened or saved; close the tab without saving to read it again
output-job-save-superseded = a newer save of the file was written

# Toolbar.
# The Profile field: its caption, and its value when the job has no profile.
output-job-profile-caption = Profile
output-job-profile-all = All enabled outputs
output-job-auto = Auto
output-job-variant = Variant
output-job-page-settings = Settings
output-job-page-automation = Automation
output-job-page-flow = Run
output-job-page-summary = Summary
output-job-run-selected = Run Selected { $count }
output-job-run-profile = Run profile
output-job-stop = Stop
output-job-chip-generating = Outputs: generating { $done }/{ $total }…
output-job-chip-stale = Outputs: { $count } out of date
output-job-chip-stopped = Outputs: run stopped
output-job-chip-up-to-date = Outputs up to date

# The profile popover.
output-job-profiles = Profiles in this .snxout
output-job-profiles-note = A profile holds the ticked outputs, the variant and the output container. Profiles are saved in the .snxout, so everyone who opens the project gets them.
output-job-profile-save-as = Save as profile…
output-job-profile-rename = Rename…
output-job-profile-duplicate = Duplicate
output-job-profile-delete = Delete…
output-job-profile-default = Set as default
output-job-profile-name = Profile name
output-job-ok = OK
output-job-cancel = Cancel

# Outputs.
output-job-add-output = Add Output
output-job-empty-title = No outputs yet
output-job-empty-body = An output is one set of files, such as Gerber, a schematic PDF or a BOM. Add the first one to start.
output-job-group-fabrication = Fabrication
output-job-group-assembly = Assembly
output-job-group-documentation = Documentation
output-job-group-reports = Reports
output-job-group-count = { $ticked }/{ $total }
output-job-enabled = Enabled
output-job-tick-note = Ticked = in this profile. An output switched off is in no run.
output-job-unknown-kind = { $name }: a kind this { -brand-name } does not write ({ $kind }); kept in the file and left out of runs.
output-job-kind-schematic-pdf = Schematic PDF
output-job-kind-schematic-png = Schematic PNG
output-job-kind-bom = BOM
output-job-kind-netlist = Netlist
output-job-kind-gerber = Gerber
output-job-kind-nc-drill = NC Drill
output-job-kind-pick-and-place = Pick and Place
output-job-kind-test-points = Test points / IPC-D-356
output-job-kind-ipc2581 = IPC-2581
output-job-kind-odb = ODB++
output-job-kind-step = 3D STEP
output-job-kind-assembly-pdf = Assembly drawings PDF

# The picked output's form.
output-job-form-nothing = Nothing selected
output-job-form-nothing-body = Settings for the selected output show here.
output-job-form-enabled = Enabled: run this output
output-job-source-sheets = Source: the project's schematic pages
output-job-source-board = Source: the project's board
output-job-form-file = File
output-job-form-file-note = The file name in the output folder. Empty takes the default.
output-job-form-stem = File name start
output-job-form-stem-note = Every file of this output starts with it. Empty takes the default.
output-job-form-default-file = Default
output-job-form-dpi = Resolution (dpi)
output-job-form-dpi-note = 36 to 1200 dpi; one PNG file per page.
output-job-form-odb-folder = Write the job as its folder tree instead of one archive
output-job-form-gerber-fixed = Gerber X2 with file attributes, as File ▸ Fabrication Outputs writes it. The settings start at that writer's own: millimetres, 4:6, leading zeros left out, every layer, standard apertures.
output-job-form-gerber-units = Units
output-job-form-gerber-mm = Millimetres
output-job-form-gerber-inch = Inches
output-job-form-gerber-format = Number format
output-job-form-gerber-format-value = { $integer }:{ $decimal }
output-job-form-gerber-format-note = Digits before and after the point of every coordinate.
output-job-form-gerber-zeros = Zero suppression
output-job-form-gerber-zeros-leading = Leading
output-job-form-gerber-zeros-trailing = Trailing
output-job-form-gerber-zeros-none = None
output-job-form-gerber-layers = Layers
output-job-form-gerber-layers-all = Every layer
output-job-form-gerber-layer-copper = All copper
output-job-form-gerber-layer-copper-top = Top copper
output-job-form-gerber-layer-copper-bottom = Bottom copper
output-job-form-gerber-layer-legend-top = Top legend
output-job-form-gerber-layer-legend-bottom = Bottom legend
output-job-form-gerber-layer-soldermask-top = Top solder mask
output-job-form-gerber-layer-soldermask-bottom = Bottom solder mask
output-job-form-gerber-layer-paste-top = Top paste
output-job-form-gerber-layer-paste-bottom = Bottom paste
output-job-form-gerber-layer-profile = Board outline
# The depth-routing image of the pockets cut from one side (#2595).
output-job-form-gerber-layer-depthrout-top = Top pockets (depth routing)
output-job-form-gerber-layer-depthrout-bottom = Bottom pockets (depth routing)
output-job-form-gerber-layer-vscore = V-score lines
output-job-form-gerber-layers-note = An inner copper layer alone is named copper-inner2, copper-inner3 and so on, from the command line.
output-job-form-gerber-apertures = Apertures
output-job-form-gerber-apertures-standard = Standard
output-job-form-gerber-apertures-macros = Macros only
# A tick, off by default (#4426): the legend is cut where the solder mask opens.
output-job-form-gerber-legend-clip = Clip legend at mask openings
output-job-form-drill-fixed = Excellon drill files, plated and non-plated apart, as File ▸ Fabrication Outputs writes them.
output-job-form-bom-format = CSV, HTML or XLSX, by the file's extension.
output-job-form-pages-fixed = Every page in print order, on the first page's paper, in the print colors.
output-job-form-step-fixed = The board and its parts' models, as File ▸ Export ▸ STEP 3D Model makes it.
output-job-form-remove = Remove output

# The container and the pipeline.
output-job-container = Output container
output-job-folder = Folder beside the job file
output-job-folder-of-job = Folder: { $folder }
output-job-no-profile = This job has no profile yet: a run writes every enabled output. Tick an output or pick a variant to make the first profile.
output-job-zip = Also write a zip file
output-job-group-folders = One subfolder per group
output-job-naming = Naming pattern
output-job-naming-hint = { "{" }project{ "}" }-{ "{" }rev{ "}" }
output-job-naming-example = Example: { $example }
output-job-release-folder = Release folder named with rev and date
output-job-clear-folder = Clear the folder before each run
output-job-clear-folder-note = Deletes the files in it that this run did not write. { -brand-name } documents are never deleted.
output-job-open-folder = Open folder
output-job-pipeline = Run pipeline
output-job-step-validate = Validate
output-job-step-generate = Generate
output-job-step-package = Package
output-job-step-validate-long = 1 · Validate: ERC, DRC, BOM checks
output-job-step-generate-long = 2 · Generate the ticked outputs
output-job-step-package-long = 3 · Package: folder and zip
output-job-step-summary-long = 4 · Summary
output-job-on-errors = On errors
output-job-on-warnings = On warnings
output-job-policy-stop = Stop
output-job-policy-ask = Ask
output-job-policy-continue = Continue
output-job-last-run = Last run
output-job-last-run-line = { $started } · { $outputs } outputs, { $files } files
output-job-never-run = Never run.

# Automation.
output-job-back-to-settings = Back to settings
output-job-automation-note = Triggers run this profile without a click. Auto runs work in the background, so editing is never blocked.
output-job-trigger-on-save = Run on save
output-job-trigger-on-save-note = When the board or a schematic is saved. Waits until saving stops, so a burst of saves runs once.
output-job-trigger-sources = Files, comma separated
output-job-trigger-sources-note = File names or *.ext patterns; empty is the board and every schematic.
output-job-trigger-wait = Wait in seconds
output-job-trigger-wait-note = Wait { $seconds } s after the last save.
output-job-trigger-keep = Keep outputs up to date
output-job-trigger-keep-note = When a source changes, re-run only the outputs made from it: a board save re-runs the board outputs, a schematic save the schematic ones.
output-job-trigger-before-close = Before closing the project
output-job-trigger-before-close-note = If outputs are out of date when the project closes: Ask names them in a notice, Always runs the profile.
output-job-trigger-off = Off
output-job-trigger-always = Always run
output-job-trigger-tag = Run on release or git tag
output-job-trigger-tag-hint = Tag pattern, such as v*
output-job-trigger-tag-note = Needs version control. { -brand-name } makes no release or tag yet, so the pattern is kept for when it does.
output-job-command-line = Command line, for CI
output-job-command-line-note = Runs the same pipeline with no window. It stops with a non-zero exit code when a step stops on an error.
output-job-copy = Copy
output-job-recent-auto = Recent auto runs
output-job-recent-auto-none = No auto run yet.
output-job-recent-auto-line = { $started } · { $trigger } · { $profile } · { $outputs } outputs

# The run flow.
output-job-no-run = No run yet this session.
output-job-flow-head = { $profile } · variant { $variant } · started { $started }
output-job-flow-progress = { $done } of { $total } steps · { $outputs_done } of { $outputs } outputs
output-job-flow-policy = On errors: { $errors } · On warnings: { $warnings }
output-job-node-pending = waiting
output-job-node-running = running
output-job-node-done = { $files } files
output-job-node-warning = warnings
output-job-node-failed = failed
output-job-ask = { $summary }. Continue anyway, or stop with nothing written?
output-job-ask-continue = Continue anyway
output-job-ask-stop = Stop
output-job-stopped-banner = Run stopped at { $at }: { $reason }. No files were written.
output-job-unfinished-banner = Run stopped at { $at }: { $reason }. The package may be unfinished.
output-job-show-in-check = Show the findings
output-job-run-again = Run again
output-job-ask-next-time = Ask instead of stopping next time (this profile)
output-job-log = Log
output-job-log-empty = Click a node to see its log.

# The summary and the history.
output-job-show-flow = Show the flow
output-job-summary-complete = Run complete · { $profile } · variant { $variant } · { $started }
output-job-summary-stopped = Run stopped · { $profile } · variant { $variant } · { $started }
output-job-summary-counts = Outputs written { $outputs } · Files { $files } · Warnings { $warnings } · Errors { $errors } · Total time { $seconds } s
output-job-written-to = Written to
output-job-plus-zip = plus { $zip }
output-job-view-in-gerber = View in Gerber Viewer
output-job-view-in-gerber-note = View in Gerber Viewer opens exactly the files this run wrote, so you check the output, not the board.
output-job-copy-path = Copy path
output-job-outputs = Outputs
output-job-file-count = { $count ->
    [one] 1 file
   *[other] { $count } files
}
output-job-view = View
output-job-history = History kept in this .snxout
output-job-history-row = { $started } · { $profile } { $variant } · { $trigger } · { $result } · { $seconds } s
output-job-history-complete = { $outputs } out · { $warnings } warn
output-job-history-stopped = Stopped · { $at }
output-job-history-note = Click a run to open its summary. The files stay wherever that run wrote them.
output-job-trigger-manual = Manual
output-job-trigger-selected = Run Selected
output-job-trigger-saved = Auto, on save
output-job-trigger-kept = Keep up to date
output-job-trigger-closed = Before close
output-job-trigger-command = Command line

# The footer.
output-job-status-ready = Ready
output-job-status-empty = No outputs. Add one, then save with Ctrl+S.
output-job-status-running = Running { $profile } · { $step } · { $done } of { $total } outputs
output-job-status-asking = Waiting for your answer
output-job-status-stopped = Stopped at { $at } · nothing written
output-job-status-complete = Run complete · variant { $variant } · { $outputs } outputs, { $files } files · { $warnings } warnings · { $seconds } s
output-job-fault = Cannot be saved or run yet: { $fault }

# The Gerber Viewer opened from a run (mockup row 193b).
output-job-viewer-from-run = From Export Job run: { $profile } · variant { $variant } · { $started }
output-job-viewer-files-missing = The files of this run are no longer at { $folder }. Open another folder.
output-job-viewer-back = Back to run summary
output-job-viewer-close = Close

# Messages line: a job file beside a saved document could not be read, so
# none of its profiles ran on that save (#3247). Said once until the reason
# changes.
output-job-auto-unreadable = Export Job { $job } was not read, so its profiles did not run on save: { $reason }

# Why a run did not start (#4445): the job has one that waits until its project
# is of one state after a branch switch.
output-job-run-waits = a run of this job is waiting to start; wait for it
# Why a profile set to run before its project closes did not: the project
# closes at once, and the job file may be the one of another branch.
output-job-not-read-since-switch = the job file was not read again since the last branch switch, so the profile { $profile } did not run before the project closed
# Which run nobody asked for did not start, and why. $trigger is the name of
# what started it in the job file, such as on_save.
output-job-profile-did-not-run = the profile { $profile } did not run by itself ({ $trigger }): { $why }
# The $why above when the job file, read again (after a branch switch, for
# example), has no such trigger any more.
output-job-trigger-gone = the job file as it is now no longer starts it

# Why a run's Package step, or its start, wrote nothing (#3247). A job file
# arrives with a cloned project, so every name and folder it gives is
# checked; `$folder`, `$file`, `$real` and `$name` are paths or names.
output-job-release-name-not-plain = the release folder { $name } is not a plain folder name: check the revision and the naming pattern
output-job-package-release-not-plain = the release folder { $name } is not a plain folder name
output-job-package-release-full = { $count } release folders named { $name } exist already
output-job-package-not-a-file-name = { $file }: not a file name inside the folder
output-job-package-kept-name = { $file }: a dot name or a { -brand-name } document, which a run never writes
output-job-package-kept-on-disk = { $file } is { $real } on disk: a dot name or a { -brand-name } document, which a run never writes
output-job-package-same-file = two outputs write the file { $file }
output-job-package-zip-clash = two outputs write the file { $file }: an output and the zip
output-job-package-owned-folder = the folder { $folder } lies in a dot folder of the project, such as .git, or in a folder of its own files, such as assets: a run writes nothing there
output-job-package-clear-refused = Clear the folder is refused for { $folder }: { $why }
output-job-package-clear-outside = it is not inside the project folder
output-job-package-clear-project-folder = it is the project folder
output-job-package-clear-job-folder = it is the job file's own folder
output-job-package-clear-not-below = it is not a folder below the project folder
output-job-package-clear-owned = it holds the project's own files
output-job-package-clear-repository = it holds a repository or a project
output-job-package-read-failed = could not read { $path }: { $error }
output-job-package-outside-project = the folder { $folder } is not inside the project folder { $project }
output-job-package-folder-failed = could not make the folder { $path }: { $error }
output-job-package-is-a-folder = { $path } is a folder, not a file
output-job-package-write-failed = could not write { $path }: { $error }
output-job-package-list-failed = could not list { $path }: { $error }
output-job-package-delete-failed = could not delete { $path }: { $error }
output-job-package-zip-no-name = { $folder } has no name to give a zip
output-job-package-unfinished = the write did not finish: { $error }
output-job-package-written-list-unread = could not read the list of files this job wrote, { $path }: { $error }; Clear the folder deleted nothing
output-job-package-written-list-unsaved = could not keep the list of files this job wrote, { $path }: { $error }; a later Clear the folder will not delete this run's files
# $why is output-job-package-written-list-unsaved, with its path and error.
output-job-package-clear-unlisted = Clear the folder deleted nothing: { $why }
# $why is the admission's reason, in English.
output-job-package-not-admitted = the outputs were not admitted for writing: { $why }
output-job-package-root-not-bound = the project folder { $path } is not bound for writing, so nothing was written; open the project again
# $why is where the folder really leads, in English.
output-job-package-outside-run = the output folder { $path } was not written: { $why }
