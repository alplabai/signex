# ADR-0008 — Shared sessions: one authoritative core per project session, a subject on every request

- **Status:** Proposed. It records maintainer decisions of 2026-12-08 (Hakan), each marked *decided 2026-12-08*. Admission PR A (slice SS-0) needs Caner's ack before it starts, because the shared-session model changes an earlier collaboration decision (Caner, 2026-11-25) that is kept in the hosting service's private record. PR A starts when Caner agrees. Items marked *this record's choice* or *this record's reading* are not maintainer decisions; review settles them.
- **Scope:** how one application core instance (ADR-0006) serves several people and their agents in one open project session. It covers who a request comes from, what admission decides, what a shell's policy source hands in, what the adapters route per person, and how the desktop stays the case of one person.
- **Builds on:**
  - [ADR-0006](adr-0006-application-core.md): driving and driven ports, admission and confine (N12), `PersonalStore` (N11), S1–S4.
  - [ADR-0007](adr-0007-cloud-boundary.md): D1, D2, D3, D4, D6, D7.
  - [ADR-0003](adr-0003-deferred-work-and-consistent-history.md): D1 owed work, D3 undo snapshots, D4, D5.
- **Amends:**
  - ADR-0006: "Driving ports" (l.374, l.377, l.378, l.380), the port table (l.483), "Admission and confine" (l.525–526, l.528), "Events are a return value, not a bus" (l.602), "Core and adapter state" (l.686, H2 at l.693–697) and the S2 statics ratchet (l.770).
  - ADR-0007: D4, D6.4, D6.6 and D7.
  - The `docs/DECISIONS.md` row of 2026-12-06 on the agent approval line (l.1934), for sessions with more than one member.
  - See "Changes to other records".
- **Relates to:** #2253 (`Origin`), #2274 (permission modes), #3065 (`network-read`), #3076 (document lease hook), #3250 (user config off the channel), #3301, #3320, #3411 (row edit locks), #3607 (mode per connection), #1923 (confine), #2977 (cells), #2326 (epic)
- **Tracking:** named by the PR that lands this record.
- **Code change:** none. This record only.

Trunk references are to `ab2019726` (2026-12-08). ADR-0006 line numbers are those of that commit.

## Context

ADR-0006 binds one person to one core instance: "A core instance has one owner. … An instance that serves several people needs its own ADR" (ADR-0006 l.380). ADR-0007 D7 leaves "multi-user editing, presence and authorisation" to the service that hosts the core (ADR-0007 l.110). A shell that serves several people now needs them, and their agents, to edit one project together in real time. The hosting service is the first such shell.

This record is the ADR that l.380 asks for. It decides two things:
- where authorisation splits between a shell's policy source and the core;
- what the core must carry so one instance can serve several people without one person's rights, data or identity reaching another.

Every rule is written so that the desktop is its degenerate case: one subject and an unrestricted ceiling.

How a hosting service maps its members, roles and plans to the values below, runs its sessions and places its processes is kept in that service's private record. It is not part of this record.

Trunk assumes one person in these places:

