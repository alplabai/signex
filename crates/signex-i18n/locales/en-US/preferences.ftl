# Preferences dialog.

# Label of the Preferences checkbox that lets a local agent connect.
preferences-agent-connections-label = Allow agent connections

# Help text under that checkbox.
preferences-agent-connections-help = When on, { -brand-name } listens for agents running as you on this computer, through a socket only you can open. An agent names its document and edits it without changing your tab, selection or tool; every request it makes is listed in Messages. Turning this off closes the socket and drops its connections. Off by default.

# Title of the confirm an extension opens to ask the person to turn agent
# connections on. Its body is the help text above.
preferences-agent-connections-ask-title = Allow agent connections?

# The confirm's button that turns agent connections on.
preferences-agent-connections-ask-turn-on = Turn on

# Messages line when an extension asks again after the person cancelled the
# confirm this session: nothing opens, and the line says where the setting is.
preferences-agent-connections-ask-refused = An extension asked again to turn on agent connections. You cancelled that question earlier, so it is not shown again this session. To turn them on, use Preferences ▸ System ▸ General ▸ Allow agent connections.

# Label of the Mouse wheel setting (Zoom or Scroll).
preferences-wheel-mode-label = Mouse wheel

# Help text of the Mouse wheel setting.
preferences-wheel-mode-help = Zoom: the mouse wheel zooms the canvas. Scroll: the wheel and a two-finger scroll pan vertically, Shift + wheel pans horizontally, and Ctrl/Cmd + wheel or a pinch zooms. Default: Zoom.

## Theme page.

# Page heading.
preferences-theme-heading = Theme

# Line under the heading.
preferences-theme-intro = Colors, density and canvas text. Changes preview live; Apply keeps them.

# Section label over the theme cards, shown in capitals.
preferences-theme-application = APPLICATION THEME

# Theme names are product names: Graphite is the name of the look.
preferences-theme-light-name = Graphite Light
# Tag on the light theme's card: it is the default theme.
preferences-theme-light-tag = Default
preferences-theme-light-description = Warm paper canvas, graphite ink, copper accent.

preferences-theme-dark-name = Graphite Dark
# Tag on the dark theme's card.
preferences-theme-dark-tag = Dark
preferences-theme-dark-description = Low-glare charcoal for long routing sessions.

## Dialog shell.

# Placeholder of the search field above the page list.
preferences-search = Search preferences

# Dialog subtitle: the open page's group, then the page.
preferences-subtitle = { $group } / { $page }

# Footer pill while there are changes not applied yet.
preferences-unsaved = Unsaved changes

# Footer note while a save of the keyboard shortcuts is being written.
preferences-keymap-saving = Saving…

# Footer hint on the Appearance page.
preferences-theme-preview-hint = Theme changes preview live

# Footer button: sets every setting on the open page back to its default.
# Nothing is saved until Apply or OK.
preferences-restore-defaults = Restore defaults

# Page names in the page list.
preferences-page-theme = Appearance
preferences-page-keyboard = Keyboard shortcuts
# The page of graphical editing options (selection, dragging, paste).
preferences-page-editing = Editing
preferences-page-annotation = Annotation
# The library of named electrical rule check (ERC) rule sets.
preferences-page-rule-profiles = Rule Profiles
# API keys of part distributors.
preferences-page-distributors = Distributor APIs
# The component classes a new library starts with.
preferences-page-component-classes = Component Classes

# Page groups: the name in the subtitle, and the heading (in capitals) over
# the group in the page list.
preferences-group-system = System
preferences-group-system-heading = SYSTEM
preferences-group-schematic = Schematic
preferences-group-schematic-heading = SCHEMATIC
# Rule checking.
preferences-group-validation = Validation
preferences-group-validation-heading = VALIDATION
preferences-group-library = Library
preferences-group-library-heading = LIBRARY

## Graphite views (#2225)
preferences-appearance-ui-font = UI Font
preferences-appearance-ui-font-help = Applies to all panels and menus. Requires restart.
preferences-appearance-grid-style = Grid Style
preferences-appearance-schematic-grid-style-help = Appearance of snap points on the schematic canvas.
preferences-appearance-fast-grid-1 = Fast grid 1
preferences-appearance-fast-grid-1-help = Snap grid set by the Fast grid 1 command, in mm. Cycle fast grid steps between the two fast grids. Default 1.27 mm (50 mil).
preferences-appearance-fast-grid-2 = Fast grid 2
preferences-appearance-fast-grid-2-help = Snap grid set by the Fast grid 2 command, in mm. Default 2.54 mm (100 mil).
preferences-appearance-fast-grid-unit = mm
preferences-appearance-fast-grid-refused = Preferences were not saved. Fast grid { $number }: { $reason }.
preferences-appearance-fast-grid-below-minimum = { $value } mm is finer than the 1 nm (0.000001 mm) minimum
preferences-appearance-gpu-render = GPU Render (experimental)
preferences-appearance-gpu-render-help = Draw the PCB canvas on the GPU (shader) instead of the CPU. Applies immediately.
preferences-appearance-antialiasing = Anti-aliasing (MSAA 4x)
preferences-appearance-antialiasing-help = Smooth the edges of canvas shapes. Applies after restart.
preferences-appearance-symbol-grid-size = Default Grid Size
preferences-appearance-symbol-grid-size-help = Applied when a symbol library is first opened. Can be changed per-library from the canvas status bar.
preferences-appearance-symbol-grid-style-help = Appearance of snap points on the symbol editor canvas.
preferences-appearance-pin-selection = Pin Selection
preferences-appearance-pin-selection-help = How a click selects a pin on the symbol editor canvas — the pin body only, or its name and number labels too.
preferences-appearance-ui-scale = Interface scale
preferences-appearance-ui-scale-help = Scales text, panels, menus and dialogs on top of the display scale. Applied to every window when you save.
preferences-appearance-text-size = Text size
preferences-appearance-text-size-help = The size of text, and the spacing around it. Some parts of the app follow it now and the rest will in coming updates. Shown while you choose; kept when you save.
# Readout beside the Text size slider. $px is a whole number of pixels.
preferences-appearance-text-size-value = { $px } px
preferences-appearance-zoom-speed = Zoom speed
preferences-appearance-zoom-speed-help = How far one mouse-wheel notch, or a middle-button drag, zooms on the schematic, PCB, symbol and footprint canvases.
preferences-appearance-trackpad-pan = Two-finger scroll pans
preferences-appearance-trackpad-pan-help = When on, a two-finger trackpad scroll pans the schematic, PCB, symbol and footprint canvases instead of zooming them. Pinching and Ctrl/Cmd + scroll still zoom, and a mouse wheel notch still zooms. Off by default.
preferences-appearance-remember-geometry = Remember window size and position
preferences-appearance-remember-geometry-help = When on, { -brand-name } reopens the main window at the size and position it had when you last closed it. Off by default.
preferences-appearance-window-buttons = Window buttons
preferences-appearance-window-buttons-help = Where minimize, maximize and close sit. Automatic follows your system.
preferences-appearance-restart-note = Takes effect after restart.

