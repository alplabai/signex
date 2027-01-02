# The Project tab (Project setup section): settings of the project itself.

# Agent journals group (#2253).
project-agent-journals-title = Agent journals
project-agent-journals-keep-in-git = Keep agent journals in git
project-agent-journals-keep-in-git-help = Keeps .signex/agent-*.jsonl in git. Turned off, { -brand-name } lists them in its managed .gitignore block when the project is saved; a journal that is already committed stays tracked.
project-agent-journals-summarise = Summarise agent changes in the commit message
project-agent-journals-summarise-help = Saved with the project; it takes effect once commit messages list agent changes, which a later version adds.
project-agent-journals-lines = Journal size (lines)
project-agent-journals-lines-help = Lines kept per journal. Older lines are dropped from the file; they stay in git history only while the journals are kept in git, otherwise they are discarded.
project-agent-journals-lines-invalid = Enter a whole number from { $min } to { $max }; the stored value is unchanged.

# The Project tab's section list (#1202, #1689-#1693).
project-section-general = General
project-section-parameters = Parameters
project-section-sheets = Sheets
project-section-variants = Variants
project-section-libraries = Libraries
project-section-erc-annotation = ERC and annotation
project-section-version-control = Version control
project-section-schematic-defaults = Schematic defaults
project-section-setup = Project setup
# The section list's group headings (mockup row 29).
project-section-group-project = PROJECT
project-section-group-rules = RULES & DEFAULTS
project-section-group-tracking = TRACKING
# The group of the sections installed extensions add (#3073).
project-section-group-extensions = EXTENSIONS
project-extension-data-unreadable = The project's extension data is not readable by this version of { -brand-name }; the change was not stored.

# General section (mockup row 29).
project-general-help = The project's name, description and the designator standard new parts follow.
project-general-name = Name
project-general-rename = Rename…
project-general-description = Description
project-general-designator-standard = Designator standard
project-general-library-designator = Library designator
# $standards is the picker's choices, joined with a middle dot.
project-general-designator-hint = { $standards }
project-general-designator-newer = Set by a newer { -brand-name } version — kept unchanged
project-general-files = Files
project-general-directory = Directory
project-general-root-schematic = Root schematic
project-general-pcb-file = PCB file
project-general-libraries = Libraries
project-general-show-in-libraries = Show in Libraries

# Project setup section (mockup row 37).
project-setup-help = The board rules and sheet defaults the project was created with. New PCBs and schematics start from these.
project-setup-pcb-rules = PCB rules
project-setup-schematic = Schematic
project-setup-your-profiles = YOUR PROFILES
# The Board rules preview under the PCB rules and Schematic cards (#2997).
project-setup-preview = Board rules preview
project-setup-preview-caption = tracks, via and stack-up

# Row actions shared by the sections' tables.
project-move-up = Move up
project-move-down = Move down

# Parameters section (mockup row 30): the filter, the Title block and Variables groups,
# and renaming a variable in place.
project-parameters-hint = Every sheet inherits these; a sheet's own Title Block value or sheet variable overrides one. A value starting with = is an expression, such as = VCC / 2. Press Enter in a value to check it.
project-parameters-filter = Filter parameters
project-parameters-totals = { $title_block } title block · { $variables ->
    [one] 1 variable
   *[other] { $variables } variables
}
project-parameters-group-title-block = TITLE BLOCK
project-parameters-group-variables = VARIABLES
project-parameters-count = { $count }
project-parameters-sheets-override = sheets override
project-parameters-not-set = Not set
project-parameters-remove = Remove
project-parameters-add = Add
project-parameters-field-title = Title
project-parameters-field-document-number = Document No.
project-parameters-field-rev = Revision
project-parameters-field-date = Date
project-parameters-field-company = Company
project-parameters-field-drawn-by = Drawn By
project-parameters-field-checked-by = Checked By
project-parameters-field-approved-by = Approved By
project-parameters-field-author = Author
project-parameters-field-engineer = Engineer
project-parameters-field-organization = Organization
project-parameters-field-address-1 = Address 1
project-parameters-field-address-2 = Address 2
project-parameters-field-address-3 = Address 3
project-parameters-field-address-4 = Address 4
project-parameter-name-empty = Enter a parameter name.
project-parameter-name-invalid = A parameter name is letters, digits and _, and does not start with a digit.
project-parameter-name-title-block = { $name } is a title block field; choose another name.
project-parameter-name-taken = The project already has a parameter named { $name }.
# A name that is a constant in expressions, `pi` (#2684): under a name box
# being renamed, and after "was not added" in Messages.
project-parameter-name-reserved = { $name } is a constant in expressions, so no expression would read this parameter; choose another name.
project-parameter-not-added-reserved = Parameter { $name } was not added: { $name } is a constant in expressions, so no expression would read it; choose another name.
# Said once when a project that already has such a parameter opens (#2684);
# $project is the project's name.
project-parameter-reserved-on-open = { $project }: the parameter { $name } keeps its value, but expressions read the constant { $name } instead; rename the parameter to use its value.
# Said once when a project opens whose file holds a value this version cannot
# read for a setting (#4210). $file is the project file's name, $setting the
# setting's place in the file (fab_outputs, router_tool_diameter or
# rules.min_slot) and $value the value as the file holds it. Each line names
# the default in use.
project-fab-outputs-unread-on-open = { $file }: this version cannot read the fabrication outputs { $setting } = { $value }, so the default outputs are in use. A save keeps the value as it is until you change the outputs.
project-router-tool-unread-on-open = { $file }: this version cannot read the router tool diameter { $setting } = { $value }, so no router tool diameter is in use and inside corners are not checked. A save keeps the value as it is until a fab tier or profile sets the diameter.
project-min-slot-unread-on-open = { $file }: this version cannot read the min slot { $setting } = { $value }, so no min slot is in use and slots are not checked. A save keeps the value as it is until a fab tier or profile sets the min slot.
# A board that opens or reloads with stored points past its project's board
# coordinate limit (#4227). $items names up to five of them; $more counts
# the rest.
project-board-limit-outside-on-open = { $file }: { $count ->
    [one] 1 item lies
   *[other] { $count } items lie
} outside the board coordinate limit of { $limit } mm from the board file's zero point: { $items }{ $more ->
    [0] {""}
   *[other] {" "}and { $more } more
}. The board opens as it is; an edit that leaves an item outside the limit is refused.
project-board-limit-unread-on-open = { $file }: this version cannot use the board coordinate limit { $setting } = { $value }, so the default limit of 1000 mm from the board file's zero point is in use. A save keeps the value as it is until the limit is set.
# How the board coordinate limit line names an item (#4227). $name is a
# footprint's designator, a room's name, a zone's net, or else a short id.
project-board-limit-part-footprint = footprint { $name }
project-board-limit-part-track = track { $name }
project-board-limit-part-via = via { $name }
project-board-limit-part-zone = zone { $name }
project-board-limit-part-text = string { $name }
project-board-limit-part-arc = arc { $name }
project-board-limit-part-free-pad = free pad { $name }
project-board-limit-part-dimension = dimension { $name }
project-board-limit-part-drawing = drawing { $name }
project-board-limit-part-room = room { $name }
project-board-limit-part-outline = the board outline
project-board-limit-part-origin = the board origin
project-board-limit-part-sketch-point = sketch point { $name }
project-board-limit-part-keepout = keepout { $name }
project-board-limit-part-cutout = cutout { $name }
project-board-limit-part-hole = hole { $name }
project-board-limit-part-v-score = V-score { $name }
project-parameter-rename-references = Sheet text that uses { $name } as a special string, and sheet values named { $name }, keep the old name: they stop showing this value. Press Enter to rename anyway.
# What a project variable's `=` expression evaluates to. $value is the
# result, such as 1.65V.
project-parameter-shows = Shows { $value }
# Why a project variable's `=` expression does not evaluate. $error is the
# reason.
project-parameter-error = Error: { $error }