| Assumption | On trunk | Why it breaks with several people |
|---|---|---|
| The source of a command is ambient state, set for one call | `Signex::with_origin` swaps `agent.origin` and puts it back; "A panic is not covered" (`crates/signex-app/src/app/agent/origin.rs:9-16`). `agent.serving` marks that an agent request is running (`app/agent/state.rs:36-38`). About 20 production sites touch `agent.origin` and about 40 read `agent.serving` (ast-grep `$X.agent.origin`, `$X.agent.serving`, test files excluded). | Owed work, effects and undo steps outlive the call, and members' calls interleave. |
| A forgotten stamp is the person | `Origin` derives `Default`, with `#[default] Person` (`app/core/origin.rs:7-11`). ADR-0006 l.378 says it has no `Default`. | The default is the most trusted origin. |
| Request content picks a permission key | The pid comes from the transport (`app/agent/handler.rs:491`); the client name comes from the request (`handler.rs:671-676`). Together they key modes and session allowances (`app/agent/permission.rs:35-37, 75-89`). | A client chooses the key its permissions are looked up under. |
| Classification fails open | `capability_of` falls back to `Read` (`crates/signex-commands/src/capability.rs:133-134`). The permission gate passes a command that has no catalog row (`app/agent/permission.rs:213`, where the `?` returns `None`, meaning "run now"). Today only the allowlist, which runs first, refuses unknown ids (`app/agent/allow.rs:111-116`). | An unclassified action is admitted as a read. |
| An agent grants itself network access | `network_refusal` reads the request's own `grants` (`app/agent/allow.rs:159-171`) | A self-claim widens rights. |
| One person's modes and answers | The mode per project is in `prefs.json`, keyed by project path (`app/agent/permission.rs:75-77`). "An answer in any window answers it"; modes stay per client process "since the listener has no connection id" (`docs/DECISIONS.md:1934`). | It is unclear whose mode applies and whose answer counts. |
| One git identity per process | The process environment, then the global git config (`crates/signex-library/src/git_identity.rs:19-21, 34-57`) | Every member's commit carries one person's name. |
| Process-wide per-person and per-session state | See D16 | One member's data reaches another member, or another trust domain. |
| Leases have no holder | The lease hook asks with a path and an edit kind only (`crates/signex-app/src/extension/lease.rs:30-36`). The board engine's `check_lease` allows every command (`crates/signex-engine/src/pcb/engine.rs:235-243`). | Nothing says who holds what. |
| Cell trust answers are one person's | Answers are kept by path with the person's preferences (`crates/signex-notebook/src/cell/trust.rs:144-154`). | One person's answer would cover another person's run. |

Admission has not landed yet:
- `signex-io` exports only `ContentHash`, `Reply`, `Lost` and `Unsupported` (`crates/signex-io/src/lib.rs:9-10`).
- No `EffectScope`, `OriginClass`, `CallContext` or `Confine` type exists in `crates/`.
- ADR-0006 lands them with admission, before 5a (l.913–914).

That PR is the cheapest place to make them carry a subject.

## Decisions

### D1. One authoritative core per project session

*Decided 2026-12-08 (Hakan).*

- **One instance per session.** A shell that serves several people runs one core instance per open project session. That instance serves every member and their agents, and the members co-edit on it in real time. This replaces ADR-0006 l.380.
- **Terms.**
  - A *session* is one open project in one core instance.
  - A *member* is an acting user whom the shell's policy source has admitted to the session (D6).
  - A desktop session has one member.
- **Sync between instances.** Two instances never share a session. Another instance, such as a clone on a desktop or another session, syncs through git (ADR-0007 D3). The remote origin of ADR-0007 D6.4 is for that sync only.
- **Leases.** Leases protect regions inside a session (D11). Which documents need a lease before a write is an input from the shell's policy source. The desktop names none.

### D2. Read the whole project, write per document

*Decided 2026-12-08 (Hakan).*

- **The rule.** A member reads the whole project. Write access is per document, by `StoreKey` prefix. There are no per-object permissions; leases protect regions.
- **Why.** The netlist, ERC, DRC, the BOM and search each combine every sheet. Read access per document would leak through those results, or would need different derived results per member, which is no longer one authoritative result.

### D3. A subject on every request

*Decided 2026-12-08 (Hakan).*

- **What a subject is.** A subject has four parts:
  - the origin class (`Person`, `Agent`, `Extension { id }`, `Service`);
  - the acting user;
  - the delegation chain (user → agent → extension);
  - the connection id.
- **The driving adapter stamps the subject from the transport**, never from request content.
  - A client's own name becomes a display label and keys nothing; today it keys modes and allowances.
  - The connection id is the key #3607 asks for.
- **Only the configurator stamps `OriginClass::Service`.** Each transport has a test proving that no request it carries can produce a `Service` subject.
- **Owed work, undo steps and effects carry their subject.** Admission and `perform` read no ambient current origin:
  - `with_origin`, `agent.origin` and `agent.serving` go (SS-1);
  - `Origin` loses `Default` (SS-0).
- **Membership check.** Before admission, the core checks the stamped acting user against the current membership.

### D4. The acting user is in `EffectScope` from admission PR A

*Decided 2026-12-08 (Hakan).*

- **`EffectScope { origin, confine }` lands in PR A (SS-0).** Its `origin` is an `OriginClass` plus the acting user.
  - This is an explicit amendment of ADR-0006 l.526, which on 2026-12-07 deferred the acting-user id to 5c.
  - There is no capability field: the capability is an input to admission, and adapters never decide permissions (D7).
  - `OriginClass::Service` is reserved. SS-6 decides which effects, if any, run under it.
