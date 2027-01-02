# Text inside the panels: History, ERC waivers, Projects, multi-selection,
# Components and the planned panels (#2059).

## History panel
panels-history-no-active-file = Open a schematic, PCB, library, or primitive to see its history.
panels-history-no-repo = This file isn't under version control. Enable from the project's right-click menu.
panels-history-loading = Loading history…
# The file is under version control but has no commits yet.
panels-history-empty = No history yet.
# Under an open folder of a tree panel that holds nothing.
panels-tree-empty = (empty)
# $reason is why reading the history failed, as the version-control tool
# words it.
panels-history-read-failed = History could not be read: { $reason }
# $folder is the full path of the folder that is not there. Also the line in
# Messages.
panels-history-folder-missing = The history cannot be opened because the folder { $folder } cannot be reached. If it is on a removable drive, connect the drive again.
panels-history-restore = Restore this version
# Shown on the restore button when the document has unsaved edits.
panels-history-discard-and-restore = Discard unsaved edits and restore
panels-history-cancel = Cancel
# A pseudo-entry above the commits while the document has unsaved changes.
panels-history-working-tree = Working tree
panels-history-uncommitted = Uncommitted changes
# How long ago a commit was made; $count is a whole number. The unit is
# abbreviated: s seconds, m minutes, h hours, d days, mo months, y years.
panels-history-ago-seconds = { $count }s ago
panels-history-ago-minutes = { $count }m ago
panels-history-ago-hours = { $count }h ago
panels-history-ago-days = { $count }d ago
panels-history-ago-months = { $count }mo ago
panels-history-ago-years = { $count }y ago
# History graph rows. $author is the commit author's name; $age is one of the
# panels-history-ago-* texts.
panels-history-byline = { $author } · { $age }
# Caption of the working-tree row above the commits.
panels-history-working-tree-caption = Working tree · now
panels-history-commit = Commit…
# Pill on the commit the working tree is checked out at (the git term).
panels-history-head = HEAD
# Status letter of a changed file in the commit detail strip.
panels-history-file-modified = M
panels-history-file-added = A
panels-history-file-deleted = D
# Commit detail strip actions.
panels-history-show-differences = Show differences…
panels-history-show-on-board = Show on board / sheet
panels-history-more = More: new branch here, tag, copy SHA
panels-history-new-branch-here = New branch here…
panels-history-tag = Tag…
panels-history-copy-sha = Copy SHA
panels-history-branch-name = Branch name
panels-history-tag-name = Tag name
panels-history-create = Create
# Panel header: how many commits are listed and how many branches hold work
# the current branch lacks. $count is a whole number.
panels-history-commits-one = { $count } commit
panels-history-commits-many = { $count } commits
panels-history-branches-ahead-one = { $count } branch ahead
panels-history-branches-ahead-many = { $count } branches ahead
# $commits and $branches are the two texts above.
panels-history-counts = { $commits } · { $branches }
panels-history-refresh = Refresh history
# Filter chips and search.
panels-history-all-branches = All branches
panels-history-this-file = This file only
panels-history-search = Search commits
panels-history-search-placeholder = Subject, author or SHA
panels-history-no-matches = No commits match these filters.
# The branch chip when HEAD is on a commit and not on a branch.
panels-history-detached = detached
# Branch switcher.
panels-history-branch-switch = Switch branch
panels-history-branch-find = Find or create a branch
panels-history-branch-local = Local branches
panels-history-branch-remote = Remote
panels-history-branch-current = current
panels-history-branch-up-to-date = up to date
panels-history-branch-ahead = { $count } ahead
panels-history-branch-behind = { $count } behind
panels-history-branch-ahead-behind = { $ahead } ahead · { $behind } behind
# Error card when a switch was refused; nothing on disk changed.
panels-history-switch-failed = Branch not switched
# Error card when a new branch or tag could not be created.
panels-history-ref-failed = Branch or tag not created

## ERC panel: per-finding waivers
panels-erc-waive = Waive
panels-erc-waiver-cancel = Cancel
# The status of one stored waiver.
panels-erc-waiver-status-one = waived
# $count is a whole number above one.
panels-erc-waiver-status-many = waives { $count } findings
panels-erc-waiver-status-lapsed = LAPSED: an involved object changed
panels-erc-waiver-status-unmatched = matches no finding
panels-erc-waiver-status-incomplete = ignored: no reason

## Properties of a multi-selection
panels-multi-title = Multi-Selection
# $count is a whole number. The English keeps "objects" for every count.
panels-multi-objects-selected = { $count } objects selected
panels-multi-value = Value
panels-multi-footprint = Footprint
# Do not place: the part is left off the board.
panels-multi-dnp = DNP
panels-multi-in-bom = In BOM
panels-multi-on-board = On board
panels-multi-justify = Justify
panels-multi-justify-left = Left
panels-multi-justify-center = Center
panels-multi-justify-right = Right
panels-multi-rotation = Rotation
# Messages warning; $text is what was typed.
panels-multi-text-not-applied = Properties: the text typed for the selected objects was not applied, because an edit removed one of them. The text was: { $text }

