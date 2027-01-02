# Error notice cards (#2058): a heading that names the operation, and a
# detail that says what went wrong. Paths, file names and system error
# lines are passed in as they are and stay untranslated.

## Headings

notice-export-failed = Export Failed
notice-save-failed = Save Failed
notice-version-control-failed = Version Control Setup Failed
notice-version-control-paused = Version Control Paused
notice-link-failed = Could Not Open Link
notice-annotate-refused = Annotate Refused
# The run went through, but not over every sheet of the project.
notice-annotate-incomplete = Annotate Left Out Sheets
notice-delete-refused = Delete Refused
notice-exclude-refused = Exclude Refused
# A quit was held because a rename or delete is still running.
notice-quit-held = App Not Closed
# A close, a quit or a save waits for text typed into a sheet.
notice-typed-text-held-title = Typed Text Not Applied Yet
notice-replace-refused = Replace Refused
notice-library-change-refused = Library Change Not Applied
notice-recovery-failed = Recovery Failed
notice-bom-exported-with-issues = BOM Exported with Issues
notice-rename-incomplete = Rename Incomplete
notice-sheet-symbol-not-changed = Sheet Symbol Not Changed
notice-rename-failed = Rename Failed
notice-import-failed = Altium Import Failed
notice-imported-with-approximations = Imported with Approximations
notice-open-failed = Open Failed
notice-library-read-only = Library Is Read-Only
notice-restore-failed = Restore Failed
notice-create-failed = Create Failed
notice-not-available = Not Available
notice-paste-failed = Paste Failed
notice-place-failed = Place Failed
notice-disk-changed-title = File Changed on Disk
notice-disk-missing-title = File Missing on Disk
notice-disk-folder-missing-title = Folder Missing on Disk
# The confirm of Remove from Signex on the Start screen's Libraries page.
notice-library-remove-title = Remove Library from { -brand-name }
# The confirm before a library file's server first gets the user's token.
notice-trust-server-title = Trust this library server?
# The confirm button of that card.
notice-trust-server-confirm = Confirm

## Details

# $origin is the server (scheme://host[:port]); $library is the library file.
notice-trust-server-detail = The library file { $library } is on the library server { $origin }. { -brand-name } will send your library token to this server.

# $library is the library's name.
notice-library-read-only-detail = The library "{ $library }" ships with { -brand-name } and is not editable.
# A library opened read-only after Skip for now on Git Repository Missing.
# $library is the library's name.
notice-library-history-missing-detail = The library "{ $library }" is open read-only because its Git history is missing. Close it and open it again to re-init its history, or restore its .git folder.
# A save found its file changed outside the app. $name is the file name.
notice-disk-changed = { $name } changed on disk since it was opened or last saved. Saving now would discard that change.
# A History restore of a symbol or footprint file found the same. "Reload" is
# the card's "Reload from disk" button; $name is the file name.
notice-disk-changed-not-restored = { $name } changed on disk since it was opened or last saved. It was not restored. Reload, then restore again.
# The same for a project file, which has no Reload from disk.
notice-disk-changed-project = { $name } changed on disk since the project was opened or last saved. Saving now would discard that change. To take the file as it is now, close the project and open it again.
# What each choice of that card does, shown beside the choice's button label
# ("Save As…", "Overwrite", "Reload from disk"). Lower case: each one
# continues the label.
notice-disk-changed-save-as = writes this document to a new file and leaves the changed file as it is.
notice-disk-changed-overwrite = replaces the file with this document.
notice-disk-changed-reload = loads the file and discards the unsaved edits in this document.
# A symbol or footprint save found that another program changed the same
# primitive. $primitives is the primitive names, comma-separated; $name is
# the file name.
notice-disk-changed-primitive = { $primitives } in { $name } changed on disk since it was opened or last saved. Saving now would discard that change.
# Overwrite on that card: the other primitives of the file keep what is on disk.
notice-disk-changed-overwrite-primitive = replaces what this editor changed with its version and keeps the other changes in the file.
# $name is the file name; $path is the full path the save writes to.
notice-disk-missing = { $name } is missing on disk (deleted or moved). Re-create writes this document to { $path }.
# $name is the file name; $folder is the folder that is gone.
notice-disk-folder-missing = { $name } cannot be saved: its folder is gone (moved or deleted). Nothing was written. Put the folder back at { $folder }, then save again.