- **The acting user is an opaque value.** The desktop's acting user is the default id, also when its person is signed in to any service. This record adds no sign-in to the desktop, and no sign-in changes what the core allows (ADR-0007 D2).
- **Routing.**
  - Driven adapters route `PersonalStore`, credentials, credential-derived caches and the git identity by acting user.
  - `RecoveryStore` routes by session, because a recovery copy belongs to the shared document.

### D5. `Confine { read, write }`

*Decided 2026-12-08 (Hakan).*

- **The type is closed.** `read` and `write` are each a non-empty set of `StoreKey` roots, and `write` must lie within `read`, checked at construction. There is no unconfined value: `WholeStore` is the store root the configurator bound.
- **Adapters check both parts.** Every read method is checked against `read`, every write method against `write`. Trunk's per-method rules stay on top: no write under a link, no FIFO or device, `.git`, the reserved `.signex/` (ADR-0006 l.529–531).
- **It lands in PR A and changes no behaviour.** On the desktop and the CLI, `read` and `write` are both today's one root set (ADR-0006 l.528; `crates/signex-cli/src/confine.rs:37`).
- **Write roots of an effect.** An effect's write roots are the acting user's writable prefixes from the ceiling admission used.

### D6. The ceiling and the shell's policy source

*Decided 2026-12-08 (Hakan).*

- **Who decides what.** The shell's policy source decides who may do what, and the core enforces it.
- **What the policy source hands in.** Flat data:
  - **a ceiling per member:** project read; the writable `StoreKey` prefixes; the capability groups (`signex_commands::capability::Capability`); the most trusting agent mode; and a session-wide flag;
  - **the membership** of the session.
  - There is no role, plan or account type (ADR-0007 D1). The ceiling type and its vocabulary live in `signex-commands`.
- **No ceiling means deny everything**, with the rule id `no-ceiling`.
- **`unrestricted()`.**
  - It is a named constructor next to the ceiling type. It gives project read, the store root as writable, every capability group, `full-auto` as the most trusting mode, and the session-wide flag.
  - The desktop, the CLI and the test boot pass it at construction, at epoch 0, so there is no window in which their person is denied.
  - The CLI's `--allow` and `--mode` keep narrowing a run as they do today.
  - Only configurator files named in a list file may call `unrestricted()`, on the pattern of `scripts/io-census/adapter-users.txt`, and a guard fails any other call.
- **Later changes are driving inputs.** Changes to membership or a ceiling arrive as ordered, journaled driving inputs from `OriginClass::Service`. Each carries an epoch that must be above the current one, or the input is refused. Every decision records the epoch it used. Apart from the epoch-0 start, ceilings are not configurator constants, and the core never pulls them through a port.
- **There is no `Authorizer` port.**
  - Ports are completion-style (ADR-0006 l.513).
  - S3 forbids blocking IO in the core (l.712).
  - A pull port answers from outside the journal, so a replay would not reproduce the decisions.
- **Two enforcement points:**
  - the shell's edge, which decides who may connect at all;
  - core admission, which decides per command.
- **ADR-0007 D7 is amended:** policy belongs to the shell's policy source, enforcement to the core.

### D7. Admission

*Decided 2026-12-08 (Hakan).*

- **One pure function** over closed, typed facts:
  - the **subject**;
  - the **action**: the catalog row flags (ADR-0006 l.524), the footprint class (D10) and the session-wide flag (D13);
  - the **resource**: the project, and the footprint's documents with their leases;
  - **consent**;
  - plus the current ceiling and membership, and the acting user's `Grants`.
- **Outcomes** are Allow, Ask or Deny, each with a rule id, and every decision is journaled. Deny overrides; the default is deny. In code, Deny is trunk's `PermissionVerdict::Refuse` (`crates/signex-commands/src/permission.rs:36-45`).
- **Only grant rules widen; every other rule narrows.**

  | Grant rules (may widen) | Narrowing rules |
  |---|---|
  | the ceiling holds the capability group | no ceiling (`no-ceiling`) |
  | the mode allows the permission class (D8) | not a member, or no project read |
  | a consent from the same acting user turns Ask into Allow | the row is unclassified |
  | a session allowance of the same acting user and connection | a person-only or self-escalation row from a subject that is not a person |
  | | a footprint document outside the writable prefixes |
  | | a footprint document leased by another holder |
  | | a session-wide command without the session-wide flag |
  | | a client claim stricter than the mode |
  | | an agent running cells in a session with more than one member |