## Keyboard shortcuts (#2057)
# Column headers shared by the Keyboard Shortcuts sheet and the preferences table.
keymap-col-action = Action
keymap-col-shortcut = Shortcut
# Names of the command groups, over the groups of the preferences table.
keymap-group-general = General
keymap-group-schematic = Schematic
keymap-group-pcb = PCB
keymap-group-3d = 3D
# Where a shortcut applies.
pref-keymap-context-global = Global
pref-keymap-context-schematic = Schematic
pref-keymap-context-footprint = Footprint
pref-keymap-context-pcb = PCB
pref-keymap-context-library = Library
pref-keymap-context-modal = Modal
pref-keymap-context-text-input = Text Input
pref-keymap-context-command-palette = Command Palette
pref-keymap-context-placement = Placement
pref-keymap-intro = Configure keyboard shortcut profiles. Command names and categories come from { -brand-name } command metadata.
# Banner when the saved shortcuts file could not be loaded. { $location } is its path, { $error } the reason.
pref-keymap-load-error = Your saved keyboard shortcuts could not be loaded from { $location } — { $error }. The built-in profiles are in use for this session and that file has not been changed. Saving from this pane overwrites it, so the original is kept beside it as a .bak file.
# Stands for the path of the shortcuts file when it is not known.
pref-keymap-usual-location = its usual location
# { $path } is where the backup of the previous shortcuts is kept.
pref-keymap-backup = A backup of your previous keyboard shortcuts is kept at { $path }.
pref-keymap-restore = Restore from backup
pref-keymap-discard-backup = Delete the backup
# Profile picker.
pref-keymap-profile = Profile
# { $count } is the number of bindings of the active profile.
pref-keymap-bindings = { $count } bindings
pref-keymap-no-profile = No active profile
# { $name } is the profile's name.
pref-keymap-profile-built-in = { $name } (built-in)
pref-keymap-profile-custom = { $name } (custom)
pref-keymap-create = Create
pref-keymap-delete = Delete
pref-keymap-import = Import
pref-keymap-export = Export
# Status line under the profile picker.
pref-keymap-conflict-one = 1 conflict in active profile
# { $count } is the number of conflicts, more than one.
pref-keymap-conflicts = { $count } conflicts in active profile
pref-keymap-no-conflicts = No conflicts detected in active keyboard shortcuts.
pref-keymap-search = Search shortcuts…
# Column headers of the table.
pref-keymap-col-category = Category
pref-keymap-col-command = Command
pref-keymap-col-context = Context
pref-keymap-col-state = State
pref-keymap-empty = No shortcuts are defined in the active profile.
# { $query } is what the user typed in the search box.
pref-keymap-no-match = No shortcuts match “{ $query }”.
# What a row's State column says.
pref-keymap-state-invalid = Invalid
pref-keymap-state-unbound = Unbound
pref-keymap-state-reserved = Reserved by macOS
pref-keymap-state-conflict = Conflict
pref-keymap-state-editable = Editable
pref-keymap-state-create-custom = Create custom
pref-keymap-state-gesture = Gesture
# A fixed key of the app claims this stroke first. { $action } names that key's action.
pref-keymap-overridden = Overridden by { $action }
pref-keymap-edit = Edit
# Chord recorder card.
pref-keymap-recorder-title = Edit Shortcut
# The empty recording box once recording has stopped; it names the Record button.
pref-keymap-recorder-hint = Press Record, then type a shortcut
# The empty recording box while it records (after Clear, for one).
pref-keymap-recorder-waiting = Press a keystroke to record it
pref-keymap-recorder-help = Press the exact keystroke to record it. ESC is recorded as a key; use Cancel to close.
pref-keymap-recording = Recording
pref-keymap-recorded = Recorded
pref-keymap-current = Current
pref-keymap-stop = Stop
pref-keymap-record = Record
pref-keymap-cancel = Cancel
pref-keymap-clear = Clear
pref-keymap-ok = OK
# { $display } is the recorded stroke, { $action } the action of the fixed key that takes it.
pref-keymap-claimed = { $display } is claimed by { $action } and will never reach this binding.
# The status line under the profile row (#3050). { $error } is the reason
# the action failed, { $path } a file path.
pref-keymap-status-switch-failed = Could not switch profile: { $error }
pref-keymap-status-created = Created a custom profile draft.
pref-keymap-status-create-failed = Could not create profile: { $error }
pref-keymap-status-deleted = Deleted the custom profile draft.
pref-keymap-status-delete-failed = Could not delete profile: { $error }
pref-keymap-status-imported = Imported a custom keyboard shortcut profile.
pref-keymap-status-import-failed = Could not import keyboard shortcuts: { $error }
pref-keymap-status-exported = Exported keyboard shortcuts to { $path }.
pref-keymap-status-export-failed = Could not export keyboard shortcuts: { $error }
pref-keymap-status-restore-unreadable = Could not restore from the backup: { $error }. Both files were left as they are.
pref-keymap-status-restore-writing = Could not restore from the backup: a save of the keyboard shortcuts is still being written. Try again when it finishes.
pref-keymap-status-restore-no-config = Could not restore from the backup: there is no config directory to write to.
pref-keymap-status-restore-write-failed = Could not restore from the backup: the profiles were read but could not be written ({ $error }).
# { $kept } is pref-keymap-status-restored-kept or nothing; { $reset } is
# pref-keymap-status-restored-reset or nothing.
pref-keymap-status-restored = Keyboard shortcuts restored from the backup.{ $kept }{ $reset }
pref-keymap-status-restored-kept = { " " }The shortcuts file it replaced was kept as { $path }.
# { $profile } is the id of the profile the backup named as active.
pref-keymap-status-restored-reset = { " " }The backup's active profile "{ $profile }" no longer exists, so a built-in one is active.
pref-keymap-status-backup-deleted = Deleted the keyboard-shortcuts backup at { $path }.
pref-keymap-status-backup-delete-failed = Could not delete the backup at { $path }: { $error }.
pref-keymap-status-backup-gone = The backup at { $path } is no longer there, so nothing was changed.
pref-keymap-status-no-backup-restore = There is no keyboard-shortcuts backup to restore from.
pref-keymap-status-no-backup-discard = There is no keyboard-shortcuts backup to discard.
pref-keymap-status-record-first = Record at least one keystroke before applying.
pref-keymap-status-invalid-shortcut = Invalid shortcut: { $error }
pref-keymap-status-fix-invalid = Fix invalid keyboard shortcuts before saving.
# { $kept } is pref-keymap-status-saved-kept or nothing.
pref-keymap-status-saved = Keyboard shortcuts saved.{ $kept }
pref-keymap-status-saved-kept = { " " }The previous file was kept as { $path }.
pref-keymap-status-backup-failed = Could not save keyboard shortcuts: the existing file could not be backed up first, so it was left untouched rather than overwritten ({ $error }).
pref-keymap-status-save-failed = Could not save keyboard shortcuts: { $error }
# Reload from disk (#3325).
pref-keymap-status-reloaded = Keyboard shortcuts reloaded from the file on disk.
pref-keymap-status-reload-failed = Could not reload keyboard shortcuts: { $error }. The edits on this page were kept.
pref-keymap-status-reload-writing = Could not reload from disk: a save of the keyboard shortcuts is still being written. Try again when it finishes.
# The button of the not-saved banner, and the question it asks while the
# page has unsaved edits (Cancel is dialog-button-cancel).
pref-keymap-reload = Reload from disk
pref-keymap-reload-confirm = Discard your unsaved shortcut changes and load the file from disk?
pref-keymap-reload-confirm-yes = Reload
# Logged to Messages when Signex quit while the shortcuts write still ran;
# $seconds is how long it waited.
pref-keymap-quit-not-saved = Keyboard shortcuts were not saved: the write was still running { $seconds } s after quit.
# Logged to Messages when a quit waited for the shortcuts write and it did
# not save: Signex stays open and asks (#3325).
pref-keymap-quit-kept = Exit: the keyboard shortcuts were not saved; { -brand-name } stays open with the edits
# Value beside the zoom speed slider. $percent is a whole number.
preferences-appearance-zoom-step-value = { $percent }% per notch

