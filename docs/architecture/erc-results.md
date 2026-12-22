# ERC results: one source, GUI copies

`DocumentState::erc` (`ErcRun`, `crates/signex-app/src/app/core/checks/erc.rs`)
holds the only list of ERC findings: `violations_by_path`, one list per sheet
file, with the run state beside it (`generation`, `running`, `epoch`,
`run_epoch`, `run_project`). The handlers write it only through the
`impl DocumentState` methods of `app/state/erc_run.rs` (ADR-0006 slice 4b,
#2448, #4198).

## Reading the findings

A sheet's findings are a query, never a stored list:
`Signex::erc_findings_shown_on(path)` returns the findings filed for `path`
that `findings_present_in` still finds in the sheet (`handlers/erc/stale_findings.rs`).
It runs per event, never per frame. Its readers:

| Reader | Path it asks for |
|---|---|
| Canvas markers (`refresh_active_erc_from_cache`) | the caller's: `tabs[active_tab].path` after a run, a tab switch or a project close; `active_path` after a live check or an edit |
| Harness panel rows (`harness_mismatch_rows`) | `active_path`, the sheet whose connector the panel shows |
| ERC panel rows (`build_erc_diagnostic_entries`) | every filed sheet |

Which of the two paths should project the markers is an open question (see
the ignored probe `the_main_windows_harness_rows_stay_on_its_sheet_after_an_edit_in_a_detached_window`);
each call site keeps its source until it is answered.

## GUI copies and when they are rebuilt

Three copies stay in the GUI because a view reads them every frame:

- **Canvas markers** (`Canvas::erc_markers`): rebuilt from the query when a
  run is kept, a live check is filed, the tab changes, an edit lands on the
  active sheet, ERC is cleared and a project closes.
- **Panel snapshot** (`PanelContext::erc_diagnostics`, `erc_ran`,
  `erc_running`, `erc_results_stale`): rebuilt by every `refresh_panel_ctx`.
- **Harness rows** (`PanelContext::harness.mismatches`): rebuilt when the
  harness key changes; the key hashes the active sheet's filed mismatches, so
  a run, a live check, a Clear or a project close that changes them rebuilds
  the rows at the next refresh. Clear refreshes the panel itself.

There is no cache key on `ErcRun`: nothing per frame reads it, so a copy is
correct as long as every writer is followed by its rebuild above.

## Late results

- A Run ERC result is kept only if its `generation` is still current
  (a newer run or a Clear moves it) and `ErcRun::lands_in` holds: the project
  in view at the start (`run_project`) is still open and no other project is
  in view. A run started with no project in view is not judged by project.
  A dropped run says so in Messages.
- A live check result is kept only if its live token is current. Clear and a
  project close drop a check still out (`LiveErc::supersede`); a close owes
  the remaining sheets a new check. Another project coming into view does
  not drop it.
- Closing a project drops the findings and page frames of the sheets that
  close with it, decided as its engine sweep decides
  (`closes_with_project` in `close_project/mod.rs`; `ErcRun::forget_sheets`).
  A run still out records them in `ErcRun::forgotten` and does not file them
  when it is kept. When the newest run was of the closing project, its rule
  set, waiver facts and checked counts go too (`ErcRun::forget_run_facts`).

What the panel and `check_erc` list with a loose sheet open, or in a project
with no declared root, is an open question; see the ignored probes in
`handlers/erc/erc_one_source_pin_tests.rs`.