# Sheets section (#1689).
project-sheets-help = The project lists its sheets in this order. The Sheet N of M in a title block and the order of the project tree follow it. PDF export numbers pages by the sheet hierarchy instead; number child sheets with Tools ▸ Annotation ▸ Number Schematic Sheets.
project-sheets-col-number = Page
project-sheets-page = { $page }
project-sheets-col-name = Name
project-sheets-col-file = File
project-sheets-empty = This project lists no sheets.
project-sheets-defaults-title = New sheets
project-sheets-defaults-help = A sheet added to this project starts with this size, orientation and title block.

# Variants section (#1690).
project-variants-help = A variant decides which parts are fitted. The BOM and the PDF export use the active variant; Base fits every part.
project-variants-col-active = Active
project-variants-col-name = Name
project-variants-base = Base
project-variants-remove = Remove
project-variant-empty = Enter a variant name.
project-variant-too-long = A variant name is at most { $max } characters.
project-variant-invalid = A variant name cannot contain line breaks or control characters.
project-variant-reserved = Base is the variant every project has; choose another name.
project-variant-taken = The project already has a variant named { $name }.
project-variant-unknown = The project has no variant named { $name }.

# Variants section in the Variant Manager layout (#1293).
# The name `+` gives a new variant. $n counts from 1.
project-variants-new-name = Variant { $n }
project-variants-active-caption = Active variant
project-variants-filter = Filter parts (R5, U*, 10k)
project-variants-only-differ = Only rows that differ
project-variants-list-title = Variants
# How many variants the list holds, Base included.
project-variants-count = { $count }
# Pill on the active variant's row, card and column.
project-variants-active = active
project-variants-row-base = { $fitted } / { $total } fitted · reference
project-variants-row =
    { $changes ->
        [one] { $fitted } / { $total } fitted · 1 change
       *[other] { $fitted } / { $total } fitted · { $changes } changes
    }
project-variants-selected = Selected: { $name }
project-variants-rename = Rename
project-variants-delete = Delete
project-variants-base-note = Base is the reference: it cannot be renamed or deleted. Double-click a name to rename it in place.
project-variants-card-parts = Parts
project-variants-card-cost = Cost
project-variants-card-vs-base = vs Base
project-variants-card-fitted = { $fitted } / { $total }
# A card value with no source yet (the cost: no prices).
project-variants-no-value = —
project-variants-reference = reference
project-variants-changes =
    { $changes ->
        [one] 1 change
       *[other] { $changes } changes
    }
project-variants-col-part = Part
project-variants-col-value = Value · Footprint
# After a part's value in the matrix.
project-variants-footprint = · { $footprint }
project-variants-fitted = Fitted
project-variants-not-fitted = Not fitted
project-variants-legend = Cells that match Base stay quiet; only differences are colored.
project-variants-hidden-rows =
    { $hidden ->
        [one] { $differ } of { $total } parts differ in at least one variant. 1 row is hidden by Only rows that differ.
       *[other] { $differ } of { $total } parts differ in at least one variant. { $hidden } rows are hidden by Only rows that differ.
    }
project-variants-no-match = No parts match the filter.
project-variants-no-parts = The project's sheets place no parts.
project-variants-status =
    { $parts ->
        [one] 1 part
       *[other] { $parts } parts
    } · { $variants } variants · { $cells ->
        [one] 1 cell differs
       *[other] { $cells } cells differ
    } from Base
project-variants-status-base =
    { $parts ->
        [one] 1 part · 1 variant
       *[other] { $parts } parts · 1 variant
    }
project-variants-reading = Reading the project's parts…
# $reason is the system's own text for why the read stopped.
project-variants-read-failed = The parts could not be read: { $reason }
project-variants-read-no-root = The parts could not be read: the project has no root sheet.
# $path is the root sheet's file path.
project-variants-read-root-unreadable = The parts could not be read: the root sheet { $path } could not be read.
project-variants-stale = The sheets changed since the parts were read.
project-variants-read-again = Read again
project-variants-empty-title = This project has one variant, Base
project-variants-empty-body = Base fits every part with the values on the schematic. A variant records only what differs from Base: parts not fitted, alternate parts and per-variant values.
project-variants-new-from-base = New variant from Base

# Libraries section (#1691).
project-libraries-help = The libraries this project mounts, in the order the project tree lists them. A read-only library cannot be edited from this project.
project-libraries-col-name = Name
project-libraries-col-location = Location
project-libraries-col-kind = Kind
project-libraries-col-state = State
project-libraries-kind-project = In the project
project-libraries-kind-shared = Shared
project-libraries-kind-global = Global
project-libraries-state-mounted = Mounted
project-libraries-state-read-only = Mounted, read-only
project-libraries-state-missing = Missing
project-libraries-state-not-mounted = Not mounted
# Button on a Missing library row: pick the file where it moved to.
project-libraries-locate = Locate…
project-libraries-import = Import library…
project-libraries-empty = This project mounts no libraries. Right-click the project in the project tree, then Add New to Project ▸ Component Library.

# ERC and annotation section (#1692).
project-erc-annotation-help = Rules and annotation settings stored in this project travel with the project file. A project that stores none uses this machine's Preferences.
project-erc-title = ERC rules
project-erc-stored = This project stores its own ERC rules; they travel with the project file.
project-erc-machine = This project uses this machine's ERC rules (User Default). Store them in the project so they travel with it.
project-erc-unreadable = This project holds ERC rules from a newer version of { -brand-name }; they are kept and not applied.
project-erc-store = Store ERC rules in this project
project-erc-edit-hint = Change a rule's severity in Project ▸ Electrical Rules Check.
project-erc-rule-count = { $count }
project-erc-severity-error = Error
project-erc-severity-warning = Warning
project-erc-severity-info = Info
project-annotate-title = Annotation
project-annotate-undo = Annotate undo
project-annotate-undo-help = How many undo steps one annotate run of this project is. The Preferences default follows this machine's Preferences.
project-annotate-undo-default = Preferences default ({ $value })
project-annotate-undo-project = One step for the whole project
project-annotate-undo-per-sheet = Per sheet