## Schematic ▸ Editing (#2058)
preferences-move-keeps-wires = Keep wires connected when moving
preferences-move-keeps-wires-help = When on, moving, rotating or mirroring symbols, child sheets or sheet pins (drag, Move, Move By, align, rotate, mirror) drags the wires on their pins along, adding a bend where needed to keep them horizontal or vertical. A net check afterwards keeps this from changing connectivity beyond what a plain move, rotate or mirror would do; a pin that cannot be kept connected moves alone and is reported in the Messages panel. When off, only the selected items move or turn and attached wires stay where they were. Hold Alt through one drag to do the opposite for that drag only; the Drag with connections command (G in the Classic profile) drags the picked object with its wires whatever this says.
preferences-net-hover = Show net info on hover
preferences-net-hover-help = When on, resting the pointer on a wire, pin or label for a moment shows a card with the net's name, its net class and the pins on it with the sheet each is on. Turn it off if the card gets in the way while you edit.
# Edge pan (#2872): the board, sheet, footprint and symbol canvases.
preferences-edge-pan = Pan at the canvas edge
preferences-edge-pan-help = When on, while a tool is armed or you drag or move something, holding the pointer near an edge of the canvas moves the view that way, faster the closer the pointer is to the edge. Moving the pointer onto a panel stops it; the tool stays armed.
preferences-edge-pan-speed = Edge pan speed
preferences-edge-pan-speed-help = How fast the view moves with the pointer at the very edge of the canvas.
preferences-edge-pan-speed-slow = Slow
preferences-edge-pan-speed-medium = Medium
preferences-edge-pan-speed-fast = Fast
preferences-drag-direction = Select by drag direction
preferences-drag-direction-help = When on, dragging a selection box from left to right selects only what the box fully contains, and from right to left selects everything the box touches. When off, the Inside / Touching selection mode (Shift+S cycles it) decides for both directions; while on, that mode is not used for box selection.
preferences-increment-step = Increment step
preferences-increment-step-help = How far the trailing number of a text moves each time it is repeated: placing the label D0 again and again gives D1, D2, ... with a step of 1, and Paste Array offers the same step. A negative step counts down; a number at the start or middle of a text is left alone.
preferences-paste-designators = Designators on paste
preferences-paste-designators-help = What pasted parts are called. Keep unless taken, the default, keeps each designator the project does not use yet and gives a taken one the next unused number of its prefix; R? stays R?. Keep leaves the designators of the copy as they were (duplicates stay until Annotate runs). Reset turns them into R?, U?, ... for Annotate to number. Next free number gives each part the next unused number of its prefix in the project. Applies to Paste, Smart Paste, Duplicate, rubber-stamp copy and Paste Array; the units of one part always stay one part.
preferences-autosave = Autosave recovery copies
preferences-autosave-help = When on, { -brand-name } keeps a recovery copy of each schematic, PCB, symbol, footprint, component, project, block diagram and Export Job with unsaved changes about once a minute. The copy is a separate file in the { -brand-name } config folder (recovery); your own file is never touched by it. The copy is removed when you save the document, close it without keeping the changes, or quit with Discard All, even if you turn this off first. Off by default.