- **Tests.** A golden table covers the whole closed fact space; the facts are projected to the finite values the rules read. A monotonicity property test checks that narrowing any input never moves an outcome up the order Deny < Ask < Allow.
- **Classification fails closed.** There is no fallback to `Read` (`capability.rs:133-134`). A command with no catalog row is denied, not passed (`app/agent/permission.rs:213`).
- **Policy is compiled, not data.** The core has no policy engine, no rule file and no rule supplied by a shell. The rules sit in `ports/admission` (ADR-0006 l.300) and the vocabulary in `signex-commands`.
- **Adapters handle claims, never permissions.** An adapter may parse a client's claimed rights (`claimed_rights`, ADR-0006 l.550) as a narrowing fact. It never defines or widens a permission.

### D8. Agents

*Decided 2026-12-08 (Hakan).*

- **An agent's rights are its acting user's rights.** The user's ceiling is the agent's ceiling.
- **The mode decides Allow or Ask.** Each user keeps one mode per project in their own `Grants` (ADR-0006 l.537), clamped to the ceiling's most trusting mode. The wire names stay as they are, so `prefs.json` and `--mode` keep working (`crates/signex-commands/src/permission.rs:12-23, 51-59`; verdicts at l.82-92):

  | Label | Wire name | Read | Edit | Disk write |
  |---|---|---|---|---|
  | Plan | `plan` | Allow | Refuse | Refuse |
  | Manual (default) | `manual` | Allow | Ask | Ask |
  | Auto-edit | `auto-edit` | Allow | Allow | Ask |
  | Full auto | `full-auto` | Allow | Allow | Allow |

- **Only the agent's own acting user answers its Ask.** On the desktop there is one user, so every window of that user still answers (`docs/DECISIONS.md:1934`).
- **No self-escalation, even in `full-auto`.** An agent cannot:
  - change its own mode;
  - answer its own Ask;
  - write `Grants` or user config (`allow.rs:64-66`);
  - add trusted library origins;
  - turn on "agents may run cells".
- **Running cells is its own grant** (`Capability::RunCells`, `capability.rs:36-38`).
- **Effective rights are min(user ceiling, mode, client claim).** Capability sets intersect and modes take the stricter (`permission.rs:68-73`; trunk already narrows by the mode a client asks for, `app/agent/permission.rs:116-126`). A claim only ever narrows.
- **Network read is a person's grant** in `Grants`, not a self-claim. No catalog command reaches the network on the channel today (`allow.rs:199-202`).
- **Consent.** Consent turns Ask into Allow only when it comes from the same acting user. "Allow for this session" (`app/agent/permission.rs:351-356`) becomes a consent kept per acting user, connection and permission class.

### D9. Owed work and revocation

*Decided 2026-12-08 (Hakan).*

- **Owed work is fully re-admitted** before it runs, under its issuing subject and that subject's current ceiling. This applies to every origin.
- **Revocation takes effect at the next admission point.** Revocation means a new ceiling or a new membership.
- **Writes already in flight complete.** A write already handed to `perform` completes through temp and rename (ADR-0006 l.571).
- The rule lands red test first (SS-0).

### D10. Write footprint

*Decided 2026-12-08 (Hakan).*

- **Each catalog row declares a footprint class:** the named document; the named document plus its linked board; or the whole project.
- **Admission requires write access** on every document in the footprint, and no other holder's lease on any of them.
- **After `execute`, the core checks** that the changed documents are a subset of the admitted ones. If not, it rolls back the whole command as one unit, as its undo group is one unit (ADR-0006 l.667), and reports it with a rule id.

### D11. Leases and fencing

*Decided 2026-12-08 (Hakan), except where marked.*

- **Project lease.** `ProjectLease` (ADR-0006 l.484) holds the project for one core instance.
  - It returns an epoch, a fencing number. Every `DocumentStore` write carries the epoch, and the store refuses a write with a stale one. The library's row lock works the same way: every write carries the lock id (`x-signex-lock`), and the server refuses a write from anyone else (`crates/signex-library/src/adapters/database/edit_lock.rs:1-13, 29-35`).
  - The core renews the lease through a declared wake-up (ADR-0006 l.397).
  - When the lease is lost, the core goes read-only and notifies every subject. Writes still in flight carry the old epoch; the store refuses them, and they complete as failures.