## Library

# $error is the system's reason, in English.
notice-row-not-saved = The component row could not be saved: { $error }
notice-project-add-library-unavailable = Adding a library to the project from the Components Panel is not yet available.
# $action is an internal tag of the change (such as "add" or "remove"), in
# English; $error is the system's reason, in English.
notice-global-libraries-not-saved = Could not save the global library list ({ $action }): { $error }
# At startup the global library list could not be read or parsed. $path is
# the list's file; $error is the system's reason, in English.
notice-global-libraries-not-read = The global library list { $path } could not be read, so no global library is loaded: { $error }. Fix or remove the file, then restart { -brand-name }.
# Remove from Signex could not take a removed library out of the global
# library list; each such library's path and the system's reason are shown
# under it. $count is how many.
notice-global-libraries-still-listed =
    { $count ->
        [one] A removed library could not be taken out of the global library list, so it loads again at the next start.
       *[other] { $count } removed libraries could not be taken out of the global library list, so they load again at the next start.
    }
# The Remove from Signex confirm; the library's path is shown under it.
# $library is the library's name.
notice-library-remove-detail = Remove “{ $library }” from { -brand-name }? It is no longer loaded for every project. Its files stay on disk, and you can add it again. Projects that list it keep their own reference to it.
# $path is the library file; $error is the system's reason, in English.
notice-library-cannot-open = Cannot open library { $path }: { $error }
# $path is the library file being added; $error is the system's reason, in
# English.
notice-library-cannot-add = Cannot add library { $path }: { $error }
# A library that ships with the app could not be opened. $path is the
# library file; $error is the system's reason, in English.
notice-stock-library-not-opened = The library at { $path } ships with { -brand-name } and could not be opened ({ $error }). It is read-only and cannot be repaired from here; reinstall { -brand-name } to restore it.
# $path is the library file.
notice-stock-library-not-reinitialised = The library at { $path } ships with { -brand-name } and cannot be re-initialised. It is read-only and cannot be repaired from here; reinstall { -brand-name } to restore it.
notice-library-write-while-renaming = A library rename or delete is still running, so this library change was not applied. Try again once it finishes.
# $kind is "symbol" or "footprint"; $library is the library file; $error is
# the system's reason, in English.
notice-stock-copy-failed =
    { $kind ->
        [symbol] The stock symbol could not be copied into { $library }: { $error }
        [footprint] The stock footprint could not be copied into { $library }: { $error }
       *[other] The stock primitive could not be copied into { $library }: { $error }
    }

## Autosave recovery: a Restore that did not happen. $name is the file name.

notice-recovery-needs-open = Restore needs the document open in a tab. { $name } has unsaved changes but no tab: open it from the project tree, which keeps those changes, then choose Restore. The copy is kept and autosave stays paused for it.
notice-recovery-still-moving = The recovery copy of { $name } is still being moved to the file's new name. It was kept; choose Restore again in a moment.
notice-recovery-renamed-while-reading = { $name } was renamed while its recovery copy was being read. The copy was kept and is offered again.
# $reason is why the copy could not be read, in English.
notice-recovery-copy-gone =
    { $reason }
    The recovery copy is gone, so there is nothing to restore. Autosave resumes for this document.
# $reason is why the copy could not be read, in English.
notice-recovery-copy-unreadable =
    { $reason }
    The copy was kept and is offered again. Autosave stays paused for this document until you answer.
notice-recovery-edited-during-prompt = { $name } was edited while the prompt was open, so its recovery copy was not loaded over those edits. If it has no tab, a project-wide run such as Annotate made them: open it from the project tree to see them. To restore the copy instead, undo or save those edits first. The copy was kept and is offered again. Autosave stays paused for this document until you answer, so neither version is overwritten.
notice-recovery-tab-not-activated = The tab of { $name } could not be activated, so its recovery copy was not restored. The copy was kept and is offered again. Autosave stays paused for this document until you answer.
notice-recovery-target-closed = { $name } was closed, so its recovery copy was not restored. The copy was kept and is offered again the next time the file is opened.