## Schematic ▸ Annotation
preferences-annotate-undo = Annotate undo
# $undo is the Undo shortcut, such as "Ctrl+Z". The two choices are named as
# preferences-annotate-undo-project and preferences-annotate-undo-per-sheet read.
# Each choice written exactly as its label reads is shown in bold; a choice
# worded differently (an inflected form) stays plain.
preferences-annotate-undo-help = How many undo steps one annotate run is. One step for the whole project reverts every sheet the run touched together, from whichever sheet { $undo } is pressed on. Per sheet undoes each sheet on its own. Applies to the next annotate run.

## Schematic ▸ Display
# The page of how the schematic is drawn.
preferences-page-schematic-display = Display
preferences-section-schematic-display = Schematic — Display
preferences-symbol-body-fill = Fill symbol bodies
preferences-symbol-body-fill-help = When on, the closed rectangles, polygons and circles that form a symbol's body are drawn filled: on the canvas, in the symbol previews, and in PDF, SVG and print. Pins, text and open lines are never filled, and power ports are not filled. A body shape the symbol fills itself keeps its own fill.
# Label of the swatch: the colour symbol bodies are filled with.
preferences-symbol-body-fill-colour = Fill color
preferences-symbol-body-fill-colour-help = A soft tint of the theme unless you pick a color. Reset to Default goes back to the theme's tint.
# A part marked DNP, or not fitted in the active variant.
preferences-cross-out-not-fitted = Cross out not-fitted parts
preferences-cross-out-not-fitted-help = When on, a part marked DNP or not fitted in the active variant is drawn greyed with a cross over its body: on the canvas and in PDF, SVG and print, where the printed variant decides. Its designator and value stay as they are.

# prefs-rules-library
# Beside the On / Off control of the rule whose severity the pin connection
# matrix sets; in Rule Profiles it opens the matrix tab.
preferences-rules-matrix-link = Severity set in the matrix
## PCB ▸ PCB Defaults (#2868)
# The page of what a new board dimension starts from.
preferences-page-pcb-defaults = PCB Defaults
preferences-group-pcb = PCB
preferences-group-pcb-heading = PCB
preferences-section-pcb-dimensions = PCB — New Dimensions
preferences-pcb-dimensions-help = Each new project starts with these as its dimension defaults, and the dimensions you place in it start from them. Projects already made keep their own; a dimension's Properties change it afterwards.
## PCB ▸ Display (#2514)
# The page of how the board is drawn.
preferences-page-pcb-display = Display
preferences-section-pcb-display = PCB — Display
preferences-pcb-dim-others = Dim other nets
preferences-pcb-dim-others-help = While a net is highlighted, or while you route, drag, move or place copper, the copper of every other net is drawn this much fainter; the nets you are working on stay at full brightness. The schematic uses the same amount for the rest of a sheet after a cross-probe from the Design Notebook. 0% leaves the board or sheet as it is, 100% hides the rest.
# Beside the slider: the dim amount, 0 to 100.
preferences-pcb-dim-others-value = { $percent }%
preferences-pcb-ratsnest-width = Ratsnest width
preferences-pcb-ratsnest-width-help = How wide the ratsnest lines are drawn on screen, the same at every zoom: 1 px at 100% interface scale by default, from 0.5 to 3 px. The board shows the width as you move the slider.
# $px is a width in pixels with one decimal, written with "." in every language.
preferences-pcb-ratsnest-width-value = { $px } px

## An installed extension's page (#2495). { $extension } is the extension's
## name.
preferences-group-extensions = Extensions
preferences-group-extensions-heading = EXTENSIONS
preferences-extension-page = { $extension }
preferences-extension-intro = The preferences { $extension } added. Their values are kept in prefs.json, under the extension's own keys.
preferences-extension-section = PREFERENCES
# A preference's key, as the extension named it.
preferences-extension-key = { $key }
# A preference's stored value, as JSON.
preferences-extension-value = { $value }
# The kind of value a preference holds.
preferences-extension-type-text = Text
preferences-extension-type-number = Number
preferences-extension-type-switch = On or off
preferences-extension-type-list = List
preferences-extension-type-group = Group
preferences-extension-type-empty = Empty

## Default Component Classes
preferences-classes-title = Default Component Classes
preferences-classes-help = The classes a new library starts with. They appear in the class picker of New Component and Edit Component. This is a seed list for new libraries: removing a class here does not change existing libraries. A library's own list is edited in that library.
preferences-classes-key = Key
preferences-classes-label = Label
preferences-classes-remove = Remove
preferences-classes-empty = No classes defined. Add Class to add one, or Reset to Defaults to restore the seed list.
preferences-classes-add = + Add Class
# The ellipsis says the button asks before it acts.
preferences-classes-reset = Reset to Defaults…

## The banner for a preferences file that could not be loaded
# Bold first line of the banner.
preferences-file-broken = Your preferences file could not be read.
preferences-file-defaults = Appearance, ERC severities, component classes and panel layout show their defaults and are not saved. The file itself has not been altered.
preferences-file-start-fresh = Start a fresh preferences file

