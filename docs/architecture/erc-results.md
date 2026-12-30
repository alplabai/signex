# ERC results: one source, GUI copies

`DocumentState::erc` (`ErcRun`, `crates/signex-app/src/app/core/checks/erc.rs`)
holds the only list of ERC findings: `violations_by_path`, one list per sheet
file, with the run state beside it (`generation`, `running`, `epoch`,
`run_epoch`, `run_project`), the sheets the newest kept run checked
(`covered_sheets`) and the `result_revision`. The handlers write it only
through the `impl DocumentState` methods of `app/state/erc_run.rs` (ADR-0006
slice 4b, #2448, #4198).

## Reading the findings

A sheet's findings are a query, never a stored list:
`Signex::erc_findings_shown_on(path)` returns the findings filed for `path`
that `findings_present_in` still finds in the sheet (`handlers/erc/stale_findings.rs`).
It runs per event, never per frame. Each view passes the path of the sheet it
shows (Hakan, #4198):

| Reader | Path it asks for |
|---|---|
| Main canvas markers (`refresh_active_erc_from_cache`) | after a run, a live check, a Clear or a project close (`refresh_erc_views`) and after an edit: `active_path`, the sheet the main slot draws (after an edit inside a window's swap, that window's sheet); on a tab switch (`sync_active_tab`): `tabs[active_tab].path`, the same sheet for a schematic tab |
| Undocked window canvas markers (`refresh_erc_views`) | the window's own sheet (`WindowKind::UndockedTab`) |
| Harness panel rows (`harness_mismatch_rows`) | `active_path`: the main window's sheet for the main panel, the window's sheet for a window's panel |
| ERC panel rows (`build_erc_diagnostic_entries`) | every filed sheet |

An edit in an undocked window changes only that window's markers; the main
window's markers, Harness rows and ERC row navigation stay on its own sheet.

## Whether ERC was run

An empty list reads as "clean" only when ERC was run for what is in view.
`ErcRun::was_run_for`, asked through `DocumentState::erc_was_run_here`, is the
one answer (#4387). The ERC panel, the board's health card and the ERC report
read it, and an undocked window asks it for its own sheet.

| In view | ERC was run when |
|---|---|
| A document of a project | the kept run is of that project (`kept_project`) |
| A sheet of no project | the kept run read that sheet (`covered_sheets`) |
| A board or editor tab of no project, or nothing | the kept run is of the project last active, the one Run ERC would run; with no such project, any result is held |

A board or editor tab counts for its own project from the moment it opens
(`DocumentState::project_of_tab`). A board that opens in front also makes that
project the active one, as a tab switch does, so Run ERC runs it. An editor tab
does that only on a tab switch. The Run button of an undocked window's ERC panel
runs the main window's project (`PanelMsg::runs_in_window`), so a window of
another project still says not run after it.

The ERC report takes its name, folder, waivers and sheet paths from the project
this answer is about (`DocumentState::erc_project_in_view`), not from the active
project. The two differ when a project is opened with a board in front: opening
it makes it the active project and opens no tab. The report's menu row needs a
sheet in view, so the report meets this only when the view moves to a board
while its save dialog is open. Run ERC follows the active project, so until the
next tab switch it runs the project just opened, and the board still says not
run after it.

A run of project P also reads the open tabs of project Q, but not the rest of
Q, so it does not count as a run of Q. Its findings on those tabs stay listed
in the panel, and P's result stands again when P comes back into view. With no
run kept, what a live check filed counts for the project of that sheet, or for
that loose sheet.

## GUI copies and when they are rebuilt

Three copies stay in the GUI because a view reads them every frame. They are
rebuilt on events, never per frame:

- **Canvas markers** (`CanvasSlot::erc_markers`): every canvas is rebuilt
  from its own sheet by `refresh_erc_views` when a run is kept, a live check
  is filed, ERC is cleared and a project closes; the main one also on a tab
  switch, and the canvas of the sheet edited after an edit.
- **Panel snapshot** (`PanelContext::erc_diagnostics`, `erc_ran`,
  `erc_running`, `erc_results_stale`): rebuilt by every `refresh_panel_ctx`.
  An undocked window's context is rebuilt when its key changes; the key holds
  `result_revision`, so a live check reaches it too.
- **Harness rows** (`PanelContext::harness.mismatches`): rebuilt when the
  harness key changes. The key holds the project in view, the sheet, its
  revision and `result_revision`.

`result_revision` moves when the findings change: a kept run, a live filing,
a forget at a project close and a Clear. It does not move when a run starts
or ends. The run token (`generation`) is not the key, because a live check
does not move it. Presentation filters stay in the GUI and are not part of
the key.

## Late results

- A Run ERC result is kept only if its `generation` is still current
  (a newer run or a Clear moves it) and `ErcRun::lands_in` holds: the project
  in view at the start (`run_project`) is still open and the main window shows
  that project or the one it showed at the start (`run_view`). The two differ for a
  run started in an undocked window of another project, such as a net waiver
  picked there; `run_in_window` notes the main window's project
  (`InteractionState::main_window_project`) while that window's sheet is in
  `active_path`. A run started with no project in view is not judged by
  project.
  A dropped run says so in Messages; a failed one adds its own error to
  that line.
- A live check result is kept only if its live token is current. Clear drops
  the wait still owed and the check still out (`LiveErc::clear`), and the next
  check reads against the sheets as they are at the Clear, so it brings no
  finding of an edit made before it. Another project coming into view and a
  project close drop them too (`LiveErc::restart_owed`, as Hakan asked on
  #4198); the edit is then owed a new check after a new wait. An edit is
  noted at each sheet it changed (the sheets whose engine revision moved),
  in that sheet's own project, whichever window showed it and whichever
  project is in view (`LiveErc::edited_in`, #4370); an edit that changed
  no sheet (a project edit) is noted at the document in view. Edits of
  several projects before one check are each noted. The owed check is one
  check per project: each project an edit was noted in, and each project of
  an open sheet that differs from its live baseline. Each reads its own
  project's rules, waivers, pages and root from the core and judges only
  that project's open tabs (`owed_live_erc_inputs`, #4363, #4370); a loose
  sheet is a check of its own. The open sheets are snapshot once for all
  of them; each run's copy is made in the worker. A sheet not open gets
  the changed net names as its scope only when it is a page of a project
  checked (or a sheet the check filed): another project's findings on a
  net of the same name stay. The core stays their one source, nothing is
  copied. A note whose project, or loose sheet's tab, has closed by the
  time the check would start is dropped; with no check left, the check is
  dropped unrun. The notes go when nothing is owed any more (the check lands
  with no newer wait, a Run ERC drops the check out with no wait owed, a
  Clear). A template change notes nothing and forgets every baseline, so
  every open sheet is checked, each by its own project.
- Closing a project drops the findings and page frames of the sheets that
  close with it, decided as its engine sweep decides
  (`closes_with_project` in `close_project/mod.rs`; `ErcRun::forget_sheets`).
  A run still out records them in `ErcRun::forgotten` and does not file them
  when it is kept. When the kept results are of the closing project
  (`ErcRun::kept_project`, adopted from `run_project` by `keep`, so a newer
  run that was dropped or failed does not count), every held finding goes,
  not only what that run filed: the findings and page frames of every sheet
  it checked, open tabs of other projects too, so none of them reads as a
  clean run, the live-check findings merged into any open tab since the
  run, and its rule set, waiver facts and checked counts
  (`ErcRun::forget_kept_run`). No row stays selected.

## Run ERC and `check_erc`

`check_erc` writes nothing to the ERC panel, the ERC state or Messages
(#2199). At the same root, sheet set, revisions, rules and waivers, its
findings and waived findings are those of the core result, before any
presentation filter.

Run ERC also checks every loose sheet open in a tab, and lists it in
`covered_sheets`; `check_erc` of a project sheet checks the project only.
That difference is current behaviour, pinned by
`a_loose_sheet_open_is_checked_by_run_erc_and_not_by_check_erc`; changing it
needs a decision of its own.

For the sheets of a project with no declared root sheet, Run ERC starts at
the sheet in view and `check_erc` at the sheet it names. Every listed page is
walked too, and a page reached from another is walked as its child
(signex-net `project_roots` and `order_roots`), so the findings are the same
whichever project sheet is in view. This is pinned by
`with_no_declared_root_run_erc_and_check_erc_start_at_different_sheets_and_find_the_same`
and `with_no_declared_root_and_the_named_sheet_in_view_run_erc_and_check_erc_agree`
(`handlers/erc/erc_one_source_pin_tests.rs`). Left open: a sheet outside the
project (pinned by `a_loose_sheet_open_is_checked_by_run_erc_and_not_by_check_erc`)
and reference cycles, which have not been compared.