## Sheet symbols

# $name is a sheet symbol name.
notice-sheet-name-taken = Another sheet symbol in this project is already named '{ $name }'.
# $file is a sheet file reference as typed.
notice-sheet-file-outside = '{ $file }' points outside the sheet's folder. A sheet file must live beside, or below, the sheet that references it.
# $file is a sheet file reference.
notice-sheet-file-taken = Another sheet symbol in this project already references '{ $file }'.
# $file is a sheet file reference as typed or browsed.
notice-sheet-file-self = '{ $file }' is the sheet this symbol is placed on. A sheet symbol cannot point at its own sheet.
# $name is the sheet symbol's name.
notice-child-sheet-no-folder = Sheet '{ $name }' has no file yet, and its parent sheet is not saved, so there is no folder to create it in. Save the parent sheet first.
# $path is the sheet file.
notice-paste-read-only = The sheet { $path } was written by a newer { -brand-name } and is read-only in this build; nothing was pasted.
# $file is the document's file name; $reason is the sentence an installed extension gave for refusing the edit (#3076).
notice-edit-lease-refused = Not changed: { $file } cannot be edited now. { $reason }
# The Messages line when a program hands over extensions once the running
# application has its own set. $count is how many, $extensions their names.
notice-extensions-came-late =
    { $count ->
        [0] Extensions are set once, while { -brand-name } starts. A later set, with no extension in it, changed nothing.
       *[other] Extensions are set once, while { -brand-name } starts. These came later and are not installed: { $extensions }. Nothing changed.
    }

## Project tree: exclude, delete, quit

# $name is the document's name in the project tree.
notice-exclude-not-a-page = "{ $name }" is placed by a sheet symbol and is not a page of this project, so there is nothing to exclude. Remove or change the sheet symbol instead.
# $name is the document's name; $parents lists the sheets that also place it.
notice-delete-placed-elsewhere = "{ $name }" was not deleted: it is also placed by { $parents }. Remove those sheet symbols first.
# $name is the document's name; $reason says why the project could not be read, in English.
notice-delete-placement-unknown = "{ $name }" was not deleted: whether another sheet places it cannot be ruled out ({ $reason }). Try again once the project has been read, or exclude it instead.
notice-project-still-saving = The project file is still being saved; try again in a moment.
# $name is the document's name.
notice-delete-outside-project = "{ $name }" is a shared library or lives outside this project's folder, so it was not deleted from disk. It has only been removed from the project.
# $name is the document's name; $error is the system's reason, in English.
notice-delete-failed = Could not delete "{ $name }": { $error }
# Delete never removes a file permanently (#2652). $name is the document's
# name; $bin is the platform's bin (dialog-recycle-bin-windows or
# dialog-recycle-bin-other); $reason is the system's reason, in English.
notice-delete-not-binned = "{ $name }" was not deleted: it could not be moved to the { $bin } ({ $reason }). { -brand-name } does not delete files permanently, so it is left where it was.
# $name is the document's name; $bin is the platform's bin.
notice-delete-no-bin = "{ $name }" was not deleted: its folder has no { $bin } (a network share has none). { -brand-name } does not delete files permanently, so it is left where it was.
# Messages, after a delete. $path is the deleted file or folder; $bin is the
# platform's bin.
notice-delete-moved-to-bin = Moved { $path } to the { $bin }.
# Messages, after a library delete that cleared the library's own folder.
# $path is the library file; $folder is the folder whose symbol, footprint,
# simulation and datasheet files went too; $bin is the platform's bin.
notice-delete-library-moved-to-bin = Moved { $path } and the library files in { $folder } to the { $bin }.
# Messages: a deleted library's lock file stayed. $path is the lock file;
# $error is the system's reason, in English.
notice-delete-sidecar-left = Could not remove { $path } beside the deleted library: { $error }
# Messages: something other than a file sits where a deleted library's lock
# file belongs, so it stayed. $path is that entry.
notice-delete-sidecar-not-a-file = Could not remove { $path } beside the deleted library: it is not a file.
# $path is the file still opening; $name is the document's name.
notice-delete-still-opening = { $path } is still opening, so { $name } was not deleted. Delete it again once it has opened.
# $path is the file being restored; $name is the document's name.
notice-delete-still-restoring = A History restore of { $path } is still running, so { $name } was not deleted. Delete it again once the restore has finished.
notice-quit-held-rewrite = Annotate or Reset Duplicate Designators is still running, so the app was not closed. Try again once it finishes.
notice-quit-held-path-op = A rename or delete is still running, so the app was not closed. Try again once it finishes.
# The quit goes on by itself, so there is nothing to try again.
notice-quit-held-export = An export is still running. The app closes once it finishes.
# $sheet is the path of the sheet the text was typed on.
notice-typed-text-refused = The text typed on { $sheet } was not applied and stays in its editor. Change it there, or press Esc to drop it.
# $sheet is the path of the sheet the text was typed on.
notice-typed-text-waits = The power net name typed on { $sheet } is still being applied to its project. Try again in a moment.
# $reason is why the rename failed, in English.
notice-rename-failed-why = Rename failed: { $reason }