## Rule Profiles
preferences-profiles-title = Rule Profiles
preferences-profiles-help = A profile is a named set of ERC rules. A new project starts with a copy of the default profile.
preferences-profiles-reading = Reading the profile library…
# Heading of the profile list.
preferences-profiles-list-heading = Profiles
preferences-profiles-automatic-name = Automatic
preferences-profiles-automatic-note = User Default if you have one, else { -brand-name } Default
# Under the profile list.
preferences-profiles-hint = The radio marks the default for new projects. Click a row to edit it.
# Notes under a profile's name and version.
preferences-profiles-note-builtin = shipped, read-only
preferences-profiles-note-user-default = this machine's rules
# $name and $version are the profile's.
preferences-profiles-row = { $name }  v{ $version }
preferences-profiles-is-default = Default for new projects
preferences-profiles-use-as-default = Use as default
preferences-profiles-new = New
preferences-profiles-duplicate = Duplicate
preferences-profiles-rename = Rename
# $name is the profile's name.
preferences-profiles-delete-confirm = Delete "{ $name }"? Projects that recorded it keep their rules but can no longer find it for Update from profile.
preferences-profiles-keep = Keep
preferences-profiles-name = Name
# Pill beside the profile's name once its edits reached its file.
preferences-profiles-saved = Saved
preferences-profiles-saved-line = Changes are saved to the profile's file immediately.
# Why edits of the User Default profile are not saved; $why is the file error.
preferences-profiles-machine-read-only = The machine's rules are read-only this session, because your old ERC preferences could not be merged into User Default yet: { $why }
preferences-profiles-machine-loading = Loading the User Default profile; changes wait until it has loaded.
preferences-profiles-machine-not-saving = User Default is not saving: { $why } Your changes last until you quit.
# Title of the rule editor opened for one rule; $name is the profile's name.
preferences-profiles-rule-title = Rule Profile: { $name }
# $rules counts every rule; $changed and $cells count what differs.
preferences-profiles-rule-summary = Preferences ▸ Rule Profiles · { $rules } rules · { $changed ->
        [one] 1 rule
       *[other] { $changed } rules
    } and { $cells ->
        [one] 1 matrix cell
       *[other] { $cells } matrix cells
    } differ from the shipped profile
# $name is the profile's name.
preferences-profiles-read-only = "{ $name }" is read-only. Duplicate it to change the rules.
preferences-profiles-none-selected = No profile is selected.
# $name is the profile's name.
preferences-profiles-reset-confirm = Put every rule of "{ $name }" back to the { -brand-name } Default values?
preferences-profiles-reset = Reset
# The ellipsis says the button asks before it acts.
preferences-profiles-reset-to-default = Reset to { -brand-name } Default…
# The changes a library profile's file lacks: an edit whose save failed
# (#4220). $rule is the rule's name; $row and $col are the pin types of a
# matrix cell; $severity is the level the change set.
preferences-profiles-missing-heading = Changes not saved to this profile
preferences-profiles-missing-severity = { $rule }: { $severity ->
        [error] Error
        [warning] Warning
        [info] Info
       *[off] Off
    } was not saved
preferences-profiles-missing-pin-cell = Pin matrix cell { $row }/{ $col }: { $severity ->
        [error] Error
        [warning] Warning
        [info] Info
       *[off] Off
    } was not saved
preferences-profiles-missing-reset = Reset to the { -brand-name } Default values was not saved
preferences-profiles-missing-apply-again = Apply again
preferences-profiles-missing-drop = Drop
# Under a missing change that a newer saved change of the same rule or cell
# (or any saved change, around a reset) came after.
preferences-profiles-missing-overtaken = A newer change of the same rules was saved after it.
# Asked before such a change is applied again.
preferences-profiles-missing-apply-again-confirm = Apply this change again? It goes back over the newer change saved after it.
preferences-profiles-missing-busy = A profile is being created, renamed or deleted; try again in a moment.
# $name is the profile's name.
preferences-profiles-missing-gone = The profile "{ $name }" is not in the library; the change was not applied.
# The Messages line when a change that was not saved is dropped; $name is
# the profile's name.
preferences-profiles-missing-dropped-log = Rule profile "{ $name }": a change that was not saved was dropped

## Designators on paste: the choices (also in Paste Array)
# The pasted part keeps its designator unless the project already uses it.
preferences-paste-designators-keep-if-free = Keep unless taken
preferences-paste-designators-keep = Keep
# Keep "R?, U?" as written: designators not numbered yet.
preferences-paste-designators-reset = Reset (R?, U?, ...)
preferences-paste-designators-next-free = Next free number

## Annotate undo: the choices
preferences-annotate-undo-project = One step for the whole project
preferences-annotate-undo-per-sheet = Per sheet

## Preferences shell (mockup row 143), Language page (mockup row 144a),
## Annotation page (mockup row 146)

# Page name of the interface-language page in the page list.
preferences-page-language = Language

# Footer note on the Language page: when a chosen language takes effect.
preferences-language-footer-note = The language changes when you press Apply or OK; no restart

# Footer note on the Rule Profiles page (mockup row 148).
preferences-rule-profiles-footer-note = Rule profiles save to their files at once.

# Third line of the preferences-file banner, under the file's path (mockup
# row 143). $error says what is wrong with the file, in English, starting
# with a verb: "is not valid JSON: …", "could not be read: …".
preferences-file-reason = The file { $error }.
# Banner button: shows the folder that holds the preferences file.
preferences-file-open-folder = Open folder
# Messages line when Open folder fails. $path is the folder; $why is the
# system's reason, in English.
preferences-file-open-folder-failed = Preferences: could not open the folder { $path }: { $why }
# $why above when the file manager launch never reported back.
preferences-file-open-folder-unfinished = the file manager launch did not finish ({ $error })

# Language page.
preferences-language-heading = Language
preferences-language-intro = The language of menus, panels, dialogs and messages. Your designs are not changed.
# Section label, shown in capitals.
preferences-language-section-interface = INTERFACE
preferences-language-interface = Interface language
preferences-language-interface-help = Applies to every open window at once. Text on the canvas (designators, values, net names) is your own and is never translated.
# First row of the language list. $language is the language the system
# setting resolves to, named in its own language.
preferences-language-follow-system = Follow the system: { $language }
# The pseudo-locale in the language list: a testing aid, not a language.
# Keep "en-XA" as written.
preferences-language-pseudo = Pseudo-locale (en-XA)
# Label over the sample strings, shown in capitals.
preferences-language-preview = PREVIEW
preferences-language-preview-caption = A few strings from the menus and dialogs in the chosen language.
# Info banner while the pseudo-locale is chosen.
preferences-language-pseudo-note = The pseudo-locale wraps every string in brackets, swaps letters for accented ones and makes it about 30 % longer. A string that shows without brackets is not translatable yet; a label that is cut off needs more room.

