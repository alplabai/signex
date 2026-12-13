# The write ledger and path operations (ADR-0006 port design decision 1)

- **Status:** decided 2026-12-14 (Hakan). This is the record ADR-0006 points to for port design decision 1 ("Open decisions"): the design as a whole for the write ledger and the removal of `SaveBarrier`, behind the walkthrough condition ("Effect ordering and completion"). Section C's answers were decided 2026-12-13 and 2026-12-14. Nothing here is implemented yet; the stages in section F land it, each with its tests, and each behaviour change with its `docs/DECISIONS.md` row and a red test first.
- **Built from:** the four path-operation walkthroughs (section E), a literature review, the Stage A characterization tests (#3912), and independent reviews against trunk.
- **Related:** [ADR-0006](adr-0006-application-core.md), [ADR-0008](adr-0008-shared-sessions.md), [path-ops.md](path-ops.md) (today's registry, the document epoch, #859), [external-change.md](external-change.md).

The record keeps three things apart: what ADR-0006 and ADR-0008 already decide (section A), what this record decides (section B), and the questions it answered (section C). Section D lists every place that touches ADR-0008; section E walks the four path operations; F stages the work; G lists the acceptance scenarios.

**How to read it.** The decision is the invariants, the responsibility boundaries, the guarantee levels, the failure semantics, the admission and reservation rules, and the acceptance and exit conditions. **Every Rust snippet is illustrative**: it shows the semantics, and the concrete types are left to the slices (ADR-0006: the contract grows with the slices). ADR-0006 is cited by section; `l.N` refers to a line of ADR-0008 at the time of writing; code is cited by symbol and file, and a file name is where the symbol lived on trunk `ff72d01fe`.

---

## A. Already decided (not reopened here)

| Rule | Where |
|---|---|
| Owed and in-flight work, writes included, is core state; an older write never lands after a newer one (#997). | ADR-0006 "Effect ordering and completion" |
| **P1.** At most one write in flight per key; a later request queues as its follower. | ADR-0006 "Effect ordering and completion" |
| Order key: canonical caseless form of the whole `StoreKey`; same-file answer `Same \| Different \| Unknown`; `Unknown` never allows a write over another spelling's record. "How the ledger asks is decision 1." | ADR-0006 "Effect ordering and completion" (decision 9) |
| `perform` is the single dispatcher; one effect, one port call; completion-style ports; `Lost`, `Overdue`, at most one `complete`; a lost write keeps its unconfirmed hash. | ADR-0006 N10 |
| External changes: hash poll plus If-Match; the stamp is an opaque store token; the adapter makes the swap atomic with the store's own version token where it has one. | ADR-0006 "Native IO", external changes |
| A document is named by an opaque key the adapter supplies; the core never resolves it against a file system. | ADR-0006 "So any shell can host the core" |
| The port table: `DocumentStore`, `RecoveryStore`, `JournalSink`, `PersonalStore`, `ArtifactSink`, … as separate ports. | ADR-0006 "Crates of the IO path", port table (decision 4) |
| A boundary command first settles its owed work; writes wait as `SaveBarrier` does today. | ADR-0006 "Effect ordering and completion" |
| A path operation becomes either one declared composite effect with its undo-on-failure steps inside the adapter call, or a chain of core steps. | ADR-0006 "Effect ordering and completion" (the walkthrough condition) |
| The contract grows with the slices; each variant is derived from the trunk type it replaces. | ADR-0006 "Slices" |
| Adapters enforce the confine on disk, links resolved; refused reference and `PermissionNeeded` are distinct from `NotFound`. | ADR-0006 N12 |
| `Confine { read, write }`. | ADR-0008 D5 |
| Revocation takes effect at the next admission point; an effect already returned to the runner runs under the policy in force when it was returned; a chained effect is admitted again. | ADR-0008 l.301-305 (D9) |
| Lease fences checked by the store; set-aside writes create-only; the hosted configurator refuses a `DocumentStore` adapter without atomic content compare-and-swap. | ADR-0008 D11, SS-7 |
| A change from another instance reaches a live core only as an external change, never silently. | ADR-0008 D21 |

---

## B. Decisions

### B1. Write key and store identity

**Problem.** `order_key` merges spellings of one name in one store. It does not say which store the name lives in, and it cannot see two different names reaching one file (a link, a hard link, a mount alias).

**Decision.**

```rust
struct WriteKey { store: StoreIdentity, order: OrderKey }
```

- `StoreIdentity` names the **physical store**, not the port. The configurator supplies it with each installed port. Ports that share a physical store report the same identity, so a `DocumentStore` write and an `ArtifactSink` write to the same file meet in one queue. On the desktop all native ports of one configurator report **one identity**, whatever root or drive spelling a key uses; on a hosted shell, the tenant store's. Over-serialising is safe; splitting one store into two identities can break P1, so a split needs evidence.
- The core holds **one ledger for all ports**, keyed by `WriteKey`. P1 applies per `WriteKey`.
- **Ordering and file identity are two questions.** An equal order key says two writes must not run together; it does not say they reach one file. On a case-sensitive disk `A.snxsch` and `a.snxsch` share a caseless order key and are two files. So an equal order key is never read as `Same`.
- **How the ledger asks the same-file question (the part decision 9 left open).** A read or stat result carries an opaque, versioned `FileIdentity` observation from the adapter (native: volume + file id; a store with canonical keys: the key itself; none when the store cannot say). The core compares observations as data and never resolves a key:
  - both observations known and equal → `Same`;
  - both known and different → `Different`;
  - the key is `Absent` → `Different` from every existing file (nothing exists there to alias);
  - otherwise → `Unknown`.
- **An observation goes stale.** One atomic replace of one name of a hard-link pair ends the link, so an identity seen before a write or move is refreshed after it, never carried over.
- **Who waits for whom.** Before a write starts, the ledger checks the in-flight and queued writes in the same store whose order key is equal, plus the alias candidates the adapter cannot rule out with evidence (same identity, or identity unknown on an existing file). Writes in different stores never wait for each other. An equal order key serialises; it never lets one file's hash count as the other file's baseline. A new file (`Absent`) waits for nothing it cannot alias. Where a store gives no identity at all, the cost is conservative serialisation of existing files in that store, and the slice states it (C2).
- **Today's asymmetry is kept** (`document_save.rs`): when deciding to *skip* an older write as superseded, `Unknown` counts as a match, because skipping cannot overwrite anything; when accepting a disk change as *this process's own* write, only `Same` counts.
- **The ledger keeps its history.** The newest write per key (today's `newest_written`) outlives the queue: when the queue drains, the supersede and own-write records stay. A list of only in-flight and waiting work does not carry them.
- On the desktop this keeps today's supersede check (`same_file` in `DocumentSaveJob::run`), moved from adapter IO into core data.
- **`StoreKey.root` is not the store identity.** A root is whatever the platform addresses it by (`signex-io/src/store_key.rs`): on Windows a drive letter, a `subst` drive and a UNC or mapped path are three roots for one store. Using the root would let two writes to one file run at once. The desktop therefore uses the one identity above.
- **Identity is known before the wait.** A path operation's scope keys get an identity query (stat) before step 3 of B3, so the alias wait covers only real alias candidates and an unrelated board's save does not wait (G row 1). During a reservation, a younger write to an existing file outside the scope first gets the same identity query; it is refused like a reserved key only if its identity is **still** unknown afterwards (a store that gives no identity, C2). **Behaviour change** (E3): on such a store a write the core cannot rule out as an alias is refused during a path operation, where today only writes by path are refused.
- **Records follow confirmed outcomes.** A key that ends `Applied(Absent)` (deleted, or a move's source) drops its baseline, real path and own-write records. A confirmed move transfers them to the destination key, or drops them, and the destination takes a fresh identity observation. (Today `rekey_disk_records` leaves the own-write record behind, E4 6 and 10 c.)
- **Every core writer joins the ledger.** Writer classes that must carry a `WriteKey` before Stage G: `DocumentStore` saves; library adapter writes (row files, datasheets, the manifest; today registered through `begin_work` and counted by `SaveBarrier`); History restore; `ArtifactSink` exports. After Stage G (C4): recovery writes (`RecoveryStore`) and the core settings and grants (`PersonalStore`). Shell-own writes (the UI values of preferences, layout, keymap) stay in the shell and never join the core's ledger (ADR-0006 "One IO path", H7). Until a class joins, it keeps today's barrier or a named refusal with a pinning test (B8). Writers that do not use the barrier today (branch-switch checkout through git2, closed-sheet writes of Annotate and re-prefix with their stamp checks, AddSheet and New Project `write_new`) lose nothing at Stage G and join with their own slices; the list is re-taken at Stage G on its trunk.
- **Ordering is not permission to overwrite.** Queueing an export behind a document save does not make an export over an open design document safe. A write whose purpose differs from the key's current owner (an `ArtifactSink` target that is an open document's key) is refused, or needs explicit consent; it is not merely ordered.
- **The ledger is per core, not per machine.** Another desktop instance and a terminal `git checkout` do not join it. Protection against them stays the external-change check (ADR-0006 "Native IO", ADR-0008 D21).

### B2. Multi-key reservation

A path operation reserves its whole scope before it reads or writes.

```rust
struct OperationScope { entries: Set<ScopeEntry>, moves: Vec<MoveIntent> }
enum ScopeEntry { Key(WriteKey), Subtree(WriteKey) }   // a folder: every key at or under it
```

**A scope entry may be a subtree.** A write at or under a `Subtree` entry, under the operation's case fold, counts as a write on a reserved key; two reservations overlap when either one's entry contains the other's. This keeps today's guard (`PendingPathOps::blocking_start` matches at-or-under in both directions, `blocking_write` a write at or under a registered path, for paths and dependents; `refuse_project_wide_while_path_op` uses the project folder as a prefix). **A library rename or delete reserves today's delete guard plus what it misses:** the target manifest and every known-folder subtree of the library (today's `library_folder_roots`, where the row files, symbols, models and datasheets live; the list is a library-format rule the core owns, not something the adapter reports), its sidecars (not guarded today), for a rename both manifest names, plus the project file. That catches a row file created during the operation (E4 9) without reserving the folder that holds the manifest, which may be the project folder itself: reserving that would refuse every save in the project.

**`ProjectRead` is not a reservation.** The read-only project scan (#1753) stays in its own registry, where saves pass and the read drops itself when the document epoch moves (#1401, `path-ops.md`). Rule 3 checks both: a reservation that overlaps a running `ProjectRead` is refused as busy, as today.

**This is a named exception to P1.** P1 queues a later write as a follower; a write on a reserved key or subtree is refused instead, for the reservation's lifetime.

Rules:

1. **All or nothing, in one `update`.** The core takes the whole scope in a single `update` call, or none of it.
2. **Older work goes first; newer work is refused, never queued behind the reservation.** Writes already in flight, and followers queued *before* the reservation, keep their place and complete; the reservation becomes active once they have settled. A write requested *after* the reservation, on a reserved key, is refused with the reason (today's `PendingPathOps::refuse_while_path_op`).
   - **Why it cannot deadlock.** Every request gets a sequence number when the core admits it. A wait edge always points to a smaller sequence number: the reservation waits for older writes, never the reverse, and a younger request is refused instead of waiting. A graph whose edges all go down a strict order has no cycle. A follower queued before the reservation is not affected by it. (This is not wait-die: in wait-die an older requester waits for a younger holder. No textbook name is claimed.)
   - The single-threaded `update` makes rule 1 atomic. It does **not** by itself rule out logical waits; the ordering above does.
   - **The boundary is fixed when the reservation is taken.** A request after the boundary is never merged into an earlier follower to jump the queue. Today `queue_follow_up` (`document_save.rs`) merges follow-ups by spelling and editor generation; from SS-1 on, a merge of two subjects' requests never carries the first request's authority over to the second, and each request keeps its own reply recipient and re-admission result. Writing identical bytes once is a separate optimisation.
3. **No second reservation overlaps.** A reservation that overlaps an active or pending one is refused (busy). Reservations never wait for each other.
4. **No growth while held.** If the operation finds it needs a key outside its scope (a parent discovered during planning), it releases and starts again with the larger scope.
5. **Lifecycle.**
   - The core owns the reservation from step 2 to its release. Every exit names its release point:

     | Exit | Composite completion? | Release |
     |---|---|---|
     | a snapshot read fails or is lost (step 4) | no | in the update that handles the read result; a lost read marks nothing `Unverified`, nothing was written |
     | the snapshot disagrees with the baseline (step 4-5) | no | in the same update that reports the external change |
     | the core cancels the plan (step 5) | no | in the same update |
     | re-admission refuses the effect (step 6) | no | in the same update that reports the refusal |
     | the composite effect completes (step 8) and the operation needs nothing more | yes | in the completing update, for every outcome |
     | the composite effect completes but the core needs a **compensating** follow-up for the same operation (C5: an undo after the app could not follow) | yes, not terminal | **held** until the follow-up's terminal outcome |
     | the composite effect completes and only a **recording** follow-up remains (C5: the library-history commit) | yes, terminal for the files | released in the completing update; the commit runs on its own, admitted again |
     | that recording follow-up is refused or fails | no | nothing to release; the verified rename stands, keys stay verified, and the history failure is reported as that (today a failed commit leaves the rename pending for the next commit, #858) |
     | that compensating follow-up is refused at re-admission | no | **not released: turned into a stranded mark** in the same update. The disk state is known (`Applied`); what fails is the app following it, so the keys are not `Unverified`. Stranded refuses **every** write, user or automatic, on the operation's keys and subtrees (a project Ctrl+S would write an in-memory project that still names the old library; an edit through the old mount could recreate the old manifest, the hazard `rename_guard.rs` exists for). The real disk result and the open drafts are kept and the user is told the partial state; the mark ends when the user reopens or closes the project. It is not a running operation: quit is allowed, and B5's quit message names it |
     | the composite effect is `Overdue` | not yet | held; the slot stays open and boundary commands report it (N10) |
     | the composite effect is `Lost` (no reply; in-adapter compensation may or may not have run) | yes, not terminal | every key the plan writes or moves, the temp name included, goes `Unverified` (B5), and the reservation, subtree entries included, stays **held** until verification has reconciled them (a library's row files are not keys the plan writes, so releasing early would reopen E4 9). The core does **not** compensate on its own: it verifies, then accepts what it finds. A half-done result (the file moved, the project entry unpatched, #1821's shape) is accepted as the disk state when the core can follow it: the project is marked dirty with #1821's warning, no move-back is issued, and the reservation is released in the update that reconciles. When the core cannot follow it (a library rename whose mount cannot relocate), the reservation stays held through C5's admitted undo or becomes the stranded mark (rows above). An inconclusive verification ends as B5's external change and releases in that update |
     | an older write the reservation waits for at step 3 is `Overdue` | no | held, unbounded, and stated: boundary commands report it, and the operation offers a **Cancel** action, which releases (a new user-facing action, E3) |
     | an older write the reservation waits for at step 3 is `Lost` | no | its key goes `Unverified`; the step-4 snapshot read of that key is its verification read (B5); the operation goes on only if it reconciles |
     | step-6 re-admission answers **Ask** (ADR-0008 D7) | yes, it runs | ADR-0008 D9's interim rule applies until #3731 lands: owed work whose change is still to be made **still runs** when its re-admission comes to Ask (#3684). The composite effect has made no change yet, so it counts as such owed work (decided 2026-12-14, Hakan), runs, and the reservation follows the normal rows. When #3731 changes D9 to park and ask, this row changes with it |
     | a follow-up's re-admission answers **Ask** (C5's compensating undo, or the library-history commit) | — | the same interim rule: neither has made its change yet, so each runs. The undo keeps the reservation held as above; the commit runs on its own. This row changes with #3731 too |
     | a scope key is already `Unverified` when the reservation is taken | — | the reservation is refused with that reason until the key is verified |

   - **The reservation belongs to the logical path operation, not to one effect.** It stays held until the operation's terminal outcome, including any admitted follow-up compensation. Today's code does the same: the `PendingPathOps` slot of a library rename stays until `LibraryRollbackJob` has finished (`rename_library.rs`). Otherwise a user save could start between "the disk move succeeded" and "the undo ran", and the undo would land over it.
   - When an outcome both puts keys into `Unverified` (B5) and releases the reservation, marking them and releasing are **one core transition**, so no write can slip in between.
   - **Stale change-detection results are discarded.** A disk-poll or query result is dropped when it returns if its key is at or under a scope entry of a reservation that was taken or released after the result was issued; the key is read again after release. This closes the false "File Missing on Disk" card (E4 10 a). It touches only those keys, not the whole poll, and it does not use the global `documents_epoch` counter (#1401), which would drop unrelated results.
   - **Quit** is refused while a path operation runs (today's notice and `tests/library_rename.rs`), and waits for in-flight writes as it does on `SaveBarrier` today. Both stay.

### B3. Path operation flow: core plans, adapter applies one composite effect

ADR-0006 ("Effect ordering and completion") allows a core step chain or one composite effect. This record chooses **one composite effect**, because of ADR-0008 D9: in a core chain each compensation is a new chained effect, admitted again, so after a revocation the compensation can be refused and the disk left half-done. A composite effect is admitted once; its compensation runs inside it.

```
1. Admit the command                       (Admission, as for any command)
2. Reserve the scope                       (B2)
3. Settle older writes on the scope        (B2 rule 2)
4. Read snapshots through query effects    (DocumentStore reads: bytes + version token + FileIdentity)
5. Core builds the plan                    (pure; domain logic stays in the core)
6. Return the composite effect             (a chained effect: admitted again, ADR-0008 l.305)
7. Adapter checks every expectation, applies, compensates on failure
8. Complete and reconcile                  (re-key, baselines, release; B5 on a bad outcome)
```

- **Step 4 to 5: baseline versus snapshot.** For a document the core holds (open), the expectation in the plan is the **core's own baseline token**, not the token just read. If the snapshot differs from that baseline, the document changed on disk: the operation stops and reports it as an external change (ADR-0008 D21); the snapshot is never taken over silently. For a document the core does not hold, the snapshot token is the expectation, since it is all the core knows (today's read-and-patch behaviour). For an open parent this is a behaviour change against today (E3, C6). The same applies to an open **moved** document: its `expect_source` is its baseline, so a moved file whose disk content diverged stops the operation (E3).
- **The project file has a disk baseline (decided 2026-12-14, Hakan).** Trunk records none for `.snxprj` (`project_save.rs`: "a project write carries no disk expectation"; baselines exist only for schematics, PCBs, block diagrams and output jobs). From the stage that adds it: the baseline is recorded when the project opens and is advanced by **every** ledger write of the project file (normal project save, entry patches of sheet rename, Save As project move and library rename, the delete's entry removal in both its normal and orphan branches, the delete restore and the library rollback patch, AddSheet). A write path that leaves it stale would make every later operation fail with a false external change, so each of those paths has a test. A normal project Ctrl+S then carries `Expect::Version(project baseline)`: a **behaviour change** (today it writes unconditionally), recorded with a `docs/DECISIONS.md` row and a red test first.
- **No promise before the first snapshot.** A parent the core never opened has no baseline; a change made to it before step 4 cannot be detected and is not promised.
- **Three scopes, kept apart.** The admission footprint (ADR-0008 D10: who may change which documents, which leases are held), the operation reservation (B2: which reads, writes and moves interfere) and `EffectScope.confine` (D4-D5: where the effect may physically reach). Passing one grants neither of the others: scanning every parent candidate does not authorise writing every parent found. A write target discovered during planning releases the plan and re-reserves and re-admits (B2 rule 4).
- **Unsaved edits in an open document** are never written to disk by a path operation (single member; in a shared session ADR-0008 D10's end-of-command save applies, C1). The plan follows today's per-operation rule from the walkthroughs (section E).
- **Step 6: re-admission.** If the composite effect is denied on re-admission, the path operation itself has changed nothing on disk (steps 4 and 5 only read). The reservation is released and the refusal reported. **Save As project move is the exception to the wording:** the normal save before it has already written the new target, so the message says the project entry was not re-pointed, not that nothing changed.
- **Step 7 under a revocation after step 6.** The composite effect was already returned to the runner and runs under the policy in force when it was returned (ADR-0008 l.304). Its compensation needs no new admission.

### B4. No general storage language

The composite effect is **not** an open list of generic steps. Its variants are fixed storage shapes derived from the four walkthroughs, with no branching, retry or user-defined compensation. The adapter knows only bytes, keys and version tokens, never what a `.snxsch` reference is.

The shapes needed by the four operations are listed in section E, derived step by step. A new shape is added only by the slice whose walkthrough needs it, naming the trunk job it replaces (ADR-0006 "Slices").

Every write in a shape carries an expectation:

```rust
enum Expect {
    Absent,                        // create only
    Version(VersionToken),         // replace only this version; VersionToken is opaque, adapter-defined
    VersionOrAbsent(VersionToken), // this version, or the file is gone
    SameFileAs(Key),               // the destination is the source itself (case-only rename)
    PresentWithin(Vec<Key>),       // folder removal only: present, holding nothing not at or under a planned key
}
```

Derived from today's `DiskCheck` (`save_async.rs`), not invented:

| Today | Meaning | `Expect` |
|---|---|---|
| `Compare` (Ctrl+S) | refuse when the file changed or is gone | `Version(baseline)` |
| `CompareWritingMissing` | refuse when changed or the folder is gone; write when only the file is gone | `VersionOrAbsent(baseline)` |
| `Skip` (the user chose to write over a changed file) | write without comparing | **Decided (C7):** `Version(seen)`, the version the user was shown, or `Absent` when what the user was shown was a missing file; a further change asks again. A behaviour change (C7). |
| Save As to a new target | no baseline | `Absent` |
| Save As onto an existing different file, "Replace?" confirmed in the OS dialog (`(DiskCheck::Compare, Some(_))`, today unconditional) | write without comparing | **Decided 2026-12-14 (Hakan):** `Version(observed)`, the version a stat query returns right after the dialog, or `Absent` if the file is gone by then. A change in the gap between the dialog and the write asks again. A behaviour change. |
| Project Ctrl+S (today no expectation) | write without comparing | `Version(project baseline)` (B3). A behaviour change. |

**Every write has an expectation; there is no unconditional variant.** The one form that carries no content version is the removal of a **folder** key (E2): a folder has no content hash, so its removal expects `PresentWithin(planned keys)`, the folder present and holding nothing that is not at or under a key the core planned, checked by the adapter at apply time. For C7 and the Save As row to work, a drift result (today `DiskDrift`, which carries no hash) and a stat answer carry the observed version or `Absent`, so the core holds what the user was shown.

**What `VersionToken` is on the native store.** The native store has no version token of its own (ADR-0006 "Native IO": the store token is used "where it has one"). Native `Expect::Version` therefore compares the **content hash**, as today's drift check does (`drift_from`); the stamp (mtime, length) only decides **whether to re-hash**, as today's poll does; the hash decides whether anything changed. A stamp change alone (a `touch`, git rewriting the same bytes) is not a change, and an unchanged stamp is not proof either, because a same-length write inside the mtime resolution keeps it. **This refines ADR-0006 "Native IO"** ("the stamp is an opaque store token"; that bullet carries a note): on the native store the token is the content hash and the stamp is a hint. Native `FileIdentity` is (volume, file id), taken in the same read. Consequence for B5: on the native store a token is a content hash, so "undo gives a new token" does not happen there; it is harmless, and the B5 rules stay correct.

A move carries two: `expect_source: Version(v)` and `expect_destination: Absent`. A case-only rename onto the same file uses `SameFileAs(source)` instead, so today's case-only rename (`move_via_temp_name`) keeps working. `SameFileAs` holds only when the adapter verifies, at apply time, both that the two spellings have `Same` identity **and that the folder does not list the destination spelling as an entry of its own**. Identity alone also holds for two hard links to one file (`Power.snxsch` and `power.snxsch` linked to one inode); a case-insensitive folder lists only the stored spelling, a hard link is listed under its own name. This keeps today's check exactly (`path_op_jobs.rs`: `is_same_file(from, to) && !folder_lists_name(to)`; an identity or listing that cannot be read counts as different). Otherwise the destination exists and the move fails as a conflict. The temp-name route has its own failure: the move from the temp name to the destination can fail and leave the file under the temp name; a test pins that the move back to the source runs and is reported. The temp name is derived from the source key, a per-run nonce the configurator passes in (S3: ids arrive as arguments; today's `unused_sibling_name` uses the process id for the same reason) and the operation's sequence number, all known at step 2 (no probing during the operation; a temp file a crash left behind does not block a later rename, because a later run has another nonce; if a leftover still collides, `expect_destination: Absent` refuses the rename with that reason), so it is in the scope from the start and rule 4 does not force a restart. It is part of the verification evidence, so a verification after `Lost` looks for the file there too.

**Mapping to ADR-0006's names.** ADR-0006 already names `Accept` (the write precondition) and `WriteOutcome`; `Expect` is the form `Accept` takes in this record, and `OperationOutcome` (B5) is the composite form of `WriteOutcome`. The slices keep one name each, derived from the trunk type it replaces (ADR-0006 "Slices").

### B5. Outcomes and reconciliation after a partial failure

One enum cannot carry the outcome: a version conflict at step 2 that leads to a successful undo of step 1 is both `Conflict` and `RolledBack`. The outcome answers two separate questions:

```rust
struct OperationOutcome {
    ended: EndReason,              // why it stopped: Done | ExternalChange{key} | Refused{reason} | IoError | ReplyLost
    disk: Vec<(Key, DiskState)>,   // what is known per key, skipped parents included
    durability: Vec<Key>,          // content verified, but a flush (e.g. directory fsync) reported an error
}
enum Observed {
    Present(VersionToken),         // the key exists; its opaque version token
    Absent,                        // the key does not exist (the source of a move, a deleted file)
}
enum DiskState {
    Unchanged,
    Applied(Observed),             // the plan's step took effect: a write is Present, a move's source and a deletion are Absent
    UndoneTo(Observed),            // compensated: rewritten bytes are Present with a NEW token; an undone create is Absent
    Unknown,                       // e.g. rename done, directory fsync failed; or the reply was Lost
}
```

`EndReason` drives what the user is told and whether a retry under current authority makes sense. `DiskState` drives which baselines may advance and which keys must be read again. Content and durability are kept apart: when a flush fails but the target bytes read back as intended, today's `settle_write` keeps the write and warns, so the key is `Applied` and listed in `durability`; only when the bytes cannot be verified is it `Unknown`. `Lost` (N10) is `ReplyLost` with every key `Unknown`, and the slot keeps the unconfirmed hash; `Overdue` keeps the slot open and starts no conflicting write.

**Invariant.** Every key whose `DiskState` is `Unknown`, or whose reported state contradicts the outcome reported for the operation (for example `Applied` on a key the plan meant to undo), enters `Unverified`; a reported `Unchanged` or `UndoneTo` after a failure is a known state, not a contradiction. Independent documents keep working. No write to an `Unverified` key starts until a verification read returns and the core has reconciled it against the expected before and after tokens:

- **Where the document lives.** The core decides from the verified tokens which key now holds each affected document (old name, new name or both), and re-keys only what is confirmed.
- **Dirty state.** A document whose content is not confirmed on disk stays dirty; its baseline is not advanced.
- **What verification needs: version tokens and content hashes are different evidence.** A `VersionToken` is opaque and adapter-defined (a generation number, an ETag); it is compared only with another token from the same store, never with a content hash. A store may hand out a new token for old bytes: bytes A at version 10, write B at 11, undo back to A at 12; the content is back but version 10 is not. So, before a path operation or a write whose result can be lost, the ledger keeps per key the evidence it needs, all of it optional per store:
  - the token before the write;
  - the content hash before the write;
  - the content hash it intended to write (or `Absent` for a removal).

  A verification read then decides per key: the token still equals the before-token, so nothing happened (only on a store whose token cannot stay the same across a content change; `capabilities()` says so, and the native content-hash token qualifies); the content hash equals the intended hash, so the write took effect (with a new token); the content hash equals the before-hash under a new token, so the content was restored (`UndoneTo`); anything else is **inconclusive**. For a move, equal content at the destination does not prove the move happened (a copy looks the same): the source must also read `Absent` for "moved", or keep its before-token for "not moved". The concrete record is left to the implementation; the semantics above are the decision.
- **Content verified is not authorship proven.** A matching hash shows the intended content is there; another process may have written the same bytes. Reconciliation needs only the content, so the key leaves `Unverified`. Anything that claims *who* wrote it (provenance, a git commit attributed to the operation, a "saved by you" record) does not rely on a hash match after `Lost`; it records the write as "content confirmed, origin unconfirmed".
- **Recovery autosave** continues. It writes to `RecoveryStore` keys, not the document key, and it is the safety net while the document is unverified. It continues only while the subject's authority and, on a shared shell, the lease fence are valid (ADR-0008 D11). On a lost lease, normal autosave stops and only D11's create-only set-aside path runs.
- **An inconclusive verification ends `Unverified` as an external change.** The disk holds something that is neither the before nor the intended content: the core raises the ADR-0008 D21 external-change card for that key (today's Overwrite / Reload choices), and an Overwrite follows C7's consent rule (`Version(seen)`). The key leaves `Unverified` with that choice. For the project file (whose baseline is new, B3) the card offers Overwrite and **Reopen project**, since a project cannot be reloaded in place; the disk poll does not cover `.snxprj`, so the card comes only from a save or an operation. Today a lost write keeps its hash as an own write and a mismatch raises the same card; a permanent refusal would be a behaviour loss.
- **A user Save to an `Unverified` key** queues behind the verification read, unless the key is inside a held reservation (B2, the `Lost` row): the reservation's refusal wins there, and a queued save is checked against reservations again when it starts, so it never lands on an old key after a re-key or before C5's undo. If the read itself fails or is lost, the key stays `Unverified` and Save is refused with the reason until a later read succeeds; the core re-issues the verification read on the next disk-poll tick and on every Save attempt, so no one has to remember it; Save As to a new key stays available.
- **Re-reading needs authority too.** If the subject has lost read authority, the key stays closed to writes and is left to an authorised session's reconciliation.
- **Messages.** The user is told what was applied and what was not. The core never reports "rolled back" unless at least one key is `UndoneTo` and every other key is `Unchanged` (E2's `RolledBack`).
- **Quit** names every operation whose disk state could not be verified. Without the crash journal (C3), no automatic completion after a restart is promised.

This generalises what `settle_write` (`project_entry_disk.rs`) already does for one write: re-read and decide, instead of assuming. The crash journal (finishing a compensation after a restart) is out of scope; see C3.

### B6. Guarantee levels

The port contract is shared; the atomicity behind it is not.

| Store | Guarantee for `Expect::Version` |
|---|---|
| Native file system (desktop, CLI) | The change is detected; the replacement is atomic (temp, `fsync`, rename, directory `fsync`). A change made between the check and the rename by another process can still be lost. This is today's guarantee, stated honestly. |
| Hosted store | Atomic conditional write with the store's version token, plus the lease fence (ADR-0008 D11, SS-7). |

`capabilities()` (N10) reports which level a store gives.

### B7. Confine through one native file layer

The port table stays as it is. In `signex-io-native`, every storage port that reaches the file system (`DocumentStore`, `RecoveryStore`, `JournalSink`, `ArtifactSink`, `PersonalStore`) goes through one internal `ScopedFs`:

- It holds the confine roots as directory handles opened by the configurator. It builds on the existing confined layer (`app/document_ids/confined_fs/`: openat, renameat, `O_EXCL`); `cap-std` is an option for it, not assumed (C9).
- It resolves every path beneath a handle, reads and writes alike (ADR-0008 D5), folder creation included.
- It is the target: the only native code that calls the file system for these ports, so the confine and the atomic write each live in one place. **It is not that today.** git2 (History restore, `VersionHistory`) and the library adapter (row files, manifest, its git commits) still do their own IO; that is the S-L migration debt ADR-0006 already names. Until they move behind it, B7's confine claim covers the five ports above only, and B8 lists them.
- It provides conditional replace, create-exclusive and conditional move.

Ports keep their own semantics on top. For example a set-aside write is create-only by type (ADR-0008 D11), and `JournalSink` appends.

### B8. Removing `SaveBarrier`

`SaveBarrier` goes only when all of these hold:

- each of the four operations has its walkthrough (section E) and its tests;
- #1821, #1849, #2652 and #2970 are pinned in the safety net;
- the quit wait is kept;
- the other two barriers stay: `AutosaveBarrier` until recovery writes join the ledger, `WriteBarrier` in the shell (C4);
- History restore (`restore_job.rs`), a fifth `SaveBarrier` user that the walkthrough condition does not list, becomes a `VersionHistory` read followed by a conditional `DocumentStore` write (expectation: the working file's baseline), so it is an ordinary ledger write and needs no barrier. **Behaviour change:** today restore overwrites unconditionally after the wait; a working file changed on disk since its baseline now raises the external-change card first. A file under a library keeps its library-lock path (`rewrite_file_under_library_lock`);
- every writer that registers through `begin_work` today (library row and datasheet saves, the library rename guard, document saves) is a ledger write with a `WriteKey`, or is refused during a reservation by a named check with a pinning test (B1, "every writer joins the ledger");
- since #3734 the Exclude prompt's Save now runs through the async `begin_save_all`, so the synchronous `save_held_path` wait (`close_project.rs`) has no production caller left (only the `#[cfg(test)] try_save_dirty_path`). The barrier's remaining production users are the path-op jobs, History restore and **the quit wait** (`save_async.rs`, `barrier.wait()` on the worker); each needs its replacement by Stage G, and the inventory is re-taken on the trunk the implementation starts from;
- the barrier's waiting, not only its refusals, is pinned without sleeps. The tests that exercise a real wait today are all sleep- or timeout-based; among them: the three `…_until_the_write_in_flight_is_dropped` tests in `path_op_jobs_tests.rs` (rename, delete, library rename), two in `tests/regression/document_save_ordering.rs`, one in `document_save_async.rs`, `the_barrier_waits_for_an_unfinished_job` (`persist/document_save.rs`), the History restore pin `a_restore_waits_for_every_write_in_flight` (`tests/regression/core_safety_net.rs`), and three quit waits (`primitive_save_tests.rs`, `save_all_tests.rs`, `images/tests_copy.rs`); several tests named "waits" assert a refusal (three in `tests/library_rename.rs`; one in `rename_library/tests.rs`, the #2970 barrier link).

The project folder rename keeps refusing while busy (`project_rename.rs`): no behaviour change.

---

## C. Questions and their answers

*Answers decided 2026-12-13 (Hakan): C1 D10 as written; C2 conservative serialisation, measured; C3 deferred; C4 the other barriers kept in the first pass; C5 four responsibilities, the reservation held to the terminal outcome; C6 a conflict only for a parent that will actually change; C7 consent limited to the version the user was shown; C8 today's behaviour kept. Decided 2026-12-14 (Hakan): C4's end state; the project-file baseline (B3); Save As onto an existing file (B4); B2's Ask row following ADR-0008 D9's interim rule (a composite effect counts as owed work whose change is still to be made), the acceptance of a verified half-done `Lost` result, and moving to the bin as a `DocumentStore` removal (E2). C9 (`cap-std`) stays open, for a separate dependency review.*

1. **Path operations in a session with more than one member.** Most of this is already decided by ADR-0008 D10-D11 (ADR-0008 l.309-352), so the question is narrower than it was:
   - *Decided there:* a command whose footprint spans more than one document takes the leases of those documents for the command's duration and is refused at once if another member holds one; nothing waits for a lease. A document lease is inside one session; protection across instances is the project lease and its fence.
   - *The real conflict:* D10 also says such a command **saves every footprint document when it ends**, in a session with more than one member. E1 says a path operation never saves a dirty document. On the desktop and the CLI (one member) nothing changes. In a shared session, a sheet rename with a dirty parent would, under D10, save that parent.
   - *Left to the slice that brings shared sessions to path operations (not open for this decision):* the footprint of a new target name, of a deleted document, and of the end-of-scope save, i.e. whether the end-of-command save covers the parents or the whole project. Decided: path operations follow D10 as written (take the leases, refuse on another holder, save the footprint at the end, admitted for `Save` too). If the maintainer wants a path operation to leave dirty parents unsaved in a shared session, that is an exception to D10 and needs an ADR-0008 change.
2. **`FileIdentity` on stores with no stable file id.** Do not make store-wide serialisation the default. Test the B1 rules first, in particular two new files at once and a store that reports no identity; the slice states the serialisation cost it measures.
3. **Crash journal.** Deferred. No automatic completion after a restart is promised (B5). When it comes, choose its location by whether it shares the recovery copies' life cycle.
4. **`AutosaveBarrier` and `WriteBarrier`.** Kept in the first pass; quit tracks the end of each separately. **End state (decided 2026-12-14, Hakan):** recovery writes join the ledger as `RecoveryStore` writes with their `WriteKey`, in a stage after G, and `AutosaveBarrier` is then removed by the same rules as B8 (its waits pinned without sleeps, the quit wait kept). `WriteBarrier` guards shell-own writes of `prefs.json` (dock layout, Library Browser search boxes, board views): UI values that stay in the shell (ADR-0006 "One IO path", H7), keep their own ordering and quit wait behind `ProfileStore`, and never join the core's ledger. `background_pref_write` is the general `prefs.json` writer and is quit-tracked the same way; its UI keys stay in the shell likewise, while its core keys (the `Grants` such as `agent_permission_modes` and the allowed notebook cells, and any `CoreSettings` value) move to `PersonalStore` with the N11 one-time import ("Personal settings and grants") and join the ledger then.
5. **Library rename: the disk succeeded but the session cannot follow.** Today `apply_library_rename` can fail after the move (the project closed, the entry gone, `relocate_library_with_drafts` failed) and `LibraryRollbackJob` undoes it. One composite effect covers failures inside it, not a failure the core meets after `complete`.
   - **`relocate_library_with_drafts` cannot move before the effect.** Verified at trunk `b20bc502f`: it calls `LibrarySet::relocate` (`signex-library/src/adapters/library_set.rs`), which needs exclusive access through `Arc::get_mut` and fails as busy while an off-thread reader holds the adapter, then calls the adapter's `relocate_library_file`; the local git adapter (`local_git/adapter.rs`) runs `commit_change` there, a git commit that assumes the file is already renamed on disk. So the "follow" step does IO and depends on the move.
   - **Decided: four responsibilities, kept apart.** (1) A preparation with no mutation (pending mount, target not mounted, project open, entry present, draft mapping) in step 5. (2) The disk move, in the composite effect. (3) The in-app relocation (keys, drafts, views) in the completing update. (4) Recording the rename in the library's own history, a separate effect after success, admitted again (ADR-0008 D9).
   - Exclusive access is the adapter's concern: no `Arc` or handle reaches the core. A reader that starts between plan and apply is either prevented by the adapter or handled in the result.
   - A refused or failed history commit is reported as that, never as a failed file move. The library's own history and the project's git commit are tested separately.
   - **The reservation stays held** from the move until the terminal outcome of any compensating undo (B2 rule 5), as today's slot does until `LibraryRollbackJob` finishes. The library-history commit is a recording step, not a compensation: the reservation is released before it, and its refusal does not make the verified files `Unverified`.
   - If the core still cannot follow after the move (the project closed, the mount changed), an undo write is a **new effect, admitted again**. Its expectations: the entry write at `Version(token after the rename)`, and the move back with `expect_source: Version(token after the move)` and `expect_destination: Absent` (today's `move_no_replace`). If it is refused, the operation ends in B2's **stranded** state (every write on its keys refused until the project is reopened or closed, the real disk result and the drafts kept, the partial state reported), and nothing says "rolled back". No implicit `Service` authority is added.
   - Alternative, a separate product decision: treat the disk change as committed and offer re-binding or reopening in the app. That changes today's undo behaviour; keep today's reverse-patch tests until it is decided.
6. **The B3 baseline rule for open parents** is a behaviour change (E3): today an open, clean parent is patched on disk from a fresh read even if its disk content diverged from the baseline. Decided: stop before the operation only for a parent that **will actually be changed** and whose disk content contradicts its known baseline. Parent candidates that are only scanned, and the project file's own version difference against its new baseline (B3, decided 2026-12-14), are tested separately. Unsaved edits are kept.
7. **One-time overwrite consent (`DiskCheck::Skip`).** Decided: limit it to the version the user was shown (`Version(seen)`) and ask again on a further change. Consent given to one disk change does not cover a later one. This is a behaviour change.
8. **Parent-patch conditions differ today:** sheet rename patches parents on any `Ok` entry result (`NotListed`, `Unreadable`, `NoProjectFile` included), Save As only on `Patched`. Decided: keep today's behaviour; shape 1 keeps each operation's own condition. Unifying them is a visible change and needs its own decision.
9. **`cap-std`** is a new dependency of `signex-io-native`. Its licence, the chosen version and its dependency tree are checked in that dependency review when it is picked, and it needs maintainer approval. It is **not** a precondition of the ledger decision: `ScopedFs` (B7) can start on the standard library.

---

## D. Touch points with ADR-0008

| ADR-0008 | This record | Change to ADR-0008? |
|---|---|---|
| D9, l.301-305: re-admission of chained effects | B3 picks the composite effect so compensation needs no admission; step 6 is re-admitted. Interpretation decided 2026-12-14 (Hakan): under the interim rule (#3684) a chained composite effect counts as owed work whose change is still to be made. This record reads C5's follow-ups the same way, since neither has made its own change yet; the other half of the interim rule (owed work that has already made its change is denied and rolled back) is not applied to the undo, because the undo is what restores the state (B2 Ask rows) | No; an interpretation of the interim rule, which #3731 replaces |
| D11, SS-7: fences, create-only set-aside, atomic CAS on hosted | B6 levels; B7 keeps set-aside create-only by type. Every write in a composite shape names its fence (D11 makes the fence a parameter of the `DocumentStore` write). A fence refusal is a lost lease: the core takes D11's path (read-only, no later result applied), and the operation ends `Refused` (nothing applied) or `PartiallyApplied`, **never `RolledBack`**, because the compensation carries the same stale fence. "Applies no later result" is kept: the stale core only records the outcome for the user and lists the touched keys; it re-keys nothing and advances no baseline. The half-done state is left to the next lease holder, who meets it as an external change (D21). A hosted adapter **may** check the fence first and apply the composite as one store transaction, which avoids the half-done state; this record adds no configurator refusal for one that does not | No |
| D21: external changes never silent | B3 baseline-versus-snapshot rule | No |
| D5: `Confine { read, write }` | B7 confines reads and writes | No |
| D10, l.309-326: write footprint, command-long leases, end-of-command footprint save | C1: path operations follow D10 as written | Only if path operations must leave dirty parents unsaved in a shared session |

---

## E. Path operations: walkthroughs and the shapes they need

The walkthroughs below summarise today's code per operation; the registry and the epoch they rely on are in [path-ops.md](path-ops.md). "Save As project move" is the job after a sheet Save As (`PathOpKind::SaveAsSheet`) that re-points the project entry; Save Project As and the project folder rename do not use the barrier.

### E1. What the four operations share today

- **Admission and refusals before any IO:** read-only, lease (#3076), pending open, pending restore, project move, an overlapping path op, and a busy project file. Three refuse up front rather than wait; Save As project move instead falls back to an in-memory re-point when the project is busy (`save_as_project.rs`), and keeps that fallback. These stay in the core as preconditions of step 1 and 2.
- **Slot:** `begin_with_dependents(kind, paths, dependents)` holds the moved paths plus the parent candidates and the project file. It matches at-or-under, in both directions, for paths and dependents. This is the reservation of B2 with its subtree entries; B2 makes it the ledger's own record.
- **Worker:** `saves.wait()`, then filesystem steps. The only compensation anywhere is "move back" (rename, library rename) or "write the original project bytes back" (delete).
- **Parents are best effort, by design:** they are patched only after the entry step has ended without an error (for sheet rename that includes the cases below where nothing was written to the project file), never undone, and a failure is left for a later save (`ParentDisk::Skipped`/`Unchecked`).
- **Dirty documents** are never saved by a path operation; their edits move with the re-key. (Single member. In a shared session ADR-0008 D10 saves the footprint at the command's end; see C1.)
- **The project entry write is not always there.** Sheet rename patches parents when the entry step returns any `Ok` (`path_op_jobs.rs`), and for `NotListed`, `NoProjectFile` and `Unreadable` there may be no entry write at all. Save As patches parents only on `Patched` (`save_as_project.rs`). Delete can run with no project.

### E2. The two shapes

The four operations need exactly two composite shapes. No other shape is added. The outcome names in the tables below are user-facing summaries, each defined by the B5 pair:

| Summary | `EndReason` | `DiskState` per key |
|---|---|---|
| `Committed` | `Done` | the move and the entry `Applied`; each parent `Applied` or `Unchanged` (skipped, best effort) |
| `Conflict` | `ExternalChange { key }` | every key `Unchanged` (stopped before applying anything) |
| `Refused` | `Refused { reason }` | every key `Unchanged` |
| `Failed` | `IoError` | every key `Unchanged` (the first step failed; nothing to undo; today's `NotRenamed` on an OS error) |
| `RolledBack` | `ExternalChange` or `IoError` (never a fence refusal: section D) | at least one key `UndoneTo`, every other key `Unchanged` |
| `PartiallyApplied` | the same reasons, a fence refusal mid-way, or `ReplyLost` | some key `Applied` that the plan meant to undo, or `Unknown` |

Every write in a shape carries its expectation and, on a shared shell, its lease fence (D11).

A case-only sheet rename uses `expect_destination: SameFileAs(source)` (B4).

**Shape 1: `RetargetEntry`**: an optional move, then one conditional entry write, then best-effort parent writes.

```rust
RetargetEntry {
    moving: Option<MoveIntent>,          // { from, to, expect_source: Version, expect_destination: Absent | SameFileAs }
    entry: Option<ConditionalWrite>,     // the project file, expect: Version(baseline or snapshot); None when there is nothing to patch
    parents: Vec<ConditionalWrite>,      // each with its own expectation; the plan includes them under each operation's own rule (C8)
}
```

| Step fails | Compensation | Outcome |
|---|---|---|
| move | none needed | `Conflict`, `Refused` or `Failed` |
| entry | move back, if there was a move | `RolledBack`; `PartiallyApplied` if the move back fails; with no move, `Conflict` or `Failed` |
| entry, flush error but the new bytes read back (today's `settle_write`) | none | `Committed`, the key listed in `durability` |
| entry, bytes cannot be verified | none; **no parent is written** after an `Unknown` entry | `PartiallyApplied`: the move `Applied`, the entry `Unknown`, parents `Unchanged`; the entry key goes to B5. **Behaviour change:** today a failed `settle_write` is an error followed by a move back (E3) |
| a parent | none, as today | `Committed`, with a `DiskState` per parent (the skipped ones `Unchanged`) |

Used by:
- **Sheet rename:** `moving = Some`, parents from `plan_reference_rewrites`.
- **Library rename:** `moving = Some`, no parents.
- **Save As project move:** `moving = None`. The new file was already written by the normal save; nothing is undone, as today.

**Shape 2: `RemoveEntry`**: one conditional entry write, then a removal.

```rust
RemoveEntry {
    entry: Option<ConditionalWrite>,     // the project file without the entry; None when there is no project
    removal: Vec<ToBin>,                 // ordered keys the core planned; empty for an orphan
}
```

**The core plans the removal; the adapter only moves keys to the bin.** A library delete applies domain rules today (lock sidecars, known artifacts, `holds_other_library`, `holds_project_files` in `library_delete.rs`). Those stay in the core: it plans an ordered `ToBin(key)` list from step-4 queries, and the adapter never learns what a library is. The first refusal triggers compensation; a refusal after the first applied removal leaves leftovers, reported per key. **Moving to the bin is a port operation the ADR-0006 port table does not name yet;** this record assigns it to `DocumentStore` (a removal with an expectation), and on a hosted store "the bin" is the store's own soft delete; a store without one reports it in `capabilities()` and the delete is refused there, never made permanent. A file key's removal expects `Version(snapshot)`; a **folder** key (a `.snxlib` directory package, a known folder) has no content hash, so its removal expects `PresentWithin(planned keys)` (B4): the adapter re-checks at apply time that it holds nothing that is not at or under a planned key and nothing outside the confine, but compares no content. **Behaviour change:** today the bin move is unconditional; a **file key** that changed after the snapshot is now not binned, and the delete stops with an external change. Files inside a folder key are still binned without a content check.

| Step fails | Compensation | Outcome |
|---|---|---|
| entry | none | `Conflict`, `Refused` or `Failed` ("nothing was deleted") |
| entry, bytes cannot be verified | none; **no removal runs** | `PartiallyApplied`: the entry `Unknown`, every removal `Unchanged`; the entry key goes to B5. Today's message says "nothing was deleted" even when the entry landed unread; it is corrected |
| the first removal (bin refuses) | write the original entry bytes back, expect `Version(new)` | `RolledBack`; `PartiallyApplied` if that write fails (today's `FailedProjectStale`) |
| a later removal | none | `PartiallyApplied`, leftovers listed per key |

Used by delete. The existence and containment checks (`try_exists`, `is_deletable`) become query effects in step 4. Today they run before the wait; under B3 they run after step 3 settles older writes, which changes the orphan branch's ordering (E3, E4 7).

### E3. What changes against today, per operation

| Operation | Kept | Changes, and whether it is a behaviour change |
|---|---|---|
| Sheet rename | Refusals, slot, move then entry then parents, move-back, `settle_write`, best-effort parents, re-key | No global wait, but it still waits for followers that started before it (B2). Entry and parents carry expectations. **Behaviour changes:** an open parent that will be changed and whose disk content contradicts its baseline stops the operation as an external change (B3, C6); an open **moved** sheet whose disk content diverged from its baseline stops it too (B3); a project file whose version differs from its new baseline (B3) is reported, not patched from a fresh read; an entry whose bytes cannot be verified ends `PartiallyApplied` without a move back and without parents (E2); followers queued before the rename now complete instead of hitting the save refusals when they fire. |
| Library rename | Refusals, move then entry, move-back | Gets `settle_write` semantics and `Unreadable` like the sheet path (today it has neither): **behaviour change, a bug-class fix.** The in-app relocation and the library-history commit split out of `relocate_library_with_drafts` (C5). The "app cannot follow" rollback (`LibraryRollbackJob`) today runs as a second job after completion, without the barrier; see C5. The reservation now covers the library's known-folder subtrees (`library_folder_roots`), so a library draft save in the rollback window is refused (E4 9; a fix of a suspected bug). Followers queued before it now complete. A refused undo leaves a **stranded** mark that refuses every write on the library until the project is reopened (B2). |
| Delete | Refusals, tabs closed first, entry then bin, original bytes written back, no permanent delete | Entry carries an expectation. `FailedProjectStale` becomes `PartiallyApplied` with the B5 invariant. The library removal is planned in the core as `ToBin` keys (E2). **Behaviour changes:** the existence and containment checks run after older writes settle, not before (E2, E4 7); an unverified entry no longer reports "nothing was deleted"; followers queued before it now complete; a bin move carries an expectation, so a file key changed after the snapshot is not binned (E2; a folder key is checked for containment only). |
| Save As project move | Listing cases, in-memory fallback when the project is busy, no undo | Entry and parents carry expectations. **Behaviour change:** followers queued before it now complete. |

**Changes across operations:** a write the core cannot rule out as an alias on a store without identity is refused during any path operation (B1); a waiting operation offers a new **Cancel** action (B2); History restore becomes conditional (B8); project Ctrl+S compares against the new baseline (B3); Save As onto an existing file compares against the version seen after the dialog (B4).

### E4. Gaps the stage 1 characterization tests must pin first

1. The disk poll during a path op. **[reproduced in Stage A, see item 10 (a)]** Neither starting the poll nor handling its result (`disk_poll.rs`) looks at `pending_path_ops`. A read started before the operation that returns after the move and before the core re-keys can give a false warning. Test both orders with a controlled runner. The fix handles the affected paths and stale results, not a global poll stop.
2. Delete cleanup. **[Stage A: records left behind, no user-visible failure; see item 10 (b)]** `drop_documents_where` (`remove.rs`) calls `discard_documents_where` (dirty marks) and `document_saves.forget_where` (errors and followers); no baseline cleanup appears in those calls, but other cleanup points are not ruled out. Test: delete, create different content under the same name, reopen, save; check the baseline and the real path separately.
3. The library entry write's missing `settle_write` and its error on an unreadable project.
4. `LibraryRollbackJob` running without the barrier. **[verified by reading]** `LibraryRollbackJob::run` (`path_op_jobs.rs`) calls no `saves.wait()`; project saves stay refused because the slot is held, library draft saves do not (item 9).
5. `FailedProjectStale`: no direct test. Not reachable deterministically today: the restore write must fail after the entry write succeeded, and no seam exists (needs one in Stage B, not a production change in Stage A).
6. `newest_written` after a rename. **[confirmed in Stage A, see item 10 (c)]** `rekey_disk_records` (`document_save.rs`) moves baselines and real paths but not the own-write record keyed by `order_key`; only `forget_disk_records` clears it. A later, different file at the old name could be taken as this process's own write.
7. The delete orphan branch writes the project and returns without waiting on the barrier (`DeleteJob::run` in `path_op_jobs.rs`); only the busy-project refusal in `begin_delete` guards it.
8. Not reachable without a seam: `move_via_temp_name` failing on its second step; a library flush error with the new bytes on disk.
9. **[Stage A test result]** In a library rename's rollback window (the move done, the app could not follow, `LibraryRollbackJob` not yet run), a **project** save is refused, but a **library draft** save (a footprint in the library's folder) is not: it writes the file, the draft reads clean, and the library cascade logs "Library alpha could not be opened (no .snxlib file at …)". Today's slot covers the project file and the moved path, not the rows written beside the manifest. B2 closes it with a subtree entry: the library rename reserves the library's known-folder subtrees (`library_folder_roots`), which also catches a row file created during the operation. Pinned by `tests/library_rename.rs::before_a_library_rollback_a_project_save_is_refused_but_a_draft_save_lands`. This contradicts the production doc at `dispatch/library/rename_guard.rs` ("saving stays refused during both"), so it is treated as a suspected bug, not intended behaviour.
10. **[Stage A test results, confirmed by failing expected-behaviour tests]** (a) A disk poll between a sheet rename's move and its re-key raises a false "File Missing on Disk" card, which stays after the re-key; a delete raises none in either order. (b) Deleting a parked sheet leaves its baseline and real path; a reopen's `set_baseline_from_read` overwrites them, so no user-visible failure was found. (c) The own-write record stays under the old key after a rename; real opens clear it the same way, so no user-visible case was found. (a) is user-visible; (b) and (c) are ledger invariants B1 must not carry over.

Stage A inventory (trunk `ee0f9187c`): end results and refusals of the four operations are well pinned, and #1821, #1849, #2652, #2970 each have pinning tests; interleavings, the library fault paths and `FailedProjectStale` are not.

**Stage A done** (#3912, trunk `63bbf4428`): 18 characterization tests pin today's behaviour, and 4 ignored expected-behaviour tests fail today, one per suspected bug: items 9 and 10 (a), both user-visible, and 10 (b) and 10 (c), ledger invariants. Still needing a seam, deferred to Stage B and not a production change in Stage A: `FailedProjectStale` (item 5), the second step of `move_via_temp_name` and a library flush error (item 8), and the delete orphan ordering (item 7).

---

## F. Stages (each a separate PR; characterization first)

| Stage | Content | Stop if |
|---|---|---|
| A | **Done (#3912).** Characterization tests of today's behaviour: the four operations, the barrier, the poll interaction, #1821, #1849, #2652, #2970 | It cannot be said which behaviour changes on purpose |
| B | Query surface and `ScopedFs` confine (reads and writes, loose documents), plus the seams E4 items 5, 7 and 8 need and sleep-free pins of the barrier's waits (B8); unblocks the confine behaviour held back from IoPorts PR1 (`--allow-path`, named-write, run folder: step 5a, decided 2026-12-13 when #3900 was narrowed) | The new path loses a refusal or the right subject |
| C | **One normal save end to end** (schematic Ctrl+S): snapshot, `Issued`, scope, `Reply`, completion, recovery, with `VersionToken` and `Expect`. Until Stage G the new-path save **holds the old in-flight token** (`SaveBarrier`'s count) and passes the `PendingPathOps` save refusals, so the old path-op jobs still see it | Old and new paths write one request twice, a late result clears dirty, or a rename's `saves.wait()` does not count a new-path save in flight (the #859 bug, `document_save_ordering.rs`; a test pins it) |
| D | One ledger (P1 followers, the same target from another port, the reservation boundary, independent files progressing); the library `begin_work` writers and History restore (as a conditional write) join it (B1, B8) | Pending work blocks each other, or two subjects' authority mixes |
| E | Composite sheet rename | Unsaved parent edits reach disk, or an unknown result rewrites the old path |
| F | Library rename, delete, Save As project move | The library after-disk failure, the orphan branch or the copy's preservation cannot be explained |
| G | Removal of `SaveBarrier` (B8) | Only new unit tests pass; quit and restore equivalence is not shown |

Stage C is the first proof that a production effect really takes over the old call path. Its review question: the user saves revision 20 and edits 21 while the IO runs; exactly which bytes reach disk, recovery and git, and which revision is marked clean, on success, on a lost reply and on a revocation?

A behaviour change in any stage lands with its `docs/DECISIONS.md` row and a red test first.

## G. Acceptance scenarios

| Scenario | Expected |
|---|---|
| An unrelated board's normal save runs during a sheet rename | No wait for it |
| The rename target appears during the operation | It is not overwritten (`expect_destination: Absent`) |
| A checkout completed before the rename started | The difference against the baseline is detected and reported |
| A checkout lands between read and write | The store's stated guarantee (B6) holds, and is tested per level |
| The second parent cannot be written | `Committed`, with a `DiskState` per parent (best effort, E2); no compensation |
| The project file changes on disk while a delete restores its original bytes (the only compensation that rewrites a file) | It is not overwritten (`Version(new)`); `PartiallyApplied` |
| Revocation during a rename | ADR-0008 D9 holds |
| A hosted lease fence is lost | The stale instance cannot write |
| The rename succeeds and the directory `fsync` fails | Bytes read back as intended: `Applied` plus a durability warning, kept as `settle_write` does. Cannot be verified: `Unknown`. Never a false rollback |
| An effect result is `Lost` | The write is not assumed absent; the keys go `Unverified`; verification uses the prior token and the intended hash (B5) |
| Case-sensitive disk: `A.snxsch` and `a.snxsch` are two files | They share an order (never run together) but neither's hash becomes the other's baseline; a case-only rename between them fails `SameFileAs` |
| An off-thread library reader holds the adapter after the disk move | The relocation is reported busy or handled in the result; the disk state is reported truly, drafts are kept, nothing claims "rolled back" |
| Sheet rename vs Save As when the project answers `NotListed` | Rename still patches parents (today's `is_ok()` rule); Save As does not (today's `Patched` rule) |
| An open parent has unsaved edits | They are not written to disk unintentionally |
| A case-only rename | Identity and write order are kept |
| A follower save conflicts with the rename | The old path is not recreated |
| Library rename: disk move succeeds, the app cannot follow, the user saves before the undo runs | The save is refused (the reservation is still held); the undo does not land over it |
| Successful rename or delete | The source / deleted key is `Applied(Absent)`, not a version token |
| Undo rewrites the old bytes and the store issues a new token | `UndoneTo(Present(new token))`; verification matches the before-hash, not the old token |
| Two hard links whose names differ only in case | `SameFileAs` fails (the folder lists the destination spelling); no case-only rename over the other link |
| The app quits during the operation | No silent data loss |
| A disk poll returns between a sheet rename's move and its re-key (E4 10 a) | No "File Missing on Disk" card; the ignored Stage A test passes |
| Library rename rollback window: a library draft save in the moved library's folder, existing or new row file (E4 9) | Refused like a project save (subtree reservation); the ignored Stage A test passes |
| A later, different file appears at a renamed sheet's old name (E4 10 c) | It is not taken as this process's own write |
| A parked sheet is deleted, then a different file is created at its name (E4 10 b) | Its baseline and real path were dropped with `Applied(Absent)`; the new file is read fresh |
| A library delete runs while a draft save targets a new row file in that folder | Refused (subtree reservation); nothing lands in the bin or an orphan folder |
| A library whose manifest sits directly in the project folder is renamed | Only its manifest, sidecars and known folders are reserved; a sheet save elsewhere in the project proceeds |
| The library undo is refused after the app could not follow; the user presses Ctrl+S on the project | Refused (stranded) until the project is reopened; the library is not lost on reopen |
| A composite reply is `Lost` and verification finds the file moved but the entry unpatched | Accepted as the disk state; project dirty with #1821's warning; no automatic move-back |
| Save As onto an existing file, "Replace?" confirmed, the file changes after the dialog | Asked again; not overwritten unconditionally |
| A project save after a library rename and its rollback | No false external change: every project-file write advanced the baseline |
| A save's reply is `Lost`, then an outside tool changes the file | The external-change card appears (Overwrite / Reload); Save is not refused for the rest of the session |
| A new-path Ctrl+S (Stage C) is in flight when a sheet rename starts | The rename waits for it; the old file is not recreated |
| Windows: one project reached through a drive letter and a `subst` drive | One store identity; two writes to one file never run at once |