# $parents lists the read-only sheets that reference the renamed one.
notice-rename-read-only-parents = Not renamed: { $parents } reference this sheet but are read-only (written by a newer { -brand-name }), so the reference cannot be updated. Edit them in that version first.
# A rename that moved the file but could not update every reference.
# $failed_count is a whole number; $failed lists the sheets, one per line.
# The English keeps "reference(s)" for every count.
notice-rename-refs-failed =
    The file was renamed, but { $failed_count } sheet reference(s) could not be updated and still point at the old name:
    {"  "}{ $failed }
# $unchecked_count is a whole number; $unchecked lists the sheets, one per
# line. The English keeps "sheet(s)" for every count.
notice-rename-refs-unchecked =
    The file was renamed, but { $unchecked_count } sheet(s) could not be read, so it is unknown whether they reference the old name:
    {"  "}{ $unchecked }
# Both of the two messages above, one paragraph each.
notice-rename-refs-failed-and-unchecked =
    The file was renamed, but { $failed_count } sheet reference(s) could not be updated and still point at the old name:
    {"  "}{ $failed }

    The file was renamed, but { $unchecked_count } sheet(s) could not be read, so it is unknown whether they reference the old name:
    {"  "}{ $unchecked }
# $new is where the library file is now; $old is the path the project still
# lists; $error is the system's reason, in English.
notice-library-rename-stranded = The library is now at { $new } but the project still lists { $old }: { $error }. Move it back by hand.
# $path is the library file; $reason is why, in English.
notice-library-rename-failed = Could not rename library { $path }: { $reason }
# Save All left some documents unsaved. $count is a whole number; $listing
# lists them, one per line. The English keeps "item(s)" for every count.
notice-save-all-project-kept =
    Could not save { $count } item(s) — project not closed:
    {"  "}{ $listing }
# Closing a library: $count is how many documents were not saved (a whole
# number); $listing names each one with its reason, one per line.
notice-save-all-library-kept =
    Could not save { $count } item(s) — library not closed:
    {"  "}{ $listing }
# Save All: $count is how many documents were not saved (a whole number);
# $listing names each one with its reason, one per line.
notice-save-all-failed =
    Save All: could not save { $count } item(s):
    {"  "}{ $listing }
# Quitting: $count is how many documents were not saved (a whole number);
# $listing names each one with its reason, one per line.
notice-save-all-quit-held =
    Could not save { $count } item(s) — { -brand-name } stayed open so nothing is lost. Save them manually, or choose Discard All to exit anyway:
    {"  "}{ $listing }
# Excluding a document from its project: $count is how many documents were
# not saved (a whole number); $name is the document's name in the project
# tree; $listing names each one with its reason, one per line.
notice-save-all-exclude-kept =
    Could not save { $count } item(s), so "{ $name }" was not excluded:
    {"  "}{ $listing }