- **Document leases.** Inside a session, the core enforces leases, each with a holder.
  - A write to a leased document by anyone other than the holder is denied with a rule id.
  - Which documents need a lease comes from the shell's policy source. The desktop names none.
  - The extension lease hook gets the subject (SS-7).
- **The desktop keeps several windows.** Its `ProjectLease` adapter maps to today's registry lock: shared among the windows, exclusive for a headless run, never both (`crates/signex-app/src/app/agent/registry.rs:270-289`). The epoch does not change while the lock is held, so behaviour does not change. Excluding a second writing instance applies only to a shell that serves several people.
- *This record's choice:* the fencing value is a parameter of the first `DocumentStore` write method (5a), with the desktop's constant value, so that method's signature does not change at SS-7.

### D12. Undo v1: the top step is mine

*Decided 2026-12-08 (Hakan).*

- **The rule.** Undo and redo of a document act only when the top step of the stack they pop was recorded under the requester's acting user.
  - Steps by the user's own agents count as the user's, so a person's undo still undoes their agent's steps.
  - An agent's `revert` is limited to steps of the same acting user, never another person's.
- **Refusals.** Every refusal names the acting user who owns the top step.
- **Undo and redo count as writes.** They need write access and the lease.
- **Undo and redo stay person-only on the agent channel** (`allow.rs:15-18`).
- **Selective undo** gets its own ADR (ADR-0007 D6.6).
- **On the desktop,** every step is the one user's, so undo does not change.

### D13. Session-wide commands, no dialog gating, a time budget

*Decided 2026-12-08 (Hakan), except where marked.*

- **Session-wide commands need the ceiling's session-wide flag:** branch switch, Save All, project settings, rules and project move.
- **No dialog gates a core command** (ADR-0006 l.390). A confirmation travels as an argument or as `consent`.
- **`execute` has a time budget, and long work must be a compute effect** (ADR-0006 l.411).
- *This record's reading:* the core reads no clock (S3, l.717), so the shell measures the time, and a CI bench over reference projects fails any row that goes over budget.

### D14. Running code

*Decided 2026-12-08 (Hakan).*

- **Location never grants a run; only a person's answer for exactly these inputs does.**
- **The desktop does not change.**
  - A notebook's location only decides whether the outside-project question is asked (`crates/signex-notebook/src/cell/trust.rs:161-166`).
  - The project's first-run question still applies, bound to the hash of exactly the run's cells and helpers (`trust.rs:168-179, 186-210`).
- **Answers move into the acting user's `Grants` at 5e** (ADR-0006 l.537), keyed by acting user, project and that hash. Only the acting user who runs the cells can answer.
- **Agents and cells.** `RunCells` is its own grant (D8). An agent may not run cells in a session with more than one member (v1).
- **Extensions.** Extension work without an acting user cannot write. Which extensions a shell installs is its configurator's choice (ADR-0006 H6).

### D15. Diagnostics, provenance and git

*Decided 2026-12-08 (Hakan).*

- **Diagnostics go to the subject that caused them.**
- **Provenance** records the acting user, the delegation chain, the rule id and the ceiling epoch. It is where an agent's part in a change is recorded.
- **Git.**
  - The author is the acting user's own identity, resolved in the `VersionRecorder` adapter.
  - For the default id, resolution is today's: environment, then git config (`git_identity.rs:19-21, 34-57`).
  - For any other acting user there is no fallback to the process environment or the global config: the commit fails with "identity not configured".
  - An agent is never the author. The committer is the author (ADR-0007 D4 unchanged).
  - There are no co-author lines in v1.

### D16. Process-wide state

*Decided 2026-12-08 (Hakan).*

