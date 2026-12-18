> An engineer must be able to trust both the results Signex produces and its ability to recognize when those results cannot be trusted.

# Signex Engineering Reliability Doctrine

Status: Accepted (Hakan, 2026-12-18; proposed 2026-12-17); refs #4001

Engineering correctness is a fundamental property of Signex.

Engineering Reliability carries the same long-term architectural importance as Hexagonal Architecture.

Signex is an engineering application whose results may influence physical manufacturing, electrical design and real-world engineering decisions. Users must be able to understand which results they can trust, under which assumptions, and within which limits.

A detected failure is preferable to an undetected incorrect result.

Signex must never silently present an incorrect, incomplete, stale or unverified engineering result as valid and complete.

Panic prevention, memory safety, numerical integrity, data preservation, deterministic execution and explicit failure handling all contribute to this objective.

The ultimate measure of reliability is whether engineers can trust the results produced by Signex and recover safely when an operation fails.

## The three pillars

Signex rests on three long-term engineering principles. **Hexagonal Architecture** ([ADR-0006](architecture/adr-0006-application-core.md)) decides what the code depends on and where its boundaries are. **Engineering Reliability**, this document, decides how the code behaves when something goes wrong and what a result is allowed to claim. **Numerical Correctness** decides whether the mathematics is right. Numerical Correctness starts inside this doctrine (see "Numerical integrity") and is expected to become its own discipline, with its own record, when SPICE, FEM, electromagnetic and thermal simulation arrive. The three do not overrule each other: a change has to satisfy all of them.

This document states principles and the rules that follow from them. The mechanisms it names (the write ledger, the deferred-work rules, integer board geometry) are decided in their own records; this document points to them and does not redesign them.

Normative words: **MUST** and **MUST NOT** are rules a reviewer holds every change to. **SHOULD** is the expected default; a deviation states its reason at the site or in the PR.

## 1. Engineering correctness

Silently producing a wrong engineering result is among the highest-priority failure classes in Signex. It ranks with data loss (see "Reliability priorities"), because the user acts on it without knowing it is wrong: a board goes to fabrication, a part is ordered, a net is trusted.

Scope: design rule check (DRC), electrical rule check (ERC), connectivity and netlist, ratsnest, copper pour, bill of materials (BOM), manufacturing output (Gerber, drill, pick-and-place, IPC-2581, ODB++), and every future simulation engine.