# $path is the project folder; $reason is why, in English.
notice-vcs-auto-commit-off = The repository at { $path } was created, but auto-commit is not enabled: { $reason }
# $path is the project folder.
notice-vcs-project-closed = The repository at { $path } was created, but its project was closed before auto-commit could be enabled. Delete the project's .git folder, reopen the project, then enable version control again.

## Files

# $path is the input project.
notice-import-running = An Altium import of { $path } is still running; wait for it to finish or cancel it from the status bar.
# $path is the converted file; $error is the system's reason, in English.
notice-import-not-opened = Converted to { $path }, but it could not be opened: { $error }
# $report is the report file name; $warnings lists what the import
# approximated, one per line, in English.
notice-import-review =
    Review before fabrication (also in the Messages panel and { $report }):
    { $warnings }
# $path is the project folder; $reason is why, in English.
notice-vcs-paused = Version control is paused for { $path }: { $reason }
# $error is the system's reason, in English.
notice-new-project-failed = Failed to create new project: { $error }
# $path is the project file that is gone.
notice-recent-gone = { $path } no longer exists. It has been removed from File > Open Recent.
# A symbol or footprint Save As whose picked name spells the editor's own
# file another way (letter case, or accents encoded another way) saves that
# file instead (#2676, #3320). $picked is the name picked; $file is the
# file that was saved.
notice-save-as-spelling-merged = { $picked } was not written: it spells { $file } another way (letter case or accents), so Save As saved { $file }.

## Annotate, Replace and other project-wide passes. $label is the name of
## the pass (such as "Annotate"), in English.

# $reason is why, in English.
notice-run-refused = { $label } was not run: { $reason }
# $sheets lists the sheets and why each is skipped.
notice-run-would-skip = { $label } was not run: it would skip { $sheets }, and renumbering around a sheet can repeat its designators. Nothing was changed; try again once the sheet is free.
# $summary lists the skipped sheets.
notice-run-skipped-read-only = { $label } skipped read-only sheets. { $summary }
# The same when an extension holds one of them; $summary lists the sheets and why.
notice-run-skipped-held = { $label } left sheets as they are. { $summary }
# $sheets lists the sheets the run went on without, each with why, in English.
notice-run-unread-sheets = { $label } did not read { $sheets }. The designators on a sheet it did not read are unknown, so new ones may repeat them.
# The same for a reset of duplicate designators.
notice-run-unread-duplicates = { $label } did not read { $sheets }. Duplicates on a sheet it did not read are not found and not reset.
# $earlier is another notice of the same run, $unread one of the two sentences
# above it (notice-run-unread-sheets, notice-run-unread-duplicates). After a
# refusal $earlier is why, and $unread the notice over the skipped sheets.
notice-run-unread-and-more = { $earlier } { $unread }
# $path is a sheet in the project being renamed.
notice-run-project-moving = { $label } was not run: { $path } is in a project whose folder is being renamed. Try again once the rename has finished.
# $path is a sheet in the project being renamed.
notice-replace-project-moving = Replace was not run: { $path } is in a project whose folder is being renamed. Try again once it finishes.
# $reason is why, in English.
notice-replace-refused-why = Replace was not run: { $reason }

## Placing a library part

notice-place-no-sheet = Open a schematic sheet before placing a library part.
# $path is the library file.
notice-place-library-closed = Library { $path } is no longer open.
# $part is the part's internal part number.
notice-place-part-gone = { $part } is no longer in the library; refresh and pick it again.

## Export

# $path is the written file; $summary counts the issues, in English; $issues
# lists the first issues, each on its own line starting with "- ".
notice-bom-issues = Wrote { $path } with { $summary }.{ $issues }
# As above, plus how many more issues are not listed ($more, a whole number).
notice-bom-issues-more =
    Wrote { $path } with { $summary }.{ $issues }
    { "..." } and { $more } more
