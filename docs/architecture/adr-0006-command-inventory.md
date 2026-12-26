# ADR-0006 slice 6: command inventory

- **Tree:** `e33264217` (`origin/trunk` after #4196, 2026-12-22). Every count and every file:line reference below was taken there. #4196 (the board job warnings and the title-bar tests) touched none of the cited files and none of the counted names. A later commit that changes only documentation leaves every count and line as it is. #4164 (the command client's journals through the `JournalSink` port) changed no count: its files hold none of the wrapper call sites and no read of `active_path`. It moved one cited line (the `active_path` write of the project rename, now `project_rename.rs:212`) and it made the command client's journal appends the third production effect that runs through admission and `perform` (section 2.1).
- **Where it differs from the slice 6 row of ADR-0006:** it adds no command id where none exists, because #4203 sends the missing ids through catalog review (question 3).
- **Kind:** an inventory. It moves no handler, adds no command id, and changes no `gui_only` flag, guard list or command behaviour. With it comes the call-site count ratchet the slice 6 row asks for (`scripts/check_wrapper_call_sites.sh`, section 1.2).
- **Record:** [ADR-0006](adr-0006-application-core.md), slice 6; issue #4203 (this inventory); tracking issues #2326 and #2704.
- **Status of what it says:** every mapping in it is read from the code at the named revision. A destination marked *proposed* is this document's suggestion for review, not a decision. The 15 questions of "Questions and decisions" are decided: proposed by Hakan (#2704, issuecomment-7959482861), agreed by Caner on 2026-12-22.

## Purpose

The slice 6 row of ADR-0006 ("Slice gates") says: "Before the first area moves, an inventory PR maps every production call site of the edit-tail and load wrappers to a catalog command (adding ids where none exists) or to a GUI-only table entry that calls `execute`; each area then moves its mapped sites with its handlers. *Amended 2026-12-02:* the inventory also maps `signex-cli`'s `check`, `render` and `token` subcommands to catalog commands, and `active_path`, `active_project` and `picks_own_project` go with the active-document operand." "Consequences" adds that new wrapper call sites are allowed until this inventory counts them, that the count may only fall from then on, and that wrapper call sites do not count as dual paths under slice 6's stop-if until they are mapped.

Issue #4203 asks for each production caller's source path and function, wrapper, driving surface, existing catalog id or proposed destination, operand source, owning area and test; totals per wrapper that reconcile, with the test-only exclusions shown; a removal criterion and a parity test per area; the smallest area whose prerequisites are met; and where the open registry, admission, SS-4 or a missing IO port is needed. Section 1 maps the wrapper call sites, section 2 groups them by area, section 3 covers the three `signex-cli` subcommands and section 4 the active-document fields.

## Method

- **The functions.** The edit-tail wrappers are the nine lines of `scripts/sheet-change-wrappers.txt`; their public forms are the ten that ADR-0006 "Consequences" lists (the nine of #2704 plus `apply_engine_command_noticing`, #2552). The load wrappers are the seven lines of `scripts/document-load-wrappers.txt`. #4148 (#4147) added two forwarding methods that the lists do not name and that call a load wrapper: `open_schematic_tab_behind` and `attach_parked_schematic_tab_behind` (`load_gateway.rs:249`, `:274`). This inventory follows them to their callers, as #4203 asks, so it counts 28 functions.
- **Method and free function.** Since #4148, `open_schematic_tab` and `attach_parked_schematic_tab` are each a method that forwards to a private free function of the same name (`load_gateway.rs:551`, `:635`), as `install_reloaded_schematic` already was. The free function is the wrapper the guard sees ("a second fn of a listed name in that file counts as the wrapper", `scripts/check_document_load_seam.sh`). A call from the method to its free function is a call from inside the set.
- **A call site** is a line under `crates/` that calls one of the 28 names (`name(`), is not a comment and is not the definition. A line is counted once per name it calls.
- **Production** excludes test code: files under a `tests/` directory, `tests.rs`, `*_tests.rs`, files under a `*_tests/` directory, files of a module declared under `#[cfg(test)]`, and lines inside a `#[cfg(test)]` item of a production file. The `git grep` commands of section 5 apply the path rules; the lines they still return inside `#[cfg(test)]` items are listed by name in section 1.5, so the subtraction can be checked by hand.
- **Delegation inside the set.** A call from one of the 28 functions to another (a public form to its wrapper, a method to its free function, a load wrapper to `apply_loaded_schematic`) is counted apart (section 1.4): it goes when the functions go and maps to no command. The guard (section 1.2) also names `apply_engine_commands_noticing`, the batch form of `apply_engine_command_noticing`, as a form of `apply_engine_commands_reporting`; no function of that name exists at this tree, so it adds no row and no count.
- **The catalog** is the command catalog of `signex-commands`, read through its golden file `crates/signex-app/src/keymap/testdata/catalog.golden.tsv` (666 ids, 242 flagged `gui_only`). The operand handlers are the `HANDLERS` table of `crates/signex-app/src/app/command/operand_handlers.rs` (343 rows).
- **Flags on an id:** `[G]` the catalog flags it `gui_only`; `[O]` it has an operand handler (`execute` with operands, `run_operands`); no mark, neither.
- **Columns of the site table (1.3).**
  - *Surface*: what drives the site today: menu/keymap (a catalog id through the bridge or the Active Bar table), Active Bar, canvas, Properties, dialog, panel, context menu, project tree, tab switch, command-log replay, extension, and "command client, CLI, replay" for an operand handler (the command-client socket, `signex-cli run`, and a command-log replay of an operand command).
  - *Catalog id or destination*: the ids that reach the site today, as read from the code (an observation, not a decision). Where no id reaches the site, the cell says *proposed:* and names a destination for catalog review (section 1.6 gives the reason).
  - *Route*: how the site is reached today:
    - **operands**: the id's operand handler reaches the site (it may also be reached from the GUI);
    - **bridge**: the id resolves through `core_to_message` (`app/command/bridge.rs`) or the Active Bar table (`app/command/active_bar.rs`) to the message whose handler reaches the site;
    - **not via the id**: the GUI site makes the same edit as the id's operand handler but through its own commit;
    - **shared tail**: a helper that several ids (and sometimes callers with no id) reach;
    - **no id**: no catalog command reaches the site.
  - *Operand source*: where the site's target and values come from today: operands, the selection, the click and the pre-placement form, a message payload, a dialog's state, the active tab.
  - *Area*: the module of `crates/signex-commands/src/catalog/` that holds the ids (the area names of #2447, which slice 6 uses for the handler areas). For a site with no id, or a shared tail with no single owner, the area is *proposed*.
  - *Test*: one existing test whose body calls the site's function, sends its message or runs its id. It was found by a search over the test bodies at `e33264217` and read for the rows whose note traces the path; "none" means no test body names the function, the message or the id. It is evidence that a test reaches the site, not a coverage measurement. 33 of the 199 rows say "none" (row 23 among them). A missing reference does not show that the site has no coverage: a test can reach it through a path the search did not follow (a shared tail, a message sent by a helper), and a named test can still leave its behaviour unchecked. Test paths are relative to `crates/signex-app/`: `tests/…` is its integration-test folder, `src/…` its library outside `src/app/`, and any other path is under `src/app/`.
- **The mapping is a static reading** of the code at `e33264217`: the entry message, the caller list (`git grep` of the function name, followed through forwarding methods) and the module documentation. Every row was traced to the end; where the path from the entry to the site is not obvious, the row's note gives it.
- **Field reads** (section 4) are `.active_path`, `.active_project` and `.picks_own_project` on the owning struct, outside test code. Writes and the fields of the same name on other structs are listed and set apart. "What it decides" is a mechanical pattern class (below), not a per-site trace.

## 1. Edit-tail and load wrappers

### 1.1 The 28 functions

All paths are under `crates/signex-app/src/app/`.

| Function | Kind | Defined at | Delegates to | Removed in | Production sites outside the set | Calls from inside the set |
|---|---|---|---|---|---|---|
| `apply_engine_commands_reporting` | edit-tail wrapper | `mutation_gateway.rs:56` | core half | slice 6 | 21 | 1 |
| `apply_engine_command_recording` | edit-tail wrapper | `mutation_gateway.rs:183` | core half | slice 6 | 0 | 3 |
| `finish_schematic_mutation` | edit-tail wrapper | `mutation_gateway.rs:341` | core half | slice 6 | 5 | 0 |
| `apply_engine_step` | edit-tail wrapper | `mutation_gateway.rs:260` | core half | slice 6 | 0 | 2 |
| `mark_active_document_dirty` | edit-tail wrapper | `mutation_gateway.rs:234` | core half | slice 6 | 2 | 1 |
| `execute_on_sheet` | edit-tail wrapper | `handlers/editing_commands/sheet_on.rs:29` | core half | slice 6 | 6 | 0 |
| `step_sheet_on` | edit-tail wrapper | `handlers/editing_commands/sheet_on.rs:53` | core half | slice 6 | 2 | 0 |
| `after_sheet_change` | edit-tail wrapper | `handlers/editing_commands/sheet_on.rs:77` | core half | slice 6 | 7 | 1 |
| `refuse_if_read_only_at` | edit-tail wrapper | `read_only_refusal.rs:29` | core half | slice 6 | 7 | 1 |
| `apply_engine_command` | public form | `mutation_gateway.rs:99` | `apply_engine_command_checked` | slice 6 | 77 | 0 |
| `apply_engine_command_checked` | public form | `mutation_gateway.rs:112` | `apply_engine_command_reporting` | slice 6 | 0 | 1 |
| `apply_engine_command_reporting` | public form | `mutation_gateway.rs:125` | `apply_engine_command_recording` | slice 6 | 14 | 1 |
| `apply_engine_command_unrecorded` | public form | `mutation_gateway.rs:144` | `apply_engine_command_recording` | slice 6 | 1 | 0 |
| `apply_engine_command_noticing` | public form | `mutation_gateway.rs:164` | `apply_engine_command_recording` | slice 6 | 1 | 0 |
| `apply_engine_commands` | public form | `mutation_gateway.rs:30` | `apply_engine_commands_checked` | slice 6 | 24 | 0 |
| `apply_engine_commands_checked` | public form | `mutation_gateway.rs:43` | `apply_engine_commands_reporting` | slice 6 | 0 | 1 |
| `apply_engine_undo` | public form | `mutation_gateway.rs:250` | `apply_engine_step` | slice 6 | 2 | 0 |
| `apply_engine_redo` | public form | `mutation_gateway.rs:256` | `apply_engine_step` | slice 6 | 1 | 0 |
| `refuse_if_active_read_only` | public form | `read_only_refusal.rs:18` | `refuse_if_read_only_at` | slice 6 | 10 | 0 |
| `open_schematic_tab` | load wrapper | `load_gateway.rs:551` (method form at `:237`) | load core half | slice 5b | 5 | 2 |
| `open_schematic_tab_behind` | forwarding method (#4148) | `load_gateway.rs:249` | `open_schematic_tab` | slice 5b, with it | 1 | 0 |
| `restore_loaded` | load wrapper | `handlers/autosave_recovery.rs:101` | load core half | slice 5b | 1 | 0 |
| `install_reloaded_schematic` | load wrapper | `handlers/document_files/history.rs:851` (method form at `:524`) | load core half | slice 5c | 1 | 1 |
| `apply_loaded_schematic` | load wrapper | `load_gateway.rs:498` | load core half | slice 6 | 0 | 5 |
| `attach_parked_schematic_tab` | load wrapper | `load_gateway.rs:635` (method form at `:268`) | load core half | slice 6 | 6 | 2 |
| `attach_parked_schematic_tab_behind` | forwarding method (#4148) | `load_gateway.rs:274` | `attach_parked_schematic_tab` | slice 6, with it | 2 | 0 |
| `sync_visible_document_from_active_tab` | load wrapper | `load_gateway.rs:336` | load core half | slice 6 | 1 | 0 |
| `clear_schematic_ui_state` | load wrapper | `load_gateway.rs:387` | load core half | slice 6 | 2 | 0 |

### 1.2 Totals

Per name, at `e33264217`. "grep" is what the per-name command of section 5 prints; "test" is the lines of section 1.5; "production" is grep minus test; "inside" is section 1.4; "outside" is the 1.3 rows.

| Name | grep | test | production | inside the set | **outside (1.3)** |
|---|---|---|---|---|---|
| `apply_engine_commands_reporting` | 24 | 2 | 22 | 1 | **21** |
| `apply_engine_command_recording` | 3 | 0 | 3 | 3 | **0** |
| `finish_schematic_mutation` | 5 | 0 | 5 | 0 | **5** |
| `apply_engine_step` | 2 | 0 | 2 | 2 | **0** |
| `mark_active_document_dirty` | 3 | 0 | 3 | 1 | **2** |
| `execute_on_sheet` | 6 | 0 | 6 | 0 | **6** |
| `step_sheet_on` | 2 | 0 | 2 | 0 | **2** |
| `after_sheet_change` | 9 | 1 | 8 | 1 | **7** |
| `refuse_if_read_only_at` | 8 | 0 | 8 | 1 | **7** |
| `apply_engine_command` | 78 | 1 | 77 | 0 | **77** |
| `apply_engine_command_checked` | 5 | 4 | 1 | 1 | **0** |
| `apply_engine_command_reporting` | 15 | 0 | 15 | 1 | **14** |
| `apply_engine_command_unrecorded` | 1 | 0 | 1 | 0 | **1** |
| `apply_engine_command_noticing` | 1 | 0 | 1 | 0 | **1** |
| `apply_engine_commands` | 25 | 1 | 24 | 0 | **24** |
| `apply_engine_commands_checked` | 1 | 0 | 1 | 1 | **0** |
| `apply_engine_undo` | 2 | 0 | 2 | 0 | **2** |
| `apply_engine_redo` | 1 | 0 | 1 | 0 | **1** |
| `refuse_if_active_read_only` | 10 | 0 | 10 | 0 | **10** |
| `open_schematic_tab` | 14 | 7 | 7 | 2 | **5** |
| `open_schematic_tab_behind` | 1 | 0 | 1 | 0 | **1** |
| `restore_loaded` | 3 | 2 | 1 | 0 | **1** |
| `install_reloaded_schematic` | 2 | 0 | 2 | 1 | **1** |
| `apply_loaded_schematic` | 7 | 2 | 5 | 5 | **0** |
| `attach_parked_schematic_tab` | 8 | 0 | 8 | 2 | **6** |
| `attach_parked_schematic_tab_behind` | 2 | 0 | 2 | 0 | **2** |
| `sync_visible_document_from_active_tab` | 1 | 0 | 1 | 0 | **1** |
| `clear_schematic_ui_state` | 2 | 0 | 2 | 0 | **2** |
| **all 28** | **241** | **20** | **221** | **22** | **199** |

**Per wrapper**, with each public form and forwarding method added to the wrapper it ends in. The slice that removes a wrapper takes all its rows. The call-site count ratchet (`scripts/check_wrapper_call_sites.sh`, baseline `scripts/wrapper-call-sites-baseline.txt`, question 8) holds these totals for the nine edit-tail wrappers and the four load wrappers that end in slice 6: 180 + 11 = 191. The three load wrappers that end in slices 5b and 5c (8 sites) are not in that number. The same script counts them apart, against `scripts/wrapper-call-sites-io-baseline.txt` (`open_schematic_tab` 6 with its behind form, `restore_loaded` 1, `install_reloaded_schematic` 1): the 8 is its own total, printed on its own line and never added to the 191. It bounds them as the 191 is bounded, exact and only falling; no line, exception or approval raises either file. Their own slices remove them, and the slice that removes one deletes its line and its `IO_FORMS` entry in the script together. When all three are gone the file cannot simply be deleted: the last slice also removes `IO_FORMS`, the file's check in the script and its controls, in the same change.

| Wrapper | Its own sites | Sites of the forms that end in it | **Total** |
|---|---|---|---|
| `apply_engine_commands_reporting` | 21 | `apply_engine_commands` 24, `apply_engine_commands_checked` 0, `apply_engine_commands_noticing` 0 (not defined yet) | **45** |
| `apply_engine_command_recording` | 0 | `apply_engine_command` 77, `apply_engine_command_checked` 0, `apply_engine_command_reporting` 14, `apply_engine_command_unrecorded` 1, `apply_engine_command_noticing` 1 | **93** |
| `finish_schematic_mutation` | 5 | — | **5** |
| `apply_engine_step` | 0 | `apply_engine_undo` 2, `apply_engine_redo` 1 | **3** |
| `mark_active_document_dirty` | 2 | — | **2** |
| `execute_on_sheet` | 6 | — | **6** |
| `step_sheet_on` | 2 | — | **2** |
| `after_sheet_change` | 7 | — | **7** |
| `refuse_if_read_only_at` | 7 | `refuse_if_active_read_only` 10 | **17** |
| `open_schematic_tab` | 5 | `open_schematic_tab_behind` 1 | **6** |
| `restore_loaded` | 1 | — | **1** |
| `install_reloaded_schematic` | 1 | — | **1** |
| `apply_loaded_schematic` | 0 | — | **0** |
| `attach_parked_schematic_tab` | 6 | `attach_parked_schematic_tab_behind` 2 | **8** |
| `sync_visible_document_from_active_tab` | 1 | — | **1** |
| `clear_schematic_ui_state` | 2 | — | **2** |
| **edit-tail (9 wrappers)** | | | **180** |
| **load (7 wrappers)** | | | **19** |
| **all** | | | **199** |

| Count | Value |
|---|---|
| Lines the `git grep` of section 5 returns (28 names) | 241 |
| of which inside `#[cfg(test)]` items (section 1.5) | 20 |
| Production call sites | 221 |
| of which calls from inside the set (section 1.4) | 22 |
| **Production call sites outside the set (section 1.3)** | **199** (edit-tail 180, load 19) |
| Functions those sites sit in | 156 |
| Load-wrapper sites by end slice | slice 6: 11 (`attach_parked_schematic_tab` 8 with its behind form, `clear_schematic_ui_state` 2, `sync_visible_document_from_active_tab` 1, `apply_loaded_schematic` 0); slices 5b/5c: 8 (`open_schematic_tab` 6 with its behind form, `restore_loaded` 1, `install_reloaded_schematic` 1) |

The 199 sites by route:

| Route | Sites | edit-tail / load |
|---|---|---|
| operands | 55 | 52 / 3 |
| bridge | 39 | 37 / 2 |
| shared tail | 20 | 14 / 6 |
| not via the id | 20 | 19 / 1 |
| no id | 65, in 39 functions | 58 / 7 |

By the flags of the ids a row names: 98 rows name at least one id with an operand handler; 25 rows name only `gui_only` ids; 11 rows name ids with neither flag (the align, distribute, bring-to-front, send-to-back, rotate and mirror ids, and two rows that serve many operand commands, `command/agent_edits/single.rs:130` and `command/placement_operands.rs:126`, the second only for a run that names a `document`); 65 rows name no catalog id.

#2704 estimated "about 110 of the ~132 production call sites of the edit-tail wrappers" as GUI handlers. This inventory counts 180 edit-tail sites outside the set because it counts the call sites of the ten public forms as well and counts each call, not each caller.

### 1.3 Production call sites

Paths are under `crates/signex-app/src/app/`. "Note" carries the entry today (the message or caller that reaches the site, as read from the code) and, where it is not obvious, the path from the entry to the site. A destination marked *proposed* is a suggestion for catalog review (section 1.6), not a decision.

| # | Site (`app/…`) | In fn | Wrapper | Surface | Catalog id or destination | Route | Operand source | Area | Test | Note |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `actions.rs:423` | `align_selected` | `apply_engine_commands` | Active Bar; menu/keymap (id → Active Bar table) | `align_left`, `align_right`, `align_top`, `align_bottom`, `align_horizontal_centers`, `align_vertical_centers`, `distribute_horizontally`, `distribute_vertically`, `align_to_grid` | bridge | the selection on the sheet in view | arrange | `view/context_menu/tests/row_effects.rs::align_rows_move_the_selection_as_the_active_bar_does` | ActiveBarMsg::Action (align group). Path: the Active Bar table maps all nine ids to `ActiveBarAction`s (command/active_bar.rs:50-80), and the align arm of `handle_active_bar_action` (handlers/active_bar/action_groups.rs:273-283) calls `align_selected`, whose one commit this is; a board selection returns earlier (`align_pcb_selection`) |
| 2 | `assign_footprints/apply.rs:238` | `commit_assignments` | `finish_schematic_mutation` | dialog (Assign Footprints Apply); command client, CLI, replay | `assign_footprints` [G], `assign_footprint` [O] | operands | dialog picks; operands `document`, `id`/`designator`/`ids`, `footprint` | pcb_sync | `command/footprint_assign_operand_tests.rs::an_assignment_is_what_assign_footprints_applies_in_one_step` | AssignFootprintsMsg (dialog apply). Path: the dialog Apply (`apply_footprint_assignments`) and the `assign_footprint` handler (`assign_footprint_on_sheet`, assign_footprints/apply.rs:34) both end in `assign_across_sheets` → `commit_assignments` |
| 3 | `command/agent_edits/apply.rs:334` | `apply_edits` | `refuse_if_read_only_at` | command client, CLI, replay | `apply_edits` [O] | operands | operands: `document` (else the edit target), ids, values | query | `src/test_adapter/render_snapshot_at_rest_tests.rs::render_snapshot_at_rest_after_an_agent_edit_list_settles` | run_operands |
| 4 | `command/agent_edits/group_run.rs:261` | `undo_landed` | `after_sheet_change` | command client, CLI, replay | `apply_edits` [O] | operands | operands: `document` (else the edit target), ids, values | query | `src/test_adapter/render_snapshot_at_rest_tests.rs::render_snapshot_at_rest_after_an_agent_edit_list_settles` | run_operands → run_group. rollback of a landed group |
| 5 | `command/agent_edits/group_run.rs:381` | `finish` | `after_sheet_change` | command client, CLI, replay | `apply_edits` [O] | operands | operands: `document` (else the edit target), ids, values | query | `command/agent_edits/group_run_tests.rs::a_commit_that_fails_on_the_second_sheet_takes_the_first_back` | run_operands → run_group |
| 6 | `command/agent_edits/land.rs:55` | `land_sheets` | `after_sheet_change` | command client, CLI, replay | `restore_revisions` [O], `revert` [O] | operands | operands: `document` (else the edit target), ids, values | documents | `edit_tail_seam_tests/messages.rs::an_agents_revert_says_what_it_took_back` | run_operands. `land_sheets` is called by restore.rs, revert_older.rs and, since #4148, revert_edits.rs (`take_back`, per-edit revert) |
| 7 | `command/agent_edits/revert.rs:323` | `revert` | `after_sheet_change` | command client, CLI, replay | `revert` [O] | operands | operands: `document` (else the edit target), ids, values | documents | `edit_tail_seam_tests/messages.rs::an_agents_revert_says_what_it_took_back` | run_operands |
| 8 | `command/agent_edits/single.rs:130` | `run_as_one_step` | `after_sheet_change` | command client, CLI, replay | (every id `runs_as_one_step` accepts) | operands | operands of the wrapped command | see question 9 | `command/agent_edits/wire.rs::the_swaps_run_as_one_step_outside_a_list` | run_operands (command-client socket). not one id: the command client's one-step wrapper around any handler |
| 9 | `command/change_component_operands.rs:214` | `change_component_from_operands` | `apply_engine_commands_reporting` | command client, CLI, replay | `change_component` [O] | operands | operands: `document` (else the edit target), ids, values | properties | `command/placed_value_operand_tests.rs::a_changed_component_takes_the_new_rows_value` | run_operands. the GUI path is handlers/placed_part/change_component.rs:416 |
| 10 | `command/directive_operands.rs:172` | `edit_no_erc_rules` | `apply_engine_command_reporting` | command client, CLI, replay | `edit_no_erc_rules` [O] | operands | operands: `document` (else the edit target), ids, values | drawing | `command/no_erc_operand_tests.rs::edit_no_erc_rules_sets_the_list_in_one_undo_step_and_left_out_is_every_rule` | run_operands. the Properties path is handlers/canvas/place_point.rs:236 |
| 11 | `command/document_operands.rs:80` | `color_net` | `refuse_if_read_only_at` | command client, CLI, replay | `color_net` [O] | operands | operands: `document` (else the edit target), ids, values | nets | `command/operand_handler_tests.rs::color_net_by_operands_is_the_pen_click` | run_operands |
| 12 | `command/document_operands.rs:93` | `color_net` | `execute_on_sheet` | command client, CLI, replay | `color_net` [O] | operands | operands: `document` (else the edit target), ids, values | nets | `command/operand_handler_tests.rs::color_net_by_operands_is_the_pen_click` | run_operands |
| 13 | `command/document_operands.rs:106` | `clear_all_net_colors` | `refuse_if_read_only_at` | command client, CLI, replay | `clear_all_net_colors` [O] | operands | operands: `document` (else the edit target), ids, values | nets | `command/operand_handler_tests.rs::clear_all_net_colors_by_operands_is_the_button` | run_operands |
| 14 | `command/document_operands.rs:126` | `clear_all_net_colors` | `execute_on_sheet` | command client, CLI, replay | `clear_all_net_colors` [O] | operands | operands: `document` (else the edit target), ids, values | nets | `command/operand_handler_tests.rs::clear_all_net_colors_by_operands_is_the_button` | run_operands |
| 15 | `command/document_operands.rs:181` | `step` | `step_sheet_on` | command client, CLI, replay | `undo` [O], `redo` [O] | operands | operand `document` | history | `tests/regression/edit_tail_seam.rs::a_net_colour_by_document_then_undo_and_redo_by_document_round_trip_the_dirty_mark` | run_operands. by-path step of a named document |
| 16 | `command/hierarchy_operands.rs:312` | `place_sheet_symbol_from_operands` | `apply_engine_commands_reporting` | command client, CLI, replay | `place_sheet_symbol` [O] | operands | operands: `document` (else the edit target), ids, values | hierarchy | `command/sheet_symbol_check_tests.rs::a_sheet_symbol_whose_file_places_this_sheet_is_a_loop` | run_operands. the GUI tool path is handlers/canvas/sheet_tool.rs:203 |
| 17 | `command/hierarchy_operands.rs:345` | `place_sheet_entry_from_operands` | `apply_engine_commands_reporting` | command client, CLI, replay | `place_sheet_entry` [O] | operands | operands: `document` (else the edit target), ids, values | hierarchy | `src/menu_bar/tests/place_design_rows.rs::sheet_entry_from_an_undocked_sheets_flyout_is_gated_by_that_sheet` | run_operands. the GUI tool path is handlers/canvas/sheet_tool.rs:236 |
| 18 | `command/hierarchy_operands.rs:361` | `sync_sheet_pins_from_operands` | `apply_engine_commands_reporting` | command client, CLI, replay | `sync_sheet_pins` [O] | operands | operands: `document` (else the edit target), ids, values | hierarchy | `command/hierarchy_operand_tests.rs::sync_sheet_pins_adds_removes_and_keeps_entries_by_the_child_file` | run_operands. the GUI path is handlers/canvas/sync_sheet_pins.rs:102 |
| 19 | `command/placed_move.rs:103` | `apply_reporting_wires` | `apply_engine_command_noticing` | Properties (rotation); command client, CLI, replay | `set_object_position` [O], `set_object_rotation` [O] | operands | operands: `document` (else the edit target), ids, values, or the row's item | transform | `command/placed_operand_tests.rs::the_commands_from_operands_edit_as_the_rows_do` | run_operands; Properties rotation picker (handlers/dock/placed_edit.rs:167, `PlacedEditMsg::RotationPicked` → `set_placed_rotation` → command/placed_operands.rs:422) |
| 20 | `command/placed_operands.rs:317` | `apply_placed_edit` | `apply_engine_commands_reporting` | Properties; rich-note editor; command client, CLI, replay | `set_object_position` [O], `set_sheet_symbol_size` [O], `set_symbol_parameter` [O], `set_net_tie` [O], `set_text_note_format` [O], `set_text_note_frame` [O], `set_text_note_size` [O], `apply_rich_note_edit` [O], `set_part_text` [O] | operands | operands: `document` (else the edit target), ids, values or the row's item | properties | `command/placed_operand_tests.rs::the_commands_from_operands_edit_as_the_rows_do` | run_operands; Properties rows. module doc: a Properties row and an operand run call the same method; also `set_part_text` and the Parameters row eye (`set_parameter_shown`, `set_parameter_font`, placed_operands/field_text.rs), `set_text_note_frame` / `set_text_note_size` (command/rich_note_operands.rs:158) and `apply_rich_note_edit` (:187), the rich-note editor's Apply (rich_note/editor.rs:256) and the text-note layout and size rows (handlers/dock/placed_edit.rs:189, :477). `set_object_rotation` goes through row 19 |
| 21 | `command/placed_operands/text.rs:186` | `apply_placed_edits` | `apply_engine_commands_reporting` | Object List inline edit; command client, CLI, replay | `set_object_text` [O] | operands | operands: `document` (else the edit target), ids, values | properties | `command/placed_operands/text_tests.rs::without_operands_the_command_names_the_object_list` | run_operands; Object List inline edit |
| 22 | `command/placement_operands.rs:126` | `on_edit_target` | `after_sheet_change` | command client, CLI, replay; compile (bound tables, sch_tables/refresh.rs:136); Sheet Sync dialog and context menu (sheet_sync/apply.rs:192, sheet_sync/create.rs:137/:163); Properties (timing drafts, timing/draft.rs:340) | (every placement id with a `document` operand) | shared tail | operand `document` | see question 9 | `edit_tail_seam_tests/tail_rules.rs::row_2_a_gateway_edit_on_the_edit_target_marks_the_target_dirty` | run_operands (named `document`). `on_edit_target` also serves image_operands.rs and selection_operands.rs |
| 23 | `command/placement_operands.rs:137` | `run_on_target` | `refuse_if_active_read_only` | command client, CLI, replay | `place_net_label` [O], `place_local_net_label` [O], `place_global_label` [O], `place_hierarchical_label` [O], `place_power_symbol` [O], `place_no_connect` [O], `place_junction` [O], `place_no_erc` [O], `place_wire` [O], `draw_wire` [O], `place_bus` [O], `draw_bus` [O], `place_text` [O], `place_text_string` [O], `draw_line` [O], `draw_graphic_line` [O], `draw_rectangle` [O] | shared tail | operands: `document` (else the edit target), ids, values | placement | none | run_operands. read-only refusal before any placement from operands; also every other `run_edit` user |
| 24 | `command/selection_operands.rs:88` | `arrange` | `apply_engine_command_reporting` | command client, CLI, replay | `bring_drawings_forward` [O], `bring_drawings_to_front` [O], `send_drawings_backward` [O], `send_drawings_to_back` [O] | operands | operands: `document` (else the edit target), ids, values | arrange | `command/arrange_tests.rs::a_z_order_change_reports_its_group_and_undo_restores_the_order` | run_operands |
| 25 | `command/selection_operands.rs:108` | `delete_on_sheet` | `apply_engine_command_reporting` | command client, CLI, replay | `delete_selection` [O] | operands | operands: `document` (else the edit target), ids, values | clipboard | `tests/headless_undo_group.rs::a_headless_delete_selection_lands_in_one_command_group` | run_operands. the GUI path is handlers/editing_commands.rs:75 |
| 26 | `command/sheet_sync_operands.rs:276` | `place_symbol_from_sheet_file` | `apply_engine_commands_reporting` | command client, CLI, replay; context menu (Create Sheet Symbol from Sheet) | `create_sheet_symbol_from_sheet` [O] | operands | operands: `document` (else the edit target), ids, values; the picked file | hierarchy | `tests/regression/context_menu_in_window.rs::create_sheet_symbol_from_an_undocked_sheets_menu_lands_on_that_sheet` | run_operands. The GUI flow commits through the same function (sheet_sync/create.rs:165, after `symbol_sheet_read`); sheet_sync/create.rs:80 is only its read-only gate (row 186) |
| 27 | `command/sheet_sync_operands.rs:358` | `sync_entries_to_symbol` | `apply_engine_commands_reporting` | command client, CLI, replay | `sync_sheet_entries` [O] | operands | operands: `document` (else the edit target), ids, values | hierarchy | `tests/regression/context_menu_in_window.rs::sync_sheet_entries_apply_from_an_undocked_sheet_lands_on_that_sheet` | run_operands. the GUI path is sheet_sync/apply.rs:193 |
| 28 | `command/timing_operands.rs:136` | `place_timing_diagram` | `apply_engine_commands_reporting` | command client, CLI, replay | `place_timing_diagram` [O] | operands | operands: `document` (else the edit target), ids, values | placement | `timing/tests_place.rs::headless_place_takes_a_template_or_the_skeleton` | run_operands |
| 29 | `command/wire_runs.rs:448` | `run_segment_operands` | `apply_engine_commands` | command client, CLI, replay | `place_wire` [O], `draw_wire` [O], `place_bus` [O], `draw_bus` [O] | operands | operands: `document` (else the edit target), ids, values | wiring | `command/wire_run_tests.rs::a_wire_between_two_pin_references_equals_two_clicks_on_the_tips` | run_operands. the GUI tool path is handlers/canvas/place_wire.rs:122/160 |
| 30 | `compare_board/apply.rs:418` | `sheets_back_from_group` | `after_sheet_change` | dialog (Compare board Apply); command client, CLI, replay | `apply_board_schematic_differences` [O] | operands | the compare read and the picked rows; operands `document`, `to_board`, `to_schematic` | pcb_sync | `compare_board/job_tests.rs::apply_by_id_makes_what_the_dialogs_apply_makes` | Compare board Apply refused part-way (take_back_compare_apply, compare_board/apply.rs:349/362). #4146: the take-back of an Apply refused part-way; GUI Compare Apply and the operand run both reach `apply_compare_plan` (apply.rs:307, job.rs:366) |
| 31 | `device_sheet/open.rs:77` | `device_sheet_opened` | `open_schematic_tab` | context menu; canvas descent (double click) | `open_child_sheet` [G] | bridge | the selected device sheet symbol's link | hierarchy | `view/context_menu/device_sheet_rows_tests.rs::a_device_sheet_symbol_offers_update_and_open_and_greys_the_sync` | device-sheet read Task finished (device_sheet/mod.rs:148). Path: `open_child_sheet` (ContextAction::OpenChildSheet, dispatch/overlay.rs) → `open_selected_child_sheet` → `descend` → `open_device_sheet` (handlers/canvas/descend.rs); the read finishes in `DeviceSheetMsg::Opened` (device_sheet/mod.rs:148); load wrapper removed in slice 5b |
| 32 | `device_sheet/place.rs:48` | `device_sheet_target` | `refuse_if_active_read_only` | Active Bar; menu/keymap | `place_device_sheet_symbol` [G] | bridge | click point, tool state and pre-placement form; sheet in view | hierarchy | `device_sheet/tests.rs::the_tool_is_live_on_a_schematic_and_says_why_elsewhere` | Tool::DeviceSheet arm. read-only gate of the device sheet tool |
| 33 | `device_sheet/place.rs:162` | `place_device_sheet_click` | `apply_engine_command` | canvas | `place_device_sheet_symbol` [G] | bridge | click point, tool state and pre-placement form; sheet in view | hierarchy | none | canvas click, Tool::DeviceSheet. gui_only tool click |
| 34 | `device_sheet/update.rs:165` | `update_from_library` | `apply_engine_commands_reporting` | context menu (Update from Library); Properties (device sheet Update, handlers/dock/multi_edit.rs:119, `SelectionFormMsg::DeviceSheetUpdateClicked`) | — (*proposed:* a new id in hierarchy (catalog review)) | no id | the selected device sheet symbol | hierarchy (proposed) | `tests/regression/project_symbol_table.rs::one_update_changes_every_placement_on_every_sheet_as_one_undo_group` | device_sheet/mod.rs:143 (context menu Update from Library). no id; place: device_sheet message `update_from_library` |
| 35 | `dispatch/library/updates.rs:948` | `adopt_library_symbol` | `apply_engine_command_reporting` | dialog (Library Updates); library mount; command client, CLI, replay | `apply_library_updates` [O] | shared tail | dialog rows; operands `document`, `designators`, `use_library` | library | `tests/regression/library_update_apply.rs::team_apply_stamps_every_instance_of_the_shared_symbol` | Library Updates apply; personal-mode mount. `adopt_library_symbol` serves Update from library (updates.rs:285) and the personal-mode mount (updates.rs:538, no id) |
| 36 | `dispatch/library/updates.rs:950` | `adopt_library_symbol` | `apply_engine_command_unrecorded` | library mount (personal mode) | `apply_library_updates` [O] | shared tail | the mounted library's rows | library | none | (same). unrecorded branch: the personal-mode mount, no undo step |
| 37 | `dispatch/library/updates.rs:953` | `adopt_library_symbol` | `apply_engine_commands_reporting` | dialog (Library Updates); command client, CLI, replay | `apply_library_updates` [O] | shared tail | dialog rows; operands | library | `tests/regression/library_update_apply.rs::team_apply_stamps_every_instance_of_the_shared_symbol` | (same) |
| 38 | `document_setup/template_sheet.rs:115` | `template_sheet_made` | `open_schematic_tab` | dialog (New Schematic, template picked); menu/keymap | `new_schematic_sheet` [O] | bridge | the project and the dialog's choice | documents | `document_setup/tests.rs::schematic_from_template_lists_the_project_templates_and_takes_the_pick` | document_setup/update.rs:165 (sheet from template made). Path: `new_schematic_sheet` opens the dialog through the bridge (`DocumentSetupMsg::OpenRequested`); its Create with a template picked runs `make_sheet_from_template` (document_setup/update.rs:319) → `TemplateSheetMade` → here. The operand form with `template` goes through `ProjectMsg::AddNewSchematicPicked` (document_setup/command.rs), not this site; load wrapper removed in slice 5b |
| 39 | `handlers/active_bar/action_groups.rs:178` | `handle_active_bar_action` | `apply_engine_command` | Active Bar; menu/keymap | `bring_to_front`, `move_to_front` | bridge | the selection on the sheet in view | arrange | `command/arrange_tests.rs::bring_to_front_of_a_selection_already_in_front_is_not_reported_as_run` | ActiveBarMsg::Action BringToFront / MoveToFront |
| 40 | `handlers/active_bar/action_groups.rs:197` | `handle_active_bar_action` | `apply_engine_command` | Active Bar; menu/keymap | `send_to_back` | bridge | the selection on the sheet in view | arrange | none | ActiveBarMsg::Action SendToBack |
| 41 | `handlers/autosave.rs:177` | `dispatch_autosave_message` | `restore_loaded` | dialog (recovery card) | — (*proposed:* none in slice 6: `restore_loaded` goes in slice 5b; the recovery card stays a GUI step) | no id | the recovery copy read | documents (proposed) | `handlers/autosave_recovery.rs::a_failed_restore_is_logged_to_messages_and_shown_in_the_dialog` | Message::Autosave(RestoreLoaded). no id; place: AutosaveMsg::RestoreLoaded (recovery card); load wrapper removed in slice 5b |
| 42 | `handlers/canvas/break_wire_tool.rs:33` | `break_wire_click` | `apply_engine_command` | canvas; menu/keymap | `break_wire` [G] | bridge | click point, tool state and pre-placement form; sheet in view | wiring | `handlers/canvas/break_wire_tool.rs::a_click_on_a_wire_splits_it_and_one_undo_joins_it_again` | canvas click, Tool::BreakWire |
| 43 | `handlers/canvas/child_sheet_create.rs:673` | `point_symbol_at_file` | `apply_engine_command_reporting` | context menu | `create_sheet_from_sheet_symbol` [G] | bridge | the selected sheet symbol; the dialog's file | hierarchy | none | Create Sheet from Sheet Symbol (child_sheet_create.rs:167). context action CreateChildSheet |
| 44 | `handlers/canvas/clicked.rs:174` | `handle_canvas_clicked` | `apply_engine_command` | canvas (reorder picker armed); Active Bar | `bring_to_front_of` [G], `send_to_back_of` [G] | bridge | click point; the selection | arrange | `handlers/menu/export/tests/class_picker.rs::the_reorder_click_hits_a_wire_at_the_width_a_net_class_draws_it` | canvas click with the reorder picker armed. the click that picks the reference object |
| 45 | `handlers/canvas/field_edit.rs:274` | `request_text_edit` | `refuse_if_active_read_only` | canvas (double click); menu/keymap | `edit_text_in_place` [G] | bridge | the text under the pointer or selected | properties | `view/overlays/text_edit.rs::opening_the_editor_focuses_it_with_the_whole_text_selected` | TextEditMsg::Requested. read-only gate of the in-place editor |
| 46 | `handlers/canvas/field_edit.rs:388` | `commit_text_edit` | `apply_engine_commands` | canvas (in-place editor) | `edit_text_in_place` [G], `set_object_text` [O] | not via the id | the edited text and its target; sheet of the editor | properties | `dispatch/window_action_tests/mod.rs::an_in_place_edit_opened_from_a_window_commits_on_the_windows_sheet` | in-place editor commit (dispatch/text_edit.rs:32, clicked.rs:210 …). `edit_text_in_place` opens the editor (gui_only); the commit is the edit `set_object_text` makes |
| 47 | `handlers/canvas/grip_drop.rs:25` | `grip_dropped` | `apply_engine_command` | canvas (grip drag) | — (*proposed:* a new id in drawing (catalog review)) | no id | the dropped drawing | drawing (proposed) | none | EditMsg::GripDropped (dispatch/document.rs:168), grip drag on a drawing. #4142: a drawing grip drop (`UpdateSchDrawing`) |
| 48 | `handlers/canvas/grip_drop.rs:32` | `grip_dropped` | `apply_engine_command` | canvas (grip drag) | — (*proposed:* `set_sheet_symbol_size` with a position, or a new id in hierarchy (catalog review)) | no id | the dropped sheet symbol bounds | hierarchy (proposed) | none | EditMsg::GripDropped, grip drag on a sheet symbol. #4142: a sheet symbol grip drop (`SetChildSheetBounds`) |
| 49 | `handlers/canvas/mod.rs:362` | `handle_canvas_interaction_event` | `apply_engine_command` | canvas (drag); Active Bar arms it | `drag` [G], `drag_selection` [G], `move_selection` [G] | bridge | the selection on the sheet in view; drag delta | transform | `tests/regression/symbol_drag_entry_points.rs::the_click_click_move_selection_drops_what_the_ghost_shows` | CanvasEvent::MoveSelected (drag). pointer gesture |
| 50 | `handlers/canvas/mod.rs:387` | `handle_canvas_interaction_event` | `apply_engine_command` | canvas (wire-end grip drag) | — (*proposed:* a new id in wiring (catalog review)) | no id | the wire, the end and the dropped point | wiring (proposed) | `src/canvas/wire_grip_tests.rs::dragging_a_grip_drops_that_end_on_the_grid_step`, canvas half only | CanvasEvent::WireEndDragged. `drag` arms a move of the selection (`SelectionRequest::ArmDrag`), it does not reach this arm. `WireEndDragged` comes only from a held grip (canvas/input/pointer.rs) and has no id |
| 51 | `handlers/canvas/mod.rs:596` | `focus_open_sheet` | `attach_parked_schematic_tab` | canvas descent; context menu; navigation; extension reveal | `open_child_sheet` [G] | shared tail | the sheet path | hierarchy | `dispatch/window_action_tests/descent.rs::focus_open_sheet_refuses_inside_a_window_swap_and_says_so` | focus_open_sheet (12 callers: device sheet, child sheet, table, sheet_open, extension reveal …); load wrapper removed in slice 6 |
| 52 | `handlers/canvas/place_bezier.rs:37` | `bezier_tool_point` | `apply_engine_command` | canvas; Active Bar; menu/keymap | `draw_bezier` [G] | bridge | click point, tool state and pre-placement form; sheet in view | drawing | `tests/regression/drawing_tools.rs::the_bezier_tool_is_no_longer_planned_and_places_in_four_clicks` | canvas click, Tool::Bezier |
| 53 | `handlers/canvas/place_curve.rs:121` | `place_curve_at` | `apply_engine_command` | canvas; command client, CLI, replay | `draw_ellipse` [O], `draw_elliptical_arc` [O], `draw_round_rectangle` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | drawing | `handlers/canvas/place_curve_tests.rs::the_ellipse_tool_places_on_its_second_click_as_one_undo_step` | canvas click; curve_operands.rs:99. shared by the tool click and the operand handler |
| 54 | `handlers/canvas/place_dimension.rs:208` | `place_sheet_dimension` | `apply_engine_command` | canvas; command client, CLI, replay | `place_linear_dimension` [O], `place_aligned_dimension` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | drawing | `tests/regression/drawing_tools.rs::linear_and_aligned_dimensions_place_in_three_clicks` | canvas click; dimension_operands.rs:54. shared by the tool click and the operand handler |
| 55 | `handlers/canvas/place_directive.rs:459` | `commit_directive` | `apply_engine_command_reporting` | canvas; Properties; grip drag; command client, CLI, replay | `place_blanket` [O], `place_compile_mask` [O], `place_diff_pair` [O], `place_parameter_set` [O], `edit_blanket` [O] | operands | click point, tool state and pre-placement form; sheet in view; Properties payload; operands | placement | `handlers/canvas/object_preview_tests.rs::net_blanket_and_compile_mask_preview_the_region_their_second_click_places` | canvas click (Blanket / CompileMask / DiffPair / ParameterSet) and Properties edits. Path: clicks (place_directive.rs:330/338/365), Properties edits (`commit_directive_edit`), a directive grip drop (grip_drop.rs:44) and the operand handlers (directive_operands.rs:124 edit, :301 place) all reach `commit_directive` |
| 56 | `handlers/canvas/place_drawing.rs:191` | `place_drawing` | `apply_engine_command` | canvas; command client, CLI, replay | `draw_line` [O], `draw_graphic_line` [O], `draw_rectangle` [O], `draw_full_circle` [G], `draw_arc` [G], `draw_polygon` [G] | shared tail | click point, tool state and pre-placement form; sheet in view; operands | drawing | `command/placement_defaults_tests.rs::an_operand_run_takes_the_project_defaults_over_the_persons_form` | shape tool click (shape_tool.rs); placement_operands.rs:603. line and rectangle are also reached by operands; circle, arc and polyline only by the gui_only tool |
| 57 | `handlers/canvas/place_harness.rs:174` | `place_harness_wire_at` | `apply_engine_commands` | canvas; menu/keymap | `place_signal_harness` [G] | bridge | click point, tool state and pre-placement form; sheet in view | wiring | `handlers/canvas/object_preview_tests.rs::a_harness_wire_previews_in_the_harness_colour_and_width` | canvas click, Tool::HarnessWire |
| 58 | `handlers/canvas/place_harness.rs:207` | `harness_connector_click` | `apply_engine_command` | canvas; menu/keymap | `place_harness_connector` [G] | bridge | click point, tool state and pre-placement form; sheet in view | wiring | none | canvas click / double click, Tool::HarnessConnector |
| 59 | `handlers/canvas/place_harness.rs:250` | `harness_entry_click` | `apply_engine_command` | canvas; menu/keymap | `place_harness_entry` [G] | bridge | click point, tool state and pre-placement form; sheet in view | wiring | `tests/regression/signal_harness.rs::a_click_on_a_connector_adds_an_entry` | canvas click, Tool::HarnessEntry |
| 60 | `handlers/canvas/place_harness.rs:262` | `update_harness_connector` | `apply_engine_command` | Properties; grip drag | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/signal_harness.rs::a_typed_y_counts_from_the_page_origin` | harness Properties edits (harness_panel.rs:403/430); place_harness.rs:301. since #4142 also a connector grip drop (grip_drop.rs:20) |
| 61 | `handlers/canvas/place_harness.rs:273` | `set_harness_entry_type` | `apply_engine_command` | Properties | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/signal_harness.rs::a_sheet_entry_takes_a_harness_type_from_properties` | harness Properties entry type (harness_panel.rs:379). no id; place: harness Properties (`set_harness_entry_type`) |
| 62 | `handlers/canvas/place_label.rs:105` | `place_label_at` | `apply_engine_command` | canvas; Active Bar; command client, CLI, replay | `place_net_label` [O], `place_local_net_label` [O], `place_global_label` [O], `place_hierarchical_label` [O], `place_port` [G] | operands | click point, tool state and pre-placement form; sheet in view; operands | wiring | `handlers/canvas/placement_tests.rs::place_label_at_matches_a_label_click` | canvas click, Tool::Label; placement_operands.rs:513. Path: `place_port` [G] sets `pending_port` and selects Tool::Label (handlers/active_bar/placement_presets.rs:70); the next click reaches `place_label_at` (handlers/canvas/clicked.rs:357) |
| 63 | `handlers/canvas/place_point.rs:170` | `place_power_at` | `apply_engine_commands` | command client, CLI, replay | `place_power_symbol` [O] | operands | operands: `document` (else the edit target), ids, values | placement | `handlers/canvas/placement_tests.rs::place_power_at_matches_a_power_click` | placement_operands.rs:530 |
| 64 | `handlers/canvas/place_point.rs:185` | `place_power_from_form` | `apply_engine_commands` | canvas (pending power port) | `place_power_symbol` [O] | bridge | click point, tool state and pre-placement form; sheet in view | placement | `command/wire_run_tests.rs::a_name_the_net_already_carries_is_no_short` | canvas click, Tool::Component with a pending power port. the pre-placement form path |
| 65 | `handlers/canvas/place_point.rs:189` | `place_no_connect_at` | `apply_engine_command` | canvas; command client, CLI, replay | `place_no_connect` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | placement | `handlers/canvas/placement_tests.rs::point_placements_match_their_clicks` | canvas click, Tool::NoConnect; placement_operands.rs:535 |
| 66 | `handlers/canvas/place_point.rs:200` | `place_junction_at` | `apply_engine_command` | canvas; command client, CLI, replay | `place_junction` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | placement | `handlers/canvas/placement_tests.rs::point_placements_match_their_clicks` | canvas click, Tool::Junction; placement_operands.rs:549 |
| 67 | `handlers/canvas/place_point.rs:208` | `place_no_erc_directive` | `apply_engine_command` | canvas; command client, CLI, replay | `place_no_erc` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | placement | `tests/regression/no_erc_directive.rs::generic_no_erc_arms_its_own_tool_not_no_connect` | canvas click, Tool::NoErcDirective; placement_operands.rs:556 |
| 68 | `handlers/canvas/place_point.rs:236` | `edit_no_erc_rules` | `apply_engine_command` | Properties | `edit_no_erc_rules` [O] | not via the id | message payload (uuid, value); sheet in view | drawing | `src/panels/element_properties/no_erc.rs::a_click_on_a_rule_name_ticks_it` | PanelMsg::EditNoErcRules (property_editor.rs:282). the operand form is command/directive_operands.rs:172, a separate commit |
| 69 | `handlers/canvas/place_table.rs:34` | `place_table_click` | `apply_engine_command` | canvas; menu/keymap | `place_table` [G] | bridge | click point, tool state and pre-placement form; sheet in view | drawing | `tests/regression/drawing_tools.rs::the_table_tool_places_one_table_and_returns_to_select` | canvas click, Tool::Table |
| 70 | `handlers/canvas/place_text.rs:75` | `place_text_note` | `apply_engine_command` | canvas; command client, CLI, replay | `place_text` [O], `place_text_string` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | placement | `handlers/canvas/placement_tests.rs::a_text_click_places_the_form_text_and_returns_to_select` | canvas click, Tool::Text; placement_operands.rs:559 (place_text_at). shared by the tool click and the operand handler |
| 71 | `handlers/canvas/place_wire.rs:122` | `place_wire_at` | `apply_engine_commands` | canvas | `place_wire` [O], `draw_wire` [O] | not via the id | click point, tool state and pre-placement form; sheet in view | wiring | `handlers/canvas/placement_tests.rs::wire_and_bus_placements_match_their_clicks` | canvas click, Tool::Wire. operands go through command/wire_runs.rs:448 |
| 72 | `handlers/canvas/place_wire.rs:138` | `place_wire_segment` | `apply_engine_commands` | Properties (pre-placement Position) | `place_wire` [O], `draw_wire` [O] | not via the id | typed coordinates; pre-placement form | wiring | none | pre-placement Position "place" (handlers/dock/pre_placement_position.rs:195). typed-coordinate wire from the pre-placement panel |
| 73 | `handlers/canvas/place_wire.rs:160` | `place_bus_at` | `apply_engine_commands` | canvas | `place_bus` [O], `draw_bus` [O] | not via the id | click point, tool state and pre-placement form; sheet in view | wiring | `handlers/canvas/placement_tests.rs::wire_and_bus_placements_match_their_clicks` | canvas click, Tool::Bus. operands go through command/wire_runs.rs:448 |
| 74 | `handlers/canvas/place_wire.rs:181` | `place_bus_entry_at` | `apply_engine_command` | canvas | `place_bus_entry` [G], `place_wire_to_bus_entry` [G] | bridge | click point, tool state and pre-placement form; sheet in view | wiring | `handlers/canvas/placement_tests.rs::wire_and_bus_placements_match_their_clicks` | canvas click, Tool::BusEntry |
| 75 | `handlers/canvas/port_net_params.rs:228` | `keep_left_name_draft` | `apply_engine_command_reporting` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/schematic_directives.rs::a_nets_parameters_add_edit_rename_and_remove_undo_step_by_step` | Properties port net parameters (name field left). no id; place: PortNetParamsMsg |
| 76 | `handlers/canvas/port_net_params.rs:351` | `port_net_params_event` | `apply_engine_command_reporting` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/schematic_directives.rs::a_nets_parameters_add_edit_rename_and_remove_undo_step_by_step` | PortNetParamsMsg::ParameterRemoveClicked. no id; place: PortNetParamsMsg |
| 77 | `handlers/canvas/port_net_params.rs:403` | `add_net_parameter` | `apply_engine_command_reporting` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/schematic_directives.rs::a_nets_parameters_add_edit_rename_and_remove_undo_step_by_step` | PortNetParamsMsg (add parameter). no id; place: PortNetParamsMsg |
| 78 | `handlers/canvas/port_net_params.rs:430` | `update_net_parameter` | `apply_engine_command_reporting` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/schematic_directives.rs::a_nets_parameters_add_edit_rename_and_remove_undo_step_by_step` | PortNetParamsMsg (edit parameter). no id; place: PortNetParamsMsg |
| 79 | `handlers/canvas/sheet_tool.rs:203` | `place_sheet` | `apply_engine_command` | canvas; Active Bar; menu/keymap | `draw_hierarchical_sheet` [G], `place_sheet_symbol` [O] | not via the id | click point, tool state and pre-placement form; sheet in view | hierarchy | `command/sheet_symbol_check_tests.rs::a_sheet_symbol_whose_file_places_this_sheet_is_a_loop` | canvas click, Tool::Sheet. operands go through command/hierarchy_operands.rs:312 |
| 80 | `handlers/canvas/sheet_tool.rs:236` | `place_sheet_entry_click` | `apply_engine_command` | canvas | `place_sheet_entry` [O] | not via the id | click point, tool state and pre-placement form; sheet in view | hierarchy | `handlers/canvas/child_sheet_create_tests.rs::the_sheet_entry_tool_places_an_entry_on_the_edge_and_undo_removes_it` | canvas click, Tool::SheetEntry. operands go through command/hierarchy_operands.rs:345 |
| 81 | `handlers/canvas/sync_sheet_pins.rs:102` | `sync_selected_sheet_pins` | `apply_engine_commands_reporting` | context menu | `sync_sheet_pins` [O] | bridge | the selected sheet symbol | hierarchy | `view/context_menu/tests/row_effects.rs::sync_sheet_pins_row_reconciles_the_symbols_pins` | context action SyncSheetPins (dispatch/overlay.rs:672). operands go through command/hierarchy_operands.rs:361 |
| 82 | `handlers/clipboard_workflows.rs:240` | `paste_with_offset` | `apply_engine_commands` | menu/keymap (smart paste, duplicate); command-log replay | `smart_paste` [O], `paste_special`, `duplicate` | bridge | the clipboard; the sheet in view | clipboard | `handlers/pcb_snap_options_tests.rs::with_snap_off_a_duplicate_keeps_its_exact_offset` | smart paste (clipboard_workflows.rs:183), duplicate (paste/mod.rs:88), command-log replay (handlers/command_log_replay/run.rs:476). one commit for several entry points; the `smart_paste` operand form is handlers/paste/at_once.rs:95 |
| 83 | `handlers/command_log_replay/edits.rs:379` | `apply_recorded_sheet` | `apply_engine_commands_reporting` | command-log replay | — (*proposed:* a GUI-only entry, or replay through `execute` of the recorded ids (question 12)) | no id | the recorded commands; the recorded sheet | history (proposed) | `full_window/route_tests.rs::a_command_log_replay_does_not_edit_the_hidden_sheet` | command log replay. no id; place: command-log replay messages |
| 84 | `handlers/dock/child_sheet_identity.rs:200` | `apply_child_sheet_edit` | `apply_engine_command_reporting` | Properties | — (*proposed:* a new id in hierarchy (catalog review)) | no id | message payload (uuid, value); sheet in view | hierarchy (proposed) | `dispatch/window_action_tests/scoped.rs::a_child_sheet_name_committed_in_a_window_lands_in_that_windows_engine` | Properties sheet symbol Name / File commit. no id; place: PanelMsg::CommitChildSheetName / CommitChildSheetFile |
| 85 | `handlers/dock/drawing_field_edit.rs:167` | `preview_drawing_field` | `refuse_if_read_only_at` | Properties (typing) | — (*proposed:* a GUI-only entry) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `handlers/dock/quit_prompt_mark_tests.rs::discard_all_asks_again_for_a_value_still_typed_behind_the_confirm` | PanelMsg::DrawingFieldTyping (live preview). no id; place: drawing field preview |
| 86 | `handlers/dock/harness_panel.rs:447` | `add_harness_entry` | `apply_engine_command` | Properties | — (*proposed:* an operand form of `place_harness_entry` (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | none | harness Properties: add entry. no id; place: harness Properties messages |
| 87 | `handlers/dock/harness_panel.rs:539` | `rename_harness_type` | `apply_engine_commands` | Properties (harness definitions) | — (*proposed:* a new id in wiring (catalog review)) | no id | the harness definition and its new name | wiring (proposed) | none | harness definitions: rename type. no id; place: harness definitions view |
| 88 | `handlers/dock/multi_edit.rs:69` | `apply_multi_edit` | `apply_engine_commands` | Properties (multi-selection) | — (*proposed:* per-field ids with a `ids` operand (catalog review)) | no id | the selection on the sheet in view; the typed value | properties (proposed) | `tests/regression/multi_selection_edit.rs::a_label_edit_leaves_parts_and_wires_alone` | MultiEditMsg (Properties of a multi-selection). no id; place: MultiEditMsg |
| 89 | `handlers/dock/panel_controls.rs:131` | `set_sheet_paper_token` | `apply_engine_command` | Properties (Page Options, title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `tests/regression/sheet_frame_canvas.rs::the_orientation_toggle_is_an_undoable_engine_edit` | PanelMsg::SetPaperSize / SetSheetOrientation. no id; place: Page Options rows |
| 90 | `handlers/dock/panel_controls.rs:141` | `apply_sheet_frame_edit` | `apply_engine_command` | Properties (Page Options, title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `tests/regression/document_options_persist.rs::the_border_title_block_and_zones_are_saved` | PanelMsg::EditSheetFrame; zone drafts. no id; place: Page Options rows |
| 91 | `handlers/dock/panel_controls.rs:156` | `commit_title_block_field` | `apply_engine_command` | Properties (title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `handlers/dock/title_block_persist_tests.rs::a_draft_typed_before_undocking_cannot_overwrite_a_later_commit` | PanelMsg::CommitTitleBlockField. no id; place: title block rows |
| 92 | `handlers/dock/panel_controls.rs:188` | `commit_title_block_drafts_where` | `apply_engine_command` | save, close, exclude (draft flush) | — (*proposed:* a GUI step before each boundary command that runs the title-block id with the drafts as operands) | no id | the title block drafts of the sheets the boundary names | documents (proposed: sheet setup) | `handlers/dock/zone_draft_persist_tests.rs::a_commit_of_the_sheet_writes_the_count_typed_in_its_window` | title block drafts flushed before save / close / exclude. no id; place: draft flush (handlers/document_files/save.rs:389, close_project, exclude_dirty) |
| 93 | `handlers/dock/panel_controls.rs:257` | `apply_command_to_sheet` | `refuse_if_read_only_at` | Properties of an undocked window | — (*proposed:* goes with the ids of its callers (their `document` operand)) | no id | the window's sheet path; message payload | properties (proposed) | `handlers/dock/panel_controls_tests.rs::a_background_sheet_edit_leaves_an_open_board_as_it_was` | apply_command_to_sheet (Properties edits of an undocked sheet). no id; shared by property_editor.rs:133, handlers/dock/placed_edit.rs:366/421, handlers/dock/sheet_variables.rs:196, handlers/dock/panel_controls.rs:179, handlers/dock/zone_drafts.rs:227 |
| 94 | `handlers/dock/panel_controls.rs:580` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (wire / bus) | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/wire_tab_options.rs::width_and_colour_of_a_placed_wire_edit_and_undo` | PanelMsg::EditWireWidth. no id; place: wire Properties |
| 95 | `handlers/dock/panel_controls.rs:591` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (wire / bus) | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/wire_tab_options.rs::width_and_colour_of_a_placed_wire_edit_and_undo` | PanelMsg::EditWireColor. no id; place: wire Properties |
| 96 | `handlers/dock/panel_controls.rs:601` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (wire / bus) | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/bus_style.rs::width_and_colour_of_a_placed_bus_edit_and_undo` | PanelMsg::EditBusWidth. no id; place: bus Properties |
| 97 | `handlers/dock/panel_controls.rs:612` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (wire / bus) | — (*proposed:* a new id in wiring (catalog review)) | no id | message payload (uuid, value); sheet in view | wiring (proposed) | `tests/regression/bus_style.rs::width_and_colour_of_a_placed_bus_edit_and_undo` | PanelMsg::EditBusColor. no id; place: bus Properties |
| 98 | `handlers/dock/panel_controls.rs:765` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (Page Options, title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `tests/regression/document_options_persist.rs::the_page_format_mode_is_saved_and_shown_per_sheet` | PanelMsg::SetPageFormatMode. no id; place: Page Options rows |
| 99 | `handlers/dock/panel_controls.rs:797` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (Page Options, title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `tests/regression/pre_placement_position.rs::a_typed_y_follows_a_page_origin_flip` | PanelMsg::SetPageOrigin. no id; place: Page Options rows |
| 100 | `handlers/dock/panel_controls.rs:812` | `handle_dock_panel_control_message` | `apply_engine_command` | Properties (Page Options, title block) | — (*proposed:* a new id in documents (catalog review)) | no id | message payload; sheet in view | documents (proposed: sheet setup) | `tests/regression/document_options_persist.rs::the_sheet_color_is_saved_and_default_writes_nothing` | PanelMsg::SetSheetColor. no id; place: Page Options rows |
| 101 | `handlers/dock/placed_edit.rs:364` | `apply_port_name_draft` | `apply_engine_command` | Properties | `set_object_text` [O] | not via the id | message payload (uuid, value); sheet in view | properties | `command/placed_operands/text_tests.rs::without_operands_the_command_names_the_object_list` | Properties port name draft commit. Sends `UpdateText { SymbolValue }` (placed_edit.rs:359), the command `set_object_text` sends for a value (command/placed_operands/text.rs:150); its supply-rail rename branch (`rename_rail`) is a different edit |
| 102 | `handlers/dock/placed_edit.rs:419` | `apply_note_draft` | `apply_engine_command` | Properties | `set_object_text` [O] | not via the id | message payload (uuid, value); sheet in view | properties | `command/placed_operands/text_tests.rs::without_operands_the_command_names_the_object_list` | Properties text note draft commit. sends UpdateText on the note |
| 103 | `handlers/dock/project_navigation/open_document.rs:204` | `open_project_tree_document` | `attach_parked_schematic_tab` | project tree | `open_document` [O] | not via the id | the tree path | documents | `handlers/dock/project_navigation/open_document.rs::open_project_tree_document_snxsym_carries_the_task_out` | project tree open. Path: the `open_document` handler (command/file_operands.rs:33) goes through `open_path_reported` or `open_document_behind`, not through the project tree; both re-attach a parked dirty sheet (rows 128, 129). Load wrapper removed in slice 6 |
| 104 | `handlers/dock/property_editor.rs:62` | `mirror_part` | `apply_engine_command` | Properties (part mirror toggles) | `mirror_x`, `mirror_y` | not via the id | message payload (uuid, value); sheet in view | transform | `handlers/selection_transform_text_tests.rs::placed_texts_go_round_with_a_part_turned_or_mirrored_alone` | PanelMsg::ToggleSymbolMirrorX / ToggleSymbolMirrorY (property_editor.rs:175/178). #4070: the part alone, as the mirror keys do on a lone part |
| 105 | `handlers/dock/property_editor.rs:84` | `label_text_edit` | `apply_engine_command` | Properties | `set_object_text` [O] | not via the id | message payload (uuid, value); sheet in view | properties | `handlers/net_nav/tests/placements.rs::renaming_the_highlighted_net_keeps_it_on_its_own_placement` | PanelMsg::EditLabelText / LabelTextLeft. module doc of placed_operands/text.rs: same engine commands |
| 106 | `handlers/dock/property_editor.rs:152` | `handle_dock_property_editor_message` | `apply_engine_commands` | Properties | `set_object_text` [O] | not via the id | message payload (uuid, value); sheet in view | properties | `runtime/designators_tests.rs::editing_the_designator_there_changes_that_placement_only_and_undoes` | PanelMsg::EditSymbolDesignator |
| 107 | `handlers/dock/property_editor.rs:155` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | `set_object_text` [O] | not via the id | message payload (uuid, value); sheet in view | properties | `handlers/object_list_edit_tests.rs::a_cell_edit_is_the_edit_properties_makes` | PanelMsg::EditSymbolValue |
| 108 | `handlers/dock/property_editor.rs:165` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/properties_footprint_card.rs::a_name_typed_over_the_binding_is_not_the_library_footprint` | PanelMsg::EditSymbolFootprint. no id; place: PanelMsg::EditSymbolFootprint (nearest: assign_footprint) |
| 109 | `handlers/dock/property_editor.rs:182` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/undo_marker_divergence.rs::panel_locked_and_dnp_toggles_write_the_symbol_and_undo_once` | PanelMsg::ToggleSymbolLocked. no id; place: PanelMsg::ToggleSymbolLocked |
| 110 | `handlers/dock/property_editor.rs:201` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `timing/tests_draft_quit.rs::a_lock_lands_the_typed_source_first_as_its_own_step` | PanelMsg::ToggleItemLocked. no id; place: PanelMsg::ToggleItemLocked |
| 111 | `handlers/dock/property_editor.rs:213` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/undo_marker_divergence.rs::panel_locked_and_dnp_toggles_write_the_symbol_and_undo_once` | PanelMsg::ToggleSymbolDnp. no id; place: PanelMsg::ToggleSymbolDnp |
| 112 | `handlers/dock/property_editor.rs:226` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `src/panels/element_properties/body_row.rs::the_segments_send_the_body_they_name` | PanelMsg::SymbolBodyStylePicked. no id; place: PanelMsg::SymbolBodyStylePicked |
| 113 | `handlers/dock/property_editor.rs:240` | `handle_dock_property_editor_message` | `apply_engine_commands` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `src/panels/properties_tests.rs::picking_a_power_port_style_asks_for_its_library_id` | PanelMsg::EditPowerPortStyle. no id; place: PanelMsg::EditPowerPortStyle |
| 114 | `handlers/dock/property_editor.rs:247` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* `set_part_text`, if the two engine commands are agreed to be one edit (question 3)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | PanelMsg::EditSymbolValueFontSizePt. no id; place: PanelMsg::EditSymbolValueFontSizePt |
| 115 | `handlers/dock/property_editor.rs:285` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | PanelMsg::EditTextFontFamily. no id; place: PanelMsg::EditTextFontFamily |
| 116 | `handlers/dock/property_editor.rs:296` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in documents (catalog review)) | no id | message payload (uuid, value); sheet in view | documents (proposed: sheet setup) | `tests/regression/text_font_family.rs::the_sheet_default_family_is_set_through_the_engine_and_undone` | PanelMsg::SetDocumentFontFamily. no id; place: PanelMsg::SetDocumentFontFamily |
| 117 | `handlers/dock/property_editor.rs:306` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | PanelMsg::EditLabelJustifyH. no id; place: PanelMsg::EditLabelJustifyH |
| 118 | `handlers/dock/property_editor.rs:318` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `src/panels/element_properties/placed_rows_tests.rs::ports_show_the_justification_grid_and_a_press_sets_the_direction` | PanelMsg::EditLabelDirection. no id; place: PanelMsg::EditLabelDirection |
| 119 | `handlers/dock/property_editor.rs:331` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | PanelMsg::EditLabelFontSizePt. no id; place: PanelMsg::EditLabelFontSizePt |
| 120 | `handlers/dock/property_editor.rs:375` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in hierarchy (catalog review)) | no id | message payload (uuid, value); sheet in view | hierarchy (proposed) | `dispatch/window_action_tests/scoped.rs::every_properties_message_that_writes_the_shown_sheet_or_its_context_is_scoped` | PanelMsg::EditChildSheetBorderColor. no id; place: PanelMsg::EditChildSheetBorderColor |
| 121 | `handlers/dock/property_editor.rs:390` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in hierarchy (catalog review)) | no id | message payload (uuid, value); sheet in view | hierarchy (proposed) | `dispatch/window_action_tests/scoped.rs::every_properties_message_that_writes_the_shown_sheet_or_its_context_is_scoped` | PanelMsg::EditChildSheetFillColor. no id; place: PanelMsg::EditChildSheetFillColor |
| 122 | `handlers/dock/property_editor.rs:416` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in hierarchy (catalog review)) | no id | message payload (uuid, value); sheet in view | hierarchy (proposed) | `tests/regression/selection_forms.rs::an_emptied_line_width_sets_the_default_back` | PanelMsg::CommitChildSheetStrokeWidth. no id; place: PanelMsg::CommitChildSheetStrokeWidth |
| 123 | `handlers/dock/property_editor.rs:446` | `handle_dock_property_editor_message` | `apply_engine_command` | Properties | — (*proposed:* a new id in hierarchy (catalog review)) | no id | message payload (uuid, value); sheet in view | hierarchy (proposed) | `dispatch/window_action_tests/scoped.rs::every_properties_message_that_writes_the_shown_sheet_or_its_context_is_scoped` | PanelMsg::ResetChildSheetStyle. no id; place: PanelMsg::ResetChildSheetStyle |
| 124 | `handlers/dock/sheet_variables.rs:150` | `set_sheet_variable` | `apply_engine_command_reporting` | Properties (sheet variables); command client, CLI, replay | `set_sheet_variable` [O] | operands | message payload (uuid, value); sheet in view; operands | properties | `tests/regression/sheet_variables.rs::a_sheet_variable_shadows_the_project_and_is_saved_as_its_source` | sheet variables rows; placed_operands.rs:137. shared by the rows and the operand handler |
| 125 | `handlers/document_files/external_change.rs:538` | `show_parked_conflict` | `attach_parked_schematic_tab` | external change (file watcher) | — (*proposed:* a GUI-only entry (the conflict card); the load wrapper goes in slice 6) | no id | the parked sheet path | documents (proposed) | none | external change of a parked sheet (external_change.rs:224/424/561). no id; place: external-change conflict card; load wrapper removed in slice 6 |
| 126 | `handlers/document_files/history.rs:351` | `install_reload_outcome` | `install_reloaded_schematic` | panel (History Restore); external change reload | — (*proposed:* none in slice 6: `install_reloaded_schematic` goes in slice 5c; History Restore and disk Reload get ids or GUI-only entries there (question 13)) | no id | the tab and the read result | documents (proposed) | `handlers/editing_commands/undo_save_point_tests.rs::a_restore_nothing_applied_to_leaves_a_parked_sheet_dirty_through_undo` | Reload / History restore (reload_pause.rs:34). `restore_revisions` goes through `land_sheets` (row 6), not here. Reached from the History panel Restore (handlers/dock/sch_library/mod.rs:544 → `handle_history_restore_clicked` → `FileMsg::HistoryRestoreFinished` → `apply_reloaded` → `apply_reloaded_reporting`, handlers/document_files/reload_pause.rs:34) and a reload after an external change (external_change.rs:658); no catalog id reaches either. Load wrapper removed in slice 5c |
| 127 | `handlers/document_files/open.rs:682` | `attach_parked_tab_for_superseded_open` | `attach_parked_schematic_tab` | menu (File > Open); command client, CLI, replay | `open_document` [O] | shared tail | the path; the read result | documents | `command/file_operand_tests.rs::open_document_with_a_path_opens_what_the_dialog_route_opens` | superseded open (dispatch/document.rs:333, open_read.rs:208, schematic_open_finished.rs:40). load wrapper removed in slice 6 |
| 128 | `handlers/document_files/open.rs:800` | `open_schematic_resolved` | `attach_parked_schematic_tab` | menu (File > Open); command client, CLI, replay | `open_document` [O] | shared tail | the path | documents | `command/file_operand_tests.rs::open_document_with_a_path_opens_what_the_dialog_route_opens` | open of a sheet already parked. load wrapper removed in slice 6 |
| 129 | `handlers/document_files/open_behind.rs:66` | `open_document_behind` | `attach_parked_schematic_tab_behind` | command client, CLI, replay; Update PCB | `open_document` [O], `update_pcb_from_schematic` [O] | operands | operand `path`, `behind=true` | documents | `agent/tests/update_pcb.rs::a_behind_open_of_a_board_the_person_is_opening_leaves_it_in_front` | `open_document behind=true` (command/file_operands.rs:39); deferred reopen (dir_case.rs:356); Update PCB board open (update_pcb/update.rs:354). #4147: a parked dirty sheet comes back behind the person's tab; load wrapper removed in slice 6 |
| 130 | `handlers/document_files/open_read.rs:255` | `install_loaded_document` | `open_schematic_tab` | menu (File > Open); project tree; command client, CLI, replay | `open_document` [O] | shared tail | the path; the read result | documents | `command/file_operand_tests.rs::open_document_with_a_path_opens_what_the_dialog_route_opens` | open read finished. load wrapper removed in slice 5b |
| 131 | `handlers/document_files/schematic_open_finished.rs:43` | `schematic_open_finished` | `attach_parked_schematic_tab_behind` | command client, CLI, replay | `open_document` [O] | operands | the path; the read result | documents | none | superseded open behind the person's tab. #4147: behind form of row 127; load wrapper removed in slice 6 |
| 132 | `handlers/document_files/schematic_open_finished.rs:57` | `schematic_open_finished` | `open_schematic_tab_behind` | command client, CLI, replay | `open_document` [O] | operands | the path; the read result | documents | none | open read finished, behind the person's tab. #4147: behind form of row 133; load wrapper removed in slice 5b |
| 133 | `handlers/document_files/schematic_open_finished.rs:59` | `schematic_open_finished` | `open_schematic_tab` | menu (File > Open); command client, CLI, replay | `open_document` [O] | shared tail | the path; the read result | documents | `command/file_operand_tests.rs::open_document_with_a_path_opens_what_the_dialog_route_opens` | File > Open read finished, in front (dispatch/document.rs, `FileMsg` open finished). load wrapper removed in slice 5b |
| 134 | `handlers/editing_commands.rs:75` | `handle_selection_delete_requested` | `apply_engine_command` | menu/keymap (Delete, Cut) | `delete_selection` [O], `cut` | bridge | the selection on the sheet in view | clipboard | `handlers/pcb_placement_tests.rs::a_parked_board_is_not_reached_by_its_old_selection` | EditMsg::DeleteSelected; cut (clipboard_workflows.rs:149). operands go through command/selection_operands.rs:108 |
| 135 | `handlers/editing_commands.rs:142` | `undo_active_sheet` | `apply_engine_undo` | menu/keymap (Undo); toolbar | `undo` [O] | bridge | the sheet in view | history | `handlers/menu/export/tests/class_styles.rs::an_export_carries_the_live_net_colours` | EditMsg::Undo → undo_target.rs:202. operands go through command/document_operands.rs:181 |
| 136 | `handlers/editing_commands.rs:163` | `redo_active_sheet` | `apply_engine_redo` | menu/keymap (Redo); toolbar | `redo` [O] | bridge | the sheet in view | history | `handlers/dock/net_classes/pick_undo_tests.rs::a_dead_marker_on_a_member_sheets_redo_stack_does_not_block_the_group_redo` | EditMsg::Redo → undo_target.rs:203. operands go through command/document_operands.rs:181 |
| 137 | `handlers/editing_commands.rs:177` | `handle_update_drawing_field` | `apply_engine_command` | Properties (drawing placement row) | — (*proposed:* a new id in arrange (catalog review)) | no id | message payload (uuid, value); sheet in view | arrange (proposed) | `command/arrange_tests.rs::the_placement_row_sets_a_drawing_above_and_undo_restores` | EditMsg::UpdateDrawingField. no id; place: EditMsg::UpdateDrawingField |
| 138 | `handlers/editing_commands.rs:188` | `handle_update_drawing_field` | `apply_engine_command` | Properties (drawing fields) | — (*proposed:* a new id in drawing (catalog review)) | no id | message payload (uuid, value); sheet in view | drawing (proposed) | none | EditMsg::UpdateDrawingField. no id; place: EditMsg::UpdateDrawingField |
| 139 | `handlers/editing_commands/net_colors.rs:41` | `commit_net_colors` | `apply_engine_command_reporting` | canvas (net colour pen); panel (net colour palette) | `color_net` [O] | not via the id | click point; picked colour; sheet in view | nets | `command/operand_handler_tests.rs::color_net_by_operands_is_the_pen_click` | net colour palette / canvas pick (clicked.rs:140, net_color_palette.rs:458). operands go through command/document_operands.rs:93 |
| 140 | `handlers/editing_commands/net_colors.rs:112` | `clear_net_colors` | `apply_engine_command` | Active Bar; panel (net colour palette) | `clear_net_color` [G], `clear_all_net_colors` [O] | not via the id | the sheet in view or every sheet | nets | `handlers/editing_commands/net_color_undo_order_tests.rs::clear_all_is_global_and_undoes_per_sheet` | Active Bar clear colours (net_colors.rs:57). operands go through command/document_operands.rs:126 |
| 141 | `handlers/erc/annotate_pass.rs:347` | `number_project` | `mark_active_document_dirty` | dialog (Annotate); menu/keymap; command client, CLI, replay | `annotate_schematic` [G], `annotate_schematic_quietly` [O], `force_annotate_all_schematics` [O] | operands | dialog options; operand `document` | annotate | `handlers/erc/annotate_command_tests.rs::the_menu_run_and_the_named_run_number_alike` | annotate run (annotate_pass.rs:58) and re-prefix job (reprefix_job.rs:182). Path: the Annotate dialog run (`annotate_schematic`, bridge `AnnotateMsg::OpenDialog`) and the two operand handlers (`begin_run_at`, handlers/erc/annotate_command.rs) end in the annotate job (annotate_job.rs:406 → `apply_annotate`, annotate_pass.rs:58); Re-prefix (`AnnotateMsg::ReprefixPressed`, reprefix_job.rs:182) has no id |
| 142 | `handlers/erc/annotate_pass.rs:445` | `roll_back_run` | `mark_active_document_dirty` | dialog (Annotate); command client, CLI, replay | `annotate_schematic` [G], `annotate_schematic_quietly` [O], `force_annotate_all_schematics` [O] | operands | the run's group | annotate | `handlers/erc/annotate_tests.rs::a_rollback_that_found_no_run_leaves_an_unrelated_edit_dirty` | annotate run rollback. Path: `number_project` calls `roll_back_run` (annotate_pass.rs:317) when a run fails part-way; same ids as row 141 |
| 143 | `handlers/erc/erc_run.rs:540` | `handle_erc_quick_fix` | `apply_engine_command` | panel (ERC quick fix) | — (*proposed:* the quick fix runs `place_no_connect` with `at`, then ERC again) | no id | the finding's point; sheet in view | erc (proposed) | `handlers/erc/stale_findings_tests.rs::navigation_and_quick_fix_use_the_right_row_when_an_earlier_one_is_hidden` | ERC panel quick fix (panel_controls.rs:392). no id; place: ERC quick fix |
| 144 | `handlers/erc/erc_run.rs:630` | `ensure_sheet_open_and_active` | `attach_parked_schematic_tab` | panel (ERC, use sites) | — (*proposed:* a GUI-only entry; the open goes with the load wrappers (slice 6)) | no id | the finding's sheet path | erc (proposed) | `handlers/erc/erc_run_tests.rs::erc_navigation_keeps_the_dirty_engine_of_a_tab_less_sheet` | ERC / use-site navigation (handlers/erc/erc_run.rs:524/589, use_site.rs:23). no id; place: ERC navigation; load wrapper removed in slice 6 |
| 145 | `handlers/erc/erc_run.rs:667` | `ensure_sheet_open_and_active` | `open_schematic_tab` | panel (ERC) | — (*proposed:* a GUI-only entry; `open_schematic_tab` goes in slice 5b) | no id | the finding's sheet path | erc (proposed) | `handlers/erc/erc_run_tests.rs::erc_navigation_keeps_the_dirty_engine_of_a_tab_less_sheet` | ERC navigation open. no id; place: ERC navigation; load wrapper removed in slice 5b |
| 146 | `handlers/erc/modals.rs:511` | `handle_move_selection_apply` | `apply_engine_command` | dialog (Move Selection X/Y); Active Bar | `move_selection_xy` [G] | bridge | the selection on the sheet in view; typed offset | transform | `tests/regression/symbol_drag_entry_points.rs::the_move_selection_dialog_commits_what_the_ghost_shows` | MoveSelectionMsg::Apply. the Move Selection X/Y dialog |
| 147 | `handlers/find_replace/project_replace.rs:478` | `commit_replace` | `finish_schematic_mutation` | dialog (Find and Replace, project) | `find_and_replace` [G] | bridge | the scan result; the typed text | search | `dispatch/window_action_tests/surfaces.rs::a_project_replace_started_in_a_window_finishes_in_that_windows_project` | project-wide Replace commit |
| 148 | `handlers/find_replace/replace.rs:73` | `replace_current_find_match` | `apply_engine_commands` | dialog (Find and Replace) | `find_and_replace` [G] | bridge | the current match; the typed text | search | none | FindReplaceMsg::ReplaceCurrent |
| 149 | `handlers/find_replace/replace.rs:94` | `replace_all_find_matches` | `apply_engine_commands` | dialog (Find and Replace) | `find_and_replace` [G] | bridge | the matches; the typed text | search | `handlers/find_replace/replace_all_tests.rs::project_replace_all_changes_every_sheet_with_no_prompt_and_one_undo` | FindReplaceMsg::ReplaceAll |
| 150 | `handlers/library_footprint_choice.rs:182` | `handle_switch_footprint_choice` | `apply_engine_commands` | Properties (footprint choice) | — (*proposed:* route through `assign_footprint`) | no id | message payload (uuid, value); sheet in view | properties (proposed) | `tests/regression/properties_footprint_card.rs::switching_the_footprint_moves_the_card_to_the_new_one` | PanelMsg::SwitchFootprintChoice (handlers/dock/mod.rs:130). no id; place: Properties footprint choice (nearest: change_footprint, a board command) |
| 151 | `handlers/library_footprint_choice.rs:292` | `apply_common_footprint` | `apply_engine_commands` | Properties (multi-selection footprint) | — (*proposed:* route through `assign_footprint`) | no id | the selection on the sheet in view; the picked footprint | properties (proposed) | none | MultiEditMsg common footprint (handlers/dock/multi_edit.rs:50). no id; place: multi-selection footprint |
| 152 | `handlers/library_symbol_choice.rs:307` | `handle_symbol_choice_resolved` | `apply_engine_commands` | Properties (symbol choice) | — (*proposed:* a new id in properties (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | SymbolChoiceResolved (dispatch/library/mod.rs:397). no id; place: Properties symbol choice (#1230) |
| 153 | `handlers/parameter_manager.rs:422` | `handle_parameter_manager_edit` | `apply_engine_command` | dialog (Parameter Manager) | `open_parameter_manager` [G], `set_symbol_parameter` [O] | not via the id | the cell and the typed value | properties | none | Parameter Manager cell edit. Path: `SetSymbolField`, the engine command `set_symbol_parameter` sends (command/placed_operands.rs, `apply_placed_edit`) |
| 154 | `handlers/parameter_manager.rs:423` | `handle_parameter_manager_edit` | `refuse_if_read_only_at` | dialog (Parameter Manager) | `open_parameter_manager` [G], `set_symbol_parameter` [O] | not via the id | the cell and the typed value | properties | none | Parameter Manager cell edit (another sheet). As row 153: the read-only gate of a cell on another sheet |
| 155 | `handlers/parameter_manager.rs:425` | `handle_parameter_manager_edit` | `execute_on_sheet` | dialog (Parameter Manager) | `open_parameter_manager` [G], `set_symbol_parameter` [O] | not via the id | the cell and the typed value | properties | none | Parameter Manager cell edit (another sheet). As row 153 |
| 156 | `handlers/parameter_manager.rs:553` | `apply_sheet_commands` | `apply_engine_commands` | dialog (Parameter Manager columns, parameter import, pin import); menu/keymap | `open_parameter_manager` [G], `import_pin_assignments` [G], `import_parameters` [G] | shared tail | the dialog's planned changes by sheet | properties | none | Parameter Manager apply; pin import (pin_import/apply.rs:149). Path: column remove and add (`handle_parameter_removed`, `handle_parameter_column_added` → `apply_parameter_commands`), parameter import (`import_parameters` [G] → preview accept, parameter_io/import.rs) and pin import (`import_pin_assignments` [G], pin_import/apply.rs:149) reach it |
| 157 | `handlers/paste/array.rs:184` | `apply_paste_array` | `apply_engine_commands` | dialog (Paste Array); menu/keymap | `paste_array` [G] | bridge | the clipboard; the dialog's counts and spacing | clipboard | `tests/regression/paste_stamp_array.rs::paste_array_places_counted_spaced_copies_as_one_undo_step` | PasteArrayMsg::ApplyPressed |
| 158 | `handlers/paste/at_once.rs:95` | `smart_paste_at_once` | `apply_engine_commands_reporting` | command client, CLI, replay | `smart_paste` [O] | operands | operands: `document` (else the edit target), ids, values | clipboard | `handlers/paste/at_once_tests.rs::an_array_lands_as_one_undo_step_numbered_from_the_sheet` | smart_paste_operands.rs:64 |
| 159 | `handlers/pcb_component/linked_parts.rs:254` | `commit_linked_footprints` | `finish_schematic_mutation` | board canvas / menus; command client, CLI, replay | `change_footprint` [O], `swap_pins` [O], `swap_gates` [O] | operands | the board selection; operands `document`, ids, `footprint`/`pins`/`units` | pcb_sync | `handlers/pcb_component/part_swap_tests.rs::swap_pins_on_two_clicked_pads_trades_their_nets_and_rewires_the_sheet_in_one_step` | board footprint change / pin and gate swap (linked_parts.rs:97, handlers/pcb_component/part_swap.rs:325, handlers/pcb_component/swap.rs:385). Path: `change_footprint` (`run_footprint_swap`, handlers/pcb_component/swap.rs:336), `swap_pins` and `swap_gates` (part_swap_operands.rs → `swap_part` → `run_part_swap`, part_swap.rs:263) reach it, as do the board menus |
| 160 | `handlers/placed_part/change_component.rs:416` | `confirm_change_component` | `apply_engine_commands` | dialog (Change Component) | `change_component` [O] | bridge | the reviewed part and the picked row | properties | `handlers/placed_part/change_session_tests.rs::change_swaps_only_the_reviewed_part_in_one_undo_step` | PlacedPartMsg::ChangeConfirmed. operands go through command/change_component_operands.rs:214 |
| 161 | `handlers/placement_extras/autoplace.rs:92` | `autoplace_fields_of` | `refuse_if_active_read_only` | menu/keymap; command client, CLI, replay | `autoplace_fields` [O] | operands | the selection on the sheet in view; operands | properties | `command/placement_extras_operand_tests.rs::the_placement_extra_ids_reach_their_messages` | AutoplaceFieldsRequested; placement_extras_operands.rs:42. shared by the key and the operand handler |
| 162 | `handlers/placement_extras/autoplace.rs:96` | `autoplace_fields_of` | `apply_engine_command_reporting` | menu/keymap; command client, CLI, replay | `autoplace_fields` [O] | operands | the selection on the sheet in view; operands | properties | `command/placement_extras_operand_tests.rs::the_placement_extra_ids_reach_their_messages` | (same) |
| 163 | `handlers/placement_extras/mod.rs:88` | `fragment_target` | `refuse_if_active_read_only` | context menu; Active Bar; command client, CLI, replay | `copy_attributes_or_add_vertex` [G], `place_design_block` [O], `place_snippet` [O], `import_graphics` [O] | shared tail | click point, tool state and pre-placement form; sheet in view; operands | placement | `view/context_menu/tests/placement_extras_rows.rs::copy_attributes_row_puts_another_of_the_part_on_the_cursor` | copy attributes, design block, snippet, import graphics (8 callers). read-only gate shared by the fragment placements |
| 164 | `handlers/placement_session.rs:411` | `place_part_at` | `apply_engine_commands` | canvas (component placement); command client, CLI, replay | `place_component` [O], `place_symbol` [G], `place_design_block` [O], `place_snippet` [O], `import_graphics` [O] | operands | click point, tool state and pre-placement form; sheet in view; operands | placement | `handlers/tests/command_log/result_lines.rs::a_part_placed_from_the_window_prints_its_designator_and_position` | component placement click (handlers/placement_session.rs:353); part_operands.rs:324; placement_extras/mod.rs:135. Path: the placement click (placement_session.rs:353), `place_component` (part_operands.rs:324) and, through `place_fragment_at` (placement_extras/mod.rs:135), `place_design_block`, `place_snippet` and `import_graphics` (reuse_operands.rs:64, placement_extras_operands.rs:61/86, image_operands.rs:88) |
| 165 | `handlers/selection_transform.rs:161` | `handle_selection_rotate_requested` | `apply_engine_command` | menu/keymap; Active Bar | `rotate_clockwise`, `rotate_counterclockwise`, `rotate_selection`, `rotate_selection_cw` | bridge | the selection on the sheet in view | transform | `handlers/selection_transform_text_tests.rs::placed_texts_go_round_with_a_part_turned_or_mirrored_alone` | EditMsg::RotateSelectedClockwise / Counterclockwise |
| 166 | `handlers/selection_transform.rs:216` | `mirror_selection` | `apply_engine_command` | menu/keymap; Active Bar; context menu | `mirror_x`, `mirror_y`, `flip_selected_x`, `flip_selected_y` | bridge | the selection on the sheet in view | transform | `view/context_menu/tests/row_effects.rs::mirror_rows_flip_the_axes_the_keys_flip` | mirror X / Y (selection_transform.rs:188/202). Path: `mirror_x` / `mirror_y` resolve through the bridge to `EditMsg::MirrorSelectedY` / `MirrorSelectedX` (command/bridge.rs:240/241), `flip_selected_x` / `flip_selected_y` through the Active Bar table (handlers/active_bar/action_groups.rs:110/111), all to `mirror_selection` |
| 167 | `handlers/selection_transform.rs:296` | `transform_part_with_placed_texts` | `apply_engine_command` | menu/keymap; Active Bar; Properties (mirror toggles) | `rotate_clockwise`, `rotate_counterclockwise`, `mirror_x`, `mirror_y`, `flip_selected_x`, `flip_selected_y` | bridge | the selection on the sheet in view; or the part of the Properties row | transform | `handlers/selection_transform_text_tests.rs::placed_texts_go_round_with_a_part_turned_or_mirrored_alone` | rotate / mirror keys on a lone part with placed texts (selection_transform.rs:152/208); mirror_part (property_editor.rs:59). #4070: a part whose texts were placed by hand turns with them |
| 168 | `handlers/selection_transform.rs:321` | `transform_selection_about_centre` | `apply_engine_command` | menu/keymap; Active Bar | `rotate_clockwise`, `rotate_counterclockwise`, `mirror_x`, `mirror_y` | bridge | the selection on the sheet in view | transform | `handlers/selection_transform_text_tests.rs::placed_texts_go_round_with_a_part_turned_or_mirrored_alone` | rotate / mirror about the selection centre |
| 169 | `handlers/selection_transform.rs:341` | `transform_selection_about_centre` | `apply_engine_command` | menu/keymap; Active Bar | `rotate_clockwise`, `rotate_counterclockwise`, `mirror_x`, `mirror_y` | bridge | the selection on the sheet in view | transform | none | (same) |
| 170 | `images/edit.rs:176` | `commit_image_command` | `apply_engine_commands_reporting` | Properties (Image); command client, CLI, replay | `set_image` [O] | operands | message payload (uuid, value); sheet in view; operands | images | `images/tests_edit.rs::set_image_sets_one_field_as_one_undo_step_and_answers_the_image` | Properties ▸ Image rows; set_image operand handler (edit_image). module doc of images/panel.rs: one method for rows and CLI |
| 171 | `images/panel.rs:214` | `remove_image` | `apply_engine_command` | Properties (Image Remove) | — (*proposed:* route through `delete_selection`) | no id | message payload (uuid, value); sheet in view | images (proposed) | `images/tests_edit.rs::the_properties_rows_edit_the_selected_image_on_enter` | ImagePanelMsg::RemovePressed. no id; place: Properties ▸ Image Remove (nearest: delete_selection) |
| 172 | `images/place.rs:84` | `image_target` | `refuse_if_active_read_only` | dialog (image placement, relink); command client, CLI, replay | `place_graphic` [O], `relink_image` [O] | shared tail | the picked file; operands | images | `images/tests_relink.rs::relink_points_every_image_naming_the_file_at_the_new_one_as_one_step` | image placement / relink / dialog (7 callers). read-only gate shared by the image commands |
| 173 | `load_gateway.rs:440` | `apply_loaded_pcb_document` | `clear_schematic_ui_state` | tab switch; open; new; autosave restore | `open_document` [O], `new_pcb_document` [O] | shared tail | the active tab | documents | `tests/regression/update_pcb_review.rs::a_sheet_opened_after_a_disk_read_makes_the_list_stale` | PCB tab shown (sync_visible_document_from_active_tab, PCB open / new / parking / autosave restore). caller of the load wrapper `clear_schematic_ui_state` (removed in slice 6); mostly the tab switch, which has no id |
| 174 | `load_gateway.rs:466` | `apply_loaded_empty_document` | `clear_schematic_ui_state` | tab switch | — (*proposed:* a GUI-only entry; goes when the active document becomes a front-end operand) | no id | the active tab | documents (proposed) | none | tab switch to a tab with no document view (load_gateway.rs:383). no id: the tab switch; caller of `clear_schematic_ui_state` (removed in slice 6) |
| 175 | `pin_junction_repair.rs:83` | `repair_pin_junctions_on_target` | `refuse_if_active_read_only` | panel (Messages link); menu; command client, CLI, replay | `repair_pin_junctions` [O] | operands | the sheet in view; operand `document` | erc | `pin_junction_repair_tests.rs::the_link_repairs_the_sheet_its_row_names` | ErcMsg::PinJunctionRepairRequested; repair_reset_operands.rs:23. shared by the GUI and the operand handler |
| 176 | `pin_junction_repair.rs:97` | `repair_pin_junctions_on_target` | `apply_engine_commands_reporting` | panel (Messages link); menu; command client, CLI, replay | `repair_pin_junctions` [O] | operands | the sheet in view; operand `document` | erc | `command/repair_reset_operand_tests.rs::repair_adds_the_dots_on_the_named_sheet` | (same) |
| 177 | `rich_note/editor.rs:48` | `request_rich_note_editor` | `refuse_if_active_read_only` | canvas (double click); Properties; command client, CLI, replay | `edit_rich_note` [O] | operands | the note; operand `id` | properties | `rich_note/tests_commands.rs::apply_rich_note_edit_with_source_applies_it_over_the_editors_typing` | rich note editor open (handlers/dock/mod.rs:267, rich_note/commands.rs:126 …) |
| 178 | `runtime/mod.rs:362` | `sync_active_tab` | `sync_visible_document_from_active_tab` | tab bar; every route that changes the active tab | — (*proposed:* a GUI-only entry; goes when the active document becomes a front-end operand) | no id | the active tab | documents (proposed) | `handlers/tests/command_log/mod.rs::replay_reaches_a_sheet_behind_the_one_in_view_and_comes_back` | sync_active_tab: 49 production call lines. `next_document_tab` [G] and `previous_document_tab` [G] reach it through the bridge; goes when the active document becomes a front-end operand (slice 6) |
| 179 | `sch_tables/mod.rs:127` | `apply_annotation_edit_on` | `apply_engine_command` | dialog (table CSV import) | — (*proposed:* a new id in drawing (catalog review)) | no id | the table and the CSV read | drawing (proposed) | `sch_tables/tests.rs::a_csv_import_replaces_columns_and_rows_in_one_step` | table CSV import (sch_tables/csv.rs:153). no id; place: schematic table CSV |
| 180 | `sch_tables/mod.rs:130` | `apply_annotation_edit_on` | `execute_on_sheet` | dialog (table CSV import) | — (*proposed:* a new id in drawing (catalog review)) | no id | the table and the CSV read | drawing (proposed) | `sch_tables/tests.rs::a_csv_import_lands_on_its_own_sheet_after_a_tab_switch` | (same, another sheet). no id; place: schematic table CSV |
| 181 | `sch_tables/mod.rs:152` | `apply_annotation_edit_to` | `apply_engine_command` | panel (table); canvas (cell edit) | — (*proposed:* a new id in drawing (catalog review)) | no id | the table and the edit | drawing (proposed) | `sch_tables/tests.rs::a_cell_edit_and_a_column_toggle_are_one_undo_step_each` | schematic table edits (handlers/canvas/mod.rs:399, sch_tables/panel.rs). no id; place: schematic table panel and in-canvas cell edit |
| 182 | `sch_tables/refresh.rs:137` | `refresh_bound_tables` | `apply_engine_commands_reporting` | compile (follow-up of `compile_project`) | `compile_project` [G] | shared tail | the compiled project | hierarchy | `sch_tables/tests.rs::the_refresh_rebuilds_a_pin_table_as_one_undo_step_and_only_when_stale` | bound tables refreshed after a compile (compiled_design/update.rs:298). Path: only `land_compile` (compiled_design/update.rs:253) calls it; the compile starts from `CompiledDesignMsg::CompileRequested`, which `compile_project` [G] reaches through the bridge (command/bridge.rs:379) |
| 183 | `sheet_swap/mod.rs:172` | `swap_on_sheet_at` | `refuse_if_read_only_at` | Part Actions rows; command client, CLI, replay | `swap_schematic_pins` [O], `swap_schematic_gates` [O] | operands | operands: `document` (else the edit target), ids, values | placement | `sheet_swap/tests.rs::swap_pins_on_the_clicked_pin_is_its_operand_handler` | sheet_swap_operands.rs:45 (Part Actions rows pass from_view) |
| 184 | `sheet_swap/mod.rs:195` | `swap_on_sheet_at` | `execute_on_sheet` | Part Actions rows; command client, CLI, replay | `swap_schematic_pins` [O], `swap_schematic_gates` [O] | operands | operands: `document` (else the edit target), ids, values | placement | `sheet_swap/tests.rs::swap_pins_on_the_clicked_pin_is_its_operand_handler` | (same) |
| 185 | `sheet_sync/apply.rs:193` | `write_sync_to_symbol` | `apply_engine_commands_reporting` | dialog (Sheet Sync); context menu | `sync_sheet_entries` [O] | bridge | the dialog rows | hierarchy | `tests/regression/context_menu_in_window.rs::sync_sheet_entries_apply_from_an_undocked_sheet_lands_on_that_sheet` | SheetSyncMsg apply (sheet_sync/apply.rs:59). operands go through command/sheet_sync_operands.rs:358 |
| 186 | `sheet_sync/create.rs:80` | `create_symbol_target` | `refuse_if_active_read_only` | context menu | `create_sheet_symbol_from_sheet` [O] | bridge | the picked sheet file; sheet in view | hierarchy | none | create sheet symbol from a sheet file (create.rs:89). operands go through command/sheet_sync_operands.rs:276 |
| 187 | `sheet_templates/pick.rs:120` | `apply_page_template` | `apply_engine_command` | Properties (Page Options template) | — (*proposed:* a new id in documents (catalog review)) | no id | the picked template | documents (proposed: sheet setup) | none | Page Options ▸ Template pick. no id; place: page template pick |
| 188 | `sheet_write.rs:216` | `commit_sheet_write` | `finish_schematic_mutation` | dialogs and runs that write several sheets; command client, CLI, replay | `back_annotate_schematics` [O], `apply_board_schematic_differences` [O], `apply_library_updates` [O], `relink_image` [O], `sync_sheet_entries` [O] | shared tail | the planned sheet writes | documents (proposed: shared multi-sheet tail) | none | write_sheets_as_group (back annotate, compare-board apply, library updates, parameter manager, image copy/relink, reset duplicates, font notice replace, sheet sync). shared multi-sheet tail; some of its callers have no id |
| 189 | `timing/bind.rs:201` | `commit_bindings` | `apply_engine_commands_reporting` | Properties (Lanes and nets); command client, CLI, replay | `bind_timing_lane` [O] | operands | message payload (uuid, value); sheet in view; operands `document`, `id`, `lane`, `net` | timing_lanes | `timing/tests_lanes.rs::bind_timing_lane_headless_binds_and_unbinds_in_one_step_each` | timing lane binding (bind.rs:165/178); bind_timing_lane |
| 190 | `timing/edit.rs:128` | `edit_timing_diagram` | `apply_engine_commands_reporting` | Properties (Timing Diagram); command client, CLI, replay | `set_timing_diagram` [O] | operands | message payload (uuid, value); sheet in view; operands | properties | `timing/tests_place.rs::set_timing_diagram_sets_its_fields_as_one_undo_step` | Properties ▸ Timing Diagram rows; timing_operands.rs:167. module doc of timing/panel.rs: one edit for rows and CLI |
| 191 | `timing/panel.rs:240` | `timing_lock_toggled` | `apply_engine_commands_reporting` | Properties (Timing Diagram Lock) | — (*proposed:* a lock operand or a new id (catalog review)) | no id | message payload (uuid, value); sheet in view | properties (proposed) | none | timing diagram Lock row. the row sends `SetItemLocked`; `set_timing_diagram` has no lock operand (its operands are `id`, `source`, `template`, `scale`, `rotation`, `name`, `document`), so no id makes this edit |
| 192 | `timing/place.rs:133` | `timing_target` | `refuse_if_active_read_only` | canvas (timing tool); menu | `place_timing_diagram` [O] | bridge | click point, tool state and pre-placement form; sheet in view | placement | `timing/tests_place.rs::headless_place_takes_a_template_or_the_skeleton` | timing diagram placement (timing/place.rs:141) |
| 193 | `undo_groups.rs:230` | `step_board_undo_group` | `finish_schematic_mutation` | menu/keymap (Undo/Redo across board and sheets); command client, CLI, replay | `undo` [O], `redo` [O] | shared tail | the undo group | history | `update_pcb/operand_tests.rs::apply_reports_its_group_and_undo_takes_the_run_back` | grouped board + sheet undo (handlers/pcb_edit.rs:148, mutation_gateway.rs:275) |
| 194 | `unions/update.rs:194` | `create_union_from_popover` | `apply_engine_command` | popover (Create Union); menu/keymap | `create_union` [G] | bridge | the selection on the sheet in view; typed name | arrange | `tests/regression/unions.rs::create_union_is_one_undo_step` | UnionPopoverMsg::Confirmed |
| 195 | `unions/update.rs:204` | `run_union_command` | `apply_engine_command` | Unions panel; context menu | `add_to_union` [G], `remove_from_union` [G], `break_union` [G] | shared tail | the union and its members | arrange | `tests/regression/unions.rs::break_union_removes_it_and_keeps_the_objects` | union commands: members (unions/update.rs:260/284), break (301), lock toggle (321), rename (371). lock toggle and rename have no id |
| 196 | `unions/update.rs:206` | `run_union_command` | `execute_on_sheet` | Unions panel; context menu | `add_to_union` [G], `remove_from_union` [G], `break_union` [G] | shared tail | the union and its members | arrange | `tests/regression/unions.rs::break_union_removes_it_and_keeps_the_objects` | (same, another sheet). lock toggle and rename have no id |
| 197 | `unions/update.rs:418` | `cancel_rename` | `apply_engine_undo` | Unions panel (rename, Esc) | — (*proposed:* an entry (Esc in the rename field) that only calls `execute` with `undo`) | no id | the union | arrange (proposed) | `tests/regression/unions.rs::escape_restores_the_name_and_leaves_no_undo_step` | UnionsMsg::RenameCancelled. no id; place: union rename field Esc |
| 198 | `unions/update.rs:419` | `cancel_rename` | `step_sheet_on` | Unions panel (rename, Esc) | — (*proposed:* as row 197) | no id | the union | arrange (proposed) | `tests/regression/unions.rs::escape_restores_the_name_and_leaves_no_undo_step` | UnionsMsg::RenameCancelled (another sheet). no id; place: union rename field Esc |
| 199 | `update_pcb/fix.rs:135` | `set_update_pcb_footprint` | `apply_engine_commands` | dialog (Update PCB fix row) | `update_pcb_from_schematic` [O] (opens the dialog), `assign_footprint` [O] | not via the id | the row's part; the picked footprint | pcb_sync | none | UpdatePcbMsg choose footprint (update_pcb/update.rs:237). a row control of the Update PCB dialog; its edit is `footprint_binding_commands` (handlers/library_footprint_choice.rs:191), the edit `assign_footprint` makes (assign_footprints/apply.rs:149), with an `UpdateSymbolFootprint` fallback |

### 1.4 Calls from inside the set

These 22 calls sit in the body of one of the 28 functions and go with it.

| Site (`app/…`) | Calls | Inside |
|---|---|---|
| `handlers/autosave_recovery.rs:216` | `apply_loaded_schematic` | `restore_loaded` |
| `handlers/autosave_recovery.rs:224` | `mark_active_document_dirty` | `restore_loaded` |
| `handlers/document_files/history.rs:532` | `install_reloaded_schematic` | `install_reloaded_schematic` |
| `handlers/document_files/history.rs:864` | `apply_loaded_schematic` | `install_reloaded_schematic` |
| `handlers/editing_commands/sheet_on.rs:62` | `after_sheet_change` | `step_sheet_on` |
| `load_gateway.rs:243` | `open_schematic_tab` | `open_schematic_tab` |
| `load_gateway.rs:255` | `open_schematic_tab` | `open_schematic_tab_behind` |
| `load_gateway.rs:269` | `attach_parked_schematic_tab` | `attach_parked_schematic_tab` |
| `load_gateway.rs:275` | `attach_parked_schematic_tab` | `attach_parked_schematic_tab_behind` |
| `load_gateway.rs:374` | `apply_loaded_schematic` | `sync_visible_document_from_active_tab` |
| `load_gateway.rs:593` | `apply_loaded_schematic` | `open_schematic_tab` |
| `load_gateway.rs:646` | `apply_loaded_schematic` | `attach_parked_schematic_tab` |
| `mutation_gateway.rs:36` | `apply_engine_commands_checked` | `apply_engine_commands` |
| `mutation_gateway.rs:49` | `apply_engine_commands_reporting` | `apply_engine_commands_checked` |
| `mutation_gateway.rs:105` | `apply_engine_command_checked` | `apply_engine_command` |
| `mutation_gateway.rs:118` | `apply_engine_command_reporting` | `apply_engine_command_checked` |
| `mutation_gateway.rs:131` | `apply_engine_command_recording` | `apply_engine_command_reporting` |
| `mutation_gateway.rs:148` | `apply_engine_command_recording` | `apply_engine_command_unrecorded` |
| `mutation_gateway.rs:174` | `apply_engine_command_recording` | `apply_engine_command_noticing` |
| `mutation_gateway.rs:251` | `apply_engine_step` | `apply_engine_undo` |
| `mutation_gateway.rs:257` | `apply_engine_step` | `apply_engine_redo` |
| `read_only_refusal.rs:21` | `refuse_if_read_only_at` | `refuse_if_active_read_only` |

`apply_loaded_schematic` has no caller outside the set: its five callers are four load wrappers (two of them now free functions).

### 1.5 Test lines the path filter keeps

The `git grep` of section 5 returns 20 lines that sit in `#[cfg(test)]` items of production files or in modules declared under `#[cfg(test)]` with a name the path rules do not catch. Each was checked to follow its file's `#[cfg(test)]` line or to be in such a module.

- `crates/signex-app/src/app/dispatch/library/use_site.rs:92`
- `crates/signex-app/src/app/handlers/autosave_recovery.rs:522`, `:599`
- `crates/signex-app/src/app/handlers/document_files/external_change.rs:700`
- `crates/signex-app/src/app/handlers/document_tiling.rs:452`
- `crates/signex-app/src/app/handlers/editing_commands/net_color_driver.rs:35` (module declared under `#[cfg(test)]` at `handlers/editing_commands.rs:382-383`)
- `crates/signex-app/src/app/load_gateway.rs:783`
- `crates/signex-app/src/app/mutation_gateway.rs:416`, `:440`, `:444`, `:449`
- `crates/signex-app/src/app/sheet_repairs.rs:89`, `:234`, `:236`, `:257`, `:268`
- `crates/signex-app/src/app/timing/tests_cross_probe.rs:296`, `:325`, and `crates/signex-app/src/app/timing/tests_place.rs:293` (modules declared under `#[cfg(test)]` in `timing/mod.rs`)
- `crates/signex-app/src/panels/element_properties/child_sheet.rs:723`

By name: `apply_engine_commands_reporting` 2, `after_sheet_change` 1, `apply_engine_command` 1, `apply_engine_command_checked` 4, `apply_engine_commands` 1, `open_schematic_tab` 7, `restore_loaded` 2, `apply_loaded_schematic` 2 (the per-name "test" column of 1.2).

### 1.6 Sites with no id: does an existing command make the same edit?

For each of the 65 "no id" rows: the existing command, if any, that makes the same edit (the id and its handler), and the destination this document proposes. "Same edit" means the same engine command on the same target; a command that reaches the same field through another engine command is named but not counted. Every destination is *proposed*: adding an id is a catalog decision (question 3).

| Row | Site | Same edit by an existing command | *Proposed* destination |
|---|---|---|---|
| 34 | `device_sheet/update.rs:165` | none: `apply_library_updates` [O] updates placed symbols, not the library sheet of a device sheet symbol | a new id in hierarchy (catalog review) |
| 41 | `handlers/autosave.rs:177` | none | none in slice 6: `restore_loaded` goes in slice 5b; the recovery card stays a GUI step |
| 47 | `handlers/canvas/grip_drop.rs:25` | none | a new id in drawing (catalog review) |
| 48 | `handlers/canvas/grip_drop.rs:32` | not the same edit: the drop always sends `SetChildSheetBounds`, which no id sends; `set_sheet_symbol_size` [O] (command/placed_operands.rs:76 → :429) reaches the same field through `ResizeChildSheet` | `set_sheet_symbol_size` with a position, or a new id in hierarchy (catalog review) |
| 50 | `handlers/canvas/mod.rs:387` | none | a new id in wiring (catalog review) |
| 60 | `handlers/canvas/place_harness.rs:262` | none | a new id in wiring (catalog review) |
| 61 | `handlers/canvas/place_harness.rs:273` | none | a new id in wiring (catalog review) |
| 75 | `handlers/canvas/port_net_params.rs:228` | none: `place_parameter_set` [O] places a parameter-set directive; it does not edit a port's net parameters | a new id in properties (catalog review) |
| 76 | `handlers/canvas/port_net_params.rs:351` | none (as row 75) | a new id in properties (catalog review) |
| 77 | `handlers/canvas/port_net_params.rs:403` | none (as row 75) | a new id in properties (catalog review) |
| 78 | `handlers/canvas/port_net_params.rs:430` | none (as row 75) | a new id in properties (catalog review) |
| 83 | `handlers/command_log_replay/edits.rs:379` | none: it replays recorded engine commands | a GUI-only entry, or replay through `execute` of the recorded ids (question 12) |
| 84 | `handlers/dock/child_sheet_identity.rs:200` | none with operands: `create_sheet_from_sheet_symbol` [G] sends the same `ModifyChildSheet` (handlers/canvas/child_sheet_create.rs:673), for a new file only | a new id in hierarchy (catalog review) |
| 85 | `handlers/dock/drawing_field_edit.rs:167` | no edit: the read-only gate of a live preview | a GUI-only entry |
| 86 | `handlers/dock/harness_panel.rs:447` | `place_harness_entry` [G] sends the same `PlaceHarnessEntry` from the canvas tool (handlers/canvas/place_harness.rs:250); it has no operand form | an operand form of `place_harness_entry` (catalog review) |
| 87 | `handlers/dock/harness_panel.rs:539` | none | a new id in wiring (catalog review) |
| 88 | `handlers/dock/multi_edit.rs:69` | none as one command; each field is the edit of a Properties row of its own | per-field ids with a `ids` operand (catalog review) |
| 89 | `handlers/dock/panel_controls.rs:131` | none | a new id in documents (catalog review) |
| 90 | `handlers/dock/panel_controls.rs:141` | none | a new id in documents (catalog review) |
| 91 | `handlers/dock/panel_controls.rs:156` | none | a new id in documents (catalog review) |
| 92 | `handlers/dock/panel_controls.rs:188` | none (as row 91) | a GUI step before each boundary command that runs the title-block id with the drafts as operands |
| 93 | `handlers/dock/panel_controls.rs:257` | none: the by-path tail of the Properties edits of an undocked window | goes with the ids of its callers (their `document` operand) |
| 94 | `handlers/dock/panel_controls.rs:580` | none | a new id in wiring (catalog review) |
| 95 | `handlers/dock/panel_controls.rs:591` | none | a new id in wiring (catalog review) |
| 96 | `handlers/dock/panel_controls.rs:601` | none | a new id in wiring (catalog review) |
| 97 | `handlers/dock/panel_controls.rs:612` | none | a new id in wiring (catalog review) |
| 98 | `handlers/dock/panel_controls.rs:765` | none | a new id in documents (catalog review) |
| 99 | `handlers/dock/panel_controls.rs:797` | none | a new id in documents (catalog review) |
| 100 | `handlers/dock/panel_controls.rs:812` | none | a new id in documents (catalog review) |
| 108 | `handlers/dock/property_editor.rs:165` | none: `assign_footprint` [O] binds a library footprint; the row writes a typed name (`UpdateSymbolFootprint`) | a new id in properties (catalog review) |
| 109 | `handlers/dock/property_editor.rs:182` | none: `lock_board_items` [O] locks board items | a new id in properties (catalog review) |
| 110 | `handlers/dock/property_editor.rs:201` | none (as row 109) | a new id in properties (catalog review) |
| 111 | `handlers/dock/property_editor.rs:213` | none: `project_set_variant_fit` [O] sets a variant's fitted state, not the part's DNP flag | a new id in properties (catalog review) |
| 112 | `handlers/dock/property_editor.rs:226` | none | a new id in properties (catalog review) |
| 113 | `handlers/dock/property_editor.rs:240` | none | a new id in properties (catalog review) |
| 114 | `handlers/dock/property_editor.rs:247` | not the same edit: `set_part_text` [O] `text=value font_size=..` (command/placed_operands/part_text.rs:172) sends `SetSymbolTextProp`, the row sends `UpdateSymbolTextSize`; the same visible field | `set_part_text`, if the two engine commands are agreed to be one edit (question 3) |
| 115 | `handlers/dock/property_editor.rs:285` | none for a note or label: `set_part_text` [O] `font=` covers part texts only | a new id in properties (catalog review) |
| 116 | `handlers/dock/property_editor.rs:296` | none | a new id in documents (catalog review) |
| 117 | `handlers/dock/property_editor.rs:306` | none | a new id in properties (catalog review) |
| 118 | `handlers/dock/property_editor.rs:318` | none | a new id in properties (catalog review) |
| 119 | `handlers/dock/property_editor.rs:331` | none | a new id in properties (catalog review) |
| 120 | `handlers/dock/property_editor.rs:375` | none | a new id in hierarchy (catalog review) |
| 121 | `handlers/dock/property_editor.rs:390` | none | a new id in hierarchy (catalog review) |
| 122 | `handlers/dock/property_editor.rs:416` | none | a new id in hierarchy (catalog review) |
| 123 | `handlers/dock/property_editor.rs:446` | none | a new id in hierarchy (catalog review) |
| 125 | `handlers/document_files/external_change.rs:538` | none: a load, not an edit | a GUI-only entry (the conflict card); the load wrapper goes in slice 6 |
| 126 | `handlers/document_files/history.rs:351` | none | none in slice 6: `install_reloaded_schematic` goes in slice 5c; History Restore and disk Reload get ids or GUI-only entries there (question 13) |
| 137 | `handlers/editing_commands.rs:177` | for an image only: `set_image` [O] `field=placement` sends the same `SetDrawingPlacement` (images/edit.rs:204); none for other drawings | a new id in arrange (catalog review) |
| 138 | `handlers/editing_commands.rs:188` | for an image or a timing diagram only: `set_image` [O] and `set_timing_diagram` [O] send `UpdateSchDrawing` for their kinds (images/edit.rs:193, timing/edit.rs:122); none for shapes | a new id in drawing (catalog review) |
| 143 | `handlers/erc/erc_run.rs:540` | `place_no_connect` [O] at the finding's point (command/placement_operands.rs:535 → handlers/canvas/place_point.rs, `place_no_connect_at`) sends the same `PlaceNoConnect` | the quick fix runs `place_no_connect` with `at`, then ERC again |
| 144 | `handlers/erc/erc_run.rs:630` | none: a navigation (open, activate, select, zoom); `open_document` [O] (command/file_operands.rs:33) does the open part only | a GUI-only entry; the open goes with the load wrappers (slice 6) |
| 145 | `handlers/erc/erc_run.rs:667` | none (as row 144) | a GUI-only entry; `open_schematic_tab` goes in slice 5b |
| 150 | `handlers/library_footprint_choice.rs:182` | `assign_footprint` [O] (command/footprint_assign_operands.rs:268 → assign_footprints/apply.rs:34, :149) sends the same `SetSymbolFootprintBinding` through `footprint_binding_commands` | route through `assign_footprint` |
| 151 | `handlers/library_footprint_choice.rs:292` | `assign_footprint` [O] (as row 150), with `ids` | route through `assign_footprint` |
| 152 | `handlers/library_symbol_choice.rs:307` | none: `change_component` [O] swaps the part for another row; the row sends `RegisterLibSymbol` and `UpdateSymbolLibId` | a new id in properties (catalog review) |
| 171 | `images/panel.rs:214` | `delete_selection` [O] with `ids=<image>` (command/selection_operands.rs:50 → :106) sends the same `DeleteSelection` | route through `delete_selection` |
| 174 | `load_gateway.rs:466` | no document edit (a tab switch) | a GUI-only entry; goes when the active document becomes a front-end operand |
| 178 | `runtime/mod.rs:362` | no document edit; `next_document_tab` [G] and `previous_document_tab` [G] reach it through the bridge (command/bridge.rs:134, :135) | a GUI-only entry; goes when the active document becomes a front-end operand |
| 179 | `sch_tables/mod.rs:127` | none | a new id in drawing (catalog review) |
| 180 | `sch_tables/mod.rs:130` | none | a new id in drawing (catalog review) |
| 181 | `sch_tables/mod.rs:152` | none | a new id in drawing (catalog review) |
| 187 | `sheet_templates/pick.rs:120` | none: `new_schematic_sheet` [O] `template=` makes a new sheet from a template | a new id in documents (catalog review) |
| 191 | `timing/panel.rs:240` | none: `set_timing_diagram` [O] has no lock operand; `lock_board_items` [O] is the board's | a lock operand or a new id (catalog review) |
| 197 | `unions/update.rs:418` | `undo` [O] with `document=<sheet>` (command/document_operands.rs:246 → `step`, :141) steps the same history | an entry (Esc in the rename field) that only calls `execute` with `undo` |
| 198 | `unions/update.rs:419` | `undo` [O] (as row 197) | as row 197 |

Of the 65, six have an existing operand command that makes the same edit (rows 143, 150, 151, 171, 197, 198). Row 86's edit is made by a `gui_only` tool with no operand form; rows 137 and 138 only for an image (or a timing diagram); rows 48 and 114 reach the same field through another engine command; rows 85, 174 and 178 make no document edit. The rest have none.

## 2. Areas

An area is a module of `crates/signex-commands/src/catalog/` (#2447), the unit slice 6 moves: "Per area, the area's ids are no longer flagged `gui_only` and have no bridge arm" (ADR-0006, slice 6 exit check). This section groups 197 of the 199 rows of 1.3 by the area column (rows 8 and 22: question 9). Every removal criterion and parity test below is *proposed*.

### 2.1 Prerequisites at `e33264217`

| Prerequisite | Where it is required | State at `e33264217` |
|---|---|---|
| **The open registry** (ADR-0006, "Contexts register; boundaries iterate a contract": decided GO 2026-12-02, "together with the registry open at construction, before slice 6"; slice graph "S7 → needs the open registry → S6") | every area: a moved handler is registered by its context, and the golden test checks each built-in id is registered once, in a context or in the GUI-only table | **not on trunk**: no `registry.rs`, no `DocumentKind` contract and no GUI-only table under `app/core/` (`git grep -n 'trait DocumentKind' e33264217 -- crates` prints nothing) |
| **Slice 7, the Core/Ui split of `Needs`** | every area: `run_operands` gates through enablement | **landed**: `app/command/needs.rs` sorts each need into `is_met_from_core` or `is_met_with_ui`; `CommandOutcome` is in `signex-commands` (`outcome.rs`) |
| **Admission** (ADR-0006 N12; ADR-0008 D3, D6, D7) | an area whose commands a non-Person origin runs (every area with an operand handler) and every area whose commands issue an effect | **partly**: the vocabulary (`signex-commands/src/admission/`) and the core decision with its golden table (`app/core/ports/admission/`) exist; production uses it for a project-tree symbol read (`app/tree_symbol_read.rs`), root binds, a library primitive write, the Export Job package and the command client's journal appends (`admit_journal`, `app/core/ports/admission/journal_grant.rs`). `execute` is not admitted per catalog row yet; the command client is gated by `app/agent/allow.rs` |
| **SS-4, footprint classes** (ADR-0008 table: "per area, with ADR-0006 slice 6") | every area: each moved row gets a class in the golden file; the post-`execute` check reports until the census is green | **not started** (#2326: SS-1 … SS-9 not started). It lands with each area, so it is part of an area's PR, not a precondition |
| **IO ports** (slice 5 groups) | the areas whose rows read or write files: the load wrappers (5b, 5c), library reads (S-L), image files, device-sheet library files | **not landed** for those groups: 5b (load) and 5c (git) have not merged; only the first production read (tree symbol), write (Export Job package) and journal append (`Effect::AppendJournal`, the command client's journals through the `JournalSink` port) run through `perform` |
| **Catalog ids** for the 65 "no id" rows (section 1.6) | the areas that hold them | open (question 3) |
| **The `Targets` operand** (slice 6) | areas whose ids act on the selection and take no operands (align, distribute, z-order, rotate, mirror, delete, cut) | not on trunk; ids with neither flag cannot be run from operands today |
| **The seam guard rule** (`scripts/check_sheet_change_seam.sh`) | every area whose moved handler calls a core half of `app/state/sheet_change/` directly | today only the nine listed wrappers may call the core halves, so the first moved handler needs that rule changed (question 14; the list itself only shrinks) |
| **The completed `DocumentKind` contract** (ADR-0006, "Contexts register; boundaries iterate a contract") | the slice 6 gate, so every area | **not on trunk** |

### 2.2 Tracking issues checked against `e33264217`

| Issue | What it asks | State in the code (counts and `state/mod.rs` lines at `e33264217`) | Bears on |
|---|---|---|---|
| #2448 (open): ERC on the core | step 1 ERC types UI-free; step 2 Run ERC reads the engine; step 3 results into core state; step 4 one handler for `run_erc` and `check_erc` | steps 1-3 done: `ErcRunOutcome`, `WaivedFinding`, `PageFrames` are in `app/core/checks/erc.rs`; ERC reads the engines (`handlers/erc/erc_run.rs`, every tab has an engine); results are `DocumentState::erc` (`state/mod.rs:632`), `UiState::erc_violations` is a projection. Step 4 open: `run_erc` bridges to `ErcMsg::Run` (`command/bridge.rs:496`), `check_erc` is a query (`command/queries/check_erc.rs`) | area `erc` (rows 143-145, 175, 176): not movable as an area until step 4 |
| #2449 (open): DRC on the core | step 1 board out of its tab; step 2 `PcbDrc` core state; step 3 one handler for `run_drc` and the headless check | steps 1-2 done: `DocumentState::boards` and `pcb_drc` (`state/mod.rs:615`, `:638`). Step 3 done: `run_drc` and `check_drc` read their setup, begin and land through `state/pcb_drc.rs`. `run_drc` still has a bridge arm (`bridge.rs:430`) | area `drc`; no wrapper row of this inventory (board edit tails are not wrappers) |
| #2875 (open): canvas clicks pass the form as operands | each click turns the form values into operands and runs `run_operands` | open: `place_label.rs:64`, `place_wire.rs:149`, `shape_tool.rs` and `place_bezier.rs:35` still read `panel_ctx.pre_placement` and commit themselves | areas `wiring` and `drawing`: rows 52, 56, 62, 71-73 (the files #2875 names); the other canvas tool rows follow the same pattern |
| #2987 (open): board batch review | General-history writers; DRC body read; `pcb_drc` readers; `create_rooms_from_sheets` and `set_footprint_position` reading GUI state; owed work in GUI structs; `picks_its_own_project` | resolved: `project_tab/rails.rs:84` writes `document.general_history`; `pcb_drc_bodies.rs` no longer reaches the renderer (it reads `signex_library::footprint_model`), though it still takes the open libraries from `app.library`; `pcb_drc` is core state; `rooms/operands.rs` reads no `ui_state`; `set_footprint_position` takes `corner` (`footprint_place_operands.rs:270`); `picks_own_project` is a catalog property (`operand_handlers.rs:912`). Open: `UpdatePcbJob.waiting` and `BackAnnotateState.waiting` (`update_pcb/state.rs:44`, `back_annotate/mod.rs:88`) still hold a `WaitingCommand` inside `UiState` structs | area `pcb_sync` (rows 2, 30, 159, 199) |

### 2.3 Per area

"Sites" counts the rows of 1.3 whose area is the area named (proposed areas included). Prerequisites name only what is area-specific; the open registry and SS-4 apply to every area (2.1).

| Area | Sites (routes) | Rows | Entry points | Removal criterion (*proposed*) | Parity test (*proposed*; existing tests that could serve) | Area-specific prerequisites |
|---|---|---|---|---|---|---|
| `properties` | 42 (operands 8, bridge 2, not via the id 9, no id 22, shared tail 1) | 9, 20, 21, 45, 46, 75-78, 85, 88, 93, 101, 102, 105-115, 117-119, 124, 150-156, 160-162, 177, 190, 191 | Properties rows, Object List, Parameter Manager, in-place editor, command client | no Properties, Parameter Manager, footprint or symbol choice handler calls a wrapper; each row's message calls `execute` with its id; the `set_*` handlers sit in the area | GUI and command client: edit one field through the Properties message and through the id with the same operands; compare the sheet, the undo steps and the dirty mark. `command/placed_operand_tests.rs::the_commands_from_operands_edit_as_the_rows_do`, `handlers/object_list_edit_tests.rs::a_cell_edit_is_the_edit_properties_makes` | ids for 22 rows (catalog review); no IO |
| `documents` | 27 (operands 5, bridge 1, not via the id 1, shared tail 6, no id 14) | 6, 7, 38, 41, 89-92, 98-100, 103, 116, 125-133, 173, 174, 178, 187, 188 | File > Open, project tree, tab bar, command client (`open_document`, `revert`, `restore_revisions`), recovery card, external change, Page Options, title block | the slice 5b, 5c and 6 load wrappers are gone (#2704); opens and tab switches call `execute` with a `document` operand; `active_path`/`active_project` are gone (section 4) | GUI and CLI: open a path through File > Open and through `open_document`, in front and behind; compare tabs, engines and the person's active tab. `command/file_operand_tests.rs::open_document_with_a_path_opens_what_the_dialog_route_opens`, `agent/tests/update_pcb.rs::a_behind_open_of_a_board_the_person_is_opening_leaves_it_in_front` | IO: slice 5b (`DocumentStore` read, `RecoveryStore` for the recovery card) and 5c (git, History Restore); admission of `open_document` per row (the tree symbol read is the precedent); the active-document operand |
| `hierarchy` | 23 (operands 5, bridge 7, not via the id 2, shared tail 2, no id 7) | 16-18, 26, 27, 31-34, 43, 48, 51, 79-81, 84, 120-123, 182, 185, 186 | canvas sheet tools, context menu, Sheet Sync dialog, Properties of a sheet symbol, compile, command client | as `properties`, and the `gui_only` ids that change a document (`draw_hierarchical_sheet`, `place_device_sheet_symbol`) move to the core, and so does `create_sheet_from_sheet_symbol`, which sends `ModifyChildSheet` (row 43); only `open_child_sheet` could be a GUI-only table entry | GUI and command client: place a sheet symbol and its entries by tool and by `place_sheet_symbol` / `place_sheet_entry`; sync by menu and by `sync_sheet_entries`. `tests/regression/context_menu_in_window.rs::sync_sheet_entries_apply_from_an_undocked_sheet_lands_on_that_sheet`, `command/hierarchy_operand_tests.rs::sync_sheet_pins_adds_removes_and_keeps_entries_by_the_child_file` | IO: device sheets read a library file (`device_sheet/library_read.rs`; S-L) and `create_sheet_symbol_from_sheet` reads a sheet file (5b); ids for 7 rows |
| `wiring` | 19 (operands 2, bridge 5, not via the id 3, no id 9) | 29, 42, 50, 57-62, 71-74, 86, 87, 94-97 | canvas wire, bus, label and harness tools, harness Properties, command client | no canvas click commits itself: each click runs the id's handler with the form as operands (#2875); harness and wire/bus Properties rows call `execute` | GUI and command client: a click and the id with the same operands make the same objects in one undo step. `handlers/canvas/placement_tests.rs::wire_and_bus_placements_match_their_clicks`, `command/wire_run_tests.rs::a_wire_between_two_pin_references_equals_two_clicks_on_the_tips` | #2875; ids for 9 rows |
| `placement` | 14 (operands 10, bridge 2, shared tail 2) | 23, 28, 55, 63-67, 70, 163, 164, 183, 184, 192 | canvas point tools, component placement, Part Actions, command client | as `wiring` | `handlers/canvas/placement_tests.rs::point_placements_match_their_clicks` (click and handler side by side) | #2875 |
| `drawing` | 12 (operands 3, bridge 2, not via the id 1, shared tail 1, no id 5) | 10, 47, 52-54, 56, 68, 69, 138, 179-181 | shape, curve, dimension, table and Bezier tools, drawing Properties, table panel and CSV import, command client | as `wiring`; table edits and drawing fields call `execute` | `command/placement_defaults_tests.rs::an_operand_run_takes_the_project_defaults_over_the_persons_form`, `sch_tables/tests.rs::a_cell_edit_and_a_column_toggle_are_one_undo_step_each` | #2875 (`shape_tool.rs`, `place_bezier.rs`); ids for 5 rows; IO: CSV import reads a file (5e) |
| `arrange` | 11 (operands 1, bridge 5, shared tail 2, no id 3) | 1, 24, 39, 40, 44, 137, 194-198 | Active Bar, menu/keymap, unions panel, command client (drawing order only) | align, distribute and z-order ids take a `Targets` operand; the union ids leave `gui_only` | GUI: the Active Bar, the context menu and a key give the same result. `view/context_menu/tests/row_effects.rs::align_rows_move_the_selection_as_the_active_bar_does`; command client: `command/arrange_tests.rs::a_z_order_change_reports_its_group_and_undo_restores_the_order` | the `Targets` operand; ids for 3 rows |
| `transform` | 9 (operands 1, bridge 7, not via the id 1) | 19, 49, 104, 146, 165-169 | keys, Active Bar, canvas drag, Move Selection dialog, Properties mirror toggles, command client | rotate, mirror and move ids take a `Targets` operand and run in the core | GUI and command client: turn or mirror a part by key and by `set_object_rotation`. `handlers/selection_transform_text_tests.rs::placed_texts_go_round_with_a_part_turned_or_mirrored_alone`, `command/placed_operand_tests.rs::the_commands_from_operands_edit_as_the_rows_do` | the `Targets` operand |
| `nets` | 6 (operands 4, not via the id 2) | 11-14, 139, 140 | net colour pen and palette, Active Bar, command client | the colour handlers run in the core; the 27 ids of `catalog/nets.rs` (board net classes and the view ids included) leave `gui_only` or join the GUI-only table | already present: `command/operand_handler_tests.rs::color_net_by_operands_is_the_pen_click`, `::clear_all_net_colors_by_operands_is_the_button` | none area-specific for the 6 rows; 13 of the module's 14 `gui_only` ids change no document and need the GUI-only table, `clear_net_color` needs an id with operands (question 2) |
| `history` | 5 (operands 1, bridge 2, shared tail 1, no id 1) | 15, 83, 135, 136, 193 | Undo/Redo keys and toolbar, grouped board and sheet undo, command-log replay, command client | undo, redo and groups run in the core; replay calls `execute` | `tests/regression/edit_tail_seam.rs::a_net_colour_by_document_then_undo_and_redo_by_document_round_trip_the_dirty_mark`, `handlers/pcb_edit_tests.rs::undo_by_document_steps_an_open_board` | multi-document undo and leases (ADR-0008 D12, SS-5, SS-7); question 12 for replay |
| `clipboard` | 5 (operands 2, bridge 3) | 25, 82, 134, 157, 158 | keys, menus, Paste Array dialog, command client | delete, cut and paste take a `Targets` operand and the clipboard content as operands | `tests/headless_undo_group.rs::a_headless_delete_selection_lands_in_one_command_group`, `handlers/paste/at_once_tests.rs::an_array_lands_as_one_undo_step_numbered_from_the_sheet` | the `Targets` operand |
| `erc` | 5 (operands 2, no id 3) | 143-145, 175, 176 | ERC panel, Messages link, command client | #2448 step 4; quick fix and navigation through `execute` or GUI-only entries | `pin_junction_repair_tests.rs::the_repair_message_reaches_the_handler`, `command/repair_reset_operand_tests.rs::repair_adds_the_dots_on_the_named_sheet` | #2448 step 4; ids for 3 rows; rows 144, 145 need slice 5b/6 load work |
| `pcb_sync` | 4 (operands 3, not via the id 1) | 2, 30, 159, 199 | Assign Footprints, Compare board, Update PCB dialogs, board menus, command client | the schematic side of the board sync runs in the core | `compare_board/job_tests.rs::apply_by_id_makes_what_the_dialogs_apply_makes`, `command/footprint_assign_operand_tests.rs::an_assignment_is_what_assign_footprints_applies_in_one_step` | PCB edit tails are not scheduled (ADR-0006 slice 2); #2987's owed-work item (`UpdatePcbJob.waiting`) |
| `query` (command-client edits) | 3 (operands 3) | 3-5 | command client only | the `apply_edits`, `revert` and `restore_revisions` handlers sit in the area; `run_as_one_step` and `on_edit_target` (rows 8, 22): see question 9 | `tests/regression/edit_tail_seam.rs::an_agents_edit_list_on_one_sheet_round_trips_the_dirty_mark_through_the_persons_undo` | admission per row (command-client origin) |
| `library` | 3 (shared tail 3) | 35-37 | Library Updates dialog, library mount, command client | the adopt path runs in the core | `tests/regression/library_update_apply.rs::team_apply_stamps_every_instance_of_the_shared_symbol` and `command/library_update_operand_tests.rs` | IO: library reads (S-L, completion-style library port) |
| `search` | 3 (bridge 3) | 147-149 | Find and Replace dialog | `find_and_replace` leaves `gui_only`: a replace takes the matches as operands | GUI only today: `handlers/find_replace/replace_all_tests.rs::project_replace_all_changes_every_sheet_with_no_prompt_and_one_undo` | an operand form for replace (catalog review) |
| `images` | 3 (operands 1, shared tail 1, no id 1) | 170-172 | Properties ▸ Image, image placement and relink dialogs, command client | image edits and Remove call `execute` | `images/tests_edit.rs::set_image_sets_one_field_as_one_undo_step_and_answers_the_image` with `::the_properties_rows_edit_the_selected_image_on_enter` | IO: image files are read on placement and relink (5b/5e) |
| `annotate` | 2 (operands 2) | 141, 142 | Annotate dialog, command client | the annotate run is a core command; `annotate_schematic` and `reset_schematic_designators` leave `gui_only` | already present: `handlers/erc/annotate_command_tests.rs::the_menu_run_and_the_named_run_number_alike` | the run is a `Task` job (a compute job, ADR-0006 "What is not an effect") |
| `timing_lanes` | 1 (operands 1) | 189 | Properties ▸ Lanes and nets, command client | `bind_timing_lane` runs in the core; Keep for (`keep_timing_lane_name`, `timing/bind.rs:168`) sends the same edit through `execute`; no wrapper call is left in `timing/bind.rs` | GUI and command client: bind a lane through `TimingLaneMsg::NetPicked` and through `bind_timing_lane` with the same operands; compare the sheet, one undo step and the answer. Existing halves: `timing/tests_lanes.rs::an_ambiguous_lane_is_not_bound_until_a_net_is_picked` (GUI), `timing/tests_lanes.rs::bind_timing_lane_headless_binds_and_unbinds_in_one_step_each` (operands). Two routes, two tests (2.4): with a `document`, and without one | the operand handler runs inside `run_edit` (`command/placement_operands.rs:63`), so it goes through row 22 (`on_edit_target`, question 9) only when a `document` is named, and through row 23 (`run_on_target`, moves with the first area that owns a caller, question 5) always; see 2.4; the unknown-net refusal (`command/timing_lane_operands.rs:38-47`) reads the lane net names, which were GUI-held state at `e33264217` and now live in the core's `DocumentState.lane_nets` (`state/lane_nets.rs`; the background reads that fill it stay in `timing/closed_nets_sync.rs`); see 2.4 |

Rows 174 and 178 (tab switch) and 188 (the shared multi-sheet tail) are listed under `documents` as *proposed*; row 173 is in `documents` by its ids. Rows 8 and 22 serve many operand commands (row 22 only a run that names a `document`) and are in no area: see question 9.

### 2.4 The smallest area to move first (conditional pilot)

**No area has every prerequisite met at `e33264217`.** The open registry, which ADR-0006 requires before slice 6, is not on trunk, and neither is the completed `DocumentKind` contract, a prerequisite of the slice and so of every area (2.1). The smallest area by call sites is **`timing_lanes`**, the pilot once its prerequisites below are met (question 2, decided). It goes after the shared core work of question 9(b). Its path depends on the decisions of questions 6, 9, 14 and 15.

What it has:
- two catalog ids: `bind_timing_lane` [O] and the query `query_timing_diagrams` (a query moves with slice 8, not here); neither is `gui_only` and neither has a bridge arm, so the area already passes the flag half of the per-area exit check;
- one wrapper site (row 189, `timing/bind.rs:201`, `commit_bindings`), reached by the operand handler (`command/timing_lane_operands.rs:61`) and by the GUI through the same method (`timing/bind.rs:125`); the GUI's Keep for (`:168`) reaches the same commit and is the same edit as `bind_timing_lane` with the lane's current net;
- no IO: the edit is one in-memory `UpdateSchDrawing`;
- admission: the parity golden records it as `operand_handler`, owner `core`, implicit input `origin` only (`command/parity/testdata/parity.golden.tsv:121`); the command client reaches it through the command-client allowlist (`agent/allow.rs:330`). Per-row admission in `execute` does not exist for any area yet (2.1); the pilot's move includes its admission and its SS-4 footprint (question 2);
- none of #2448, #2449, #2875 or #2987 touches it.

What it still needs:
- the open registry and the completed `DocumentKind` contract (2.1);
- the two shared tails it runs through: its handler runs inside `run_edit` (`command/placement_operands.rs:63`), which has two routes (`:63-90`). With a `document` operand, `run_on_document` (`:79`) resolves the named sheet and, only if that succeeds, calls `on_edit_target` (`:88`, whose `after_sheet_change` is row 22 at `:126`), which runs row 23 inside it. A named sheet that does not resolve is refused (`:84-87`) before either row runs. Without a `document` operand there is no `on_edit_target` call: the run goes straight to `run_on_target` (`:71`; row 23, whose read-only refusal is at `:137`) on the active sheet, or on the edit list's target when a list is running (`edit_path`, `state/agent_edits.rs`). Row 23 moves with the first area that owns a caller (question 5). A core handler cannot call either while they are in the shell (question 9);
- the two routes as two tests for the pilot: (1) with `document` naming B while A is visible, the edit, its undo and the dirty mark land on B, and A's focus and selection stay as they were; (2) with no `document`, the edit lands on the edit target (the active sheet, outside an edit list) and a read-only target is refused. Neither route writes to a read-only B. The core handler takes its target as an explicit operand and does not infer it from the visible tab (question 9);
- the net names without GUI state: met since `e33264217`. The unknown-net refusal (`command/timing_lane_operands.rs:38-47`) reads `DocumentState.lane_nets` through `DocumentState::lane_net_names` (`state/lane_nets.rs`), which a core handler can read (question 15);
- a change to the seam guard: `scripts/check_sheet_change_seam.sh` lets only the nine listed wrappers call the core halves, so a handler that moves into the core and calls a core half directly needs that rule changed (question 14);
- Keep for through `bind_timing_lane`: a Keep for that `bind_timing_lane` would refuse (an unknown net with every sheet read) would then be refused, a visible change the area PR names (question 6);
- SS-4: its row needs a footprint class (one document), which lands with the area.

The next smallest, `annotate` (2 rows) and `nets` (6 rows), each carry a `gui_only` id with a bridge arm (`annotate_schematic`; `clear_net_color` and 13 other ids in `nets`), and `annotate` runs as a job. `nets` is where the GUI-only table gets its first entries (question 2, decided): its operand handlers take a named `document`, and 13 of its 14 `gui_only` ids are entries that change no document.


## 3. `signex-cli` `check`, `render` and `token`

The three are verbs of `signex-cli library` (`crates/signex-cli/src/cli/library.rs:12`, `LibraryCommand`; the fourth verb, `textconv`, is not asked about). `main.rs` runs them through `cli::library::run` (`main.rs:56-66`), outside `run` and outside any project session.

| Subcommand | Entry | What it calls | Catalog command | `execute` path |
|---|---|---|---|---|
| `library check <dir> [--with <dir>]... [--strict] [--json]` (#3111) | `cli/library.rs:58` → `cli/library_check.rs:50` | `signex_library::check::check_library` (`library_check.rs:51`); prints problems; exit 1 on an error | none | none. No project, no document, no `signex-app` call. No GUI counterpart calls `check_library` in `signex-app`. |
| `library render <library> [--out <dir>] [--symbol <id>]... [--footprint <id>]... [--png]` (#3116) | `main.rs:57`, `main.rs:73` (`check_listing`, the folder listing) → `cli/library.rs:61` → `cli/library_render.rs:129` | `signex_app::library::primitive_scene::symbol_scene` (`library_render.rs:12`), `signex_app::library::editor::footprint::PreviewFootprint` (`:200`), `signex_app::styles` (`:140`), the bundled fonts of `signex_app::fonts` (`library_render/raster.rs:19-21`) | none. The nearest id, `render_view` (`app/command/queries/mod.rs:256`), renders a view of an open document, not library files. | none |
| `library token set\|remove <url> <name>` (#3425) | `cli/library.rs:62` → `cli/library_token.rs:154` (`run_os`) | `signex_library::distributors::keyring::{write_library_token, delete_library_token}` (`library_token.rs:40`, `:44`), account from `signex_library::adapters::database::keychain_account`; the token comes from standard input only | none. No catalog row names a token, keychain or credential. | none |

## 4. The active document: `active_path`, `active_project` and `picks_own_project`

Owning fields: `DocumentState::active_path` (`crates/signex-app/src/app/state/mod.rs:559`), `DocumentState::active_project` (`state/mod.rs:573`) and `CommandMetadata::picks_own_project` (`crates/signex-commands/src/catalog/mod.rs:289`). Writes of the first two are on the outside-write count already (`scripts/core-outside-writes.txt:107`, `:217`).

### 4.1 Totals

| Field | Lines the `git grep` returns | in `#[cfg(test)]` items | on another struct | writes | **Production reads** |
|---|---|---|---|---|---|
| `.active_path` | 372 | 47 | 19 | 17 | **289**, in 172 files |
| `.active_project` | 45 | 8 | 0 | 7 | **30** |
| `.picks_own_project` | 1 | 0 | 0 | 0 | **1** |

The lines set apart, so the subtraction can be checked:

- **`.active_path` on another struct (19):** the History panel's `active_path` (`panels/history.rs:55`): `app/handlers/document_files/history.rs:23`, `app/runtime/history.rs:108`, `:109`, `:131`, `:162`, `:178`, `:179`, `:182`, `:185`, `:196`, `:201`, `:210`, `app/runtime/history_repo.rs:243`, `:481`, `:483`, `:525`, `panels/mod.rs:619`; the annotate preview's inputs (`handlers/erc/annotate_preview.rs:115`): `annotate_preview.rs:167`, `:461`. (Paths under `crates/signex-app/src/`.)
- **`.active_path` writes (17):** `app/dispatch/library/browser/mod.rs:290`, `app/dispatch/library/editor.rs:332`, `app/dispatch/library/row_locks.rs:226`, `app/dispatch/ui.rs:900`, `:906`, `:1003`, `app/handlers/dock/project_navigation/project_rename.rs:212`, `app/handlers/document_files/open_read.rs:388`, `app/handlers/document_identity.rs:129`, `app/handlers/document_tabs.rs:506`, `app/load_gateway.rs:103`, `app/state/document.rs:394`, `app/state/document_load/install.rs:45`, `app/state/document_load/open.rs:41`, `:51`, `:54`, `:63`.
- **`.active_project` writes (7):** `app/handlers/dock/project_navigation/close_project/mod.rs:535`, `app/handlers/dock/project_navigation/project_actions.rs:30`, `app/handlers/document_files/open.rs:543`, `:553`, `:647`, `app/runtime/mod.rs:358`, `app/state/document.rs:308`.
- **Lines in `#[cfg(test)]` items, by file:** `.active_path`: `bom_tab/tests_data.rs` 1, `command/bridge.rs` 1, `command/enablement.rs` 2, `dispatch/library/components_panel.rs` 3, `dispatch/tool.rs` 1, `handlers/annotations/tests_placed.rs` 2, `handlers/canvas/break_wire_tool.rs` 2, `handlers/document_tiling.rs` 1, `handlers/editing_commands/move_selection_dialog.rs` 1, `handlers/editing_commands/net_color_driver.rs` 3, `handlers/erc/validation_panels.rs` 1, `handlers/library_footprint_choice.rs` 1, `handlers/menu/export/mod.rs` 1, `handlers/menu/export/page_list.rs` 1, `handlers/parameter_manager.rs` 1, `handlers/paste/array.rs` 1, `handlers/project_case.rs` 1, `hierarchy_fixture.rs` 1, `load_gateway.rs` 4, `mutation_gateway.rs` 6, `read_only_refusal.rs` 1, `runtime/history.rs` 1, `state/project_case.rs` 1, `timing/tests_draft.rs` 1, `timing/tests_draft_close.rs` 1, `timing/tests_place.rs` 1, `view/context_menu/submenu.rs` 1, `view/overlays/text_edit.rs` 3 (all under `app/`), `panels/element_properties/harness_connector.rs` 1, `panels/element_properties/harness_definitions.rs` 1. `.active_project`: `bom_tab/sourcing/tests_join.rs` 1, `bom_tab/tests_data.rs` 1, `command/enablement.rs` 3, `runtime/navigator_ctx.rs` 2, `view/status.rs` 1 (all under `app/`).

The counts are field reads only. Many readers reach the fields through `DocumentState` accessors (`active_engine`, `active_engine_mut`, `edit_path`, `active_document_project`, `active_loaded_project`, `sheet_path_for_window`); their callers are not counted here. Question 11 is decided: both fields are counted with one level of accessor calls, and the direct and the indirect totals are published apart. The totals above are the direct ones (289 and 30 production reads; 5 in the seam modules); the indirect total, over the accessor callers, is taken with the seam baseline change and is not in this inventory.

**What a read decides**, by pattern (mechanical, read at the site; for `.active_path`):

| Pattern | Reads | What it decides |
|---|---|---|
| target | 200 | the sheet in view is taken as the document (or default target) of the action: the operand a front end would fill in |
| compare | 70 | whether a given sheet is the one in view: picks the gateway tail or the by-path tail, a redraw, or whether a dialog or draft still applies |
| engine | 15 | the engine of the sheet in view is looked up |
| presence | 4 | whether a schematic is in view at all (enablement, view choice) |

For `.active_project`: target 19, presence 8, compare 3.

### 4.2 The active-document operand: the three fields side by side

ADR-0006 deletes `active_path` and `active_project` in slice 6 "together with the active-document operand", and removes `picks_own_project` (its fallback to the active project) with them. The three are one change seen from three places: a front end names the document (and through it the project) in the operands, so neither the core nor a command reads which tab is in front.

| Field | Owner | Production reads | Writes | What replaces the read (*proposed*) | Goes when |
|---|---|---|---|---|---|
| `active_path` | `DocumentState` (`app/state/mod.rs:559`) | 289 (target 200, compare 70, engine 15, presence 4) | 17 (on `scripts/core-outside-writes.txt`) | a target read: the `document` operand the front end fills in; a compare read: the window's own document (GUI state); an engine read: the engine of the named document | slice 6, area by area; the last reads go with `sync_visible_document_from_active_tab` (row 178's caller) |
| `active_project` | `DocumentState` (`app/state/mod.rs:573`) | 30 (target 19, presence 8, compare 3) | 7 | the project of the named document; for a project command, a `project` (or `document`) operand | slice 6 |
| `picks_own_project` | `CommandMetadata` (`crates/signex-commands/src/catalog/mod.rs:289`) | 1 (`app/command/operand_handlers.rs:912`, `picks_its_own_project`) | set on one catalog row, `update_pcb_from_schematic` | `update_pcb_from_schematic` with no `document` falls back to `active_loaded_project()` (`app/update_pcb/command.rs`); with the active project gone, the operand becomes required or the front end fills it in | slice 6, with the `pcb_sync` area |

The per-read tables follow (4.3 to 4.5).

### 4.3 `picks_own_project`

| Read | In fn | What it decides | Command / area |
|---|---|---|---|
| `crates/signex-app/src/app/command/operand_handlers.rs:912` | `picks_its_own_project` | whether a command run from operands with no `document` picks its project itself instead of passing the active tab's enablement gate; called by `run_operands` (`operand_handlers.rs:935`; the other caller, `command/parity/forms.rs:210`, is test-only) | the only catalog row that sets it is `update_pcb_from_schematic` (`crates/signex-commands/src/catalog/pcb_sync.rs:26`); its fallback to the active project is `active_project_with_board` (`app/update_pcb/command.rs:86`, `:103`), which reads `active_loaded_project()` |

### 4.4 `active_project`

Paths under `crates/signex-app/src/app/`. "What it decides" is read from the pattern and the function.

| Read | In fn | Pattern | What it decides | Command / area |
|---|---|---|---|---|
| `block_diagram/commands.rs:204` | `new_block_diagram_body` | target | the project a new block diagram goes into | `new_block_diagram` |
| `block_diagram/update.rs:148` | `dispatch_block_diagram_message` | target | the project a block diagram message acts on | block diagram |
| `command/enablement.rs:369` | `command_context` | presence | the "a project is open" fact for enablement | every command's enablement |
| `command/enablement.rs:389` | `command_context` | presence | (same) | every command's enablement |
| `command/enablement.rs:489` | `active_project_is_dirty` | target | the "active project has unsaved changes" fact | save enablement |
| `compiled_design/update.rs:163` | `compile_target` | target | the project a compile runs on | `compile_project` |
| `dispatch/library/import_dialog/mod.rs:543` | `start_dialog_run` | presence | whether an import has a project to land in | `import_library` |
| `dispatch/library/library_import.rs:354` | `mount_target_for` | target | the project a library is mounted into | library import |
| `handlers/dock/net_classes.rs:219` | `handle_net_class_message_on` | target | the project whose net classes the panel edits | net class commands |
| `handlers/dock/project_navigation/close_project/mod.rs:162` | `close_active_project` | target | the project that closes | project close |
| `handlers/dock/project_navigation/mod.rs:291` | `project_add_new_target` | target | the project a new document is added to | `new_schematic_sheet`, `new_pcb_document` |
| `handlers/document_files/open_behind.rs:69` | `open_document_behind` | target | the project a document opened behind the person's tab must not take over (#3044, #4147) | `open_document` (`behind=true`), `update_pcb_from_schematic` |
| `handlers/document_files/pinned.rs:309` | `start_screen_shown` | presence | whether the start screen shows | start screen |
| `handlers/document_files/save.rs:302` | `attach_library_for_path` | target | the project a saved library attaches to | `save_document` |
| `handlers/document_files/save.rs:500` | `save_sheet_pcb_and_project` | compare | whether the saved document's project is the active one | `save_document` |
| `handlers/document_files/save.rs:511` | `save_active_project_if_dirty` | target | which project file is saved | `save_document`, `save_all` |
| `handlers/menu/file_commands.rs:99` | `handle_menu_file_command` | target | the project a File menu command acts on | File menu |
| `handlers/pcb_primitive/facts.rs:344` | `active_net_classes` | target | the net classes a board primitive shows | board Properties |
| `new_project/update.rs:28` | `default_project_location` | target | the default folder of a new project | `new_project_with_profile` |
| `runtime/mod.rs:354` | `sync_active_tab` | compare | whether a tab switch changes the active project | tab switch (no id) |
| `runtime/panel_ctx.rs:141` | `refresh_main_panel_ctx` | target | the project the panels show | panels |
| `runtime/panel_ctx.rs:830` | `net_class_panel_state` | target | the project of the net class panel | panels |
| `sheet_numbering/update.rs:54` | `sheet_numbering_project` | target | the project whose sheets are numbered | `number_schematic_sheets` |
| `state/document.rs:51` | `active_loaded_project` | target | accessor: the active project's record | every accessor caller (incl. the `picks_own_project` fallback) |
| `state/document.rs:305` | `restore_active_project` | compare | whether a run must put the active project back | runs that switch project |
| `update_pcb/target.rs:110` | `project_in_view` | target | the project Update PCB targets from the GUI | `update_pcb_from_schematic` |
| `view/mod.rs:238` | `view_main_for` | presence | what the main view draws | view (pure) |
| `view/mod.rs:274` | `view_main_for` | presence | (same) | view (pure) |
| `view/mod.rs:739` | `view_center` | presence | what the centre area draws | view (pure) |
| `view/overlays/modals.rs:961` | `library_dialog_card` | presence | the scope the library dialog offers | library dialog (view) |

### 4.5 `active_path`

**In the seam modules and the other core-side files** (the reads ADR-0006 counts "the way the `tabs` reads are" are the five in `app/state/sheet_change/`; `app/state/document_load/` has none, only the writes listed in 4.1):

| Read | In fn | Pattern | What it decides |
|---|---|---|---|
| `app/state/sheet_change/execute.rs:164` | `step_active_history` | target | the sheet an active undo or redo steps |
| `app/state/sheet_change/group.rs:52` | `step_undo_group` | target | the sheet a grouped step starts from |
| `app/state/sheet_change/group.rs:204` | `step_group_members` | compare | whether a group member is the sheet in view (redraw) |
| `app/state/sheet_change/mod.rs:103` | `settle_active_sheet` | target | the sheet the active tail settles |
| `app/state/sheet_change/mod.rs:209` | `sync_active_history_dirty` | target | the sheet whose dirty mark follows its history |
| `app/state/agent_edits.rs:178` | `edit_path` | target | accessor: the edit target, else the sheet in view |
| `app/state/document.rs:70` | `active_document_project` | target | accessor: the project of the document in view |
| `app/state/document.rs:136` | `new_pre_placement` | target | the sheet whose pre-placement defaults apply |
| `app/state/document.rs:197` | `engine_entries_in_active_document_project` | target | the project whose engines are listed |
| `app/state/document.rs:345` | `active_engine` | engine | accessor: the engine in view |
| `app/state/document.rs:349` | `active_engine_mut` | engine | accessor: the engine in view, mutable |
| `app/state/document.rs:390` | `clear_active_engine` | target | the engine dropped with the active sheet |
| `app/state/document.rs:431` | `sheet_path_for_window` | target | accessor: the main window's sheet |
| `app/mutation_gateway.rs:293` | `apply_engine_step` | target | the sheet an active undo or redo steps |
| `app/mutation_gateway.rs:372` | `debug_assert_owed_to_agent_target` | compare | debug check that owed work belongs to the command client's edit target |
| `app/mutation_gateway.rs:375` | `debug_assert_owed_to_agent_target` | target | (same) |
| `app/load_gateway.rs:46` | `rekey_active_schematic` | target | the sheet re-keyed after a rename |
| `app/load_gateway.rs:590` | `open_schematic_tab` (free function) | target | the sheet in view before an open |
| `app/load_gateway.rs:600` | `open_schematic_tab` (free function) | compare | whether the opened sheet is already in view |
| `app/load_gateway.rs:358` | `sync_visible_document_from_active_tab` | target | the sheet in view before a tab switch |
| `app/load_gateway.rs:360` | `sync_visible_document_from_active_tab` | compare | whether the tab switch changes the sheet in view |
| `app/projector/document_changed.rs:91` | `repaint_sheet` | compare | whether a changed sheet is the one in view (repaint) |
| `app/projector/slots.rs:26` | `sync_canvas_from_visible_schematic` | target | the sheet the canvas slots follow |
| `app/command/document_operands.rs:311` | `save_as` | compare | whether Save As renames the sheet in view (`save_document_as`) |
| `app/command/enablement.rs:391` | `command_context` | presence | the "a sheet is in view" fact for enablement |
| `app/command/placed_operands/text.rs:131` | `set_object_text_body` | compare | gateway or by-path tail for `set_object_text` |
| `app/command/placed_operands/text.rs:168` | `stored_object_text` | compare | which engine `set_object_text` reads back |
| `app/command/queries/library/placed.rs:83` | `call_sheets` | target | the default sheet of a library query (`query_library`) |
| `app/command/queries/library/placed.rs:114` | `project_sheets` | target | the default project of a library query |
| `app/command/request/mod.rs:308` | `settle_person_timing_drafts` | target | the sheet whose timing drafts settle before a request |
| `app/command/reuse_operands.rs:114` | `snippet_to_save` | compare | whether `save_snippet` saves from the sheet in view |
| `app/command/window_document.rs:421` | `run_in_window_document` | compare | whether a window's document is the one in view |
| `crates/signex-cli/src/session.rs:353` | `implicit_write_targets` | target | where a save without an operand can land (CLI policy) |

**Every production read, by file** (paths under `crates/signex-app/src/` unless they start with `signex-cli/`):

| File | Reads | target / compare / engine / presence | Functions |
|---|---|---|---|
| `app/assign_footprints/apply.rs` | 1 | 1 / 0 / 0 / 0 | `commit_assignments` |
| `app/assign_footprints/update.rs` | 3 | 2 / 1 / 0 / 0 | `open_assign_footprints_in` |
| `app/bootstrap/subscription/open_overlays.rs` | 1 | 0 / 1 / 0 / 0 | `open_overlays_where` |
| `app/command/document_operands.rs` | 1 | 0 / 1 / 0 / 0 | `save_as` |
| `app/command/enablement.rs` | 1 | 0 / 0 / 0 / 1 | `command_context` |
| `app/command/placed_operands/text.rs` | 2 | 0 / 2 / 0 / 0 | `set_object_text_body`, `stored_object_text` |
| `app/command/queries/library/placed.rs` | 2 | 2 / 0 / 0 / 0 | `call_sheets`, `project_sheets` |
| `app/command/request/mod.rs` | 1 | 1 / 0 / 0 / 0 | `settle_person_timing_drafts` |
| `app/command/reuse_operands.rs` | 1 | 0 / 1 / 0 / 0 | `snippet_to_save` |
| `app/command/window_document.rs` | 1 | 0 / 1 / 0 / 0 | `run_in_window_document` |
| `app/compiled_design/update.rs` | 1 | 1 / 0 / 0 / 0 | `compile_target` |
| `app/compiled_design/view_model.rs` | 1 | 1 / 0 / 0 / 0 | `channel_strip_view` |
| `app/design_reuse/snippets.rs` | 1 | 1 / 0 / 0 / 0 | `save_selection_as_snippet` |
| `app/device_sheet/place.rs` | 2 | 1 / 1 / 0 / 0 | `device_sheet_target`, `place_device_sheet_click` |
| `app/dispatch/command_palette.rs` | 1 | 1 / 0 / 0 / 0 | `palette_sheet_path` |
| `app/dispatch/library/components_panel.rs` | 1 | 0 / 0 / 0 / 1 | `finish_components_row_drag_here` |
| `app/dispatch/library/updates.rs` | 1 | 0 / 1 / 0 / 0 | `adopt_library_symbol` |
| `app/document_lease.rs` | 1 | 1 / 0 / 0 / 0 | `refuse_if_group_leased` |
| `app/edge_pan/sheet_limit.rs` | 1 | 0 / 0 / 1 / 0 | `sheet_pan_limit` |
| `app/full_window/canvas_editors.rs` | 1 | 0 / 1 / 0 / 0 | `settle_rich_note_editor` |
| `app/handlers/annotations/jump.rs` | 1 | 1 / 0 / 0 / 0 | `jump_to_net` |
| `app/handlers/annotations/mod.rs` | 1 | 1 / 0 / 0 / 0 | `design_notes_badges` |
| `app/handlers/canvas/descend.rs` | 2 | 2 / 0 / 0 / 0 | `descend`, `focused_sheet_placement` |
| `app/handlers/canvas/directive_panel.rs` | 1 | 1 / 0 / 0 / 0 | `refresh_directive_panel` |
| `app/handlers/canvas/field_edit.rs` | 3 | 3 / 0 / 0 / 0 | `begin_text_edit`, `commit_text_edit`, `stale_text_edit` |
| `app/handlers/canvas/mod.rs` | 1 | 1 / 0 / 0 / 0 | `cursor_document_now` |
| `app/handlers/canvas/pause_end.rs` | 1 | 1 / 0 / 0 / 0 | `sheet_of_window` |
| `app/handlers/canvas/place_table.rs` | 1 | 1 / 0 / 0 / 0 | `table_link_path` |
| `app/handlers/canvas/port_net_params.rs` | 1 | 1 / 0 / 0 / 0 | `net_parameters_snapshot` |
| `app/handlers/canvas/sheet_open.rs` | 1 | 0 / 1 / 0 / 0 | `arrive_at_sheet` |
| `app/handlers/clipboard_workflows.rs` | 3 | 2 / 1 / 0 / 0 | `prepared_paste`, `open_smart_paste`, `handle_smart_paste_message` |
| `app/handlers/cross_probe/probe.rs` | 2 | 1 / 1 / 0 / 0 | `probe_request` |
| `app/handlers/cross_probe/surfaces.rs` | 1 | 0 / 1 / 0 / 0 | `main_sheet` |
| `app/handlers/dock/child_sheet_identity.rs` | 4 | 3 / 0 / 1 / 0 | `browse_child_sheet_file`, `child_sheet_file_browsed`, `is_the_sheet_the_symbol_sits_on`, `file_used_by_another_open_sheet` |
| `app/handlers/dock/drawing_field_edit.rs` | 1 | 0 / 1 / 0 / 0 | `project_drawing_preview` |
| `app/handlers/dock/harness_panel.rs` | 3 | 3 / 0 / 0 / 0 | `harness_facts_key`, `harness_panel_facts`, `rename_harness_type` |
| `app/handlers/dock/net_classes.rs` | 1 | 1 / 0 / 0 / 0 | `handle_net_class_message_on` |
| `app/handlers/dock/net_classes/assign.rs` | 1 | 1 / 0 / 0 / 0 | `assign_net_to_class` |
| `app/handlers/dock/net_classes/pick_undo.rs` | 1 | 1 / 0 / 0 / 0 | `step_net_class_pick` |
| `app/handlers/dock/panel_controls.rs` | 10 | 10 / 0 / 0 / 0 | `commit_title_block_field`, `commit_title_block_drafts_where`, `commit_custom_paper_edge`, `handle_dock_panel_control_message` |
| `app/handlers/dock/placed_edit.rs` | 3 | 1 / 2 / 0 / 0 | `handle_dock_placed_edit_message`, `apply_port_name_draft`, `apply_note_draft` |
| `app/handlers/dock/project_navigation/project_rename.rs` | 2 | 1 / 1 / 0 / 0 | `rekey_renamed_project_file`, `rekey_project_folder` |
| `app/handlers/dock/project_navigation/rename_library.rs` | 1 | 1 / 0 / 0 / 0 | `library_keyed_paths` |
| `app/handlers/dock/project_navigation/sheet_references.rs` | 1 | 0 / 1 / 0 / 0 | `apply_one_rewrite` |
| `app/handlers/dock/property_editor.rs` | 1 | 0 / 1 / 0 / 0 | `is_label_shown` |
| `app/handlers/dock/sheet_variables.rs` | 2 | 2 / 0 / 0 / 0 | `edit_sheet_variables`, `commit_sheet_variable_drafts_where` |
| `app/handlers/dock/zone_drafts.rs` | 1 | 0 / 1 / 0 / 0 | `write_zone_edit` |
| `app/handlers/document_files/dir_case.rs` | 1 | 0 / 1 / 0 / 0 | `resume_deferred_save` |
| `app/handlers/document_files/save.rs` | 3 | 3 / 0 / 0 / 0 | `save_active_document`, `save_sheet_pcb_and_project`, `save_as_target_is_other_open_document` |
| `app/handlers/document_identity.rs` | 1 | 0 / 1 / 0 / 0 | `rekey_document` |
| `app/handlers/document_tabs.rs` | 1 | 0 / 1 / 0 / 0 | `close_tab` |
| `app/handlers/drawing_order.rs` | 1 | 1 / 0 / 0 / 0 | `handle_drawings_arrange_requested` |
| `app/handlers/editing_commands.rs` | 2 | 2 / 0 / 0 / 0 | `active_pick_refused`, `delete_sheet_selection` |
| `app/handlers/editing_commands/net_color_palette.rs` | 5 | 3 / 2 / 0 / 0 | `dispatch_net_color_message`, `clear_all_from_palette`, `show_clear_toast`, `net_color_toast_can_undo`, `submit_custom_net_color` |
| `app/handlers/editing_commands/net_colors.rs` | 1 | 0 / 1 / 0 / 0 | `clear_net_colors` |
| `app/handlers/editing_commands/sheet_on.rs` | 3 | 0 / 3 / 0 / 0 | `refresh_selection_on`, `is_drawing_on`, `person_busy_on` |
| `app/handlers/erc/annotate_command.rs` | 1 | 0 / 0 / 0 / 1 | `annotate_by_operands` |
| `app/handlers/erc/annotate_job.rs` | 2 | 2 / 0 / 0 / 0 | `capture_sheet_read_at`, `check_unchanged` |
| `app/handlers/erc/annotate_pass.rs` | 2 | 1 / 1 / 0 / 0 | `number_project`, `roll_back_run` |
| `app/handlers/erc/annotate_preview.rs` | 2 | 2 / 0 / 0 / 0 | `preview_inputs` |
| `app/handlers/erc/erc_run.rs` | 1 | 1 / 0 / 0 / 0 | `erc_run_inputs` |
| `app/handlers/erc/live/run.rs` | 1 | 1 / 0 / 0 / 0 | `apply_live_erc_result` |
| `app/handlers/erc/modals.rs` | 2 | 1 / 1 / 0 / 0 | `handle_open_move_selection_dialog`, `handle_move_selection_apply` |
| `app/handlers/erc/reprefix.rs` | 2 | 2 / 0 / 0 / 0 | `report_undo_sheets`, `plan_for` |
| `app/handlers/erc/stale_findings.rs` | 1 | 1 / 0 / 0 / 0 | `refresh_erc_after_edit` |
| `app/handlers/find_replace/navigate.rs` | 1 | 0 / 1 / 0 / 0 | `focus_find_result` |
| `app/handlers/find_replace/project_replace.rs` | 1 | 1 / 0 / 0 / 0 | `commit_replace` |
| `app/handlers/find_replace/project_scan.rs` | 1 | 1 / 0 / 0 / 0 | `capture_scan_inputs` |
| `app/handlers/find_replace/replace.rs` | 1 | 1 / 0 / 0 / 0 | `active_sheet_replace_commands` |
| `app/handlers/find_replace/scan.rs` | 2 | 2 / 0 / 0 / 0 | `active_designator_scope`, `refresh_active_sheet_matches` |
| `app/handlers/find_similar/mod.rs` | 3 | 2 / 1 / 0 / 0 | `handle_find_similar_message`, `close_find_similar_if_sheet_changed`, `open_find_similar` |
| `app/handlers/find_similar/project_search.rs` | 1 | 1 / 0 / 0 / 0 | `start_project_search` |
| `app/handlers/library_drift.rs` | 1 | 1 / 0 / 0 / 0 | `update_symbol_from_library` |
| `app/handlers/library_footprint_choice.rs` | 1 | 1 / 0 / 0 / 0 | `report_footprint_choice_failure` |
| `app/handlers/library_place.rs` | 4 | 1 / 2 / 0 / 1 | `try_place_library_component_from`, `undocked_window_of_other_sheet`, `arm_resolved` |
| `app/handlers/library_symbol_choice.rs` | 2 | 1 / 1 / 0 / 0 | `handle_switch_symbol_choice`, `handle_symbol_choice_resolved` |
| `app/handlers/menu/export/bom.rs` | 1 | 1 / 0 / 0 / 0 | `handle_bom_preview_open` |
| `app/handlers/menu/export/erc_report.rs` | 1 | 1 / 0 / 0 / 0 | `handle_erc_report_requested` |
| `app/handlers/menu/export/mod.rs` | 1 | 0 / 0 / 1 / 0 | `build_export_scope` |
| `app/handlers/menu/export/pdf_netlist.rs` | 3 | 3 / 0 / 0 / 0 | `handle_export_pdf_open_dialog`, `handle_export_netlist_requested` |
| `app/handlers/menu/export/print_preview.rs` | 3 | 3 / 0 / 0 / 0 | `handle_print_preview_requested` |
| `app/handlers/menu/save_target.rs` | 1 | 1 / 0 / 0 / 0 | `save_target` |
| `app/handlers/missing_fonts.rs` | 2 | 2 / 0 / 0 / 0 | `show_font_texts`, `report_missing_fonts_for_active_document` |
| `app/handlers/net_nav/cross_refs.rs` | 1 | 1 / 0 / 0 / 0 | `warm_net_index_for_cross_refs` |
| `app/handlers/net_nav/highlight.rs` | 1 | 1 / 0 / 0 / 0 | `sync_net_highlight_to_canvases` |
| `app/handlers/net_nav/hover.rs` | 1 | 1 / 0 / 0 / 0 | `observe_net_hover` |
| `app/handlers/net_nav/index_job.rs` | 5 | 4 / 1 / 0 / 0 | `warm_net_index_for_pin_rows`, `wait_for_net_index`, `run_pending_for`, `settle_net_index_blocking` |
| `app/handlers/net_nav/inspector.rs` | 2 | 2 / 0 / 0 / 0 | `inspected_project`, `net_inspector_stamp` |
| `app/handlers/net_nav/navigate.rs` | 1 | 0 / 1 / 0 / 0 | `go_to_member` |
| `app/handlers/net_nav/target.rs` | 2 | 2 / 0 / 0 / 0 | `target_at`, `target_from_selection` |
| `app/handlers/object_list.rs` | 2 | 1 / 1 / 0 / 0 | `go_to_object`, `list_sheet` |
| `app/handlers/object_list_edit.rs` | 2 | 0 / 2 / 0 / 0 | `open_object_list_cell`, `write_object_list_cell` |
| `app/handlers/parameter_closed_sheets.rs` | 1 | 1 / 0 / 0 / 0 | `closed_project_pages` |
| `app/handlers/parameter_manager.rs` | 3 | 2 / 1 / 0 / 0 | `parameter_sheets_listing`, `handle_parameter_manager_edit`, `apply_sheet_commands` |
| `app/handlers/paste/array.rs` | 3 | 2 / 1 / 0 / 0 | `open_paste_array`, `seed_paste_array`, `close_paste_array_if_sheet_changed` |
| `app/handlers/paste/mod.rs` | 3 | 1 / 2 / 0 / 0 | `new_paste_request`, `undocked_window_of_paste`, `paste_request_is_stale` |
| `app/handlers/pcb_component/linked_parts.rs` | 1 | 1 / 0 / 0 / 0 | `commit_linked_footprints` |
| `app/handlers/placed_part/change_component.rs` | 2 | 0 / 2 / 0 / 0 | `undocked_window_of_change`, `target_document` |
| `app/handlers/placed_part/mod.rs` | 1 | 1 / 0 / 0 / 0 | `selected_placed_part` |
| `app/handlers/placement_extras/copy_attributes.rs` | 1 | 1 / 0 / 0 / 0 | `copy_attributes_at` |
| `app/handlers/placement_extras/mod.rs` | 2 | 1 / 1 / 0 / 0 | `fragment_target`, `fragment_read_is_current` |
| `app/handlers/placement_session.rs` | 2 | 0 / 1 / 1 / 0 | `placement_ghost_for_window`, `handle_placement_click` |
| `app/handlers/selection_workflow.rs` | 1 | 0 / 0 / 1 / 0 | `apply_selection_request` |
| `app/images/assets.rs` | 2 | 2 / 0 / 0 / 0 | `scan_active_assets`, `missing_asset_count` |
| `app/images/cache.rs` | 1 | 1 / 0 / 0 / 0 | `request_picture_loads` |
| `app/images/dialog/mod.rs` | 1 | 0 / 1 / 0 / 0 | `place_from_dialog` |
| `app/images/panel.rs` | 1 | 1 / 0 / 0 / 0 | `image_panel_state` |
| `app/images/place.rs` | 2 | 1 / 1 / 0 / 0 | `image_target`, `picked_file_read` |
| `app/load_gateway.rs` | 5 | 3 / 2 / 0 / 0 | `rekey_active_schematic`, `open_schematic_tab`, `sync_visible_document_from_active_tab` |
| `app/mutation_gateway.rs` | 3 | 2 / 1 / 0 / 0 | `apply_engine_step`, `debug_assert_owed_to_agent_target` |
| `app/notebook_references/badge_hover.rs` | 2 | 1 / 0 / 1 / 0 | `notebook_flag_at`, `open_badge_block_in_notebook` |
| `app/off_sheet/mod.rs` | 1 | 1 / 0 / 0 / 0 | `shown_sheet_paths` |
| `app/output_job/png.rs` | 1 | 1 / 0 / 0 / 0 | `pick_sheet_png_folder` |
| `app/parameter_io/export.rs` | 1 | 1 / 0 / 0 / 0 | `export_parameters` |
| `app/parameter_io/import.rs` | 2 | 1 / 1 / 0 / 0 | `import_parameters`, `accept_parameter_import` |
| `app/pin_import/read.rs` | 1 | 1 / 0 / 0 / 0 | `request_pin_import` |
| `app/project_bodies.rs` | 1 | 1 / 0 / 0 / 0 | `hydrate_from_owning_project` |
| `app/project_sheets.rs` | 1 | 1 / 0 / 0 / 0 | `resolve_netlist_root` |
| `app/project_tab/variants/commands.rs` | 1 | 1 / 0 / 0 / 0 | `variant_bom` |
| `app/projector/document_changed.rs` | 1 | 0 / 1 / 0 / 0 | `repaint_sheet` |
| `app/projector/slots.rs` | 1 | 1 / 0 / 0 / 0 | `sync_canvas_from_visible_schematic` |
| `app/rich_note/commands.rs` | 2 | 2 / 0 / 0 / 0 | `open_rich_note_link`, `compile_rich_note` |
| `app/rich_note/editor.rs` | 2 | 1 / 1 / 0 / 0 | `request_rich_note_editor`, `apply_rich_note_editor` |
| `app/rich_note/link.rs` | 1 | 0 / 0 / 1 / 0 | `link_folder` |
| `app/runtime/designators.rs` | 3 | 2 / 0 / 1 / 0 | `refresh_canvas_designators`, `designators_key`, `designator_edit_commands` |
| `app/runtime/footprint_card.rs` | 1 | 0 / 0 / 1 / 0 | `resolve_footprint_card` |
| `app/runtime/label_class_pick.rs` | 1 | 0 / 0 / 1 / 0 | `selected_label_class_pick` |
| `app/runtime/mod.rs` | 2 | 1 / 1 / 0 / 0 | `update_selection_info` |
| `app/runtime/net_class_styles.rs` | 3 | 3 / 0 / 0 / 0 | `active_class_styles`, `active_class_revision`, `active_wire_widths` |
| `app/runtime/not_fitted.rs` | 1 | 1 / 0 / 0 / 0 | `refresh_canvas_not_fitted` |
| `app/runtime/panel_ctx.rs` | 3 | 3 / 0 / 0 / 0 | `refresh_main_panel_ctx` |
| `app/runtime/placed_ctx.rs` | 1 | 1 / 0 / 0 / 0 | `sync_placed_panel` |
| `app/runtime/selection_filter_ctx.rs` | 1 | 1 / 0 / 0 / 0 | `schematic_filter_facts` |
| `app/runtime/sheet_frame.rs` | 4 | 4 / 0 / 0 / 0 | `refresh_canvas_sheet_frame`, `sheet_frame_for_active`, `loose_sheet_position` |
| `app/runtime/variant_values.rs` | 1 | 1 / 0 / 0 / 0 | `refresh_all_variant_values` |
| `app/runtime/window_hierarchies.rs` | 1 | 0 / 1 / 0 / 0 | `hierarchy_describing` |
| `app/sch_tables/csv.rs` | 1 | 1 / 0 / 0 / 0 | `csv_import_dialog` |
| `app/sch_tables/mod.rs` | 1 | 0 / 1 / 0 / 0 | `apply_annotation_edit_on` |
| `app/schematic_layout/keepout.rs` | 3 | 2 / 1 / 0 / 0 | `start_keepout_tool`, `add_drawn_keepout`, `drawn_keepout_mark` |
| `app/schematic_layout/keepout_pick.rs` | 2 | 1 / 1 / 0 / 0 | `keepout_at`, `is_shown_in_view` |
| `app/schematic_layout/modules.rs` | 3 | 3 / 0 / 0 / 0 | `selected_part_designators`, `new_module_from_selection`, `select_module_members` |
| `app/sheet_numbering/update.rs` | 1 | 1 / 0 / 0 / 0 | `sheet_numbering_project` |
| `app/sheet_swap/mod.rs` | 1 | 1 / 0 / 0 / 0 | `sheet_swap_in_view` |
| `app/sheet_sync/create.rs` | 1 | 1 / 0 / 0 / 0 | `create_symbol_target` |
| `app/sheet_sync/open.rs` | 1 | 1 / 0 / 0 / 0 | `open_sheet_sync` |
| `app/sheet_templates/draw.rs` | 1 | 1 / 0 / 0 / 0 | `note_missing_sheet_template` |
| `app/sheet_templates/sync.rs` | 1 | 1 / 0 / 0 / 0 | `sheet_template_roots` |
| `app/sheet_write.rs` | 1 | 1 / 0 / 0 / 0 | `commit_sheet_write` |
| `app/snippets_panel/reuse_block.rs` | 1 | 1 / 0 / 0 / 0 | `close_reuse_block_picker_off_its_sheet` |
| `app/state/agent_edits.rs` | 1 | 1 / 0 / 0 / 0 | `edit_path` |
| `app/state/document.rs` | 7 | 5 / 0 / 2 / 0 | `active_document_project`, `new_pre_placement`, `engine_entries_in_active_document_project`, `active_engine`, `active_engine_mut`, `clear_active_engine`, `sheet_path_for_window` |
| `app/state/sheet_change/execute.rs` | 1 | 1 / 0 / 0 / 0 | `step_active_history` |
| `app/state/sheet_change/group.rs` | 2 | 1 / 1 / 0 / 0 | `step_undo_group`, `step_group_members` |
| `app/state/sheet_change/mod.rs` | 2 | 2 / 0 / 0 / 0 | `settle_active_sheet`, `sync_active_history_dirty` |
| `app/timing/bind.rs` | 1 | 1 / 0 / 0 / 0 | `timing_lane_msg` |
| `app/timing/draft.rs` | 2 | 2 / 0 / 0 / 0 | `commit_active_timing_drafts`, `selected_timing_diagram` |
| `app/timing/frames.rs` | 1 | 0 / 1 / 0 / 0 | `sync_timing_frames` |
| `app/timing/lanes_view.rs` | 1 | 0 / 0 / 1 / 0 | `timing_lanes_view` |
| `app/timing/place.rs` | 1 | 1 / 0 / 0 / 0 | `timing_target` |
| `app/timing/probe.rs` | 2 | 1 / 0 / 1 / 0 | `lane_at`, `lighting_nets` |
| `app/undo_groups.rs` | 1 | 1 / 0 / 0 / 0 | `step_board_undo_group` |
| `app/unions/update.rs` | 9 | 5 / 4 / 0 / 0 | `union_selection`, `create_union_from_popover`, `run_union_command`, `cancel_rename`, `select_union_members`, `expand_selection_to_unions`, `select_union_at_tab`, `unions_panel_key`, `sync_unions_panel` |
| `app/update_pcb/target.rs` | 1 | 1 / 0 / 0 / 0 | `update_pcb_source` |
| `app/view/dialogs/annotate/mod.rs` | 1 | 1 / 0 / 0 / 0 | `annotate_undo_is_one_step` |
| `app/view/dialogs/annotate/numbering.rs` | 1 | 1 / 0 / 0 / 0 | `annotate_numbering_block` |
| `app/view/dialogs/annotate/options.rs` | 1 | 1 / 0 / 0 / 0 | `annotate_sheets_block` |
| `app/view/dialogs/erc/layout_page/preview.rs` | 1 | 1 / 0 / 0 / 0 | `preview_sheet` |
| `app/view/overlays/symbol_hover.rs` | 1 | 0 / 0 / 1 / 0 | `view_hover_tooltip` |
| `app/view/parameter_manager/mod.rs` | 1 | 1 / 0 / 0 / 0 | `parameter_sheet_name` |
| `extension/context_read.rs` | 1 | 0 / 1 / 0 / 0 | `focused_selection` |
| `extension/project_options_open.rs` | 1 | 1 / 0 / 0 / 0 | `project_in_front` |
| `signex-cli/src/session.rs` | 1 | 1 / 0 / 0 / 0 | `implicit_write_targets` |


## 5. Reproducing the counts

Run from the repository root, in bash (git built with PCRE). The commands read the named revision through `git grep <rev>`, so no checkout is needed; each line they print starts with `e33264217:`, which the filters allow for.

```sh
R=e33264217                              # e332642175e4e1862eee30ce7af7bc5b128cde37
N='apply_engine_commands_reporting|apply_engine_command_recording|finish_schematic_mutation|apply_engine_step|mark_active_document_dirty|execute_on_sheet|step_sheet_on|after_sheet_change|refuse_if_read_only_at|apply_engine_command|apply_engine_command_checked|apply_engine_command_reporting|apply_engine_command_unrecorded|apply_engine_command_noticing|apply_engine_commands|apply_engine_commands_checked|apply_engine_undo|apply_engine_redo|refuse_if_active_read_only|open_schematic_tab|restore_loaded|install_reloaded_schematic|apply_loaded_schematic|attach_parked_schematic_tab|sync_visible_document_from_active_tab|clear_schematic_ui_state|open_schematic_tab_behind|attach_parked_schematic_tab_behind'
X=(':!**/tests/**' ':!**/*_tests.rs' ':!**/tests.rs' ':!**/*_tests/**')

# Section 1: wrapper call sites. 241 lines; minus the 20 of 1.5 = 221; minus the 22 of 1.4 = 199.
git grep -nP "\b($N)\s*\(" $R -- 'crates/**/*.rs' "${X[@]}" \
  | grep -vP '^\S+?:\d+:\s*(//|\*)' | grep -vP "\bfn\s+($N)\b" | wc -l

# Per name (the "grep" column of 1.2):
git grep -nP "\b($N)\s*\(" $R -- 'crates/**/*.rs' "${X[@]}" \
  | grep -vP '^\S+?:\d+:\s*(//|\*)' | grep -vP "\bfn\s+($N)\b" \
  | grep -oP "\b($N)(?=\s*\()" | sort | uniq -c

# The same totals per wrapper, as the ratchet counts them (191 for the 13 wrappers it covers,
# and on its own last line 8 for the three 5b/5c load wrappers):
bash scripts/check_wrapper_call_sites.sh

# The wrapper lists (9 and 7 names):
for f in scripts/sheet-change-wrappers.txt scripts/document-load-wrappers.txt; do
  git show $R:$f | grep -vc '^#'; done

# Section 3: the library verbs reach no catalog command and no execute path (0 lines) ...
git grep -nE 'signex_commands|AppCommandId|run_operands|core_to_message|dispatch_command|catalog' $R -- \
  crates/signex-cli/src/cli/library.rs crates/signex-cli/src/cli/library_check.rs \
  crates/signex-cli/src/cli/library_render.rs crates/signex-cli/src/cli/library_render/ \
  crates/signex-cli/src/cli/library_token.rs | wc -l
# ... only `render` links signex-app (6 lines, all in library_render*) ...
git grep -nE 'signex_app::' $R -- crates/signex-cli/src/cli/library_check.rs \
  crates/signex-cli/src/cli/library_render.rs crates/signex-cli/src/cli/library_render/ \
  crates/signex-cli/src/cli/library_token.rs | wc -l
# ... and no catalog row names a token, keychain or credential (0):
git show $R:crates/signex-app/src/keymap/testdata/catalog.golden.tsv | grep -ciE 'token|keychain|credential'

# Section 4: field reads. 372 / 45 / 1 lines; the subtractions are listed in 4.1.
for f in active_path active_project picks_own_project; do
  git grep -nP "\.$f\b" $R -- 'crates/**/*.rs' "${X[@]}" | grep -vP '^\S+?:\d+:\s*(//|\*)' | wc -l
done

# Seam-module reads of active_path (5, all in sheet_change) and active_project (0):
git grep -nP '\.active_(path|project)\b' $R -- crates/signex-app/src/app/state/sheet_change \
  crates/signex-app/src/app/state/document_load ':!**/tests.rs' ':!**/*_tests.rs' | grep -vP '\.active_path\s*=(?!=)'

# Catalog size and gui_only rows (666 / 242); operand handlers (343); gui_only mentions under crates (277):
git show $R:crates/signex-app/src/keymap/testdata/catalog.golden.tsv | tail -n +2 | wc -l
git show $R:crates/signex-app/src/keymap/testdata/catalog.golden.tsv | tail -n +2 | cut -f9 | grep -c gui_only
git show $R:crates/signex-app/src/app/command/operand_handlers.rs \
  | awk '/^const HANDLERS/,/^\];/' | grep -oE '"[a-z_0-9]+"' | wc -l
git grep -c gui_only $R -- crates | awk -F: '{s+=$NF} END {print s}'

# Areas (section 2): the catalog module of an id.
git grep -n 'id: "bind_timing_lane"' $R -- crates/signex-commands/src/catalog
```

The path rules in `X` do not see `#[cfg(test)]` items inside production files or test modules with other names; sections 1.5 and 4.1 list every line they let through, so the production counts are the `git grep` count minus those lists. Sections 1.4 and 1.3 split the production lines by the function they sit in: a line whose enclosing function is one of the 28 is in 1.4, every other line is a row of 1.3.

## What this inventory does not do

Against the slice 6 row and "Consequences" of ADR-0006, and the scope of #4203:

- **No ids were added.** The row says the inventory PR maps sites to a catalog command "adding ids where none exists". This inventory adds none: 65 sites in 39 functions are "no id", each with a *proposed* destination (section 1.6), and no catalog row was added. By question 3 the missing ids go to catalog review, and their delivery sequence is reconciled with ADR-0006 before the inventory is said to satisfy that requirement; until then it does not.
- **No GUI-only table entries.** No table of GUI-only entries that call `execute` exists at `e33264217`; rows with only `gui_only` ids are mapped to those ids as they resolve through the bridge today. The flag is evidence of today's route only (question 1, decided): each built-in id ends up exactly once, in a context or in the GUI-only table.
- **No change to `gui_only`, the guard lists or command behaviour**, and no handler moved. Those stay in the owning area PRs.
- **`signex-cli` verbs not mapped to catalog commands.** None of `check`, `render` and `token` has a catalog command to map to (section 3).
- **"What it decides" for `active_path` is a pattern class, not a per-site trace**, for the 256 reads outside the core-side table of 4.5.
- **The test column is a search result, not coverage.** It names one test whose body reaches the site's function, message or id; it does not show that the test checks the site's behaviour. The 33 rows that say "none" are rows where the search found no reference; that does not prove the site has no coverage.
- **Linking the inventory PR from #2326 and #2704** is a GitHub step for the PR, not part of this document.
- **No new test.** Row 23 (`run_on_target`, the read-only refusal) says "none" in the Test column. A focused refusal test, one that shows a read-only sheet refused on both routes of 2.4, belongs to the shared edit work (question 9), not to this inventory. It is a follow-up of that work.

## Questions and decisions

Each question of the inventory has its decision below it, marked *Decided*. Source of all 15: proposed by Hakan (#2704, issuecomment-7959482861), agreed by Caner on 2026-12-22. Questions 1 to 7 are the ones needed before any area can move; questions 8 to 13 are settled as the areas move; questions 14 and 15 come from the first area (section 2.4) and are needed before it moves. A decision fixes the rule, not the work: nothing here has moved a handler, and each area PR carries its own parity tests.

1. **What a "GUI-only table entry" is.** At `e33264217`, `gui_only` is a catalog flag (242 rows), and a `gui_only` id reaches its handler through the bridge (`core_to_message`), not through `execute`. Does a `gui_only` id routed through the bridge count as the mapping, or does slice 6 need a separate table, and does each entry carry an id?
   *Decided:* the existing flag is evidence of today's route only, not the mapping. Each built-in id ends up exactly once, in a context or in the GUI-only table. A dialog may collect input; a design change goes through `execute`, including one that the dialog starts.
2. **The first area.** No area has every prerequisite met while the open registry is not on trunk (section 2.4). Is `timing_lanes` (proposed) the first area once the registry lands, or does the first area wait for an area with a GUI-only id, so the GUI-only table is exercised from the start?
   *Decided:* `timing_lanes` is a conditional pilot. It needs the open registry, the completed `DocumentKind` contract, the shared edit path, the guard and the net data (question 15) first, and its move includes admission and the SS-4 footprint. The single commit site alone does not make it ready. It moves one wrapper site with no IO and no `gui_only` id. The GUI-only table gets its first entries with `nets`: of its 14 `gui_only` ids, 13 open panels or dialogs or move a highlight and change no document (`clear_net_highlighting`, `go_to_net_partner`, `highlight_net_under_cursor`, `highlight_related_net_objects`, `next_highlighted_net_item`, `previous_highlighted_net_item`, `open_compiled_design`, `open_diff_pair_classes`, `open_harness_definitions`, `open_net_classes`, `open_net_classes_panel`, `open_net_color_palette`, `open_net_inspector`); `clear_net_color` clears net colours on a sheet (row 140), so it gets an id with operands instead. Both `gui_only` ids of `annotate` change documents and leave `gui_only` (section 2.3).
3. **Ids for the "no id" sites.** 65 sites in 39 functions have no catalog command: mostly Properties rows (symbol, label, wire, bus, sheet symbol, harness, port net parameters), Page Options and the title block, schematic tables, grip drops, the ERC quick fix and navigation, union rename, command-log replay, History Restore, and the tab switch and navigation opens. Six of them have an existing operand command that makes the same edit (section 1.6). Does each such edit get a catalog id with operands, or a GUI-only table entry that calls `execute`, and is that decided per group or per site? Is a command that reaches the same field through another engine command (row 114, `set_part_text`) the same edit?
   *Decided:* ids are grouped by the edit a user requests: an id is reused when the operands, the refusals, the effects and the undo agree. The six candidates of section 1.6 are checked against those four criteria. For row 114, the saved text properties and the undo result are compared before it is decided whether `set_part_text` is the same edit. The ids that are missing go to catalog review, and their delivery sequence is reconciled with ADR-0006 before this inventory is said to satisfy the slice 6 requirement.
4. **The `Targets` operand.** Align, distribute, z-order, rotate, mirror, delete and cut ids take no operands today (`arrange`, `transform`, `clipboard`). Does the `Targets` operand land before those areas move, or with the first of them?
   *Decided:* explicit `Targets` land in a focused PR before the first selection-based area. Its test: a request for B leaves A's selection and focus unchanged.
5. **Shared tails.** 20 sites are helpers that several ids reach, some callers with no id (for example `sheet_write.rs:216`, `command/placement_operands.rs:137`, `images/place.rs:84`, `handlers/placement_extras/mod.rs:88`, `unions/update.rs:204`). Is a shared tail mapped once and moved with the first area that owns a caller, or mapped per caller?
   *Decided:* each shared helper is mapped once, with all its callers listed, and its core part moves by the first dependent area; there is no second implementation for the remaining callers. For the two calls that serve many operand commands, see question 9.
6. **One edit, two commits.** 20 GUI sites make the edit an id's operand handler makes, through their own commit (for example `handlers/canvas/place_wire.rs:122` against `command/wire_runs.rs:448`, `handlers/canvas/place_point.rs:236` against `command/directive_operands.rs:172`, `handlers/canvas/sheet_tool.rs:203` against `command/hierarchy_operands.rs:312`, the Properties text rows against `set_object_text`). Must the GUI site call the id's handler before its area moves, and does the pair count as a dual path under slice 6's stop-if once it is mapped?
   *Decided:* the 20 separate GUI commits are tracked from the mapping onward. Each pair is resolved in its area's PR, with parity tests and an explicit decision for any visible change. There is no open-ended exemption after the mapping.
7. **Wrapper calls inside operand handlers.** 27 rows sit under `app/command/` and are already the id's handler. Are they mapped by being the handler, moving with their area and calling the wrapper until the wrapper goes?
   *Decided:* the operand handler identifies the mapping. Once a handler has moved, it uses the core API even if the shell wrapper still exists for other areas.
8. **The call-site count ratchet.** "Consequences" places it in the inventory PR, and this PR adds it (`scripts/check_wrapper_call_sites.sh`). Is its counting rule the right one: production code only, one count per call, per wrapper, the nine edit-tail wrappers and the four load wrappers that end in slice 6, a public or `_behind` form counted toward the wrapper it ends in, and the three load wrappers that end in slices 5b and 5c counted apart, in a number of their own?
   *Decided:* the 191 slice 6 calls stay visible apart from the eight 5b/5c calls, which are tracked with their own exit checks. The counting rule is the one above: it starts at 191 (180 edit-tail, 11 load) and only falls, and nothing raises it: a count above its baseline fails, with no approval line. The 5b/5c wrappers are not in the 191, because they end in the IO slices, so that count never gets in the way of the IO work that removes them. They are bounded by their own baseline, `scripts/wrapper-call-sites-io-baseline.txt`: `open_schematic_tab` has 6 call sites today (with its behind form), `restore_loaded` 1 and `install_reloaded_schematic` 1, 8 in all. The script prints that 8 on its own line, and slice 5b or 5c deletes its wrappers' lines together with their `IO_FORMS` entries in the script; the last of them also retires the file's check and its controls.
9. **Calls that serve many operand commands.** `command/agent_edits/single.rs:130` (the command client's one-step run) and `command/placement_operands.rs:126` (`on_edit_target`) map to no single id. The first serves every operand command the command client runs. `on_edit_target` serves only a run that names a `document` (a run without one goes straight to `run_on_target`, row 23; section 2.4), and it also has GUI callers (the bound tables after a compile, Sheet Sync and the timing drafts; row 22). A core handler cannot call them while they are in the shell. When do they move? The ways:
   - (a) they move last; then no area whose handlers use `run_edit` meets "runs in the core" before the end of slice 6;
   - (b) their core part moves first, as its own step before any area: choosing the document, the read-only refusal and the core half of the edit tail; the shell part (what the window shows) follows from the returned events;
   - (c) areas move with a narrower criterion and the tails stay in the shell; this lets the core call the shell, or needs a port for it.

   The catalog places `apply_edits` in the `query` module; is that the area for the command client's edit lists?
   *Decided:* (b), first, then a small pilot once its prerequisites are in place. The step includes the target and the read-only check of rows 22 and 23 as well as the transaction of row 8. The core owns admission, commit, rollback and undo grouping, and returns notices and events with the request origin; the GUI handles the repaint and the Messages. No callback to a GUI handler runs between begin and commit. The joined-sheet failure case is preserved, and the outer edit list keeps ownership of the refresh. The catalog grouping of `apply_edits` stays under `query` for this inventory; it still needs mutation permissions and a write footprint.
10. **The `signex-cli` library verbs.** `library check`, `render` and `token` run no catalog command and no `execute`, and need no project. Do they get catalog commands, as the amended row says, or are they shell tools outside the core? `token` writes the OS keychain from standard input; `render` links `signex-app` (the scene builder, the footprint preview, the fonts and the styles), which bears on slice 9's check that the CLI drops `signex-app`.
    *Decided:* all three follow the December amendment and become catalog commands. A projectless command can take explicit inputs. The render dependencies are extracted before slice 9. Credential handling stays owner-scoped through the vault, and secret values stay out of catalog arguments, logs and replay. A shell-only exception would need an explicit ADR change.
11. **Counting `active_path` and `active_project` in the seam modules.** ADR-0006 says their reads in the seam modules "are counted the way the `tabs` reads are". `scripts/seam-tab-reads-baseline.txt` counts only `tabs` and `active_tab`; the seam modules hold 5 `.active_path` reads (all in `app/state/sheet_change/`) and no `.active_project` read. Should they join that baseline, and do reads through `DocumentState` accessors (`active_engine`, `edit_path`, `active_document_project`, `active_loaded_project`) count one level deep, as the `tabs` readers do?
    *Decided:* both active fields are counted, with one level of accessor calls. The direct and the indirect totals are published separately, so the five direct reads are not mistaken for the full baseline. The removal of the implicit project fallback is tracked.
12. **Command-log replay** (row 83) re-runs recorded engine commands on a sheet. Does replay become `execute` of the recorded ids, or a GUI-only entry, and which area owns it?
    *Decided:* `history` owns replay. Recorded ids run with explicit targets and fresh permission checks. Unsupported steps are reported before any change is applied, and replay never falls back to an unreviewed engine write.
13. **History Restore and disk Reload** (row 126) have no id and end in a load wrapper removed in slice 5c. Do they get ids there, or GUI-only entries?
    *Decided:* both are handled in slice 5c. The prompts stay in the GUI and the authorised replacement of document state is in the core; unsaved changes and failed reads are checked.
14. **Who may call the core halves once a handler is registered in a context.** Today `scripts/check_sheet_change_seam.sh` lets only the nine listed wrappers call the core halves of `app/state/sheet_change/`, and its list may only shrink. A handler that moves into the core and calls a core half directly breaks that rule. Who may call them then, and does the rule change come with the registry PR or with the first area?
    *Decided:* the allowed callers are defined together with the registry, and the boundary is enforced before the first new caller lands. The callers are registered handlers of a narrow core mutation API; a directory alone is too broad. The shrinking list of shell wrappers stays. The guard is tested with a permitted core call, an unregistered caller and a direct shell call.
15. **Net names a handler needs for a refusal.** The `bind_timing_lane` refusal of an unknown net (`command/timing_lane_operands.rs:38-47`) read `ui_state.timing.lane_nets` and `closed_nets` at `e33264217`, which lived in `UiState`. Do they move to core state before the area, or with it?
    *Decided:* the target project's net names, revision and completeness move into core-owned data by the pilot; the picker stays in the GUI. An incomplete lookup cannot establish that a net is absent. The existing "Keep for" difference is decided explicitly before it is changed.
    *Done, before the pilot:* they live in `DocumentState.lane_nets` (data in `core/schematic/lane_nets.rs`, methods in `state/lane_nets.rs`); the picker and the background reads stay in the GUI. The "Keep for" difference is unchanged and not decided yet.