- **A shell must not host cores of different trust domains in one process until the S2 statics baseline is empty.**
- **Process-wide state found so far.** This is not a census; the SS-3 ratchet is.

  | Static | Where | Holds |
  |---|---|---|
  | `DIAGNOSTIC_ENTRIES` | `crates/signex-app/src/diagnostics.rs:488` | the Messages ring |
  | `SESSIONS` | `crates/signex-library/src/distributors/digikey.rs:122`, keyed `client_id@token_url` (l.201) | OAuth sessions and refresh tokens, shared by every user of one client id |
  | `HEADLESS_ORIGIN_TRUST` | `crates/signex-app/src/library/database_mounts.rs:188` | trusted library origins |
  | `CAP_HEIGHT_RESOLVER`, `ADVANCE_RESOLVER`, `FAMILY_RESOLVER` | `crates/signex-types/src/font.rs:77, 90, 199` | font resolvers, where the first registration wins |
  | `NEXT_REVISION` | `crates/signex-engine/src/lib.rs:385` | the revision source of every engine |
  | `STATE` | `crates/signex-app/src/config_root.rs:123` | the folder holding `prefs.json`, `distributors.toml` and `global_libraries.toml` |

- **The S2 ratchet widens** (ADR-0006 l.770) from the `DOMAIN` crates and `app/core/` to the `signex-app` modules a shell that serves several people links, named in the ratchet's list file. No script on trunk implements the S2 ratchet yet.

### D17. The desktop is the degenerate case

*Decided 2026-12-08 (Hakan).*

What stays the same on the desktop:
- one subject with the default id, also when signed in;
- `unrestricted()` at epoch 0;
- the same modes;
- every window answers;
- undo;
- notebook trust;
- the git identity;
- several windows on one project.

The observable changes are listed under "Consequences". Each one gets its own `docs/DECISIONS.md` row.

## Alternatives considered

| Alternative | What it offers | Why not |
|---|---|---|
| (a) One instance per person, synced by CRDT or OT | Offline-first; no shared process | Merges converge, but not to valid designs. Two people annotate and both take R12. A deleted wire meets a new connection, giving a split or a short nobody drew. Sheet entries and sheet pins diverge across the hierarchy. These rules live in the engine, so a merge outside the engine cannot keep them. |
| (b) Check-out only | Simple | No real-time co-editing. Leases stay as the region guard (D11). |
| (c) Read access per document | Finer secrecy | Leaks through the netlist, ERC, DRC, the BOM and search, or needs derived results per member (D2). |
| (d) An `Authorizer` pull port | Live answers | Against N10 and S3; replays stop reproducing decisions (D6). |
| (e) A policy engine and policy data in the core | One mechanism for every shell | A shell or an adapter could widen rights. No closed fact space to test. Carries a service's relationship model into the core, against ADR-0007 D1. |
| (f) A policy input at boot instead of `unrestricted()` at construction | One path for every shell | A window in which the person is denied, and the desktop would depend on an input path it does not need. |
| (g) Keep the ambient origin (`with_origin`) | No threading work | Owed work, effects and undo steps outlive the call; a panic leaves it set; members interleave. |
| (h) Acting user at 5c (ADR-0006 l.526) | A smaller PR A | Effects added between admission and 5c would ship without the acting user. `PersonalStore` (5e) and credential routing would have no key. |
| (i) One confine root set, with per-method write rules in the adapters | No new type | Cannot say "read the whole project, write these documents" without an adapter holding each member's write prefixes, which is policy in an adapter. |
| (j) Several trust domains per process now | Higher density | The statics of D16 leak across them. |

## Slices

They land one PR at a time. Each slice can be reverted by reverting its PR. The stop rule for every slice: stop and come back to the maintainers if the exit check fails, or if a desktop behaviour test must change in a way "Consequences" does not list. The gate column is *this record's ordering* against the ADR-0006 slices.