# Annotation page.
preferences-annotation-heading = Annotation
preferences-annotation-intro = How annotate runs behave on the schematic.
# Section labels, shown in capitals.
preferences-annotation-section-undo = UNDO
preferences-annotation-section-related = RELATED
# Help of the "Designators on paste" row that points to the Editing page.
preferences-annotation-paste-help = Lives on Editing, because it applies to paste, not annotate.
# Link to the Editing page.
preferences-annotation-open-editing = Open Editing ›

## Appearance page and Editing page (mockup rows 144 and 147)

# Shared by both pages. The link after a shortened help text that shows the
# whole text; the leading space separates it from that text.
preferences-pages-more = { " " }More…
# The link after a whole help text that shortens it again.
preferences-pages-less = { " " }Less
# Tooltip of the button that grows a preview to fill the page.
preferences-pages-expand-preview = Expand preview
# Tooltip of the same button while the preview fills the page.
preferences-pages-close-preview = Close the expanded preview (Esc)
# A length in millimetres. $value is the number.
preferences-pages-millimetres = { $value } mm
# Pill beside a setting that applies at the next start.
preferences-pill-restart = Restart
# Pill beside a setting that is still being tried out.
preferences-pill-experimental = Experimental

# Appearance page.
preferences-appearance-heading = Appearance
# Section labels of the page, shown in capitals.
preferences-appearance-section-look = LOOK
preferences-appearance-section-canvas = CANVAS
preferences-appearance-section-navigation = NAVIGATION
preferences-appearance-section-window = WINDOW
preferences-appearance-ui-font-short-help = Applies to all panels and menus.
# Readout beside the Interface scale slider. $percent is a whole number.
preferences-appearance-ui-scale-value = { $percent }%
preferences-appearance-grid-style-label = Grid style
preferences-appearance-grid-style-help = Appearance of snap points, per editor.
# Captions of the two grid style pickers: the editor each one is for.
preferences-appearance-grid-style-schematic = Schematic
preferences-appearance-grid-style-symbol = Symbol
# The grid styles.
preferences-grid-style-dots = Dots
preferences-grid-style-lines = Lines
preferences-grid-style-small-crosses = Small crosses
# Label over the grid preview, shown in capitals.
preferences-appearance-grid-preview = GRID PREVIEW
# Caption beside that label. $schematic and $symbol are grid styles, $grid a length.
preferences-appearance-grid-preview-caption = Schematic: { $schematic } · Symbol: { $symbol }, { $grid }
# Captions drawn on the two halves of the preview. $style is a grid style, $grid a length.
preferences-appearance-grid-preview-schematic = Schematic · { $style } · { $grid }
preferences-appearance-grid-preview-symbol = Symbol · { $style } · { $grid }
preferences-appearance-symbol-grid-label = Symbol editor default grid
preferences-appearance-symbol-grid-help = Applied when a symbol library is first opened. Can be changed per library from the canvas status bar.
preferences-appearance-pin-selection-label = Pin selection
preferences-appearance-pin-selection-short-help = How a click selects a pin on the symbol editor canvas: the pin body only, or its name and number labels too.
# The two pin selection choices.
preferences-pin-selection-pin-only = Pin only
preferences-pin-selection-text-and-pin = Text and pin
# The Hardware acceleration switch and, under it, one read-only status line.
preferences-hardware-acceleration-label = Hardware acceleration
preferences-hardware-acceleration-help = Draw schematic sheets on the graphics card. Applies immediately. Turn it off if sheets draw wrongly.
# $adapter is the graphics card's name, $backend its graphics API: DirectX 12, Vulkan, Metal.
preferences-hardware-acceleration-using = Using { $adapter } ({ $backend })
preferences-hardware-acceleration-no-hardware = Not in use: no compatible graphics card was found.
# $adapter is the driver's name, such as llvmpipe.
preferences-hardware-acceleration-software-driver = Not in use: { $adapter } is a software graphics driver.
# The graphics card draws through OpenGL, chosen by the system or by the user.
preferences-hardware-acceleration-opengl-only = Not in use: drawing through OpenGL is not supported.
# The graphics card refused to set up drawing for sheets; it stays so until Signex restarts.
preferences-hardware-acceleration-pipelines-refused = Not in use: the graphics card could not set up drawing.
preferences-hardware-acceleration-off = Off
preferences-hardware-acceleration-checking = Checking the graphics card…
# The same reasons as said in Messages, where no label stands beside them.
preferences-hardware-acceleration-message-no-hardware = Hardware acceleration: not in use, no compatible graphics card was found.
preferences-hardware-acceleration-message-software-driver = Hardware acceleration: not in use, { $adapter } is a software graphics driver.
preferences-hardware-acceleration-message-opengl-only = Hardware acceleration: not in use, drawing through OpenGL is not supported.
preferences-hardware-acceleration-message-pipelines-refused = Hardware acceleration: not in use, the graphics card could not set up drawing.
# The GPU render setting; the Experimental pill stands beside it.
preferences-appearance-gpu-render-label = GPU Render
# Said in Messages when GPU Render is on but the PCB draws on the CPU.
preferences-appearance-gpu-render-message-no-hardware = GPU Render: not in use, no compatible graphics card was found.
preferences-appearance-gpu-render-message-pipelines-refused = GPU Render: not in use, the graphics card could not set up drawing.
preferences-appearance-antialiasing-short-help = Smooth the edges of canvas shapes.
# The two Mouse wheel choices.
preferences-wheel-mode-zoom = Zoom
preferences-wheel-mode-scroll = Scroll
preferences-wheel-mode-short-help = Zoom: the wheel zooms the canvas. Scroll: the wheel and two-finger scroll pan, Shift + wheel pans sideways, Ctrl/Cmd + wheel or a pinch zooms.
# How a board picks its active layer.
preferences-layer-switcher-label = Layer switcher
preferences-layer-switcher-strip = Strip
preferences-layer-switcher-dropdown = Dropdown
preferences-layer-switcher-help = Strip: layer tabs under the board. Dropdown: the status bar's Layer pill opens a list of the visible layers.
# How a selected option looks: every selected chip, row, tab and cell, and the segmented control.
preferences-selected-segment-label = Selected option
preferences-selected-segment-neutral = Neutral
preferences-selected-segment-accent = Accent
preferences-selected-segment-help = How every selected chip, row, tab and cell looks, and the selected option of a segmented control. Neutral: a neutral fill, #E9E6DF with dark text in Graphite Light and #3D4047 with text #FFFFFF in Graphite Dark. Accent: fill #C2552D, text #FFFFFF. The segmented control follows in Graphite Dark only, with the chip shadow under Neutral and none under Accent; Graphite Light keeps its own segmented chip.
# How large the floating Active Bar over the canvas draws.
preferences-active-bar-size-label = Active bar size
preferences-active-bar-size-small = Small
preferences-active-bar-size-medium = Medium
preferences-active-bar-size-large = Large
preferences-active-bar-size-help = The size of the Active Bar's buttons, icons and menus in every editor. Small is the standard size.
preferences-appearance-trackpad-pan-short-help = A two-finger trackpad scroll pans instead of zooming. Pinch and Ctrl/Cmd + scroll still zoom. Only used when Mouse wheel is Zoom.
preferences-appearance-remember-geometry-short-help = Reopen the main window at the size and position it had when you last closed it.