notice-export-page-invalid = Pages must be page numbers or ranges from 1 up, such as 1-2, 4.
notice-export-no-files = Select at least one file in the Settings tab before exporting.
notice-bom-no-sheet = Cannot build BOM: no active schematic.
# $path is the source document.
notice-bom-source-closed = Cannot export BOM: the source document { $path } is no longer open.
# $error is the system's reason, in English.
notice-bom-export-failed = BOM export failed: { $error }
# $menu is the menu path of Run ERC.
notice-erc-report-not-run = Cannot export the ERC report: ERC has not been run. Run ERC ({ $menu }) first, then export.
# A menu row named in a notice: $menu is the menu's title, $row the row's
# label, both as the menu bar shows them.
notice-menu-path = { $menu } ▸ { $row }
# $path is the source document.
notice-pdf-source-closed = PDF export refused: the source document { $path } is no longer open.
notice-pdf-no-files = Cannot export PDF: no files selected in the Settings tab.
# $path is the source document. The project was read again after the dialog
# listed its pages (#4445), and it has other pages now.
notice-pdf-pages-changed = Nothing was written: the project of { $path } was read again after a branch switch or a reload, and its pages changed. Export PDF lists the pages as they are now; check them and export again.
# $error is the system's reason, in English.
notice-netlist-export-failed = Netlist export failed: { $error }
# $job is the .snxout file; $reason is why, in English. Nothing was written.
notice-output-job-failed = Export Job { $job } wrote nothing: { $reason }
# $job is the .snxout file; $files the files it wrote before it stopped,
# comma-separated; $reason is why, in English. Those files stay written.
notice-output-job-stopped-part-way = Export Job { $job } stopped part-way after writing { $files }: { $reason }
# $job is the .snxout file; $reason is why, in English. The answer to the write
# was lost, so which files were written is not known.
notice-output-job-unfinished = Export Job { $job }: the package may be unfinished: { $reason }
# $job is the .snxout file, $profile the run profile, $count its outputs out of
# date when the project closed (mockup row 114, Before closing the project: Ask).
notice-output-job-out-of-date = Export Job { $job }: profile { $profile } has { $count } outputs out of date. Open the project and run it to bring them up to date.
# $error is why, in English.
notice-sheet-png-failed = PNG export failed: { $error }
notice-preview-no-pages = Preview has no pages for the selected range. Check page range input.
# $reason is why, in English.
notice-preview-render-failed = The preview could not be rendered: { $reason }

## Board sketch

# The board kept its sketch and the last refusal follows on its own line.
# $board is the board file name; $refusal is the already-worded refusal.
notice-board-sketch-held-why =
    { board-sketch-held }
    { $refusal }

## Links

# $url is the web address; $error is the system's reason, in English.
notice-link-not-opened = Could not open { $url } in a browser: { $error }
# The browser was started but the launch did not finish. $url is the web
# address; $error is the system's reason, in English.
notice-link-launch-incomplete = The browser launch for { $url } did not complete: { $error }

## Messages lines of a schematic edit and of a sheet load (#2644). Counts
## come as text, written as the code always wrote them. $error is the
## engine's reason, in English.