| # | What ships | Exit check | Gate |
|---|---|---|---|
| SS-0 | Admission PR A: input shaped as a subject; the acting user in `EffectScope` (amends ADR-0006 l.526); `Confine { read, write }` with write within read, no behaviour change; the ceiling type with `unrestricted()` and its guard on listed callers; no ceiling denies with `no-ceiling`; the desktop, CLI and test boot pass `unrestricted()` at epoch 0; only the configurator stamps `Service`, with a test per transport; decisions with rule ids; classification that fails closed; owed work re-admitted, red test first; `Origin` without `Default`; a ratchet on the ambient `agent.origin` and `agent.serving` reads | (1) `Origin` has no `Default`. (2) The red test passes on the head and fails on the base: owed agent work issued under `auto-edit` is denied when the mode drops to `plan` before it runs. (3) An unclassified row and a command with no catalog row are each denied. (4) A core built with no ceiling denies every command with `no-ceiling`. (5) A call of `unrestricted()` from an unlisted file fails the guard. (6) No transport test can produce a `Service` subject. (7) The golden table and the monotonicity property test pass. (8) The ambient-read ratchet runs in CI. (9) The existing `agent::tests::permission` and `signex-commands` permission tests pass unchanged. | after Caner's ack; before 5a (ADR-0006 l.913) |
| SS-1 | The subject threaded through driving calls, owed work, undo steps and effects; modes and allowances keyed by connection id | The ratchet count is 0, and `with_origin`, `agent.origin` and `agent.serving` are gone. #3607 is closed. | before slice 6 |
| SS-2 | Routing per user: `PersonalStore`, credentials, credential-derived caches, git identity; `RecoveryStore` per session; the distributor session static moves into the adapter, keyed by the credential's owner; the git rule of D15 | A two-user test on `signex-io-memory`: B cannot see A's `Settings`, `Grants` or credential-derived entries. A commit B triggers carries B's identity. A user other than the default id with no identity fails with "identity not configured". `rg 'static SESSIONS' crates/signex-library` has no hits. | per port: 5c (git), 5e, S-L |
| SS-3 | The statics of D16 emptied; the S2 ratchet widened | The baseline is empty for its scope. A two-session test in one process shows no diagnostics, trust, revision or config root crossing between sessions. | after SS-2; the font resolvers go with N4 (5b) |
| SS-4 | A footprint class on every catalog row; the check after `execute` | Every row declares a class in a golden column. A command that changes a document outside its footprint is rolled back and reported. The census for open question 1 is in the PR. | per area, with slice 6 |
| SS-5 | Provenance with the acting user; undo v1 | `query_provenance` returns the acting user, delegation chain, rule id and epoch. B's undo when A's step is on top is denied, naming A. A person undoes their own agent's step. An agent's `revert` of another person's step is denied. The desktop undo tests pass unchanged. | after SS-1 |
| SS-6 | Membership and ceiling inputs from `Service`, with an epoch; the core's reactions | Lowering a ceiling refuses the member's parked asks, denies their owed work at the next admission, ends their agent sessions and releases their leases. A stale epoch is refused. A write in flight completes. A journal replay gives the same decisions. | after SS-0 |
| SS-7 | `ProjectLease` with a fencing epoch; renewal by wake-up; read-only on a lost lease; the desktop adapter on the registry lock; document leases enforced by the core with a holder; the lease hook gets the subject | A write with a stale epoch is refused by the store. A lost lease makes the core read-only and notifies every subject. Two desktop windows still open one project, and a headless run is still refused while they do. A non-holder's write is denied with a rule id. `EditRequest` carries the subject, and the extension `API_VERSION` is bumped. | after SS-1; `ProjectLease` per the port table |
| SS-8 | Session-wide commands behind the flag; the time budget; no dialog gating | The five commands are denied without the flag. Each runs with its confirmation passed as an argument. The CI bench runs against the budget. | after slice 6 |
| SS-9 | Running code where several people share a session | Trust is keyed by acting user, project and input hash, and another member's answer does not start my run. An agent's `run-cells` in a two-member session is denied. Extension work without an acting user cannot write. | after S-L and S-N |

## Changes to other records

The PR that lands this record adds a "proposed" pointer under each item below, and an "Amended" header line to ADR-0006 and to ADR-0007. If this record is not accepted, the pointers and the header lines are removed.

**ADR-0006**

1. **l.374.** `query` takes a `CallContext`. A query is admitted for membership and project read, and its diagnostics go to its subject.
2. **l.377.** `consent` is defined. It is none, or one answered Ask: its ticket, the answering subject and the epoch. It turns Ask into Allow only when the answering subject is a person with the request's acting user and the ticket names this request. A session allowance is a consent kept per acting user, connection and permission class.
3. **l.378.** Added: only the configurator stamps `OriginClass::Service`, and the core checks the acting user against the membership.
4. **l.380, "One owner per instance."** Replaced by D1 and D4. One core per project session; per-person ports route by acting user and `RecoveryStore` by session. The desktop is the case of one member.
5. **l.483, `DerivedCache`.** Credential-derived data is keyed by the credential's owner.
6. **l.525–526.** `EffectScope { origin, confine }` carries the acting user from PR A. This amends the 2026-12-07 decision at l.526 that deferred the acting user to 5c. There is no capability field, and `OriginClass::Service` is reserved.
7. **l.528.** `Confine { read, write }`, with write within read and no unconfined value. Adapters check reads and writes per method (D5).
8. **l.602.** All owed work is fully re-admitted under its issuing subject and that subject's current ceiling (D9).
9. **l.686 and H2 (l.693–697).** The adapter that owns a shared instance fans events out per member.
   - Document events go to every member, because read access is the whole project.
   - Diagnostics, asks and refusals go only to the subject that caused them.
   - An event caused by another member never moves my view.
   - Enforcement is decided here; policy and presence stay with the shell.
