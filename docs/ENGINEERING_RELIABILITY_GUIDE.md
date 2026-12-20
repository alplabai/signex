# Applying the Engineering Reliability Doctrine in Signex

The [doctrine](ENGINEERING_RELIABILITY.md) states the principles. This guide applies them to changes in Signex. Use the parts relevant to the change. The [trunk snapshot](#where-trunk-stands) separates known gaps from the behaviour we ask reviewers to check.

Engineering Reliability carries the same long-term architectural importance as Hexagonal Architecture. Our objective is to give engineers results they can rely on and protect their work when something fails. Panic prevention, memory safety, numerical integrity, data preservation, deterministic execution and explicit failure handling all contribute to this objective.

| Responsibility | Question for a change |
|---|---|
| [Hexagonal architecture](architecture/adr-0006-application-core.md) | Which component owns the decision and which dependencies may carry it out? |
| Numerical correctness | Does the computation represent the intended physical quantity within the required accuracy? |
| Engineering reliability | What may someone conclude from the result, including when a dependency fails? |

A product change can ship while unrelated migration work continues. Apply the architecture rules to the path being changed. When a feature needs a missing storage operation, provide the smallest appropriate port contract and adapter support alongside the feature.

## Review an engineering decision

Start with the action someone might take. For example, an engineer might send a board to fabrication because the design rule check (DRC) reported zero violations.

| Evidence | Conclusion the recipient may draw |
|---|---|
| All requested checks ran on the current board and found no violations. | The board passed those checks under the stated rules. Other manufacturing requirements remain outside this claim. |
| All requested checks ran and reported a clearance violation. | A valid analysis can establish that the design fails that requirement. |
| No violations were found, but one required copper pour could not be evaluated. | The assessed subset has no findings. Do not mark the board clean. Identify the pour and the affected checks. |
| The report describes an earlier board revision. | It describes that revision only. Reassess it before approving the current board. |

For the failed pour, follow the result from the geometry engine to the DRC panel, the automation response and any output that uses that copper. Test a board with **both** a successful zone and a failed pour. The successful zone must never conceal the failure. A deliberately shelved pour is a separate case.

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

A caller can request a subset. A sheet excluded by that request does not make the result partial. A missing sheet that makes a requested page number ambiguous can prevent the export. Turning off Validate selects which checks run. It cannot make a missing output complete.

Use the [batch exit contract](BATCH_CLI.md) for the CLI. In particular, an incomplete PDF that was written returns 1. A write failure takes precedence and returns 2. A waiver can change whether a finding blocks the run. It cannot supply missing coverage.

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
- State the rounding rule and error bound. Convert directly to each target resolution. At 0.0004996 mm, rounding to the nearest micrometre gives 0 µm. Rounding first to 500 nm and then to micrometres with ties away from zero gives 1 µm. That difference can change connectivity.
- Preserve operation order and existing engineering decisions in conversion refactors unless a behaviour change is approved. In `f64`, `7 / 0.0254` and `7 * (1 / 0.0254)` differ in the last bit. Check the affected output fixtures.
- Verify the geometric assumptions an algorithm relies on, including ring closure, orientation and non-degeneracy. Report an invalid input before using its result. Never take a physical dimension from a visual aid such as a minimum drawn pad size.

### A decision at a numerical boundary

For the [width example in principle 4](ENGINEERING_RELIABILITY.md#4-uncertainty-limits-what-can-be-claimed), the upper end of the stated range exceeds the limit. A display that rounds both the estimate and the maximum to 10 mm cannot settle the question. Test the decision with the physical values, including a case exactly at the limit, and check that changing display precision leaves it unchanged.

### Reproducibility and validation

Record the relevant design revision, effective rules and assumptions for consequential results. Preserve the method version when it can change the conclusion. Keep exported evidence traceable outside the session. Use deterministic ordering for reports and a defined reduction order for parallel computations. Test serial against parallel results and incremental against full recomputation where applicable.

Use exact comparisons where the domain specifies them. Otherwise justify the tolerance for each quantity in its unit and test either side of a decision boundary. Use property tests for invariants such as a unit round trip within the documented rounding bound. Keep a physical acceptance limit separate from the tolerance used to compare numerical implementations. For a new numerical method, compare against an independently established case, such as an analytical solution or a measurement with known uncertainty. Repeating the same computation tests repeatability alone.

## Protect user work

### Unknown or unreadable data

Follow [Format versions](FORMAT_VERSIONS.md) and the [recorded decisions](DECISIONS.md). No general legacy reader is required. Choose the outcome the format permits.

| Condition | Required behaviour |
|---|---|
| The format supports lossless preservation. | Retain the original data through a save and reopen. Report any resulting limitation on interpretation. |
| A required field or format cannot be read. | Refuse the load. Identify the file, field and offending value, or the unsupported format token. Leave the source intact. |
| The format permits viewing a newer minor version. | Open read-only and refuse writes that would lose data. Explain the limitation. |
| An explicitly permitted optional cosmetic field cannot be interpreted. | Use its display default, name the file, item and value in Messages, and preserve the raw cell unchanged on save. |

An unfamiliar engineering constraint may survive a round trip and still be absent from an analysis. Check both the saved data and the limitations reported with the result.

The documented **Save Project As** exception for a read-only project creates a separate copy. List affected keys and obtain explicit consent before making a lossy conversion. Preserve the original. Never infer permission to discard a field from permission to save.

An unreadable document must never turn into an empty document that a later save can write over the original. A failed inspection cannot establish that a [deletion is safe](architecture/path-ops.md).

### Edits, saves and late results

- A failed model edit leaves the original state and undo history intact. Schematic and board edits use command history. Footprint and symbol editors use snapshots. Exercise failure at the last step of a multi-part edit. Follow [ADR-0003 D3–D5](architecture/adr-0003-deferred-work-and-consistent-history.md) for finished snapshots, instance and generation checks, and lost results. D4's path-only exception applies to Place from library.
- Preserve atomic document replacement under [ADR-0006](architecture/adr-0006-application-core.md) and the [write ledger](architecture/write-ledger.md). Follow the [IO census](architecture/io-census.md) during migration. In particular, an edit to an existing counted IO call must move it behind a port. Keep direct filesystem calls out of the core. Atomic replacement of one file does not guarantee atomic publication of a package.
- Report a lost result and reclaim the worker slot under ADR-0003 D5. An `Overdue` notice leaves the slot open. A `Lost` reply ends the wait for a result. Neither proves that the backend stopped.
- Apply the ledger guarantees as their stages land. B2 keeps a storage key reserved until completion, confirmed cessation, or fencing followed by reconciliation. B5 keeps recovery saves running while disk state is unverified. B6 states the limits of native replacement. [ADR-0008 D11 and D21](architecture/adr-0008-shared-sessions.md) define the additional shared-session obligations. Check the stage before claiming a guarantee has shipped.

### Panic prevention and recovery

Never unwrap external input. Propagate recoverable errors. Production code must not introduce an unjustified `unwrap`, `expect`, `panic!`, `unreachable!` or process exit. Where a panic site expresses a genuine internal invariant, state why it holds at that site. Give each new lint exception a `reason`. Never silence a consequential error to reduce a lint count.

Keep the existing isolation boundaries for the footprint sketch solver, MCAD kernel, bounded notebook work and cell worker audit hook. They turn panics into explicit failures such as `McadError::KernelPanicked`. Do not introduce `catch_unwind` to hide a failed update. The [application check](../scripts/check_app_catch_unwind.sh) tracks this separately. The existing `run_in_window` restores the window swap and resumes unwinding. Retain unwinding support. Test the promised recovery state, including unsaved edits.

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

Prioritise by consequence. Silent engineering errors, data loss, corruption and security boundary violations are P0. A production panic, failed recovery or incorrect transition is P1 unless the consequence elevates it. Diagnostic and defensive gaps are P2. Maintenance and additional tooling are P3. A partial engineering result passed off as complete is P0. A panic that loses user work also takes P0 priority.

## Where trunk stands

This is a source review of [trunk at `0811d535a`](https://github.com/alplabai/signex/tree/0811d535a54f5b1b97478a97a7b6ee0dc693b11e) on 2026-12-20. [#4001](https://github.com/alplabai/signex/issues/4001) tracks implementation work.

- [#4020](https://github.com/alplabai/signex/pull/4020) introduced the batch handling of incomplete ERC, BOM, PDF and Export Job results described above.
- Since [#4021](https://github.com/alplabai/signex/pull/4021), [fabrication](../crates/signex-output/src/fab/mod.rs) refuses failed pours on copper layers it would write. [DRC](../crates/signex-drc/src/lib.rs) includes failed fills in `is_clean`. The [board PDF](../crates/signex-output/src/pdf/board/draw.rs) and [3D scene](../crates/signex-renderer/src/pcb/zone_fill.rs) can draw a pour outline without its fill or an explanation. A [solid zone](../crates/signex-output/src/fab/extras.rs) whose outline cannot be converted can still contribute no region without appearing in the failed-pour list.
- `DrcReport::rules` records the rules used. `is_clean` checks findings and several coverage gaps, but omits rule-level notes that [Validate treats as incomplete](../crates/signex-drc/src/findings.rs). The [agent's board status](../crates/signex-app/src/app/command/queries/board_status.rs) reports violations, waivers and freshness without an unchecked-item count.
- The [ledger's stages C through G](architecture/write-ledger.md) remain migration work. Its planned per-key outcomes and shared-session fencing must not be claimed as present guarantees.
- The [production panic check](https://github.com/alplabai/signex/pull/4011) remains a draft. Some existing lint exceptions still lack a reason. The [release profile](../Cargo.toml) does not enable overflow checks.