# An edit passed over locked objects. $count is how many; $names lists them
# ("R1, R2").
notice-edit-locked-skipped = Skipped { $count } locked object(s): { $names }; unlock in Properties to change them
# An edit refused on a sheet a newer Signex wrote. $name is the file name, or
# notice-edit-this-sheet; $format is the newer format ("snxsch/1.7").
notice-edit-read-only = Not changed: { $name } is read-only, written by a newer { -brand-name } ({ $format }). Edit it in that version.
notice-edit-this-sheet = This sheet
# An edit refused on a library device sheet opened from a device sheet symbol
# (#3511). $name is the file name, or notice-edit-this-sheet; $library is the
# library's name.
notice-edit-library-device = Not changed: { $name } is read-only, a library device sheet of { $library }. Edit it in the library.
# An edit refused because what it changes is locked. $action is what the edit
# would do, in English ("moved"); $names lists the objects ("R1, R2").
notice-edit-item-locked-one = { $name } is locked and cannot be { $action }; unlock it in Properties first
notice-edit-item-locked-many = { $names } are locked and cannot be { $action }; unlock them in Properties first
# `place_junction` where a junction already is (#4059). $id is that junction's
# id; $x and $y are the point in mm, as text.
notice-edit-junction-already-there = place_junction: junction { $id } is already at { $x },{ $y }; nothing was added
notice-edit-command-execution-failed = Engine command execution failed: { $error }
notice-edit-command-failed = Engine command failed: { $error }
notice-edit-undo-failed = Engine undo failed: { $error }
notice-edit-redo-failed = Engine redo failed: { $error }
notice-edit-group-step-failed = Engine group step failed: { $error }
# A command client's step of several sheets failed to commit, and a sheet that
# had already landed could not be taken back. $name is the file name.
notice-edit-take-back-failed = Command client edit: could not take back { $name } after a failed commit: { $error }
# A project-wide undo or redo refused. $run names the step ("project-wide
# annotate"), $noun the run alone ("annotate") and $command its command
# ("Annotate"), all in English; $files lists sheet file names.
notice-edit-group-redo-dropped = Cannot redo the { $run }: { $files } went back to its saved state. Run { $command } again.
notice-edit-group-undo-blocked = Cannot undo the { $run }: { $files } has a later step (an edit or a net-class pick). Undo the newer edit on { $files } first.
notice-edit-group-redo-blocked = Cannot redo the { $run }: { $files } was edited after the undo, so the { $noun } can't be redone across sheets.
notice-edit-group-undo-out-of-reach = Cannot undo the { $run }: { $files } was saved and closed, or no longer holds this step, so no sheet was changed.
notice-edit-group-redo-out-of-reach = Cannot redo the { $run }: { $files } was saved and closed, or no longer holds this step, so no sheet was changed.
# Clear All Net Colors ran on one sheet. $name is its file name.
notice-net-colors-cleared = Cleared net-color overrides on { $name }
# Repair Pin Junctions ran. $count is how many junctions it added.
notice-pin-junctions-added = Added { $count } pin junction(s)
notice-pin-junctions-none = No pin touches a wire without a junction
# A sheet read from disk whose engine could not start. $file is its path.
notice-load-not-installed = { $file } could not be loaded into the editor ({ $error }); the sheet already open was kept
# The same for a sheet a git restore wrote behind a tab not in view.
notice-load-restore-engine-failed = [git] restore: { $file } was restored but its engine could not start: { $error }
# A Reload or a History restore whose sheet was edited meanwhile. A restore has
# written the file by then, so this says only that it may differ. $file is a name.
notice-load-edited-during-read = { $file } was edited while it was read, so the open sheet was kept. The file on disk may hold another version.
# What Sync Sheet Pins did for one child file (#359). $file is the file a sheet
# symbol names; $symbol is that symbol's name; $names, $added and $removed list
# port names ("SCL, SDA"); $count is how many labels.
notice-sync-pins-no-slot = Sync Sheet Pins: no free slot on sheet symbol '{ $symbol }' ('{ $file }') for { $names }; enlarge the sheet symbol or move the wires on its edge, then sync again
notice-sync-pins-blank-labels = Sync Sheet Pins: '{ $file }' has { $count } Hierarchical or Global label(s) with blank text; they name no port and were ignored
notice-sync-pins-no-ports = Sync Sheet Pins: '{ $file }' has no hierarchical or global labels, so it exposes no ports
notice-sync-pins-no-ports-removed = Sync Sheet Pins: '{ $file }' has no hierarchical or global labels, so it exposes no ports; its auto-generated sheet pins were removed
notice-sync-pins-added-removed = Sync Sheet Pins: updated pins for '{ $file }': added { $added }; removed { $removed }
notice-sync-pins-added = Sync Sheet Pins: updated pins for '{ $file }': added { $added }
notice-sync-pins-removed = Sync Sheet Pins: updated pins for '{ $file }': removed { $removed }
notice-sync-pins-updated = Sync Sheet Pins: updated pins for '{ $file }'
notice-sync-pins-match = Sync Sheet Pins: pins for '{ $file }' already match its labels
# What a DXF import left out (#1667). $count is how many entities of the file
# $file (a path) are of a kind the import does not read.
notice-import-graphics-skipped = Import graphics: { $count } entit(ies) in { $file } are not lines, circles, arcs or polylines and were skipped.
# What a placed design block or snippet leaves out (#1667). $count is how many
# sheet symbols the file $file (a path) has.
notice-design-block-skipped = Place design block: { $count } sheet symbol(s) in { $file } are not placed; a design block carries parts, wires, labels, text and drawings.
# A sheet $file (a path) of the project was not read for the reason $why when
# the parts of a block or a snippet were numbered (#4445).
notice-design-block-uncounted = Designators on paste: { $file } could not be read ({ $why }), so its designators and net names are not counted.
# chrome-copy-help
# After the detail of a Save Failed card (mockup row 11): nothing was lost.
notice-save-failed-edits-kept = Your edits are still open and unsaved.
# The sentence of a Save Failed card whose write failed (mockup row 11).
# $file is the file name; the path and the system's error are shown below it.
notice-save-failed-file = { $file } could not be written.
# Why a save of a document will be refused, in the answers of list_documents
# and query_document_holders. $name is the file name; $format is the format it
# was written in, such as "snxprj/1.5"; $library is the library's name.
notice-save-refused-library-read-only = The library "{ $library }" is open read-only, so nothing is saved into it.
notice-save-refused-newer-format = { $name } was written by a newer { -brand-name } ({ $format }), so this build does not save it.
notice-save-refused-repaired = { $name } was repaired when it opened and is written only when you save it yourself (Save on its tab).
notice-save-refused-stale = { $name } changed on disk and was not read again, so what is open here is out of date. Close and reopen it before you save it.