# Version control section (#1693).
project-vcs-help = Version control keeps the project's design files in a Git repository in the project folder. Each commit is a point to compare against or restore from in the History panel.
project-vcs-repository = Repository
project-vcs-repository-present = A Git repository is in the project folder.
project-vcs-repository-absent = The project folder has no Git repository.
project-vcs-repository-checking = Checking the project folder…
project-vcs-enable = Enable Version Control…
project-vcs-auto-commit = Commit every save
project-vcs-auto-commit-help = Each save of a project file is committed to the project's repository. Turned off, saves are not committed; the repository and its history stay as they are.
project-vcs-auto-commit-needs-repo = Enable version control first: the project folder has no Git repository.
project-vcs-pending = Commits in progress: { $count }

# Graphite look (mockup rows 31 and 33).
project-sheets-root = root
project-sheets-missing = missing
project-sheets-add-schematic = Add New ▸ Schematic
project-sheets-preview = Preview
# $size is the sheet size name, such as A4 or ANSI B.
project-sheets-preview-landscape = { $size } landscape
project-sheets-preview-portrait = { $size } portrait
project-sheets-preview-mm = { $width } × { $height } mm
project-libraries-where = Add, remove and rename libraries in the project tree: right-click the project, then Add New to Project ▸ Component Library.

# ERC, version control look (mockup rows 34 and 35).
project-erc-source-machine = User Default
project-erc-source-project = Stored in project
project-erc-source-unreadable = Newer version
project-erc-by-severity = Rules by severity
project-erc-by-severity-caption = (how the { $total } rules are set, not ERC results)
project-erc-tile-error = rules set to Error
project-erc-tile-warning = rules set to Warning
project-erc-tile-info = rules set to Info
project-erc-tile-off = rules turned off
project-erc-open-dialog = Open Electrical Rules Check…
project-vcs-state-present = Present
project-vcs-state-absent = None
project-vcs-state-checking = Checking…
project-vcs-state-folder-missing = Folder not found
project-vcs-status = Status
project-vcs-open-history = Open History panel

# Branch, last commit and author (mockup rows 35 and 39).
project-vcs-branch = Branch
project-vcs-branch-count = { $count ->
    [one] 1 local branch
   *[other] { $count } local branches
}
project-vcs-branch-detached = Detached HEAD
project-vcs-branch-current = current
project-vcs-branch-ahead = { $count } ahead
project-vcs-branch-behind = { $count } behind
project-vcs-branch-ahead-behind = { $ahead } ahead · { $behind } behind
project-vcs-switcher-heading = Local branches
# Messages panel, after a branch switch.
project-vcs-switched = Switched to branch { $branch }. Clean documents were reloaded; documents with edits offer Reload.
# The busy overlay over every window while a branch switch's checkout runs.
project-vcs-switching-title = Switching branch…
project-vcs-switching-branch = To { $branch }
# Messages, once per branch switch, for an action refused while its checkout ran.
project-vcs-switching-refused = Not done: a branch switch was running
project-vcs-switch-unsaved = { $file } has unsaved edits. Save or discard them before switching; { -brand-name } never saves for you.
project-vcs-switch-busy = A save, commit or restore is still running. Try again when it finishes.
project-vcs-switch-unknown = That branch no longer exists.
project-vcs-switch-no-commits = The repository has no commit yet, so there is nothing to switch from.
# $file is a path inside the repository.
project-vcs-switch-held = { $file } is open and differs on that branch. Close it, then switch.
project-vcs-switch-project-unreadable = { $file } is missing or unreadable on that branch, so the project could not reopen. Nothing was changed.
project-vcs-switch-lfs = The Git LFS content of { $file } on that branch is not in this repository. Fetch it with your Git tool, then switch.
# Button under the unsaved-edits notice, for a branch with another project file.
project-vcs-switch-save-and-switch = Save and switch
# Error card: the branch did switch, the project did not follow.
project-vcs-switch-reopen-title = Project not reopened
project-vcs-switch-reopen-failed = The branch was switched, but { $file } could not be reopened: { $why }. Close the project and open it again.
project-vcs-switch-reopen-held = The branch was switched, but { $file } has edits or work still running, so it stayed open with its old content. Save or discard them, then close the project and open it again.
project-vcs-switch-overwrite = Files changed since their last commit would be overwritten. Commit them first.
project-vcs-switch-failed = The branch was not switched: { $why }
# $file is a path inside the repository.
project-vcs-switch-unsafe-path = { $file } on that branch would be written outside the project's files, so the branch was not switched.
# $files is a comma-separated list of paths inside the repository.
project-vcs-switch-not-restored = The branch was not switched, and these files could not be put back: { $files }. Check them before your next commit.
project-vcs-last-commit = Last commit
# After the short commit id, which is drawn in mono: the subject and how long
# ago, as the History panel says it.
project-vcs-last-commit-rest = · { $subject } · { $age }
project-vcs-no-commits = No commits yet
project-vcs-read-failed = The repository could not be read: { $why }
project-vcs-author = Author
project-vcs-author-help = Commits are written as this person. Enter saves it to this repository's git config; left empty, your own git identity applies.
project-vcs-author-placeholder = Name <email>
project-vcs-author-invalid = Write the author as Name <email>.
project-vcs-author-failed = The author was not saved: { $why }

