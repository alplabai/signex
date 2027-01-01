# New Project dialog (#2232). Engineering numbers are not localised.

# Dialog title.
dialog-new-project-title = New Project

dialog-new-project-name-label = Project name

dialog-new-project-location-label = Location

# Button beside the Location field.
dialog-new-project-browse = Browse…

# Checkbox label; $name is the project name as typed.
dialog-new-project-make-folder = Create "{ $name }" folder

# The same checkbox while the name field is empty.
dialog-new-project-make-folder-unnamed = Create a folder named after the project

dialog-new-project-profile-heading = Start from a profile

dialog-new-project-profile-hint = Sets board rules and sheet defaults. You can change everything later.

# Fab tier cards (#2537): the tier sets the rules; the copper layer count is
# its own stepper on each card.
dialog-new-project-profile-standard-name = Standard

dialog-new-project-profile-standard-blurb = Most fabs at standard pricing.

dialog-new-project-profile-advanced-name = Advanced

dialog-new-project-profile-advanced-blurb = Tighter rules for denser boards.

dialog-new-project-profile-hdi-name = HDI

dialog-new-project-profile-hdi-blurb = Fine-pitch BGAs, laser microvias.

dialog-new-project-profile-custom-name = Custom

dialog-new-project-profile-custom-blurb = Your own rules from scratch.

# The rule line of a tier card; values in mm.
dialog-new-project-card-specs = { $clearance } mm clearance · { $track } mm tracks · { $via }/{ $drill } vias

# The rule line of the Custom card.
dialog-new-project-summary-custom-note = set every value yourself

# Tag on a built-in card the user edited (#2536).
dialog-new-project-card-edited = edited

# A card's pencil button and the menu row that opens the profile editor.
dialog-new-project-card-edit = Edit profile…

# Header of an edited built-in's menu; $name is the card name.
dialog-new-project-card-menu-header = { $name } (built-in, edited)

dialog-new-project-card-duplicate = Duplicate as my profile

dialog-new-project-card-reset = Reset to default

# Caption at the foot of an edited built-in's menu.
dialog-new-project-card-override-note = Your edits are kept as an override with the same id. Reset to default drops them.

# Bar over the fields while a profile is edited; $name is the profile name.
dialog-new-project-edit-bar = Editing { $name }. Change the values below, then save the profile.

# The edit bar's button that stores the values as the profile.
dialog-new-project-edit-save = Save profile

dialog-new-project-customize = Customize settings

dialog-new-project-customize-optional = (optional)

# Section label.
dialog-new-project-pcb-heading = PCB RULES

# Section label.
dialog-new-project-sheet-heading = SCHEMATIC

# The field that mirrors the picked card (#2537).
dialog-new-project-fab-label = Fab tier

dialog-new-project-fab-import = Import rules…

dialog-new-project-fab-note = Generic capability class. Values below are its minimums; any of them can be tightened.

dialog-new-project-fab-note-imported = Rule file loaded. It filled the values below.

# $why is the reason from the rule file parser.
dialog-new-project-import-failed = Rule file not used: { $why }

dialog-new-project-layers-label = Copper layers

dialog-new-project-field-clearance = Clearance

dialog-new-project-field-track = Track width

dialog-new-project-field-via = Via size

dialog-new-project-field-drill = Via drill

dialog-new-project-unit-mm = mm

dialog-new-project-sch-size = Sheet size

dialog-new-project-sch-title-block = Title block

dialog-new-project-sch-title-block-default = { -brand-name } default

dialog-new-project-sch-title-block-none = None

dialog-new-project-sch-designators = Designators

dialog-new-project-preview-heading = PREVIEW

# Bold start of the board line.
dialog-new-project-preview-layers = { $count }-layer

# Rest of the board line; $thickness such as 1.6 mm.
dialog-new-project-preview-board = board, { $thickness } thick

# Sheet line; $paper such as A3 landscape.
dialog-new-project-preview-sheet = { $paper } sheet