# Editing page.
preferences-editing-heading = Editing
preferences-editing-intro = How moving, selecting, pasting and snapping behave on the schematic canvas.
# Section labels of the page, shown in capitals.
preferences-editing-section-move = MOVE AND SELECT
preferences-editing-section-grid = GRID
preferences-editing-section-text = TEXT AND PASTE
preferences-editing-section-files = FILES AND AGENTS
# Shortened help texts; More… shows the whole text.
preferences-move-keeps-wires-help-summary = Moving, rotating or mirroring symbols, child sheets or sheet pins drags the wires on their pins along, adding a bend where needed. Hold Alt through one drag to do the opposite.
preferences-drag-direction-help-summary = Left to right selects only what the box fully contains; right to left selects everything the box touches. When off, the Inside / Touching mode (Shift+S) decides.
preferences-paste-designators-help-summary = What pasted parts are called. Applies to Paste, Smart Paste, Duplicate, rubber-stamp copy and Paste Array; the units of one part always stay one part.
preferences-autosave-help-summary = Keeps a recovery copy of each schematic, PCB, symbol, footprint, component, project, block diagram and Export Job with unsaved changes about once a minute, in the { -brand-name } config folder. Your own file is never touched. Off by default.
preferences-agent-connections-help-summary = { -brand-name } listens for agents running as you on this computer, through a socket only you can open. Every request is listed in Messages. Off by default.
preferences-editing-fast-grid-1-help = Snap grid set by the Fast grid 1 command. Cycle fast grid steps between the two fast grids. Default 1.27 mm (50 mil).
preferences-editing-fast-grid-2-help = Snap grid set by the Fast grid 2 command. Default 2.54 mm (100 mil).
# Readout beside a fast grid field: the grid in mil. $value is the number.
preferences-editing-fast-grid-mil = { $value } mil
# The same readout while the field holds no valid grid.
preferences-editing-fast-grid-mil-invalid = —
# Error under a fast grid field. $reason says why the text would be refused.
preferences-editing-fast-grid-problem = { $reason }
# Label over the snap preview, shown in capitals.
preferences-editing-snap-preview = SNAP PREVIEW
# Caption beside that label. $first and $second are a length or the text below.
preferences-editing-snap-caption = Fast grid 1 { $first } (dots) · Fast grid 2 { $second } (rings)
# Stands for a fast grid the field would refuse.
preferences-editing-snap-not-valid = not valid
# Label on the drawing. $number is 1 or 2, $pitch a length.
preferences-editing-snap-label = Fast grid { $number } · { $pitch }
# The same label while its field holds no valid grid.
preferences-editing-snap-label-invalid = Fast grid { $number } · invalid
# Note when a fine grid is drawn with only some of its points. $count is a whole number.
preferences-editing-snap-every = 1 point in { $count } drawn
# Note at the point the pointer snaps to.
preferences-editing-snap-here = snaps here
# Note while Fast grid 2 is not valid.
preferences-editing-snap-no-rings = no rings until it is fixed
preferences-editing-snap-help = Click a pitch on the drawing to type it; Enter commits, Tab moves to the other pitch, Esc cancels. Drag a ● handle to change a pitch. The fields above follow, and the other way round.
# Tooltips of the Increment step buttons.
preferences-editing-increment-down = Step down
preferences-editing-increment-up = Step up

## Keyboard shortcuts page (mockup row 145)
# Profile picker entries. $name is the profile's name, $count its number of bindings.
preferences-keymap-profile-option-built-in = { $name } · { $count ->
    [one] { $count } binding
   *[other] { $count } bindings
}
preferences-keymap-profile-option-custom = { $name } (custom) · { $count ->
    [one] { $count } binding
   *[other] { $count } bindings
}
preferences-keymap-import = Import…
preferences-keymap-export = Export…
# Conflict banner, before the clashing keys. $count is the number of conflicts.
preferences-keymap-conflict-lead = { $count ->
    [one] { $count } conflict in active profile:
   *[other] { $count } conflicts in active profile:
}
# Conflict banner, after the clashing keys. $first and $second are the two commands.
preferences-keymap-conflict-pair = is bound to both { $first } and { $second }.
# Conflict banner, after keys macOS keeps for itself. $command is the command bound to them.
preferences-keymap-conflict-reserved = is reserved by macOS but bound to { $command }.
# Banner button: turns on the Conflicts filter.
preferences-keymap-show = Show
# Context filter chips; the context names reuse the table's.
preferences-keymap-filter-all = All
preferences-keymap-filter-conflicts = Conflicts
# Marks the column the table is sorted by, ascending.
preferences-keymap-sorted-ascending = ▲
# Between the strokes of a key sequence: P then W.
preferences-keymap-then = then
# Shortcut cell of a command with no key.
preferences-keymap-no-shortcut = —
preferences-keymap-no-rows-in-filter = No shortcuts in this context.
# Recorder popover, while keys are being captured.
preferences-keymap-recording-live = ● Recording