## A project written by a newer version opens read-only (#2904)

# The Save Failed card. $project is the project's name; $format is the
# format it was written in, such as "snxprj/1.5".
notice-project-read-only-save = '{ $project }' was written by a newer { -brand-name } ({ $format }) and is read-only in this build, so it was not saved. Edit it in that version.
# The Rename dialog's error. $project is the project's name; $format is the
# format it was written in.
notice-project-read-only-rename = Not renamed: '{ $project }' was written by a newer { -brand-name } ({ $format }) and is read-only in this build, so its file list cannot change. Nothing was changed.
# $project is the project's name; $file is the new sheet's file name.
notice-project-read-only-add = '{ $project }' was written by a newer { -brand-name } and is read-only in this build, so { $file } was not created.
# Add Existing in such a project. $project is the project's name; $count is
# how many files were picked (a whole number); $files lists their names.
notice-project-read-only-add-existing =
    { $count ->
        [one] '{ $project }' was written by a newer { -brand-name } and is read-only in this build, so its file list cannot change: { $files } was not added. Nothing was copied.
       *[other] '{ $project }' was written by a newer { -brand-name } and is read-only in this build, so its file list cannot change: { $files } were not added. Nothing was copied.
    }
# Remove from Project or Delete in such a project. $project is the
# project's name; $file is the file's name.
notice-project-read-only-remove = '{ $project }' was written by a newer { -brand-name } and is read-only in this build, so its file list cannot change: { $file } was not removed. Nothing was moved or deleted.
# A board opened with vias whose side has its own mask expansion but no
# tented setting (#4486): such a side was open before and reads as covered
# now. $file is the board's path; $count is how many vias.
notice-board-vias-covered-without-tenting =
    { $count ->
        [one] { $file }: 1 via has a side with its own mask expansion and no tented setting. That side now reads as covered, so the design rule check and the 3D view show no mask opening there. If it should be open, untick Tented for that side under Protection in the via's properties. If it should stay covered, untick Tented, set that side's Source to Rule under Solder Mask Expansion, then tick Tented again. Either way this note stops.
       *[other] { $file }: { $count } vias have a side with its own mask expansion and no tented setting. Those sides now read as covered, so the design rule check and the 3D view show no mask opening there. If a side should be open, untick Tented for it under Protection in the via's properties. If it should stay covered, untick Tented, set that side's Source to Rule under Solder Mask Expansion, then tick Tented again. Either way this note stops.
    }