10. **l.770, the S2 ratchet.** Its scope widens to the `signex-app` modules a shell that serves several people links. It also qualifies l.273 ("A hosted server shell may run many core instances"): instances of different trust domains share a process only once the baseline is empty (D16).

**ADR-0007**

1. **D4** (l.57–67).
   - Leases are enforced by the core, with a holder and a fencing epoch (D11), not advisory.
   - The author is the acting user's own identity, never an agent; the committer is the author, as before.
   - An agent's part in a change is recorded in provenance (D15).
2. **D6.4** (l.98–99). The remote origin is for sync between instances only.
3. **D6.6** (l.101). Undo v1, "the top step is mine" (D12), is the interim rule until the selective-undo ADR.
4. **D7** (l.103–111). Policy belongs to the shell's policy source, enforcement to the core (D6). D1 still holds.

**`docs/DECISIONS.md:1934`.** In a session with more than one member, only the agent's acting user answers its Ask, and modes and allowances are kept per connection (#3607). On the desktop the row stands.

## Open questions

1. **How fine the footprint classes are.** Three classes may be too coarse, for example for annotate or back-annotation. **Recommendation:** SS-4's first PR runs a census of the catalog, and a class is added only where a real row needs it.
2. **Memory cost of snapshot undo when one instance holds many members' documents.** **Recommendation:** measure snapshot size per document kind on a reference project, and cap history depth per instance. Inverse deltas belong to the selective-undo ADR.
3. **The subject of core wake-ups:** the autosave sweep, the external-change poll and lease renewal. **Recommendation:** `OriginClass::Service`, admitted only by narrow grant rules for recovery copies and lease bookkeeping, never for document writes.
4. **Lease holder.** **Recommendation:** the holder is an acting user, so that user's agents work under the lease, consistent with D12. Within one user, the revision checks (`if_revision`) settle conflicts.
5. **Journal volume.** A drag journals one decision per command. **Recommendation:** journal every decision that is not Allow, and every decision for a subject that is not a person. For a person's Allow, record the rule id on the undo step and in provenance.

## Consequences

- **Admission is the one place where a command's rights are decided, per subject.** A shell's policy reaches the core only as data.
- **Observable desktop changes,** each with its own `docs/DECISIONS.md` row:
  - Modes and allowances are kept per connection (#3607), and a client's name keys nothing. A client that reconnects starts on the project's mode.
  - Network read is a person's grant. Nothing observable changes today (`allow.rs:199-202`).
  - Unclassified rows are denied. Only extension rows can be affected, and extension commands are already closed on the agent socket (`allow.rs:72-73`).
- **The core is only as current as the last policy input.** The shell's edge must drop a revoked member's connections itself.
- **A command over several documents** must roll back as one unit; a failed rollback is reported as a failure.
- **SS-7 changes the extension lease API** (`EditRequest`) and bumps `API_VERSION`.
- **The shells pay the fan-out;** the core still publishes nothing (ADR-0006 epic D12).

## References

- ADR-0006:
  - "Driving ports" (l.370–390)
  - "Driven ports" (l.392–412)
  - the port table (l.475–495)
  - "The effect contract" (l.507–518)
  - "Admission and confine" (l.520–531)
  - "Personal settings and grants" (l.533–550)
  - "Events are a return value, not a bus" (l.596–602)
  - "Core and adapter state" (l.682–718)
  - "Enforcement" (l.746–775)
  - "Slice gates" (l.911–918)
- ADR-0007: D1, D2, D3, D4, D6, D7
- ADR-0003: D1, D3, D4, D5
- `docs/DECISIONS.md` (2026-12-06, l.1934); `docs/AGENT_SOCKET.md`, "Permission modes"
- Issues: #2253, #2274, #3065, #3076, #3250, #3301, #3320, #3411, #3607, #1923, #2977, #2326