# Schematic defaults (mockup row 36).
project-defaults-help = Unset widths and sizes on every sheet of this project follow these. Leave a field empty for the built-in value.
project-defaults-lines = Lines
project-defaults-text-markers = Text and markers
project-defaults-wire-width = Wire width
project-defaults-bus-width = Bus width
project-defaults-symbol-line-width = Symbol line and pin width
project-defaults-shape-stroke = Shape stroke
project-defaults-text-size = Text size
project-defaults-junction-diameter = Junction diameter
project-defaults-unit-mm = mm
project-defaults-unit-pt = pt
project-defaults-font = Font
project-defaults-wire-line-style = Wire line style
project-defaults-shape-fill = New shape fill
project-defaults-built-in = Built-in ({ $value })
project-defaults-line-solid = Solid
project-defaults-line-dashed = Dashed
project-defaults-line-dotted = Dotted
project-defaults-fill-none = No fill
project-defaults-fill-outline = Outline color
project-defaults-fill-background = Background color
project-defaults-reset = Reset to built-in ({ $value })
# A typed value the field refuses: the stored default stays. $min and $max are
# millimetres.
project-defaults-refused = Not applied: enter { $min } to { $max } mm.
# The same for the text size. $min and $max are points.
project-defaults-refused-pt = Not applied: enter { $min } to { $max } pt.
project-defaults-caption = Grey values are the built-in defaults. An edited field has an accent border and a reset button; an invalid value has a red border, a tinted fill and a warning icon.
project-defaults-preview = Preview
project-defaults-preview-caption = schematic canvas · click a value to edit · empty = built-in
project-defaults-preview-wire = wire { $value }
project-defaults-preview-bus = bus { $value }
project-defaults-preview-line = line { $value }
project-defaults-preview-stroke = stroke { $value }
project-defaults-preview-text = text { $value } pt
project-defaults-preview-junction = ⌀ { $value }
# The larger preview window (mockup rows 31 and 36).
project-preview-expand = Expand preview
project-preview-close = Close
project-preview-hint-values = Click a value on the drawing to edit it · Tab moves to the next · Esc closes
project-preview-hint-sheet = Esc closes
# variant-manager
# The Variant Manager document tab (mockup row 32): its page name in
# "<project> — Variants" and its short kind code in the tab strip.
variant-manager-tab-title = Variants
variant-manager-tab-kind = VAR
variant-manager-settings = Settings…
variant-manager-compare = Compare variants…
variant-manager-open-bom = Open in BOM Studio
# Compare variants (mockup row 59, view d): the button between the two
# sides, its tooltip, a parameter other than the value, the line shown when
# the two sides do not differ, a side the project does not define, the
# footer and its Close.
variant-manager-compare-swap = Swap sides
variant-manager-compare-swap-mark = ⇄
variant-manager-compare-parameter = { $parameter }: { $value }
variant-manager-compare-none = { $from } and { $to } fit every part alike, with the same values.
variant-manager-compare-unknown = The variants cannot be compared: { $reason }
variant-manager-compare-footer =
    { $differences ->
        [one] 1 difference
       *[other] { $differences } differences
    } · parts { $from } → { $to }
variant-manager-compare-close = Close
# Settings… (mockup row 59, "Not-fitted parts on the canvas"): the
# not-fitted style picker's heading, where it is opened from, the note under
# its cards and its Close; each card's number, name and line, the NF mark of
# the "Fitted, marked" preview, and the designator and value of the sample
# part every preview draws. A click on a card chooses the project's style.
variant-manager-settings-heading = Not-fitted parts on the canvas
variant-manager-settings-where = Variant Manager ▸ Settings…
variant-manager-settings-note = One style per project, stored in the project file. Sheets, the board, and SVG and PDF export draw a part that is not fitted in the active variant in it while Cross out not-fitted parts is on (Preferences ▸ Schematic ▸ Display). Click a card to choose; Grey + cross is the default.
variant-manager-settings-close = Close
variant-manager-style-number = { $number }
variant-manager-style-nf-mark = NF
variant-manager-style-preview-designator = R5
variant-manager-style-preview-value = 47k
variant-manager-style-hidden = Hidden
variant-manager-style-hidden-detail = Not drawn; wires end open
variant-manager-style-greyed = Greyed
variant-manager-style-greyed-detail = Drawn faint
variant-manager-style-cross = Cross
variant-manager-style-cross-detail = Normal, crossed out
variant-manager-style-grey-cross = Grey + cross
variant-manager-style-grey-cross-detail = Faint and crossed
variant-manager-style-outline = Outline only
variant-manager-style-outline-detail = Dashed box, no body
variant-manager-style-marked = Fitted, marked
variant-manager-style-marked-detail = Normal with an NF mark
variant-manager-style-delta = Normal + Δ
variant-manager-style-delta-detail = Normal look, Δ badge
variant-manager-duplicate = Duplicate
variant-manager-set-default = Set as default
# Pill on the default variant's row and card.
variant-manager-default = default
# Tooltip of the star that marks the default variant.
variant-manager-default-star = The default variant
# The name Duplicate gives the copy; $n counts from 2 when the first is taken.
variant-manager-copy-name = { $name } copy
variant-manager-copy-name-n = { $name } copy { $n }
# Right pane heading: the selected cell's part in its variant, "R5 in Lite".
variant-manager-detail-in = { $designator } in { $variant }
variant-manager-detail-empty = Click a cell in the matrix to see that part in that variant.
variant-manager-fitting = Fitting in { $variant }
variant-manager-alternate = Alternate…
# Back to the fit the sheets give the part in this variant.
variant-manager-as-on-sheets = As on the sheets
variant-manager-base-fitting = Base fits what the sheets say: change it on the sheets.
variant-manager-overrides = Parameter overrides
variant-manager-col-parameter = Parameter
variant-manager-same-as-base = same as Base
variant-manager-reset = Back to the Base value
variant-manager-overrides-off = A part that is not fitted has no values to override.
variant-manager-other-variants = { $designator } in other variants
# A matrix cell with a value of its own: the kind of value it replaces.
variant-manager-override-value = value
variant-manager-override-footprint = footprint
variant-manager-override-field = override
variant-manager-parameter-value = Value
variant-manager-parameter-footprint = Footprint
variant-manager-settings-unreadable = The project's variant settings could not be read. They are kept as they are and cannot be changed.
# Why a value typed for a part is not stored after the sheets changed, and the
# line under each refusal that names the kept value.
variant-value-part-replaced = Nothing was changed, because { $designator } is another part now than when the value was typed.
variant-value-part-gone = Nothing was changed, because there is no part { $designator } any more on the sheets that were read.
variant-value-kept = The value `{ $value }` typed for { $designator } is kept. Press Esc to drop it; while its box has the cursor, the first Esc only leaves the box.
# Per-channel variant state (#2662): the matrix row of a part on a repeated
# sheet stands for every channel's copy of it. $count is the number of copies.
project-variants-channel-copies =
    { $count ->
        [one] 1 channel
       *[other] { $count } channels
    }