## Net Parameters section of Properties: a name typed but not entered
# Messages warnings; $parameter is the parameter's stored name, $net its net,
# $name what was typed.
panels-net-parameter-name-object-gone = Properties: the name typed for parameter { $parameter } of net { $net } was not applied, because the selected object is no longer on the sheet. The name was: { $name }
panels-net-parameter-name-net-unnamed = Properties: the name typed for parameter { $parameter } of net { $net } was not applied, because the selected object's net no longer has a name. The name was: { $name }

## Projects and Navigator panels
panels-projects-none-open = No project open
# The menu path that opens a project.
panels-projects-open-hint = File > Open to begin
# Branches of a project in the Projects tree.
panels-projects-group-schematics = Schematics
panels-projects-group-pcb = PCB
panels-projects-group-block-diagrams = Block Diagrams
panels-projects-group-notebook = Notebook
panels-projects-group-bom = Bill of Materials
panels-projects-group-outputs = Export Jobs
panels-projects-group-libraries = Libraries
panels-projects-group-settings = Settings
# The group under the PCB row for rooms with no source sheet.
panels-projects-board-rooms = Board rooms
# A room row's area, in square millimetres. $area is the number, already rounded.
panels-projects-room-area = { $area } mm²
panels-navigator-sheets = Sheets
panels-navigator-no-project = No project
# Navigator rows of a sheet that is not a plain page. $name is the sheet's name.
panels-navigator-missing = { $name } (missing)
panels-navigator-unreadable = { $name } (unreadable)
# The sheet was refused (it is not a sheet Signex can place).
panels-navigator-rejected = { $name } (rejected)
# The sheet places itself further down, so it is not opened again.
panels-navigator-cycle = { $name } (cycle)
# The hierarchy is too deep to show this sheet's children.
panels-navigator-not-expanded = { $name } (not expanded)
# Navigator panel (Graphite mockup #54): the filter box, the no-project card and the hint.
panels-navigator-filter = Filter sheets
panels-navigator-no-project-body = Open a project to see its sheet hierarchy.
panels-navigator-open-project = Open Project…
panels-navigator-hint = Click highlights · double-click opens the sheet.
# Shown when no sheet name or file name contains the filter text.
panels-navigator-no-match = No sheet matches the filter.
# $filter is the filter text, $total a whole number.
panels-navigator-no-match-body = Nothing named { $filter } in { $total ->
        [one] { $total } sheet
       *[other] { $total } sheets
    }.
panels-navigator-clear-filter = Clear filter
# A row's sheet number. A whole number.
panels-navigator-sheet-number = { $number }

## Components panel: the details of the selected row
panels-components-details-select = Select a component to see its details.
panels-components-details-loading = Loading…
panels-components-details-no-symbol = No symbol.
panels-components-details-footprint-unreadable = Footprint could not be read.
panels-components-details-no-footprint = No footprint.
# Footprint pick-list entry of the row's own footprint. $name is its name.
panels-components-details-footprint-default = { $name } (default)
# Name of the row's footprint when it could not be read.
panels-components-details-footprint-unnamed = Default
panels-components-details-no-parameters = No parameters.

## Planned panels: what each will do, under its name and the planned note
panels-stub-snippets = Reusable schematic snippets
panels-stub-library = Open a library from the Projects panel to browse it.