- An engine MUST report every input it does not support or cannot evaluate, by name, as part of its result. Dropping such an input from the computation without a trace is a defect even when the rest of the result is right.
- An engine MUST NOT present an incomplete analysis as successful and complete. A run that skipped items, rules, sheets or layers says so in the same place it says "passed".
- A refusal is an acceptable result. Refusing to produce an output (no outline, an unreadable sheet) is better than producing one that is quietly wrong.
- Every consumer of a result (the GUI, the batch CLI, an agent, an export job) MUST carry the completeness of the result through to its own output: a summary line, an exit status, a JSON field. A note on a side channel that the consumer's success signal ignores is not enough.
- Disabling validation MUST NOT suppress the reporting of incomplete results. Every consumer MUST preserve the completeness status of the results it consumes. A switch that turns engineering checks off (an export job's Validate step, a DRC or ERC rule set left off) decides which checks run, never whether an incomplete result is reported as one: the batch `signex-batch outjob` exiting 0 on a partial PDF, BOM or PNG with Validate off (#4014) is the case that made this rule explicit.

Rationale: an engineer can work around a known gap. An unknown gap is indistinguishable from a correct result until hardware fails.

## 2. Explicit result validity

Every engineering result has a validity state. The model is conceptual:

| State | Meaning |
|---|---|
| Valid | completed successfully for the declared scope and assumptions |
| Partial | some inputs or checks could not be evaluated |
| Invalid | a required invariant or input constraint was violated |
| Stale | the underlying design changed since computation |
| Indeterminate | completion or correctness cannot be established |

Engines are **not** forced onto one shared Rust enum. Each engine expresses these states in its own domain types, in the vocabulary of its domain: a list of skipped items, a coverage record, a revision stamp, a convergence flag. What is required is that every state an engine can reach is representable in its result and reaches the user, not that the representation is shared. A shared type is considered only when a third engine adopts the same shape (the trigger ADR-0003 D1 sets for owed work).

- A result type MUST be able to say which of these states it is in. A type that can only hold findings cannot say Partial.
- Validity MUST be decided by the engine that knows it, not reconstructed by a consumer from side effects.
- Stale is decided against an identity of the design state, not a guess from content (ADR-0003 D4: compare the instance and generation).

### "No violations" is not "every check completed"

"DRC found no violations" and "DRC completed every required check" are different statements. The first is about findings; the second is about coverage. A clean result is Valid only when coverage is complete. A run that found nothing and skipped something is Partial, and it MUST NOT be shown, logged or returned as clean.

The DRC already draws this line in its own types: `DrcReport` lists the items, keepouts and drawings it could not check and whether the board-edge check ran, and its `is_clean` is false while any of them is non-empty. Validate classifies such a note as incomplete (`NoteLevel::Incomplete`), an error rather than a warning. That is the shape this doctrine asks of every engine. DRC is the closest engine to this section today, not a complete one: see "Where trunk stands".

## 3. Numerical integrity

Numbers in Signex stand for physical quantities. A numeric error is an engineering error.

### Representation and the conversion boundary

Board geometry follows [ADR-0005](architecture/adr-0005-integer-nm-board-geometry.md): the model holds `f64` mm, `pcb-geom` computes in integer nanometres (`i64`, with `i128` products), and the conversion happens once, at its boundary, with the rounding a save applies (`mm_as_stored_nm`). This doctrine adopts ADR-0005 as written and extends ADR-0005 decision 4 to every unit-conversion boundary:

- A conversion boundary MUST refuse, not clamp: NaN, an infinity or a value out of range is an error naming the field, and the item that failed is listed (as `BoardIndex::rejected` lists it for board geometry), never dropped.
- Code that converts between units MUST use the existing conversion for that seam, or be pinned to it by a shared fixture test; a second conversion with neither is a defect (ADR-0003 D6).
- Parsing a number from text or TOML goes through the one authority, `signex_types::numeric` (ADR-0003 D6).

### Arithmetic and overflow

- New or changed arithmetic on design, file or user values MUST have a stated bound or a checked operation; a bound stated once at the boundary (ADR-0005 `MAX_ABS_NM`) covers what follows it. Existing sites are measured under #4001. `checked_*` reports an invalid result; `saturating_*` and `wrapping_*` are allowed only where that behaviour is the specification, and say so.
- Overflow policy MUST NOT depend on the build profile. Release builds have `overflow-checks` off today, so an overflow wraps silently in shipped builds; #4001 moves this to an explicit policy (see "Relationship to #4001").
- An engineering calculation that overflows returns a controlled error (for example a geometry error naming the quantity), not a panic and not a wrapped value.
- A new or changed lossy `as` cast (float to integer, wide to narrow integer) on design, file or user values MUST be justified by a stated bound or replaced by a checked conversion (`TryFrom`, a finite and range check first): a float-to-integer `as` truncates, saturates and turns NaN into zero, each of which can be a silently wrong length. Existing casts are measured under #4001.

### Non-finite and unrepresentable values

NaN, infinities and values beyond the representable range are rejected where they enter: at file read, at user input, at the conversion boundary. They MUST NOT be replaced with zero or a default without being reported, since a default coordinate is a real place on the board.

### Units, rounding and precision

- A length carries its unit. Until the single length type of #1058 lands, the unit is carried by name (`*_mm`, `*_nm`); new code MUST NOT add a length whose unit is unstated.
- Every rounding step states its rule and its worst-case error, as ADR-0005 does for the three `f64` steps inside `pcb-geom` (under 1 nm, below what the file stores).
- "The same point" uses the existing shared key (`signex_net::pt_key` for schematic connectivity, integer nm for the board), never a hand-rolled epsilon.

### Engineering constants and physical quantities

- Physical conversion factors MUST have a single authoritative definition, a meaningful name and a documented source or derivation. For display and entry lengths the authority is `signex_types::measure` (`mm_per`); the file's nanometres are `signex_types::format::mm_as_stored_nm` ([ADR-0005](architecture/adr-0005-integer-nm-board-geometry.md) decision 3). A second home for either responsibility is a defect (ADR-0003 D6). A unit whose house meaning differs from its common meaning (the schematic text point, 0.127 mm, is not the 1/72 in typographic point) carries a qualifier in its name.
- Every conversion boundary MUST preserve its intended unit, precision, rounding semantics and representable range. Two conversions to different resolutions are different seams: the file's 1 nm (`mm_as_stored_nm`) and the schematic connectivity key's 1 µm are each computed from the value directly, never one through the other, since rounding twice moves a half-step value to the other side (0.0004996 mm rounds to 0 µm directly, but it rounds to 500 nm first, and rounding 500 nm to the µm gives 1).
- Engineering thresholds MUST state their physical meaning, unit, justification and ownership. Configurable thresholds MUST distinguish the documented default from the effective user or project value. Numeric tolerances follow "Tolerances" below.
- New or changed float-to-integer conversions that produce engineering quantities, storage values or identity keys MUST validate finiteness and range before conversion. This tightens the lossy-cast rule under "Arithmetic and overflow": for these three, a bound stated elsewhere is not enough, because the conversion is where a wrong value becomes a different identity. An invalid value is an error, never a key of zero or another sentinel. Existing sites (among them `Point::um_key`) are tracked under #4001.
- A conversion refactor MUST preserve the rounding semantics of existing engineering decisions unless a separately approved behaviour change explicitly replaces them. Algebraic equivalence is not enough: `x / k` and `x * (1 / k)` can differ in the last bit (x = 7, k = 0.0254: 275.5905511811024 against 275.59055118110234), and that bit can reach an output file, so a consolidation keeps each expression's operation order and is pinned by the output's golden tests.
- Display precision, storage precision and computational precision are separate concerns. Display rounding MUST NOT silently become the basis of an engineering calculation.

### Geometric invariants

Geometry an engine produces or consumes has invariants: closed rings, a known orientation, no degenerate segments, holes inside their outline, transforms that preserve these. An engine SHOULD check the invariants its algorithm relies on at its input, and MUST report a violation as Invalid rather than compute on through it.

### Tolerances

Every numeric tolerance MUST carry its unit and its engineering justification, in the code comment or in the doc it points to: why this value, and what a larger or smaller one would break. A tolerance chosen to make a test pass is not a justification.

### Testing numeric code

Numeric and geometric code SHOULD be tested beyond examples: property-based tests for invariants (a round trip, a transform that preserves area, a union that contains its parts), and differential tests against an independent reference or a previous version (an incremental result against a full recomputation, as the incremental netlist and the pour refill already are). Boundary cases (zero, the representable limit, degenerate shapes) are tested explicitly.

### Future simulation

SPICE, FEM, electromagnetic and thermal engines bring their own validity conditions. When they arrive:

- A result MUST record whether the solver converged, the residual or error estimate it reached, and the criteria it was held to.
- An iteration cap reached, a singular matrix or a residual above its criterion is not Valid: it is Indeterminate or Invalid, and is shown as such.
- A result MUST state the validity limits of its model (frequency range, mesh resolution, linearity assumptions) where they bound what the result may be used for.

## 4. Failure atomicity and data integrity

A failure must leave the user's work as it was, or tell the user exactly what changed.

- **A failed model change preserves the original state.** A change is computed and validated before it is published. Schematic and board edits go through the engine's command and patch path (`signex_engine::Command`, the board engine's inverse commands); the footprint and symbol editors go through their snapshot histories (ADR-0003 D3). That is what makes undo exact; a failure part way through an edit MUST NOT leave half of it applied.
- **Partial results of multi-step external operations are explicit.** The target for path operations (rename, delete, a Save As that moves files) is decided in the [write ledger](architecture/write-ledger.md) (B5, outcomes and reconciliation; B6, the guarantee levels stated honestly): the operation reports, per key, what was applied, undone or left unknown; a key whose state is unknown is `Unverified`, and no write to it starts until a verification read settles it. This is not implemented yet and lands with the write ledger's stages C to G; until then path operations report as the write ledger's E3 ("Kept") describes. A batch export that stops part way lists the files it wrote and says the folder is partly written.
- **A stale completion must not overwrite newer user changes.** A late result applies only to the same document instance and generation it was issued for (apart from the one path-only exception ADR-0003 D4 accepts) ([ADR-0003](architecture/adr-0003-deferred-work-and-consistent-history.md) D4; ADR-0006, "Effect ordering and completion"). For shared sessions, [ADR-0008](architecture/adr-0008-shared-sessions.md) decides that a lease fence refuses an old holder's writes (D11, to land with its slices) and that an outside change is never written over silently (D21).
- **A lost result is a failure.** A worker that panics or a task that is dropped produces a failure that reaches the Messages panel and frees its worker slot (ADR-0003 D5; the effect contract's `Lost` reply, ADR-0006 "The effect contract (N10)"; a leaked reply becomes an `Overdue` notice, ADR-0006 N10).
- **A worker slot is not a storage reservation.** Freeing the slot says that no result will arrive; it does not say that a write stopped, and `Lost` alone does not guarantee that it has. The write ledger decides this (B2, "A lost reply is not a stopped backend", decided 2026-12-14): the key "stays excluded from new writes until the write completes, the adapter confirms the backend stopped, or a fence takes effect and reconciliation follows". Its acceptance scenario reads: "The key stays excluded until completion, confirmed cessation, or fence plus reconciliation; a late write cannot land over a later save" (section G). Like the rest of the ledger, this lands with stages C to G. On trunk, a save's token is released when its write code ends, never because a reply is lost (write ledger B2, on `DocumentSaveJob`'s in-flight guard).
- **A failed read MUST NOT become an empty document silently.** A file that exists and cannot be read is an error that names it. It is never replaced by `Default`, an empty sheet or an empty board that a later save would write back over the original. The same holds for a read that decides safety: a failed read never makes a delete look safe ([path-ops.md](architecture/path-ops.md)).
- **User data stays recoverable.** Document writes go through `signex_types::atomic_io::atomic_write`; IO moves onto the IO path of ADR-0006 ("One IO path"; the sites still outside it are counted by the [IO census](architecture/io-census.md) and only fall); once the write ledger lands (stages C to G), recovery autosave keeps running while a document's disk state is unverified (write ledger B5). Data this build does not understand is kept and written back, not dropped.