# A cell of that row where the channels disagree.
project-variants-channel-mixed = mixed · { $count } of { $total } not fitted
# The right pane of a channel's copy: its fit in every channel at once.
variant-manager-every-channel = Every channel ({ $count })
variant-manager-fit-every-channel = Fitted in every channel
variant-manager-unfit-every-channel = Not fitted in every channel
variant-manager-every-channel-as-on-sheets = Every channel as on the sheets
# Refusals of the variant part commands (#3038). $designator is a part as
# the Variant Manager lists it, CH2_R5 for a channel's copy.
variant-command-no-part = The project has no part { $designator }.
# $sheets is the variant-sheet-* items joined: the part may be on one of them.
variant-command-part-not-found = Nothing was changed: { $designator } is on no sheet that was read, and { $count ->
    [one] one sheet
   *[other] { $count } sheets
} could not be read: { $sheets }
variant-command-bad-scope = The scope is part or channels.
variant-command-not-repeated = { $designator } is not on a repeated sheet, so it has no other channels.
variant-command-alternate-needs-mpn = An alternate part needs its part number (mpn).
variant-command-no-copy-name = The project has no free name for the copy; name it with value.
# An edit of the whole parts list while some sheets could not be read
# (#4221): nothing is changed. $sheets is the variant-sheet-* items joined.
variant-sheets-unread = Nothing was changed: { $edit ->
    [duplicate] Duplicate variant
   *[channels] an edit of every channel
} needs the parts of every sheet, and { $count ->
    [one] one sheet
   *[other] { $count } sheets
} could not be read: { $sheets }
# The Variant Manager's line while some sheets could not be read (#4221).
variant-sheets-unread-listed = { $count ->
    [one] The parts of one sheet are not listed, because it could not be read: { $sheets }
   *[other] The parts of { $count } sheets are not listed, because they could not be read: { $sheets }
}
# One unread sheet of those lists.
variant-sheet-unreadable = { $path } { $why }
variant-sheet-missing = { $path } is not there
variant-sheet-refused = { $reference } (placed by { $parent }) is outside its folder, so it is not read
# The Alternate part picker (mockup row 208). $part is the part as the canvas
# names it (CH1_C22 on a channel tab), $variant the active variant, $sheet
# the sheet's file and $channel the channel tab shown.
variant-edit-alternate-title = Alternate part
variant-edit-where = { $part } in { $variant } · { $sheet }
variant-edit-where-channel = { $part } in { $variant } · { $channel } tab of { $sheet }
variant-edit-base-part = Base part
# The Base part card's pill: whether the variant fits the part.
variant-edit-fitted-in = Fitted in { $variant }
variant-edit-not-fitted-in = Not fitted in { $variant }
variant-edit-fact-mpn = MPN
variant-edit-fact-manufacturer = Manufacturer
variant-edit-fact-value = Value
variant-edit-fact-footprint = Footprint
variant-edit-fact-pins = Pins
variant-edit-fact-stock = Stock
variant-edit-fact-lifecycle = Lifecycle
variant-edit-search-placeholder = Search the project libraries by MPN, value or manufacturer
variant-edit-same-footprint = Same footprint only
# The candidate list's group headings. $library is the library file.
variant-edit-group-alternates = Library alternates of { $part } in { $library } · { $count }
variant-edit-group-no-row = Library alternates of { $part }: its library row is not in the project libraries
variant-edit-group-found = Search results for "{ $query }" in the project libraries · { $shown } of { $total }
variant-edit-group-found-empty = Type in the search field to look through the project libraries.
variant-edit-reading = Reading the project libraries…
variant-edit-read-failed = The project libraries could not be read: { $why }
variant-edit-unread =
    { $count ->
        [one] 1 project library could not be read.
       *[other] { $count } project libraries could not be read.
    }
# A candidate another variant already uses for the part.
variant-edit-used-in = used in { $variant }
variant-edit-used-in-tip = The { $variant } variant already uses this part for { $part }
# A candidate whose stock the cached prices do not give.
variant-edit-stock-unknown = —
# An alternate's approval in its library row.
variant-edit-status-approved = Approved
variant-edit-status-conditional = Conditional
variant-edit-status-disqualified = Disqualified
# The compare strip: the picked part against the placed one.
variant-edit-pins-match = Pins match
variant-edit-pins-match-detail = { $count } of { $count }, same numbers and names
variant-edit-pins-differ = Pins differ
variant-edit-pins-differ-detail = { $theirs } pins vs { $ours }: numbers or names differ
# The pin whose wiring changes, from the sheet's connectivity: $pin is its
# number, $name its name.
variant-edit-pins-loses-wire = { $theirs } pins vs { $ours }: pin { $pin } ({ $name }) loses its wire
variant-edit-pins-no-wire = { $theirs } pins vs { $ours }: pin { $pin } ({ $name }) has no wire
variant-edit-pins-unknown = Pins not compared
variant-edit-pins-unknown-detail = The library part's symbol could not be read.
variant-edit-same-footprint-head = Same footprint
variant-edit-same-footprint-detail = { $footprint } in Base and in { $variant }
variant-edit-footprint-differs = Footprint differs
variant-edit-footprint-differs-detail = { $theirs } vs { $ours }: the board changes in { $variant }
# The compare strip's cell for a library alternate's stock and lifecycle
# (#3046). $stock is a number of units or "—"; $lifecycle is Active, NRND,
# EOL or Unknown.
variant-edit-supply-head = Stock and lifecycle
variant-edit-supply-stock = Stock { $stock }
variant-edit-supply-lifecycle = Lifecycle { $lifecycle }
variant-edit-gets = { $variant } gets
variant-edit-gets-detail = MPN { $mpn } · value { $value } · footprint { $footprint }
# The scope on a channel tab (mockup rows 208, 209); $first and $last are the
# first and last channel.
variant-edit-scope = Scope
variant-edit-scope-this = This channel only ({ $channel })
variant-edit-scope-all = All channels ({ $first } to { $last })
variant-edit-foot-one-step = Apply is one undo step. Nothing is written until you save the project.
variant-edit-foot-differs = Pins or footprint differ: check the wiring and the board after Apply.
variant-edit-apply = Apply to { $variant }
# Messages line after Apply (#3139): the part by its part number; without
# one, by its value and its library row's internal number ($row), by the
# row's number alone, or by its value alone; with none of them, as the
# alternate part.
variant-edit-alternate-done = { $part } uses { $mpn } in { $variant }.
variant-edit-alternate-done-row = { $part } uses { $value } (row { $row }) in { $variant }.
variant-edit-alternate-done-row-only = { $part } uses row { $row } in { $variant }.
variant-edit-alternate-done-value = { $part } uses { $value } in { $variant }.
variant-edit-alternate-done-unnamed = { $part } uses the alternate part in { $variant }.
# The Edit value popover (mockup row 209).
variant-edit-value-title = Edit value for this variant
variant-edit-value-where = { $part } · { $variant }
variant-edit-value-where-channel = { $part } · { $variant } · { $channel }
variant-edit-parameter = Parameter
variant-edit-base = Base
variant-edit-base-tip = Base value, read-only here
variant-edit-keys = Enter OK · Esc Cancel · one undo step
variant-edit-empty = Type a value, or use Reset to base.
variant-edit-reset = Reset to base
variant-edit-reset-tip = Remove the { $variant } override; { $part } shows { $base } again
variant-edit-parameters-head = Parameters of { $part } · Base value
variant-edit-overridden-in = { $value } in { $variant }
variant-edit-parameters-note = Orange: already overridden in { $variant }. To change the part or its footprint, use Alternate…
# Messages lines after OK and Reset to base. $parameter is the parameter's name.
variant-edit-value-done = { $part } { $parameter } is { $value } in { $variant }.
variant-edit-reset-done = { $part } { $parameter } is the Base value again in { $variant }.
# The same when the edit left the project as it was.
variant-edit-nothing-set = Nothing was set for { $part } in { $variant }: the project was not changed.
# The canvas marks of a part the active variant changes (mockup rows 208,
# 209), and their hover lines.
variant-mark-alt = alt
variant-mark-alt-head = Alternate part in { $variant }
variant-mark-value = Δ
variant-mark-value-head = Value in { $variant }: { $value }
variant-mark-value-hint = Right-click ▸ In variant: { $variant } ▸ Edit value… to change it
variant-mark-base = Base: { $value }
# Tooltips of the Variant Manager cells of an alternate part and of a value.
variant-manager-alternate-tip = Alternate part in { $variant }: { $mpn }
variant-manager-value-tip = Value override in { $variant }
# Compare variants' footer with the cost of a board on each side (#3136,
# mockup row 59 view d). $summary is the differences and parts line, $cost
# the cost line; $boards is the board quantity the parts are priced at, and
# $from and $to each side's cost: an amount with its currency code, or one of
# the words below.
variant-manager-compare-footer-cost = { $summary } · { $cost }
variant-manager-compare-cost =
    { $boards ->
        [one] cost { $from } → { $to }
       *[other] cost per board at { $boards } boards { $from } → { $to }
    }