dialog-new-project-preview-note = New schematics and PCBs in this project start from these settings. Edit them any time in Project Options.

# The board rules drawing (mockup rows 21 and 22).
dialog-new-project-preview-rules = BOARD RULES
dialog-new-project-preview-rules-hint = click a value to edit
# Under the drawing; both values such as 0.15.
dialog-new-project-preview-rules-line = { $clearance } mm clearance · { $track } mm tracks
dialog-new-project-preview-sheet-heading = SHEET
dialog-new-project-preview-expand = Larger view
dialog-new-project-preview-close = Close
# On the drawing while the drill is not smaller than the via.
dialog-new-project-preview-drill-error = drill ≥ via size
# Captions of the values on the drawing. Engineering shorthand.
dialog-new-project-rule-cap-width = w
dialog-new-project-rule-cap-clearance = clr
dialog-new-project-rule-cap-drill = drill
dialog-new-project-rule-cap-via = ⌀

dialog-new-project-stack-silk-top = Top Silkscreen

dialog-new-project-stack-mask-top = Top Solder

dialog-new-project-stack-prepreg = Prepreg

dialog-new-project-stack-core = Core

dialog-new-project-stack-mask-bottom = Bottom Solder

dialog-new-project-footer-hint = Enter to create · Esc to cancel

dialog-new-project-cancel = Cancel

dialog-new-project-create = Create project

# The steps installed extensions add after the dialog's own page (#3073).
dialog-new-project-next = Next

dialog-new-project-back = Back

dialog-new-project-skip = Skip

dialog-new-project-step-of = Step { $step } of { $count }

dialog-new-project-err-name-empty = Enter a project name.

dialog-new-project-err-name-invalid = A project name cannot contain \ / : * ? " < > | or end with a dot or space.

dialog-new-project-err-location-empty = Choose where to save the project.

dialog-new-project-err-location-missing = The location folder does not exist.

dialog-new-project-err-exists = { $path } already exists. Choose another name or location.

dialog-new-project-err-folder-not-empty = The folder { $path } already exists and is not empty. Choose another name or location.

dialog-new-project-err-not-number = Enter a number in mm.

dialog-new-project-err-range = Use a value from { $min } to { $max } mm.

dialog-new-project-err-drill = Must be smaller than the via size.

# OS folder picker title, from Browse…
dialog-new-project-pick-location-title = Choose the project location

# OS file picker title and filter name, from Import rules…
dialog-new-project-pick-rules-title = Import rules
dialog-new-project-pick-rules-filter = Rule file

# Projects panel, empty-area context menu row that opens this dialog.
dialog-new-project-entry-row = New Project…

dialog-new-project-field-thickness = Board thickness

# Create failed; $why is the reason the file writer gave.
dialog-new-project-err-create-failed = The project was not created: { $why }

# Rule-file problems, shown after "Rule file not used:".
dialog-new-project-err-rules-read = { $path } could not be read ({ $detail }).
dialog-new-project-err-rules-syntax = it is not valid TOML ({ $detail }).
dialog-new-project-err-rules-no-pcb = it has no [pcb] table.
dialog-new-project-err-rules-missing = { $key } is missing from [pcb].
dialog-new-project-err-rules-value = { $key }: { $why }
dialog-new-project-err-rules-too-large = it is larger than { $max } bytes.

# Create button label while the project is being written.
dialog-new-project-creating = Creating…

# Create refused because the same project is already being created.
dialog-new-project-err-create-pending = This project is already being created.

# Messages line and notice when a quit waits for a New Project still being
# written; the app stays open.
dialog-new-project-quit-held = A new project is still being created, so the app was not closed. Try again once it finishes.

# Project Options, Project setup section: the stored section is not usable.
dialog-new-project-setup-unreadable = The project's setup defaults are not readable by this version of { -brand-name }; they are kept unchanged and not applied. Editing a value here replaces that section when you save.

# Placeholders of the name and location fields, shown while they are empty.
dialog-new-project-name-placeholder = Project name
dialog-new-project-location-placeholder = Folder the project goes in