# history-show-differences
## History panel: the lines a commit changed in one file (mockup row 39)
panels-history-diff-close = Close
panels-history-diff-loading = Reading the differences…
# $reason is why reading failed, as the version-control tool words it.
panels-history-diff-failed = Differences could not be read: { $reason }
# Lines added and removed; each count is a whole number.
panels-history-diff-counts = +{ $added } −{ $removed }
panels-history-diff-binary = Not a text file, so there are no lines to compare.
# A footprint file whose change is inside a 3D model's data only (#3109).
panels-history-diff-inside-model-data = The change is inside 3D model data; the lines are shown as stored.
panels-history-diff-no-lines = This commit changed no lines of this file.
# $count is how many lines of the differences are listed.
panels-history-diff-truncated = Only the first { $count } lines are shown.
# Where a run of changes starts, in the file before and after the commit.
panels-history-diff-hunk = Line { $old } before, line { $new } after
# Marks in front of an added and a removed line.
panels-history-diff-added-sign = +
panels-history-diff-removed-sign = −
# The To-Do panel (#3505, mockup row 225): the project's tasks, saved in
# the project file.
panels-todo-add = Add a task (Enter)
# The button beside the field: add the typed task linked to the selection.
panels-todo-link = Link the new task to the selection
panels-todo-link-none = Select one object on a sheet or the board of this project to link a task to it
# The two groups of tasks.
panels-todo-group-open = Open
panels-todo-group-done = Done
panels-todo-edit-hint = Enter saves · Esc cancels
panels-todo-delete = Delete task
# A task's link. $object is what the object was called when it was linked
# (a designator), $document the sheet or board it is on.
panels-todo-target = { $object } · { $document }
# The name a link shows for an object that had none when it was linked.
panels-todo-target-unnamed = Object
panels-todo-target-sheet-tip = Open the sheet with { $object } selected
panels-todo-target-board-tip = Open the board with { $object } selected
# A link whose object is gone from the design.
panels-todo-target-gone = { $object } · no longer in the design
panels-todo-target-gone-tip = The linked object is gone. The task stays; delete it when it is done.
# The foot of the panel. $open and $done are whole numbers.
panels-todo-foot = { $open } open · { $done } done
panels-todo-foot-saved = saved with the project
panels-todo-empty-title = No tasks yet
panels-todo-empty-body = Type a task above. Select an object first to link the task to it.
panels-todo-no-project-title = No project open
panels-todo-no-project-body = Open a project to keep its To-Do list.
panels-todo-unreadable = A newer { -brand-name } wrote this project's To-Do list. It is kept as it is and cannot be edited here.
# Why a task edit was refused, in the Messages panel.
panels-todo-refused-empty = A task needs text.
# $max is a whole number.
panels-todo-refused-too-long = A task is at most { $max } characters.
# $why says why, as the app worded it.
panels-todo-refused = The task was not changed: { $why }
panels-todo-refused-unknown = The task was not changed: it is no longer in the project's To-Do list.
# $why is the error the project file's writer gave.
panels-todo-refused-not-stored = The task was not changed: the To-Do list could not be stored ({ $why }).
# The task's project was closed while its text was being edited.
panels-todo-refused-project-closed = The task was not changed: its project is no longer open.
panels-todo-target-not-found = The task's object is no longer on { $document }.
# The Snippets panel (#3141, mockup row 212).
panels-snippets-search = Search snippets
panels-snippets-group-project = Project
panels-snippets-group-library = Library
# A snippet card's caption. $parts, $wires and $labels are whole numbers;
# the net labels are left out when there are none.
panels-snippets-card-counts = { $parts ->
        [one] { $parts } part
       *[other] { $parts } parts
    } · { $wires ->
        [one] { $wires } wire
       *[other] { $wires } wires
    }{ $labels ->
        [0] {""}
        [one] {" · "}{ $labels } net label
       *[other] {" · "}{ $labels } net labels
    }
# A snippet file the panel could not read; $why says why.
panels-snippets-card-unreadable = Could not be read: { $why }
panels-snippets-hint = Drag onto a sheet to place
# The foot of the panel. $count is a whole number.
panels-snippets-foot = { $count ->
        [one] { $count } snippet
       *[other] { $count } snippets
    }
# The foot's right side: which folders the snippets come from. $project and
# $library are 1 when that scope lists a snippet, else 0.
panels-snippets-foot-sources = { $project ->
        [1] { $library ->
            [1] project + 1 library
           *[other] project
        }
       *[other] { $library ->
            [1] 1 library
           *[other] {""}
        }
    }
# The tooltip of the title-bar button that folds every group.
panels-snippets-collapse-all = Collapse all
panels-snippets-empty-title = No snippets yet
panels-snippets-empty-body = Save a selection as a snippet (Edit ▸ Save as Snippet)
# $filter is the search text.
panels-snippets-no-match = No snippet named { $filter }
panels-snippets-reading = Reading snippets…
panels-snippets-dropped-elsewhere = The snippet was released off the sheet; nothing was placed.
# The Active Bar's Reuse Block picker (#3512, mockup row 229): a reuse block is
# a snippet, listed as the Snippets panel lists it.
panels-reuse-block-title = Reuse Block
# The picker's close button tooltip, and its Close button with no block listed.
panels-reuse-block-close = Close
panels-reuse-block-search = Search blocks
# A group caption: $group is the scope name (Project, Library), $count how many.
panels-reuse-block-group = { $group } · { $count }
panels-reuse-block-foot = Same list as the Snippets panel
panels-reuse-block-place = Place
panels-reuse-block-empty-title = No reuse blocks yet
panels-reuse-block-empty-body = Save a selection as a snippet (Edit ▸ Save as Snippet), then place it here.
panels-reuse-block-main-window-only = Reuse Block opens in the main window; show the sheet there to place a block.
# The Favorites panel (#3504, mockup row 224): the components the user
# starred, kept with the user's preferences.
panels-favorites-search = Search favorites
# The heading of the one group, the starred components.
panels-favorites-group = Components
panels-favorites-empty-title = No favorites yet
panels-favorites-empty-body = Star a component in the Components panel to keep it here.
panels-favorites-hint = Place, or drag a row onto a sheet
# $filter is the search text.
panels-favorites-no-match = No favorite matches { $filter }
# A favorite no loaded library has. $library is the library it was starred in.
panels-favorites-gone = Not in a loaded library · was in { $library }
panels-favorites-gone-why = This component is in no loaded library. Load its library again, or remove it from Favorites.
# The foot of the panel. $count is a whole number.
panels-favorites-foot = { $count ->
        [one] { $count } favorite
       *[other] { $count } favorites
    }
# The foot's right side: where the list is kept.
panels-favorites-foot-scope = yours, on this computer
# The star on a row and its hover hint.
panels-favorites-star-add = Add to Favorites
panels-favorites-star-remove = Remove from Favorites