## The lock file beside keyboard_shortcuts.toml (#3340)
# $path is the lock file, $seconds how long the write waited for it.
preferences-keymap-lock-timeout = Another program has held the lock file { $path } for { $seconds } seconds, so the keyboard shortcuts were not written. Close that program, or delete the lock file if none is running, and try again.
# $path is the lock file, $error why it could not be used.
preferences-keymap-lock-file-failed = The lock file { $path } could not be used ({ $error }), so the keyboard shortcuts were not written. Check that this user may write it.

## Component Classes page (Library ▸ Component Classes)
# Placeholder of the filter field above the table.
preferences-classes-filter = Filter classes
# How many classes the list holds; $count is a whole number.
preferences-classes-count = { $count ->
    [one] { $count } class
   *[other] { $count } classes
}
# Column captions: the key is what a part stores, the label what pickers show.
preferences-classes-key-note = stored in parts
preferences-classes-label-note = shown in pickers
# Pill on the row Add Class just appended.
preferences-classes-new = new
# $filter is the text typed in the filter field.
preferences-classes-no-match = No class matches "{ $filter }".
# $key is the repeated key; $label the class that already has it.
preferences-classes-key-duplicate = The key "{ $key }" is already used by { $label }. Keys must be unique.
preferences-classes-key-missing = This class has no key. Give it one, or Save leaves the class out.
# $key is the key as typed.
preferences-classes-key-malformed = The key "{ $key }" should use only lowercase letters, digits and underscores, like the built-in keys.
# Asked by Reset to Defaults…; $count is how many classes the list holds and
# $defaults how many default classes replace them.
preferences-classes-reset-confirm = { $count ->
    [one] Replace the one class in this list
   *[other] Replace the { $count } classes in this list
} with the { $defaults } default classes?
preferences-classes-reset-confirm-yes = Reset

# board-3d-keys-screenshot
# Where a shortcut applies: the board 3D view (mockup row 175).
pref-keymap-context-board-3d = PCB 3D View
# prefs-shell-pages
## System ▸ General page (mockup row 147)
preferences-page-general = General
preferences-general-heading = General
preferences-general-intro = Settings that cover every editor: recovery copies of unsaved documents and connections from agents.
# Section label of the page, shown in capitals.
preferences-general-section-performance = PERFORMANCE
# How many processor cores checks may use (#4138): Automatic or a number.
preferences-check-cores-label = Processor cores for design rule checks
preferences-check-cores-automatic = Automatic
preferences-check-cores-help = How many cores design rule checks, pour fills and connection lines may use together. Automatic uses as many as the work needs and leaves one free for the rest of the computer. A new choice applies from the next check. The findings are the same with any number.
## Editing page (mockup row 147): the shortened net hover help; More… shows the whole text.
preferences-net-hover-help-summary = Resting the pointer on a wire, pin or label shows a card with the net's name, net class and pins.
## Rule Profiles page (mockup row 148): the action that asks before it deletes.
preferences-profiles-delete-action = Delete…
## System ▸ General page (#2274): what agents may do in the project in view,
## and a mode for one connection while it lasts.
preferences-agent-mode-label = Agent permission mode
# $project is the project's name.
preferences-agent-mode-help = What an agent may do in { $project } without asking you. Plan: it only reads and proposes. Manual: it asks before each edit and each write. Auto-edit: it edits, and asks before it writes to disk. Full auto: it edits and writes inside the project's folders. Kept in your preferences, not in the project. Manual unless you pick another mode.
preferences-agent-mode-no-project = Open a project to choose what agents may do in it.
preferences-agent-mode-plan = Plan
preferences-agent-mode-manual = Manual
preferences-agent-mode-auto-edit = Auto-edit
preferences-agent-mode-full-auto = Full auto
preferences-agent-peers-heading = Connected agents
preferences-agent-peers-help = A mode for one connection until it closes; Project follows the mode above. An agent cannot change either.
preferences-agent-peers-none = No agent is connected.
preferences-agent-peer-project = Project
# One connected agent's row; $client is its name or process.
preferences-agent-peer = { $client }
## Notebook ▸ Python cells (mockup row 200, #2977): the runtime, the time limits, agents, and the run answers.
preferences-group-notebook = Notebook
preferences-group-notebook-heading = NOTEBOOK
preferences-page-notebook = Python cells
preferences-section-notebook-runtime = Python runtime
preferences-notebook-runtime = Runtime
preferences-notebook-runtime-help = Each cell runs in a process of its own, under the sandbox: it reads the project, writes only under notebook/cell-output/ and .signex/cells/, never a { -brand-name } document, and cannot start programs, open network connections or load native code.
preferences-section-notebook-limits = Limits
preferences-notebook-cell-seconds = Time limit per cell
preferences-notebook-cell-seconds-help = A cell that runs longer is stopped. Memory is capped at 1 GiB, printed text at 1 MB, and figures at 20 of at most 5 MB each.
preferences-notebook-run-seconds = Time limit per Run all or export
preferences-notebook-seconds-value = { $seconds } s
preferences-notebook-agents = Agents may run cells
preferences-notebook-agents-help = Off: an agent's notebook export prints the cells' last results without running them, and an agent cannot run cells.
preferences-notebook-forget-answers = Ask again before cells run
preferences-notebook-forget-answers-help = Forget the answers given for project folders and for notebooks from outside their project.
preferences-notebook-forget-answers-action = Forget answers
## Rule Profiles page (mockup row 213, #3142): the live ERC switch, the
## preference toggle_live_erc flips.
preferences-section-live-erc = Live check
preferences-live-erc = Check nets as you edit
preferences-live-erc-help = Re-checks the nets you change a moment after each edit and updates the ERC panel and the canvas markers; Run ERC is still the full check.