# A cost that leaves out $count fitted parts with no cached price.
variant-manager-cost-part-unpriced =
    { $count ->
        [one] { $cost } + 1 part unpriced
       *[other] { $cost } + { $count } parts unpriced
    }
# The parts are priced in more than one currency, which are not added up.
variant-manager-cost-mixed = mixed
variant-manager-cost-unpriced = no prices
# Messages line when the part of a Compare variants line is on no sheet of
# the project.
variant-manager-compare-part-gone = { $designator } was not found on a sheet of the project.
# dialog-polish
# The result pill of a project variable's `=` expression that does not
# evaluate (mockup row 30); the reason is in the Error line under the row.
project-parameter-unresolved = ?
# The banner over the Project tab of a project written by a newer version
# (#2904). $format is the format it was written in, such as "snxprj/1.5".
project-read-only-banner = Read-only: this project was written by a newer { -brand-name } ({ $format }). Its changes cannot be saved in this build; edit it in that version.

# Fonts section (#1178, mockup row 205): font files stored with the project.
project-section-fonts = Fonts
project-fonts-help = Font files stored with the project in assets/fonts/, so they travel with it to every machine that opens it.
project-fonts-title = Project fonts
project-fonts-summary = { $families ->
    [one] 1 family
   *[other] { $families } families
} · { $files ->
    [one] 1 font file
   *[other] { $files } font files
}
project-fonts-add = Add font file…
project-fonts-adding = Adding…
project-fonts-empty = No fonts are stored with this project. Add a .ttf, .otf or .ttc file to keep a font that is not installed everywhere with the project.
project-fonts-col-family = Family
project-fonts-col-styles = Styles
project-fonts-col-embedding = Embedding
project-fonts-col-license = License
# What uses the family (mockup row 205): the defaults it is, then how many
# sheet texts are drawn in it.
project-fonts-col-used-by = Used by
project-fonts-used-texts = { $count ->
    [one] 1 text
   *[other] { $count } texts
}
# A family no default names and no sheet text or board string is drawn in.
project-fonts-unused = Not used
# The file count under a family's name.
project-fonts-files = { $count ->
    [one] 1 file
   *[other] { $count } files
}
project-fonts-no-style = Regular
project-fonts-license-placeholder = SPDX id or license file
project-fonts-license-missing = A license is not set for every font. Check that each font's license lets it travel with the project.
project-fonts-remove = Remove from the project; the file stays in assets/fonts/
# The OS/2 embedding permission a font file states.
project-fonts-embedding-installable = Installable
project-fonts-embedding-editable = Editable
project-fonts-embedding-preview-and-print = Preview & print
project-fonts-embedding-restricted = Restricted
project-fonts-dialog-title = Add font file to the project
project-fonts-filter = Font files
# Messages lines of an add.
project-fonts-added = Added { $file } to the project as { $families } ({ $embedding }), stored as { $path }.
project-fonts-license-hint = { $file } names its license: { $license }
project-fonts-refused = { $file } was not added to the project: { $why }
# Why a font file or a font edit was refused; nothing was changed.
project-fonts-not-a-font-file = { $file } is not a .ttf, .otf or .ttc font file
project-fonts-too-large = { $file } is larger than { $mib } MiB, the most a project font may be
project-fonts-unreadable-file = { $file } is not a font this build can read
project-fonts-no-family = the font file names no font family
project-fonts-restricted = { $family } does not allow embedding, so it is not copied into the project
project-fonts-io = { $file } could not be read or copied: { $why }
project-fonts-unread = { $file } is listed but could not be read. Check that the file is readable.
project-fonts-not-a-regular-file = { $file } is not a regular file
# { $path } is where the font would be stored, inside the project folder.
project-fonts-outside-project = { $path } leaves the project folder through a link, so the font is not copied
project-fonts-list-unreadable = The project's font list could not be read. It is kept as it is and cannot be changed.
project-fonts-no-such-family = The project has no font { $family }
project-fonts-license-too-long = A license is at most { $max } characters
project-fonts-bad-path = { $path } is not a file of the project's assets/fonts folder
project-fonts-read-only = This project was written by a newer version and is read-only, so no font is added to it
project-fonts-project-moving = The project folder is being moved or renamed; add the font once that has finished
project-fonts-no-project = { $document } is not an open project or a document of one
project-fonts-project-gone = The project is no longer open
# Default badge and missing file (#3358). The badge marks the family that is
# the Schematic defaults font; the button sets it. New text is placed in it,
# placed text keeps its own font.
project-fonts-schematic-default = Schematic default
project-fonts-use-for-new-text = Use for new text
project-fonts-file-missing = missing
# $standin is the bundled font drawn instead.
project-fonts-missing-note = A font file listed here is not in assets/fonts/. Text in that family is drawn with { $standin } until the file is put back.
# A project font file refused when the project's fonts load (#3358), said in
# Messages. $file is the file, $why one of the reasons below.
project-fonts-not-loaded = { $file } was not loaded as a project font: { $why }
project-fonts-not-loaded-wrong-family = the font inside names { $found }, which is not a family the project lists for this file
project-fonts-not-loaded-reserved = { $family } is a bundled or installed font, and a project font cannot take its name
project-fonts-not-loaded-unreadable = it is not a font this build can read
project-fonts-not-loaded-too-many = a project loads at most { $max } font files
project-fonts-not-loaded-too-many-faces = a font collection loads at most { $max } font faces
project-fonts-not-loaded-too-big = a project loads at most { $mib } MiB of fonts
project-fonts-not-loaded-not-hashed = its name is not the SHA-256 of its content, which Add font file… gives every project font
project-fonts-not-loaded-family-absent = the font inside does not contain the family { $family } the project lists for it, so that name is not registered
# Said only by signex-batch (#4480): the app follows such a link.
project-fonts-not-loaded-link-out = it is reached through a link that leaves the project folder, which a command line run does not follow
# $names, $records and $bytes are the bounds a family name table is read within (#4393).
project-fonts-not-loaded-names-cut = its family names go past what a project font may hold (at most { $names } names per face, { $records } name records of at most { $bytes } bytes each), so not every name it would register can be checked
# Block diagram from the sheet hierarchy (#2968), said in Messages. $path is
# the .snxblk file, $blocks and $connections what it holds, $changes how many
# changes a regenerate found, $reason why nothing was done.
project-block-diagram-generated = Block diagram { $path } generated: { $blocks ->
        [one] 1 block
       *[other] { $blocks } blocks
    }, { $connections ->
        [one] 1 connection
       *[other] { $connections } connections
    }.