# A Messages line (#4268): New Project saved the queued changes of the rule
# profile the project copies, one of them failed, and the project was made
# without it. Key words first, as a long line is cut. $project is the new
# project's name, $profile the user profile it copied (never the shipped
# one, also after a fallback to it), $why the write's reason.
dialog-new-project-rules-lack-change = New project rules lack a change, check them: "{ $project }" copied "{ $profile }" without a change that was not saved: { $why }

# A Messages line (#4464): the profile the new project copied already had a
# change listed as not saved (Preferences, Rule Profiles), so the project was
# made without it. One line per change, key words first. $project and
# $profile as above; $change is the change in words, as the page lists it.
dialog-new-project-rules-lack-listed-change = New project rules lack a change, check them: "{ $project }" copied "{ $profile }" without a change still listed on its Rule Profiles page: { $change }
# The same line for a listed change a newer saved change of the same rules
# came after: the project holds that newer one, as the page notes.
dialog-new-project-rules-lack-listed-change-overtaken = New project rules lack a change, check them: "{ $project }" copied "{ $profile }" without a change still listed on its Rule Profiles page: { $change }. A newer change of the same rules was saved after it.

# File ▸ Save Project As… (#2908), a copy of an open project in a new
# folder: the dialog title.
dialog-save-project-as-title = Save Project As

# Under the title; $project is the open project's name.
dialog-save-project-as-subtitle = A copy of '{ $project }' in a new folder

# The name the dialog suggests; $name is the open project's name.
dialog-save-project-as-default-name = { $name } copy

# The dialog's primary button, and its label while the copy is written.
dialog-save-project-as-save = Save copy
dialog-save-project-as-saving = Saving…

# What the copy takes.
dialog-save-project-as-note = The copy takes the project's settings and every sheet, board and project library as they are now, with the unsaved edits of open block diagrams, notebooks and Export Jobs. The open project is not changed, and the copy opens beside it.

# The open project was written by a newer version and is read-only here.
# $project is its name; $format is the file version it was written as.
dialog-save-project-as-read-only = '{ $project }' was written by a newer { -brand-name } ({ $format }). The copy is written in this version's format and can be edited here.

# Documents of the project with unsaved edits when the dialog opened, which
# the copy includes while the originals stay unsaved; $count is how many (a
# whole number).
dialog-save-project-as-unsaved =
    { $count ->
        [one] The copy includes the unsaved edits of one document.
       *[other] The copy includes the unsaved edits of { $count } documents.
    }

# The copy could not be written; $why is the reason the writer gave. Nothing
# of the copy is left behind and the open project is unchanged.
dialog-save-project-as-failed = The copy was not saved: { $why }

# The project was written by a newer version, and this version cannot keep
# some of its settings as they are in the file: the copy would leave them out
# or change them. Nothing was written. $keys lists them by their place in the
# project file, separated by commas; $count is how many (a whole number).
dialog-save-project-as-not-kept =
    { $count ->
        [one] This version cannot keep one setting of the project file as it is written: { $keys }. The copy would leave it out or change it. Nothing has been written yet.
       *[other] This version cannot keep { $count } settings of the project file as they are written: { $keys }. The copy would leave them out or change them. Nothing has been written yet.
    }

# The primary button once the dialog names the settings the copy cannot keep:
# it writes the copy without them.
dialog-save-project-as-save-without = Save copy without them

# A Messages line: a picture a sheet of the copy places was not copied with
# it (#3660); the copy was written without it. $file is its path in the
# project; $why is the reason, worded by the image checks.
dialog-save-project-as-picture-left-out = Save Project As: the picture { $file } is not in the copy: { $why }

# A Messages line: a sheet of the copy could not be read, so the pictures it
# places are not in the copy (#3660); the sheet itself is copied as it is.
# $sheet is its path in the project.
dialog-save-project-as-sheet-not-read = Save Project As: { $sheet } could not be read, so the pictures it places are not in the copy
