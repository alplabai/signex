# New PCB and New Schematic setup dialogs, and the user's saved setup
# profiles (#2232). Engineering numbers are not localised.

# Messages panel; $name is the profile name.
setup-profile-saved = Saved the setup profile "{ $name }". It is offered in every project.

# Messages panel; $name is the profile name.
setup-profile-removed = Removed the setup profile "{ $name }".

# Messages panel; $profile is the name the profile had when it was removed, $project the project name.
setup-profile-missing = Project { $project } names the setup profile "{ $profile }", which was removed from your saved profiles. Its stored values are used.

# Heading over the user's saved profile cards.
setup-profiles-heading = Your profiles

# Shown under the heading while no profile is saved.
setup-profiles-none = Save the values below as a profile to use them in every project.

# Button that opens the profile name field.
setup-profile-save-as = Save as profile…

setup-profile-name-placeholder = Profile name

setup-profile-save = Save

setup-profile-cancel = Cancel

# Button under a saved profile's card.
setup-profile-remove = Remove

setup-profile-err-name-empty = Give the profile a name.

# $max is the longest name, in characters.
setup-profile-err-name-too-long = A profile name can be at most { $max } characters.

setup-sheet-orientation = Orientation

setup-sheet-landscape = Landscape

setup-sheet-portrait = Portrait

# Messages panel, when New Schematic runs with no project open.
setup-sheet-no-project = Open a project to add a schematic to it.

# Dialog title.
setup-sheet-title = New Schematic

# The question over the intro of the New PCB and New Schematic dialogs; $project is the project name.
setup-pcb-intro-question = A new board for { $project }
setup-sheet-intro-question = A new sheet for { $project }

# Description under the New PCB question.
setup-pcb-intro = Starting from the project's setup. Every value stays editable after it is made.

# Description under the New PCB question for a project with no saved setup.
setup-pcb-intro-no-setup = This project has no saved setup yet, so pick a profile. Every value stays editable after it is made.

# Description under the New Schematic question.
setup-sheet-intro = Starting from the project's setup. Create asks where to save it; every value stays editable later.

# Primary button of the New PCB dialog.
setup-create-pcb = Create PCB

# Primary button of the New Schematic dialog; it opens the file dialog.
setup-create-sheet = Create schematic…

# Note under the New PCB preview.
setup-pcb-preview-note = The board opens unsaved. Nothing is written until you save it.

# Inline confirm under a saved profile's card; $name is the profile name.
setup-profile-remove-confirm = Remove "{ $name }" from your profiles? Projects that use it keep their own values.

# The confirm's button that keeps the profile.
setup-profile-keep = Keep

# Under the profile name field when a rule value is not valid.
setup-profile-err-rules = Fix the values marked below before saving them as a profile.

# Messages panel; $why is the reason the settings file was not written.
setup-profile-write-failed = The setup profile change was not saved, so it was undone: { $why }

# Messages panel at start-up; $count is how many saved profiles are not offered.
setup-profiles-skipped = { $count ->
    [one] One saved setup profile could not be read and is not offered. It is kept in your settings unchanged.
   *[other] { $count } saved setup profiles could not be read and are not offered. They are kept in your settings unchanged.
}

# Messages panel; $project is the project name.
setup-profile-missing-unknown = Project { $project } names a setup profile that was removed or is not among your saved profiles. Its stored values are used.

# Messages panel; $project is the project name.
setup-project-closed = Project { $project } was closed, so its New PCB or New Schematic dialog was closed and nothing was made.

# Messages panel; $why is why a free Sheet<n> name could not be found.
setup-sheet-name-failed = New schematic sheet: no free sheet name could be found, so nothing was made: { $why }

# Messages panel after Edit profile... on a built-in (#2536); $name is the card name.
setup-profile-edited = Saved your edits to the built-in profile "{ $name }". Reset to default drops them.