project-block-diagram-changes = Block diagram { $path }: { $changes ->
        [one] 1 change
       *[other] { $changes } changes
    } in the hierarchy, not applied yet.
project-block-diagram-applied = Block diagram { $path }: { $changes ->
        [one] 1 change
       *[other] { $changes } changes
    } applied; the layout is kept.
project-block-diagram-in-sync = Block diagram { $path } matches the sheet hierarchy.
project-block-diagram-refused = Block diagram: { $reason }
# Why generate_block_diagram or regenerate_block_diagram did not run or wrote
# nothing. $command is the command id, $name a document or project name,
# $path a file, $format a format token such as "snxblk/2", $reason the
# system's or the reader's own words.
project-block-diagram-no-project = open a sheet of a project first
project-block-diagram-needs-document = `{ $command }` needs the operand `document`
project-block-diagram-not-in-project = `{ $command }` works on a project, and { $name } is not part of an open one
project-block-diagram-no-root = the project { $name } has no root sheet
project-block-diagram-not-snxblk = { $path } is not a block diagram file (.snxblk)
project-block-diagram-open-in-tab = { $path } is open in a tab; close it first, so the run does not write under the open diagram
project-block-diagram-sheet-unreadable = the sheet { $path } could not be read: { $reason }
project-block-diagram-exists = { $path } exists; regenerate it to keep its layout, or pass overwrite=true to replace it
project-block-diagram-unreadable = { $path } could not be read: { $reason }
project-block-diagram-not-written = { $path } was not written: { $reason }
project-block-diagram-changed-since = { $path } was changed, made or removed after the run started, and overwrite=true holds only for the file as it was then; nothing was written. Look at the file, then run the command again
project-block-diagram-read-only = { $path } was written by a newer version ({ $format }) and is read-only here
project-block-diagram-not-run = nothing was written: { $reason }
# The block diagram tab's Re-sync, which merges into the open diagram as an
# undo step. $path is the .snxblk file, $changes how many changes it applied.
project-block-diagram-applied-in-tab = Block diagram { $path }: { $changes ->
        [one] 1 change applied to the open diagram; the layout is kept. Save to keep it.
       *[other] { $changes } changes applied to the open diagram; the layout is kept. Save to keep them.
    }
project-block-diagram-resync-changed = { $path } was edited while Re-sync read the hierarchy; nothing was applied. Run Re-sync again.
project-block-diagram-resync-closed = { $path } was closed while Re-sync read the hierarchy; nothing was applied.
# Blocks whose sheet left the project, left for the review (mockup row 210)
# or by unlink=skip. $blocks is how many.
project-block-diagram-skipped = Block diagram { $path }: { $blocks ->
        [one] 1 block would become unlinked; review it before it changes.
       *[other] { $blocks } blocks would become unlinked; review them before they change.
    }
project-block-diagram-bad-unlink = `unlink` takes apply or skip, not `{ $value }`
# A sheet that would be a block has no document id in its file yet (no build
# has saved it since ids came in, or it is open and its new id is not saved).
# $path is the first such sheet, $count how many.
project-block-diagram-sheet-no-id = { $count ->
    [one] the sheet { $path } has no document id yet; open it and save it, then run again
   *[other] { $count } sheets have no document id yet (the first is { $path }); open and save them, then run again
}
# An open sheet's file is missing (never saved, or deleted) or does not read,
# so its saved id cannot be checked. $path is the file, $reason the OS answer.
project-block-diagram-open-sheet-file-unreadable = the open sheet's file { $path } could not be read ({ $reason }); save the sheet, then run again
# Snippets (#1283), in Messages. $name is the snippet's name, $file its file,
# $items how many objects it holds.
snippet-saved = Snippet { $name } saved to { $file }: { $items } objects
snippet-not-written = Snippet { $name } could not be written to { $file }: { $why }
# $what is the command's menu label, $why the reason.
snippet-refused = { $what }: { $why }

## Why `query_cross_references` (#1273) was refused.
project-cross-refs-document = no sheet to read cross references from: { $reason }
project-cross-refs-not-open = { $name } is not open; open it first (`open_document`)
project-cross-refs-not-a-sheet = `query_cross_references` reads a schematic sheet; this document is not one
project-cross-refs-no-index = the project's net index could not be built; see Messages
project-cross-refs-index-failed = the project's net index could not be built: { $reason }

## The default board text font in the Fonts section (#3379). The badge marks
## the family new board text is placed in; the buttons set or clear it.
project-fonts-board-default = Board default
project-fonts-use-for-board-text = Use for board text
project-fonts-clear-board-default = Clear board default
# $family is the board text font. A board string is drawn in its own font;
# new strings still start in the built-in stroke font.
project-fonts-board-default-note = Board text font: { $family }. New board strings still start in the built-in stroke font; set a string's font in its properties.
project-fonts-board-text-font-unreadable = The project's board text font could not be read. It is kept as it is and cannot be changed.

## A font file copied into the project for an add the project then refused
## (its file held by an extension, #3076) is removed; this says it could not be.
# $path is the copied file, $why the system's reason.
project-fonts-copy-left = { $path } was copied for a font that was not added and could not be removed: { $why }

## A missing font's notice in Messages, the mark on its texts and the hover
## line (#3401, mockup row 205). $family is the font the texts ask for,
## $standin the bundled font drawn instead, $document a sheet's file name,
## $with the font picked to replace it.
project-fonts-locate = Locate font files…
project-fonts-replace = Replace with another font…
project-fonts-show-texts = Show texts
project-fonts-sheet-not-open = { $document } is not open; open it to change its texts
project-fonts-no-texts = No text on { $document } uses { $family } now
# Replace with another font… changes the family on every sheet of the
# project as one undo step (Caner, 2026-12-02, #3401 Q1); $sheets is how
# many sheets changed.
project-fonts-replaced = Texts in { $family } now use { $with } on { $sheets ->
    [one] 1 sheet
   *[other] { $sheets } sheets
}; save the sheets to keep it.
project-fonts-substituted-mark = { $family } missing · drawn with { $standin }
project-fonts-substituted-hover = Font “{ $family }” is missing, so this text is drawn with { $standin }.