## 5. Panic prevention and recovery

Rust guarantees memory safety. It does not guarantee that code never panics, and a panic in an editor is lost work or a half-applied change.

- Production panic sources will be measured mechanically: a per-site panic ratchet over `unwrap`, `expect`, `panic!`, `unreachable!` and process exit in production code is being introduced by [#4001](https://github.com/alplabai/signex/issues/4001) (PR [#4011](https://github.com/alplabai/signex/pull/4011)); once it lands, a new site fails CI.
- Production code MUST NOT add an unjustified `unwrap`, `expect` or `panic!`. External input (files, TOML, network, user text) is never unwrapped (see CONTRIBUTING.md, "Architecture rules"). Where a panic is a true invariant, the site states the invariant.
- A new lint exception (`#[allow]`, `#[expect]`) MUST carry `reason = "…"`. An exception without one is not accepted.
- Errors MUST NOT be swallowed to lower a panic count. Replacing `unwrap()` with `unwrap_or_default()`, `.ok()` or `let _ =` turns a visible failure into a silently wrong value, which ranks higher in "Reliability priorities" than the panic did.
- Recovery guarantees are tested: a test shows that the failure path leaves the state the guarantee promises (the document unchanged, the slot freed, the error reported).
- The existing worker and solver `catch_unwind` boundaries are kept. Each turns a panic into a reported failure (ADR-0003 D5): the footprint sketch solve (`signex-app` `library/editor/footprint/sketch_solve_task.rs`, a `SolveFailed` answer), the MCAD kernel calls (`signex-mcad` `error.rs`, `McadError::KernelPanicked`), bounded notebook work (`signex-notebook` `bounded.rs`, `Bounded::Panicked`) and the cell worker's audit hook (`signex-cell-worker` `hook.rs`, a `PermissionError` refusal).
- Inside the application, `catch_unwind` is not a fix for a panic. The one call the app ratchet counts, `run_in_window` (`signex-app` `app/dispatch/ui.rs`), restores the window swap and then re-raises the panic with `resume_unwind`; it does not swallow it. The count of such calls in the app may only fall (`scripts/check_app_catch_unwind.sh`).
- Signex does not switch to `panic = "abort"`.

## 6. Determinism and reproducibility

- The same inputs, settings and algorithm version MUST give the same result. A DRC report or a ratsnest that changes between two runs on the same board is a bug.
- **Collection order.** Output order MUST NOT depend on hash-map iteration order, thread scheduling or allocation addresses. Results are sorted by a stated key, or collected in an ordered container, before they are shown, written or compared.
- **Parallelism.** Parallel work is combined in a fixed order. A parallel result and a serial one MUST agree, and a test SHOULD pin that.
- **Floating point.** Summation order, fused operations and platform math libraries can change the last bits of an `f64` result. Where a decision depends on a comparison (equality, orientation, a clearance), it is made in exact arithmetic, as board geometry compares in integer nm, after at most the rounding ADR-0005 decision 5 bounds.
- **Engineering equivalence.** Where bit equality is not required, equivalence is defined with an explicit tolerance per quantity, with its unit and justification (see "Tolerances"). Two results "match" only under that definition, and the definition is written next to the test that uses it.
- **Provenance.** A critical result can, when needed, be tied to the design revision it was computed from and the settings it used. The DRC report already carries the rules it checked against (`DrcReport::rules`). A result that leaves the session (an exported report, a fabrication package) SHOULD name the design revision and the settings, so a later reader can tell which design it describes.

## 7. Verification and enforcement

Not every principle becomes a lint. Each principle is enforced by the mechanism that fits it, and several need more than one.

| Principle | Fitting mechanisms |
|---|---|
| Engineering correctness (report what was not evaluated) | Rust type system (a result type that can hold skipped items), unit and integration tests with an unevaluable input, code review |
| Explicit result validity | Rust type system, integration tests through every consumer (GUI, batch CLI, agent), code review |
| Numerical integrity | Rust type system (newtypes, `TryFrom`), compiler and Clippy (overflow and cast lints, measured), property-based testing, differential testing, code review of tolerances |
| Failure atomicity and data integrity | architecture guards (core guard, IO census), Dylint (type-resolved IO facts; `check_then_use_fs`, planned), failure injection (a write that fails part way, a lost reply), regression tests, code review |
| Panic prevention and recovery | compiler and Clippy (the panic-site ratchet of #4001), `catch_unwind` ratchet, failure injection, mutation testing of recovery paths |
| Determinism and reproducibility | integration tests that run twice and compare, differential testing (serial against parallel, incremental against full), fuzzing of readers, code review |
| Code review principles | code review, with mutation testing to show a protection is real |

Rules for the table:

- A rule that can be checked mechanically without false alarms SHOULD become a guard, so it does not depend on a reviewer remembering it.
- A rule that needs judgement (is this tolerance justified, is this result Partial) stays with review, and review applies the checklist below.
- A test that protects a guarantee MUST fail when the protection is removed. Protections can overlap: a fault may be caught by two independent guards, so a mutant that survives because the other guard also catches it is not by itself a weak test. The requirement is precise: each protection's test must go red when its own check is removed, with the overlapping guard disabled for that run or the overlap named next to the test.

## 8. Reliability priorities

| Priority | Risk |
|---|---|
| P0 | silent engineering errors, data corruption, data loss, security boundary violations |
| P1 | production panics, failed recovery, incorrect state transitions, unreported incomplete results |
| P2 | defensive programming gaps, insufficient diagnostics, unverified assumptions |
| P3 | maintainability, additional lint coverage, tooling |

**Rule:** an incomplete result shown as valid is P0 if it affects engineering decisions. A DRC, ERC, BOM or fabrication output that reads as complete while it is not is a silent engineering error, not a diagnostics gap.

A visible failure ranks below a silent one of the same cause: a panic that loses no data is P1; the same defect "fixed" by returning a default value that is wrong without a trace is P0.

## 9. Concrete failure scenarios

Each scenario is a *possible* failure mode, used to show what the doctrine requires. None is a statement about current Signex behaviour.

| Possible failure | Doctrine response |
|---|---|
| DRC shows clean while geometry it could not evaluate exists. | The run is Partial. The report lists what it could not evaluate and why; the summary, the panel and every gate (Validate, batch exit status) treat Partial as not clean. |
| Connectivity evaluates a net incompletely (a sheet missing, a reference unresolved). | The netlist result names what was not stitched. Every consumer that reads the netlist (ERC, PCB net assignment, export) carries that forward; a netlist export does not present the partial net as the whole net. |
| Copper pour produces invalid geometry. | The pour's invariants are checked; an invalid fill is Invalid, reported against the pour, and never handed to DRC, the ratsnest or fabrication output as if it were copper. Output that omits the pour says so. |
| A stale background-job result is applied to the current board. | The result carries the revision it was computed for and is applied only if that revision is current (ADR-0003 D4). A result for an older revision is dropped or shown as Stale, never installed as current. |
| BOM silently skips unreadable components. | Each component that could not be read is listed in the BOM result. The BOM is Partial, and an export of it states that in its output and its success signal. |
| Gerber export produces a missing layer. | Every requested layer either produces its file or is reported as not produced, with the reason. A fabrication package with a missing layer is not reported as complete. |
| A simulation that did not converge is shown as valid. | Convergence, the residual reached and the criteria are part of the result. A non-converged run is Indeterminate and is never shown with the presentation of a Valid one. |

## 10. Code review principles

A reviewer checks, for every change that produces or applies an engineering result or touches user data:

- [ ] **Validity and coverage are stated.** The result can say Partial, Invalid, Stale or Indeterminate where those can happen, and every consumer shows it.
- [ ] **Failure leaves the original state.** A failed operation leaves the document and the disk as they were, or reports per item what changed.
- [ ] **Stale results are rejected.** A late result checks instance and generation (or revision) before it applies (apart from the one path-only exception ADR-0003 D4 accepts).
- [ ] **No silent default on a failed read.** No `unwrap_or_default`, `.ok()` or `let _ =` on a read or a result whose failure changes what the user sees or saves.
- [ ] **Units and tolerances are justified.** Every new length has a unit; every tolerance has a unit and a reason.
- [ ] **Determinism is considered.** No output order from hash iteration or scheduling; float comparisons that decide a result are exact or have a stated tolerance.
- [ ] **A regression test fails when the protection is removed.** Shown by removing the guard and seeing the test go red; where another independent guard overlaps, it is disabled for that run or the overlap is named.

## 11. Relationship to #4001

[#4001](https://github.com/alplabai/signex/issues/4001) is the first implementation programme of this doctrine; the doctrine is not a by-product of it and outlives it. The implementation programme and its order live in #4001.

## Where trunk stands

The doctrine describes the target. These known gaps are stated plainly so that no reader takes the target for the present. Every finding below is as of trunk `f01605026` (2026-12-17), where the evidence was read; each names the issue or change that takes it up, where one exists.

- **Fabrication output and failed pours.** Fabrication output leaves out the copper of a pour whose fill failed and, when another copper zone exists, adds no note ([#4012](https://github.com/alplabai/signex/issues/4012)).
- **DRC is the closest engine to section 2, not a complete one.** `DrcReport::is_clean` does not count the rule-level notes Validate treats as incomplete (for example unrecognised severity entries, written rule notes other than the cautions, rule text or rules not applied, a clearance taken from the default), and it does not list pours whose fill failed ([#4013](https://github.com/alplabai/signex/issues/4013)).
- **Panic sites are not measured yet.** The per-site panic ratchet is being introduced by #4001 ([#4011](https://github.com/alplabai/signex/pull/4011), open).
- **Batch exit codes and partial runs.** `signex-batch bom` and `signex-batch erc` exit 0 on a run they report on standard error as partial (for example a BOM whose child-sheet parts are missing or whose computed cells were written empty, or an ERC run that went on without an `erc.dsl` it could not read or compile), and so do `signex-batch pdf` and an `outjob` run with Validate off whose PDF, BOM or PNG output is partial. This is the documented contract ([BATCH_CLI.md](BATCH_CLI.md), "Exit codes", the `erc` rule sources and the `bom` section) and tests pin it for `bom` and `erc`. Bringing it under section 1 changes a CLI contract that CI scripts test; the maintainer approved that change, and it is tracked in [#4014](https://github.com/alplabai/signex/issues/4014).
- **Lint exceptions without a reason.** Production `#[allow]` and `#[expect]` attributes without `reason = "…"` remain ([#4001](https://github.com/alplabai/signex/issues/4001)).
- **The write ledger is not implemented.** Its stages C to G are decided in [write-ledger.md](architecture/write-ledger.md), not built (see section 4). No separate issue is named here; the record's stage list is the plan.
- **Release overflow checks are off.** Release builds wrap on integer overflow ([#4001](https://github.com/alplabai/signex/issues/4001)).