# Messages panel after Reset to default; $name is the card name.
setup-profile-reset = Reset the built-in profile "{ $name }" to its shipped values. Projects keep the values they copied.

# Messages panel after Rename; $old and $name are the names before and after.
setup-profile-renamed = Renamed the setup profile "{ $old }" to "{ $name }".

# Messages panel after Duplicate; $name is the new profile's name.
setup-profile-duplicated = Saved a copy as the setup profile "{ $name }".

# Rows of a saved profile's menu.
setup-profile-rename = Rename
setup-profile-duplicate = Duplicate
setup-profile-delete = Delete

# Name a duplicate starts from; $name is the source profile's name.
setup-profile-copy-name = { $name } copy

# Under the Rename field when another saved profile has the name.
setup-profile-err-name-taken = Another saved profile already has this name.

# Caption of a saved profile in the New PCB row: copper layers, clearance / track (mm).
setup-profile-ucard-pcb = { $layers }L · { $clearance }/{ $track }

# Caption of a saved profile in the New Schematic row: sheet size and designator standard.
setup-profile-ucard-sheet = { $paper } · { $designators }

# New PCB form: the via size and drill on one row.
setup-field-via-pair = Via size / drill

# Summary row of New PCB / New Schematic when the project saved a setup (#2538).
setup-summary-heading = From project setup:

# The PCB summary; $profile is the profile name, values in mm.
setup-summary-pcb = { $profile } · { $layers } layers · { $clearance } mm clearance · { $track } mm tracks

# The schematic summary; $paper such as A4 landscape, $block the title block, $designators the standard.
setup-summary-sheet = { $paper } · { $block } · { $designators }

# New Project: the folded "Customize settings" header's value line.
setup-customize-summary = { $clearance } mm clearance · { $sheet } · { $designators }

setup-summary-block-default =Signex default title block

setup-summary-block-none = No title block

# The summary row's button that unfolds the profile cards.
setup-summary-other = Use another profile…

# The same button while the cards are unfolded: folds them and takes the project's setup back.
setup-summary-keep = Keep project setup

## Project and sheet templates (mockup row 216).

# New Project: the Start from switch, its two choices and the caption beside it.
setup-start-from = Start from
setup-start-profile = Profile
setup-start-template = Template
setup-start-caption = A template brings a saved project's settings and its first sheet's frame; a profile brings the setup only.

# Group headings of the template cards.
setup-templates-built-in = Built-in
setup-templates-this-project = This project
setup-templates-library = Library templates

# Caption at the right of the Library templates heading.
setup-templates-library-caption = from the open libraries

# A group while the template folders are read.
setup-templates-reading = Reading templates…

# A group with nothing in it.
setup-templates-none-project = No project templates in the open libraries
setup-templates-none-sheet-here = No sheet templates in this project
setup-templates-none-sheet-library = No sheet templates in the open libraries

# Under the cards when a template folder could not be read; $why says which and why.
setup-templates-unreadable = Some templates could not be read: { $why }

# The blank cards, first in the Built-in group, and their captions.
setup-template-blank-project = Blank project
setup-template-blank-project-sub = one blank sheet · the default setup
setup-template-blank-sheet = Blank sheet
setup-template-blank-sheet-sub = project sheet setup

# Captions of a saved template's card.
setup-template-project-sub = settings and first sheet frame
setup-template-sheet-sub = frame, title block and sheet parameters

# Heading of the template preview column.
setup-template-preview = Preview

# Where the picked template comes from, under its name in the preview.
setup-template-kind-built-in = Built-in
setup-template-kind-project = Project template
setup-template-kind-library = Library template

# Notes under the preview.
setup-template-note-project = The new project takes the template's settings, and its first sheet takes the template's frame. Nothing is written until you click Create project.
setup-template-note-sheet = Create asks where to save the sheet, then writes it with the template's frame.

# Title of Add New ▸ Schematic from template...
setup-sheet-template-title = New Schematic from template
