# Applying the Engineering Reliability Doctrine in Signex

The [doctrine](ENGINEERING_RELIABILITY.md) states the principles. This guide applies them to changes in Signex. Use the parts relevant to the change. The [trunk snapshot](#where-trunk-stands) separates known gaps from the behaviour we ask reviewers to check.

Engineering Reliability carries the same long-term architectural importance as Hexagonal Architecture. Our objective is to give engineers results they can rely on and protect their work when something fails. Panic prevention, memory safety, numerical integrity, data preservation, deterministic execution and explicit failure handling all contribute to this objective.

| Responsibility | Question for a change |
|---|---|
| [Hexagonal architecture](architecture/adr-0006-application-core.md) | Which component owns the decision and which dependencies may carry it out? |
| Numerical correctness | Does the computation represent the intended physical quantity within the required accuracy? |
| Engineering reliability | What may someone conclude from the result, including when a dependency fails? |

A product change can ship while unrelated migration work continues. Apply the architecture rules to the path being changed. When a feature needs a missing storage operation, provide the smallest appropriate port contract and adapter support alongside the feature.

## Where the doctrine applies in the architecture

Take a board check that reports zero violations. The geometry engine knows whether it computed the copper. The application knows which board revision the engineer intends to release. The recipient needs both facts. **A guarantee can fail at the handoff even when each calculation is correct.**

![Target architecture. Front ends carry intent and limitations. AppCore checks coverage, revision and authority. Domain engines establish physical evidence. Ports and adapters carry authorised effects and their outcomes. Corrections can affect every recipient.](figures/reliability-architecture.svg)

The numbers mark review questions from the [ten principles](ENGINEERING_RELIABILITY.md). They can apply at several boundaries. For example, the core must authorise the requested operation and the adapter must stay within that grant. Either check alone leaves a gap.

Read the upper arrows from left to right and the lower arrows back to the caller. They show information flow in the [ADR-0006 target](architecture/adr-0006-application-core.md). The shell runs admitted effects through `perform` and returns results to `complete`. Domain engines do the calculations without calling storage. Existing paths such as `signex-batch` have their own wiring and the same duty to qualify results.

| Change under review | Where to look | What would expose a broken guarantee? |
|---|---|---|
| [Run a board check](#one-failed-pour-three-consumers) | Geometry → DRC → report and manufacturing output | Remove one required fill while another succeeds. Can a recipient still infer that the whole board passed? |
| [Export selected pages](#one-missing-sheet-three-requests) | Request → page selection → file and exit status | Leave yesterday’s PDF at the destination. Can automation mistake it for today’s export? |
| [Edit two sheets](#check-the-outcome-of-each-command) | Target selection → permission → edit → reply and undo | Refuse the same request twice. Does the second reply claim success because nothing changed? |
| [Convert a coordinate](#when-rounding-changes-connectivity) | Model → connectivity key | Put a point just below a rounding boundary. Does an intermediate conversion move it across? |
| [Save during an edit](#a-successful-write-can-leave-unsaved-work) | Core → storage port → completion → editor | Hold the reply until the next edit. Which revision does the editor claim is saved? |

## Review an engineering decision

Start with the action someone might take. For example, an engineer might send a board to fabrication because the design rule check (DRC) reported zero violations.

| Evidence | Conclusion the recipient may draw |
|---|---|
| All requested checks ran on the current board and found no violations. | The board passed those checks under the stated rules. Other manufacturing requirements remain outside this claim. |
| All requested checks ran and reported a clearance violation. | A valid analysis can establish that the design fails that requirement. |
| No violations were found, but one required copper pour could not be evaluated. | The assessed subset has no findings. Do not mark the board clean. Identify the pour and the affected checks. |
| The report describes an earlier board revision. | It describes that revision only. Reassess it before approving the current board. |

### When a change needs a decision

Check the [recorded decisions](DECISIONS.md) and the relevant architecture decision record (ADR) for the command, caller and scope. If they already settle the behaviour, cite the decision and test it. If several behaviours satisfy the doctrine, explain the choice that remains, who would see a change and what existing work could be affected. Keep that choice separate from fixes that already have an agreed outcome. Take the question in the last column to the recorded decisions first.

| Situation | What the doctrine settles | What still needs a decision if the contract is silent |
|---|---|---|
| A required sheet cannot be read (principles 2 and 7). | The caller must learn which sheet was missed. The result cannot establish full coverage. | Can this caller use a partial result, or must the operation stop? |
| A sheet symbol refers outside the project folder (principles 8 and 9). | Check authority for each target before changing either sheet. A refusal must preserve both. | May this operation use a file outside the folder? A rule recorded for one operation does not by itself decide another. |
| A checklist command identifies a project through a sheet (principles 8 and 9). | Preserve the text the user has typed. A refused or failed command leaves the design as it was. | Should the command end the typing group for Undo? Check the window and command client contracts separately. |

### One failed pour, three consumers

In the [two-layer regression case](../crates/signex-drc/src/failed_fills_tests.rs), the top pour fills successfully. On the bottom layer the requested hatch is too fine to compute. A test that asks only whether *any* copper was produced would pass.

![One top fill succeeds and the bottom hatch fails. DRC cannot claim a clean board, automation must identify the gap, and fabrication must refuse outputs that require the failed fill.](figures/reliability-pour.svg)

Check the failed zone’s identity and reason, then assert that `is_clean()` is false. For a control, deliberately shelve the pour. A missing fill alone cannot distinguish those cases. Follow the same distinction through the DRC panel, the automation response and the output that uses that copper.

The figure shows the **required behaviour**. The [current board status response](#where-trunk-stands) illustrates the gap. A caller that sees only the violation count cannot reconstruct the missing coverage. If a released report omitted that gap, use its board revision and affected layers to identify which reports and manufacturing decisions need another check.

### Carry the evidence through every consumer

The engine identifies unsupported inputs, skipped work and failed assumptions. Consumers must preserve that assessment even when they can display or export a useful subset. Give the item, the reason and the affected scope. A consumer that cannot carry an essential qualification must withhold the affected success claim. A warning in a log alone cannot qualify an automated success signal.

Use the following vocabulary where applicable. Distinguish an invalid analysis from a valid analysis that finds a design fault. These facts can coexist. A report can be both partial and stale. Each engine can express the facts in its own types. No shared result enum is required.

| Term | What the producer knows |
|---|---|
| Valid | Evidence supports the result for the stated inputs, scope and assumptions. |
| Partial | The result leaves out part of the requested scope. |
| Invalid | A required condition for the analysis or input failed. Identify the condition and withhold any conclusion that depends on it. |
| Stale | A relevant input, rule or design revision has changed. |
| Indeterminate | Completion or correctness cannot be established. |

### One missing sheet, three requests

Suppose `top.snxsch` opens, its child `power.snxsch` is missing, and yesterday’s PDF is still at `--out`. Start each run with that same file. Only the requested scope changes.

| `signex-batch pdf` selection | What happens at the destination | Exit | What automation can conclude |
|---|---|---|---|
| `--pages current` | Writes the root page. | 0 | The requested root page is complete. |
| `--pages all` | Writes available pages and names the missing sheet on standard error. | 1 | A new, incomplete PDF exists. |
| `--pages 1,3` | Refuses the numbered selection because page numbers cannot be verified. Leaves the old PDF untouched. | 1 | No new PDF exists. |

Both failing runs can leave a readable PDF at the same path. Compare its contents with the original fixture and check the diagnostic as well as the exit status. A pipeline that merely checks whether the file exists can publish yesterday’s design.

For an Export Job, turning off Validate selects which checks run. It cannot make a missing output complete.

Use the [batch exit contract](BATCH_CLI.md) for the CLI. In particular, an incomplete PDF that was written returns 1. A write failure takes precedence and returns 2. A waiver can change whether a finding blocks the run. It cannot supply missing coverage.

### Other changes worth exercising

| Change | Failure case to exercise | Evidence to inspect |
|---|---|---|
| Connectivity, electrical rule check or net assignment | A referenced sheet cannot be read. | The affected nets remain identifiable as unresolved in downstream results. |
| Bill of materials | A component on a child sheet cannot be evaluated. | The report identifies the affected sheet or component and the caller receives an incomplete status. |
| Manufacturing package | A requested layer fails after other files have landed. | The report identifies what was written, omitted or left uncertain. A previous file cannot stand in for a new one. |
| Background update | A result arrives after an edit or after reopening the same path. | The later design and its unsaved changes survive. |
| Future simulation | The solver reaches its iteration limit, or converges under unsuitable boundary conditions. | State the convergence criterion, residual or error estimate where applicable, model assumptions and limits on interpretation. |

## Numerical integrity

- Follow [ADR-0005](architecture/adr-0005-integer-nm-board-geometry.md) for board geometry. The model stores `f64` millimetres. At the geometry boundary, use the file's rounding through `signex_types::format::mm_as_stored_nm`. Geometry uses `i64` nanometres and `i128` products within the documented bounds. Surface rejected items, as `BoardIndex::rejected` does.
- Use the established authority for each conversion. [ADR-0003 D6](architecture/adr-0003-deferred-work-and-consistent-history.md) permits a shared implementation or independent implementations pinned together by a shared fixture. Use `signex_types::numeric` for finite parsing from text and TOML, `signex_types::measure` for length entry and display, and `signex_net::pt_key` for schematic connectivity.
- Give each new quantity a unit in its type or name. Give physical factors a meaningful name and a source or derivation. Distinguish the schematic text point (0.127 mm) from the typographic point (1/72 inch). State each threshold's meaning, owner, unit and justification. Distinguish an effective setting from its default.
- For new or changed arithmetic on design, file or user values, establish bounds including intermediate values or use checked operations. Report overflow as a controlled error in every build. Saturation and wrapping require explicit domain semantics. Before converting floating-point values to integer quantities, storage or identity keys, validate finiteness and range. Reject invalid values with the item and field identified.
- State the rounding rule and error bound. Convert directly to each target resolution.
- Preserve operation order and existing engineering decisions in conversion refactors unless a behaviour change is approved. In `f64`, `7 / 0.0254` and `7 * (1 / 0.0254)` differ in the last bit. Check the affected output fixtures.
- Verify the geometric assumptions an algorithm relies on, including ring closure, orientation and non-degeneracy. Report an invalid input before using its result. Never take a physical dimension from a visual aid such as a minimum drawn pad size.

### When rounding changes connectivity

Consider two schematic endpoints with the same y coordinate. One has x = 0 mm. The other has x = 0.0004996 mm. Do they occupy the same [micrometre key](../crates/signex-types/src/schematic/mod.rs)?

![At 499.6 nm, direct rounding to micrometres gives 0. Rounding first to 500 nm lands on the tie and produces 1 µm when ties round away from zero.](figures/reliability-rounding.svg)

Direct rounding gives both endpoints key 0 on the x axis. Passing the second coordinate through integer nanometres first moves it to 500 nm. With ties away from zero its key becomes 1. The endpoints now occupy different buckets, which can change connectivity.

Exercise the conversion at **499.6, 500 and 500.4 nm** and expect **0, 1 and 1 µm** respectively. Mirror the inputs about zero and expect **0, −1 and −1 µm**. Keep the board geometry conversion to stored nanometres separate from this schematic test.

### A decision at a numerical boundary

For the [width example in principle 4](ENGINEERING_RELIABILITY.md#4-uncertainty-limits-what-can-be-claimed), the upper end of the stated range exceeds the limit. A display that rounds both the estimate and the maximum to 10 mm cannot settle the question. Test the decision with the physical values, including a case exactly at the limit, and check that changing display precision leaves it unchanged.

### Reproducibility and validation

Record the relevant design revision, effective rules and assumptions for consequential results. Preserve the method version when it can change the conclusion. Keep exported evidence traceable outside the session. Use deterministic ordering for reports and a defined reduction order for parallel computations. Test serial against parallel results and incremental against full recomputation where applicable.

Use exact comparisons where the domain specifies them. Otherwise justify the tolerance for each quantity in its unit and test either side of a decision boundary. Use property tests for invariants such as a unit round trip within the documented rounding bound. Keep a physical acceptance limit separate from the tolerance used to compare numerical implementations. For a new numerical method, compare against an independently established case, such as an analytical solution or a measurement with known uncertainty. Repeating the same computation tests repeatability alone.

## Protect user work

### Unknown or unreadable data

Data this build does not understand is never dropped silently. It is kept and written back, the file opens read-only, or the file is refused with an error that names the file, the field and the value, or the unsupported format token. None of these requires a legacy reader or new support for keeping unknown keys. Follow [Format versions](FORMAT_VERSIONS.md) and the [recorded decisions](DECISIONS.md) for the outcome each format permits.

| Condition | Required behaviour |
|---|---|
| The format supports lossless preservation. | Retain the original data through a save and reopen. Report any resulting limitation on interpretation. |
| The format permits viewing a newer minor version. | Open read-only and refuse writes that would lose data. Explain the limitation. |
| An explicitly permitted optional cosmetic field cannot be interpreted. | Use its display default, name the file, item and value in Messages, and preserve the raw cell unchanged on save. |
| An optional project setting that a recorded decision reads as its default cannot be interpreted. | Open the project with the default. Name the file, setting, value and default in Messages. Write the original value back until someone changes the setting ([#4210](https://github.com/alplabai/signex/issues/4210)). |
| Any other field, value or format cannot be read or preserved. | Refuse the load. Identify the file, field and offending value, or the unsupported format token. Leave the source intact. |

**Try the same malformed value in two fields.** The [wire colour test](../crates/signex-types/src/format/wire_color_tests.rs) puts `#nothex` on wire 2. Loading succeeds, the wire displays without a colour override and the repair report identifies the row and value. An unchanged save must reproduce the original bytes. The [bus colour test](../crates/signex-types/src/format/bus_style_tests.rs) uses the same token and expects loading to fail with the value in the error. Extending the wire exception to every colour field would break the bus contract.

An unfamiliar engineering constraint may survive a round trip and still be absent from an analysis. Check both the saved data and the limitations reported with the result.

The documented **Save Project As** exception for a read-only project creates a separate copy. List affected keys and obtain explicit consent before making a lossy conversion. Preserve the original. Never infer permission to discard a field from permission to save.

An unreadable document must never turn into an empty document that a later save can write over the original. A failed inspection cannot establish that a [deletion is safe](architecture/path-ops.md).

### Edits, saves and late results

- A failed model edit leaves the original state and undo history intact. Schematic and board edits use command history. Footprint and symbol editors use snapshots. Exercise failure at the last step of a multi-part edit. Follow [ADR-0003 D3–D5](architecture/adr-0003-deferred-work-and-consistent-history.md) for finished snapshots, instance and generation checks, and lost results. D4's path-only exception applies to Place from library.
- Preserve atomic document replacement under [ADR-0006](architecture/adr-0006-application-core.md) and the [write ledger](architecture/write-ledger.md). Follow the [IO census](architecture/io-census.md) during migration. In particular, an edit to an existing counted IO call must move it behind a port. Keep direct filesystem calls out of the core. Atomic replacement of one file does not guarantee atomic publication of a package.
- Report a lost result and reclaim the worker slot under ADR-0003 D5. An `Overdue` notice leaves the slot open. A `Lost` reply ends the wait for a result. Neither proves that the backend stopped.
- Apply the ledger guarantees as their stages land. B2 keeps a storage key reserved until completion, confirmed cessation, or fencing followed by reconciliation. B5 keeps recovery saves running while disk state is unverified, as long as the subject's authority and any shared-session lease remain valid. B6 states the limits of native replacement. [ADR-0008 D11 and D21](architecture/adr-0008-shared-sessions.md) define the additional shared-session obligations. Check the stage before claiming a guarantee has shipped.

### Check the outcome of each command

**Target.** For a command that accepts an explicit target, select an object on sheet A and request an edit on sheet B. Change the selection while the request waits. Verify that only the authorised target changes, or that the request is refused if the target is stale. Where the window supplies a missing target from the selection, test that path separately. An explicit target still needs permission.

**Undo.** Type `A`, run the command, type `B`, then undo once in the sheet editor. If the typing group (a typing run in the recorded decisions) continues, both letters disappear. If the command ends the group, only `B` disappears. Check the command's own history too. In a run from the window, a command that edits the sheet can end the typing group even when refused. A command that only uses the sheet to find its project can leave the group intact. A request from the command line or a command client ends the open typing groups before and after it runs.

**Reply.** Exercise these cases through each affected caller. Compare the reply for that request with the document contents, unsaved markers and undo history. A zero change count alone cannot distinguish the outcomes.

| Test case | Evidence the caller needs |
|---|---|
| All requested parts already have the requested numbers. | Numbering completed and no changes were necessary. |
| The same synchronisation request is refused twice. | Each call returns its own refusal and reason, even if the UI shows the message once. Neither sheet changes. |
| Numbering fails after the first edit and rollback succeeds. | The call reports failure and confirms rollback. The original numbers and undo steps are intact. Any lost redo history is stated. |
| An external write loses its reply. | Identify which effect remains uncertain. Verify the destination before retrying an action that could run twice. |

For a grouped edit, make the first change succeed and the last one fail. Check the whole group after rollback. If restoration cannot be confirmed, report the uncertainty and protect newer work (principle 9).

### A successful write can leave unsaved work

Suppose a board is at revision 41. While its snapshot is being written, the engineer moves a via, creating revision 42. The storage adapter can confirm which bytes it wrote. Only the application can compare that snapshot with the board now open.

![Target save sequence. AppCore issues a write for revision 41. The editor advances to 42 before the reply. Completion confirms 41 on disk and leaves 42 unsaved in the editor.](figures/reliability-save.svg)

To test this sequence, hold the reply in a fake store, apply the edit, then release the reply. Verify the bytes on disk or in the fake, the via position in the open board and the unsaved marker. A test that checks only a successful reply misses the loss of the marker.

Repeat with no intervening edit as a control. Then reopen the same path with a new document instance before delivering the old reply in the test harness. The earlier completion must never mark that new instance clean. The [board revision code](../crates/signex-app/src/app/state/pcb_revision.rs) explains how the current editor distinguishes those instances.

**Change one condition in the target design.** A save also requests a version-control commit. Revoke the member’s permission after the core admits the write but before the reply triggers the commit. Under [ADR-0008 D9](architecture/adr-0008-shared-sessions.md), the write stands and the new effect needs admission again. Verify that the commit port receives no call and the authorised recipient can distinguish “file saved” from “commit refused”. This exercises principles 8 and 9 across the same boundary.

### Panic prevention and recovery

Never unwrap external input. Propagate recoverable errors. Production code must not introduce an unjustified `unwrap`, `expect`, `panic!`, `unreachable!` or process exit. Where a panic site expresses a genuine internal invariant, state why it holds at that site. Give each new lint exception a `reason`. Never silence a consequential error to reduce a lint count.

Keep the existing isolation boundaries, including those for the footprint sketch solver, MCAD kernel, bounded notebook work and cell worker audit hook. They turn panics into explicit failures such as `McadError::KernelPanicked`. Do not introduce `catch_unwind` to hide a failed update. The [application check](../scripts/check_app_catch_unwind.sh) tracks this separately. The existing `run_in_window` restores the window swap and resumes unwinding. Retain unwinding support. Test the promised recovery state, including unsaved edits.

## Verification and review

Choose evidence that can expose the failure. Static checks suit structural rules. Exercise recovery with failures at the point where a state change becomes visible. Follow incomplete results through all affected interfaces. Review the physical assumptions and the justification for thresholds with the relevant domain expertise.

When correcting a published result, identify the affected versions and conditions. Explain how a user can recognise affected work, which outputs need to be regenerated and what remains uncertain. Follow the [security policy](../SECURITY.md) when disclosure needs coordination.

## Review checklist

Use the relevant questions in normal review. A test protecting a guarantee must fail when the protection is removed. Where protections overlap, isolate the check or explain the overlap.

- [ ] What decision can the recipient make, and which inputs or assumptions could change it?
- [ ] Do missing, invalid and stale inputs remain distinguishable through every affected consumer?
- [ ] Do units, bounds, precision and tolerances preserve the decision at its limits?
- [ ] After failure, can the user tell what changed and safely recover without losing newer work?
- [ ] Does the regression test check the observable consequence, including the failure case?
- [ ] If an earlier result may have been wrong, which versions, outputs and users are affected? What needs to be recomputed or withdrawn?

Prioritise by consequence. Silent engineering errors, data loss, corruption and security boundary violations are P0. A production panic, failed recovery, incorrect transition or unreported incomplete result is P1 unless the consequence elevates it. Diagnostic and defensive gaps are P2. Maintenance and additional tooling are P3. An incomplete result shown as valid is P0 when it affects engineering decisions. A panic that loses user work also takes P0 priority.

## Where trunk stands

This is a source review of [trunk at `4ea8d4cdb`](https://github.com/alplabai/signex/tree/4ea8d4cdbee853f09929c35f1325b7632ae55eb5) on 2026-12-22. [#4001](https://github.com/alplabai/signex/issues/4001) tracks implementation work.

- [#4020](https://github.com/alplabai/signex/pull/4020) introduced the batch handling of incomplete ERC, BOM, PDF and Export Job results described above.
- Since [#4021](https://github.com/alplabai/signex/pull/4021), [fabrication](../crates/signex-output/src/fab/mod.rs) refuses failed pours on copper layers it would write. [DRC](../crates/signex-drc/src/lib.rs) includes failed fills in `is_clean`. The [board PDF](../crates/signex-output/src/pdf/board/draw.rs) and [3D scene](../crates/signex-renderer/src/pcb/zone_fill.rs) can draw a pour outline without its fill or an explanation. Since [#4211](https://github.com/alplabai/signex/issues/4211), fabrication also refuses a [solid zone](../crates/signex-output/src/fab/extras.rs) whose outline cannot be converted.
- `DrcReport::rules` records the rules used. `is_clean` checks findings and several coverage gaps, but omits rule-level notes that [Validate treats as incomplete](../crates/signex-drc/src/findings.rs). The [agent's board status](../crates/signex-app/src/app/command/queries/board_status.rs) reports violations, waivers and freshness without an unchecked-item count.
- Since [#4159](https://github.com/alplabai/signex/pull/4159), the answer to a route, a via or a footprint move that dragged copper carries `drc_coverage` when its DRC check was incomplete, failed or stale. An incomplete check keeps its findings under `drc_coverage.partial_findings`. A route or via then also answers `"drc": null`. An incomplete drag answer has no `drc` field, so read `drc_coverage.status`. Since [#4185](https://github.com/alplabai/signex/pull/4185), a `baseline=` comparison establishes `new` only against a complete earlier run and `gone` only from a complete current run. A side it cannot establish is `null`. The [CLI reference](CLI.md) gives both shapes.
- The unknown-data rule still has a known gap. Some typed records do not keep an unknown key on save and do not report it, such as the pins and graphics of a project's embedded symbols, and a field inside `fab_outputs` that this build does not know. [Format tokens](FORMAT_VERSIONS.md) protect content written by a newer build. They do not protect a stray key in a file whose token this build reads. Since [#4209](https://github.com/alplabai/signex/issues/4209), a [board room](PCB_ROOMS.md) with an unknown key refuses the board and names the file, the room and the key. Since [#4210](https://github.com/alplabai/signex/issues/4210), an unreadable `fab_outputs`, `router_tool_diameter` or `rules.min_slot` opens with its default. Messages names the file, setting, value and default, and a save writes the value back until the setting changes ([project settings](PROJECT_SETUP.md)).
- The [ledger's stages C through G](architecture/write-ledger.md) remain migration work. An Export Job package that a person runs from the window already writes through `ArtifactSink`, but the ledger's closure criteria for its confinement are still open. The ledger's planned per-key outcomes and shared-session fencing must not be claimed as present guarantees.
- The [production panic check](https://github.com/alplabai/signex/pull/4011) remains a draft. Some existing lint exceptions still lack a reason. The [release profile](../Cargo.toml) does not enable overflow checks.