## The missing-font notice is one per family across the project, with its
## count (Caner, 2026-12-02, #3401 Q6, mockup row 205). $texts is how many
## texts ask for $family, $sheets on how many sheets.
project-fonts-missing-notice = Font “{ $family }” is missing: it is not installed on this computer and is not one of the project's fonts. { $texts ->
    [one] 1 text
   *[other] { $texts } texts
} on { $sheets ->
    [one] 1 sheet
   *[other] { $sheets } sheets
} { $texts ->
    [one] is
   *[other] are
} drawn with { $standin } until it is found; the files keep the name, and PDF and SVG export use { $standin } too.

## Bold text in a family that has no bold face draws in the family's weight
## nearest bold, $weight (100 to 900), so it keeps its typeface (#4403).
## $italic is "yes" when the text is bold italic and the family lacks the bold
## italic face (its upright bold may be there), else "no". $project is "yes"
## when the face can be added to the project's fonts, "bundled" for a family
## built into Signex (a project font may not take its name, #4435), else "no"
## (install it on the machine). The face name is written out in
## each $italic variant, not selected mid-sentence: a selected word would be
## wrapped in direction-isolation marks and split the phrase.
project-fonts-no-bold-face =
    { $italic ->
        [yes] Font “{ $family }” has no bold italic face: its bold italic text is drawn in the family's weight { $weight }, so it looks lighter than bold. { $project ->
            [yes] Add that face of { $family } to the project's fonts to draw it bold.
            [bundled] { $family } is built in without that face: pick a family that has one to draw it bold.
           *[no] Install that face of { $family } to draw it bold.
        }
       *[no] Font “{ $family }” has no bold face: its bold text is drawn in the family's weight { $weight }, so it looks lighter than bold. { $project ->
            [yes] Add that face of { $family } to the project's fonts to draw it bold.
            [bundled] { $family } is built in without that face: pick a family that has one to draw it bold.
           *[no] Install that face of { $family } to draw it bold.
        }
    }

# Replace leaves symbol body texts as they are: they are changed in the
# library symbol (#4401). $count is how many of them still use $family.
project-fonts-body-texts-kept = { $count ->
    [one] 1 symbol body text still uses { $family }: Replace does not change body texts, so change it in its library symbol.
   *[other] { $count } symbol body texts still use { $family }: Replace does not change body texts, so change them in their library symbols.
}

## A Replace that changed nothing, and why. $why is one of the lines below;
## $path is a sheet, or the system's reason when the sheets could not be read.
project-fonts-no-texts-in-project = No text in the project uses { $family } now
project-fonts-replace-refused = { $family } was not replaced with { $with } on any sheet: { $why }
project-fonts-replace-why-stale = the project's sheets changed while they were read. Try again.
project-fonts-replace-why-read-failed = the sheets could not be read ({ $path }).
project-fonts-replace-why-unreadable = { $path } could not be read, so it may hold texts in this font.
project-fonts-replace-why-busy = { $path } is being saved or moved.
project-fonts-replace-why-read-only = { $path } opens read-only.
project-fonts-replace-why-not-loaded = { $path } could not be loaded.
project-fonts-replace-why-not-changed = { $path } refused the change: it is locked or held, or it could not be edited.

## Add <family> to project (Caner, 2026-12-02, #3401 Q3), and a file the
## project lists in the way of either add, never overwritten (Q8; a file it
## does not list is a leftover and is replaced, Q14). $file is the font file
## added, $path the project's file it would be copied to, $family the
## installed font.
project-fonts-target-exists = { $path } is a font file the project lists, with other content, so it was left as it is and { $file } was not copied.
project-fonts-no-installed-files = No font files of { $family } were found on this computer, so nothing was added; use Add font file… to pick its files

## A project-wide Replace refused because a sheet is also part of another
## open project (Caner, 2026-12-02, #3401 Q11). $path is the sheet, $project
## the other project's name.
project-fonts-replace-why-shared = { $path } is also part of the open project { $project }, whose texts would change with it.
project-fonts-replace-another-project = another project

## Add installed font… (Caner, 2026-12-02, #3401 Q13): the picker of this
## machine's font families. $why is the system's reason.
project-fonts-picker-title = Add installed font
project-fonts-picker-filter = Filter fonts
project-fonts-picker-scanning = Reading this computer's fonts…
project-fonts-picker-empty = No installed font can be added.
project-fonts-scan-failed = The installed fonts could not be listed: { $why }

## A family whose project font file a schematic PDF or PNG export could not
## draw from (#4410): its texts printed in the bundled default font. One line
## per family and reason per export. $max is the most project faces one
## export embeds, $megabytes the most project font data, in MB. The caller
## puts what made the file in front: "PDF export: " in the Export PDF
## dialog, the output's name in an Export Job.
project-fonts-export-not-truetype = Text in { $family } was printed in the bundled default font; its project font file has no TrueType outlines.
project-fonts-export-unreadable = Text in { $family } was printed in the bundled default font; its project font file could not be read.
project-fonts-export-damaged = Text in { $family } was printed in the bundled default font; its project font file is damaged.
project-fonts-export-not-embeddable = Text in { $family } was printed in the bundled default font; its project font file does not allow embedding.
project-fonts-export-no-subsetting = Text in { $family } was printed in the bundled default font; its project font file may only be embedded whole, and an export embeds only the characters it uses.
project-fonts-export-bitmap-only = Text in { $family } was printed in the bundled default font; its project font file allows embedding only bitmaps, not outlines.
project-fonts-export-too-many = Text in { $family } was printed in the bundled default font; the export already embeds { $max } project font faces.
project-fonts-export-too-large = Text in { $family } was printed in the bundled default font; the export already embeds { $megabytes } MB of project font data.
## $weight is the weight the canvas draws the text at, $default the weight
## of the variable font's default instance, the only one an export draws.
project-fonts-export-variable-weight = Text in { $family } that the canvas draws at weight { $weight } was printed in the bundled default font; its project font file is a variable font, and an export draws it only at its default weight, { $default }.
## $weight is the weight of the face bold text was drawn in.
project-fonts-export-no-bold = Bold text in { $family } was printed in its weight { $weight } face, as on the canvas; the project's font files hold no bold face.
## An export before the project's font files were read: one line.
project-fonts-export-not-read = The project's font files were not read yet, so text in its fonts was printed in the bundled default font. Export again once they are read.
## A Messages line, once per Print Preview layout (#4480): a page of the
## preview draws at most so many outline points from the project's fonts,
## and the texts past them are shown in the bundled default font. $count is
## how many such texts the pages drawn so far hold.
project-fonts-preview-past-budget = { $count ->
    [one] Print Preview: a text in the project's fonts is shown in the bundled default font, because its page holds more font outline than the preview draws; the PDF prints it in its font.
   *[other] Print Preview: { $count } texts in the project's fonts are shown in the bundled default font, because their pages hold more font outline than the preview draws; the PDF prints them in their fonts.
}
