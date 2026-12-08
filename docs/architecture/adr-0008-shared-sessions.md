# ADR-0008 — Shared sessions: one authoritative core per project session, a subject on every request

- **Status:** Proposed. It records maintainer decisions of 2026-12-08 (Hakan), marked *decided 2026-12-08*. Items marked *this record's choice* are not maintainer decisions; review settles them. Revised on 2026-12-08 after review on #3694.
  - Acceptance needs Caner's ack on the reversal of the earlier collaboration design (see "What this reverses"). That design is kept in a hosting service's private record.
  - SS-0a (types only, no behaviour change) may land before acceptance. SS-0b and every later slice wait for acceptance.
- **Scope:** how one application core instance (ADR-0006) serves several people and their agents in one open project session. It covers:
  - who a request comes from;
  - what admission decides;
  - what a shell's policy source hands in;
  - what the adapters route per person;
  - how the desktop stays the case of one person.
- **Builds on:**
  - [ADR-0006](adr-0006-application-core.md): driving and driven ports, admission and confine (N12), `PersonalStore` (N11), S1–S4.
  - [ADR-0007](adr-0007-cloud-boundary.md): D1, D2, D3, D4, D6, D7.
  - [ADR-0003](adr-0003-deferred-work-and-consistent-history.md): D1, D2, D3, D4, D5.
- **Amends:**
  - ADR-0003 D3, by pointer.
  - ADR-0006 l.273, l.374, l.377, l.378, l.380, l.483, l.525, l.526, l.528, l.537–550 (N11), l.602, l.686, H2 (l.693–697), l.728, l.770 and l.913.
  - ADR-0007 D4, D6.4, D6.6 and D7.
  - `docs/DECISIONS.md` l.1934 and l.1936, for sessions with more than one member.
  - See "Changes to other records".
- **Relates to:** #2253 (`Origin`), #2274 (permission modes), #3065 (`network-read`), #3076 (document lease hook), #3194 (settle), #3250 (user config off the channel), #3301, #3320, #3411 (row edit locks), #3577 (draft before an agent's edit), #3607 (mode per connection), #1923 (confine), #2977 (cells), #2429 (caller-minted ids), #2326 (epic)
- **Tracking:** named by the PR that lands this record.
- **Code change:** none. This record only.

Trunk references are to `17906647b` (2026-12-08). ADR-0003, ADR-0006 and ADR-0007 line numbers are those of that commit.

## Context

ADR-0006 binds one person to one core instance: "A core instance has one owner. … An instance that serves several people needs its own ADR" (ADR-0006 l.380). ADR-0007 D7 leaves "multi-user editing, presence and authorisation" to the service that hosts the core (ADR-0007 l.110). A shell that serves several people now needs them, and their agents, to edit one project together in real time. The hosting service is the first such shell.

This record is the ADR that l.380 asks for. It decides two things:
- where authorisation splits between a shell's policy source and the core;
- what the core must carry so one instance can serve several people without one person's rights, data or identity reaching another.

Every rule is written so that the desktop is its degenerate case: one subject and an unrestricted ceiling.

A hosting service's private record holds four things that are not part of this record: how that service maps its members, roles and plans to the values below; how it runs its sessions; how it places its processes; and how this record compares with its earlier collaboration design.

Trunk assumes one person in these places:

| Assumption | On trunk | Why it breaks with several people |
|---|---|---|
| The source of a command is ambient state, set for one call | `Signex::with_origin` swaps `agent.origin` and puts it back; "A panic is not covered" (`crates/signex-app/src/app/agent/origin.rs:9-16`). `agent.serving` marks that an agent request is running (`app/agent/state.rs:36-38`). About 20 production sites touch `agent.origin`, and about 45 read `agent.serving` (41 outside every file named for tests; ast-grep `$X.agent.origin`, `$X.agent.serving`). | Owed work, effects and undo steps outlive the call, and members' calls interleave. |
| A forgotten stamp is the person | `Origin` derives `Default`, with `#[default] Person` (`app/core/origin.rs:7-11`). ADR-0006 l.378 says it has none. | The default is the most trusted origin. |
| Request content picks a permission key | The pid comes from the transport (`app/agent/handler.rs:492`); the client name comes from the request (`handler.rs:672-677`). Together they key modes and allowances (`app/agent/permission.rs:35-37, 75-89`). | A client chooses its own key. |
| A write can be classified as a read | `capability_of` derives a capability for every row, and its last arm is `Read` (`crates/signex-commands/src/capability.rs:122-136`). Only 39 of the 647 catalog rows name one. A row that writes something other than a document, without `mutates_doc`, derives as `Read`. The permission gate also passes a command that has no catalog row (`app/agent/permission.rs:213`); today the allowlist, which runs first, refuses unknown ids (`allow.rs:111-116`). | A non-document write can be admitted as a read. |
| An agent grants itself network access | `network_refusal` reads the request's own `grants` (`app/agent/allow.rs:159-171`) | A self-claim widens rights. |
| One person's modes and answers | The mode per project is in `prefs.json`, keyed by project path (`app/agent/permission.rs:75-77`). "An answer in any window answers it"; modes are per client process (`docs/DECISIONS.md:1934`). | It is unclear whose mode applies and whose answer counts. |
| One git identity per process | Environment, then repo config, then global config (`crates/signex-library/src/git_identity.rs:13-15, 19-21, 34-57`) | Every member's commit carries one name. |
| Rules that assume one actor | A drag batch rewinds to its anchor, and a rejected solve restores its redo stack and dirty flag (ADR-0003 l.89-90). One actor's unfinished change is settled before the next command (ADR-0006 l.728, #3194). The person's draft lands as its own step before an agent's edit (`docs/DECISIONS.md:1936`, #3577). | One member's rewind, settle or draft landing changes another member's work. |
| Process-wide state | See D16 | Data crosses members or trust domains. |
| Leases have no holder | The lease hook asks with a path and an edit kind only (`crates/signex-app/src/extension/lease.rs:30-36`). `check_lease` allows every command (`crates/signex-engine/src/pcb/engine.rs:235-243`). | Nothing says who holds what. |
| Cell trust answers are one person's | Answers are kept by path with the person's preferences (`crates/signex-notebook/src/cell/trust.rs:144-154`). | One person's answer would cover another person's run. |

Admission has not landed:
- `signex-io` exports only `ContentHash`, `Reply`, `Lost` and `Unsupported` (`crates/signex-io/src/lib.rs:9-10`).
- No `EffectScope`, `OriginClass`, `CallContext` or `Confine` type exists in `crates/`.

## What this reverses

The earlier collaboration design was op-based: engine commands as ops, merged per field, with advisory leases, local undo and offline work. Each of its invariants, as this record treats it:

| Earlier invariant | Here | Why |
|---|---|---|
| Co-editing works offline | **Dropped** for live sessions | A member is connected to the session's instance. Offline work is a separate instance that syncs through git (D1). One authoritative result needs one instance. |
| Edits apply locally, with no round trip | **Changed** | In a session, every edit is a round trip to the session's instance. A desktop instance keeps local latency. |
| The code every build ships carries no multi-user mechanism | **Changed** | Subjects, ceilings, membership, leases and per-member undo are generic core mechanisms in every build, and the desktop is the case of one member. **Kept:** no account, plan, role, licence or entitlement type, and no behaviour that depends on a plan (ADR-0007 D1, D2). |
| A hosting service is a sync target, not the source of truth | **Changed** while a session runs | The session's instance is the source of truth. **Kept** between sessions and instances: git history (ADR-0007 D3). |
| Undo is local, never shared | **Changed** | Undo is per document in the shared instance, limited to the requester's own top step (D12). Selective undo comes later (ADR-0007 D6.6). |
| Presence, cursors and comments | **Kept** outside the core | They belong to the shell. The core carries none of them. |
| Engine commands as ops in a server-ordered log, replayed by every client (ADR-0007 D6.1–D6.3 prepared for it) | **Deferred**, not rejected | The session's instance is the server that orders and validates commands; client replicas are a later relaxation. Their preconditions are not met yet: caller-minted ids (#2429 part 2 is open), per-object deltas in `CoreOutput` (D6.3), and a revision source per instance (D16). |

## Decisions

### D1. One authoritative core per project session

*Decided 2026-12-08 (Hakan).*

- **One instance per session.** A shell that serves several people runs one core instance per open project session. That instance serves every member and their agents, and they co-edit on it in real time. This replaces ADR-0006 l.380.
- **Terms.**
  - A *session* is one open project in one core instance.
  - A *member* is an acting user whom the shell's policy source has admitted (D6).
  - A desktop session has one member.
- **Desktop instances.** Several desktop processes may hold one project at once, as today.
  - The registry lock is shared among windows and processes, and exclusive only for a headless run (`crates/signex-app/src/app/agent/registry.rs:270-289`).
  - Each desktop process is its own one-member session. Their writes meet through today's compare-and-swap on content (ADR-0006 l.572), not through a shared session.
  - Excluding a second writing instance (D11) applies only to a shell that serves several people.
- **Sync between instances is git** (ADR-0007 D3).
  - A git merge is a step a person runs and reviews, not a live merge.
  - A change from another instance reaches a live core only as an external change (D21), never silently.
  - The remote origin of ADR-0007 D6.4 is for this sync only.

### D2. Read the whole project, write per document

*Decided 2026-12-08 (Hakan), except where marked.*

- **The rule.** A member reads the whole project. Write access is per document, by `StoreKey` prefix. There are no per-object permissions.
- **Why.** The netlist, ERC, DRC, the BOM and search each combine every sheet. Read access per document would leak through them, or would need derived results per member.
- **How a prefix matches.** By whole path components, under ADR-0006's one case fold (l.569). So `sheets/a` covers `sheets/a/x.snxsch` but not `sheets/ab.snxsch`. A save makes its temp file in the target's own folder (ADR-0006 l.571), so the temp file is inside every prefix that covers the target.
- **Check results are session state.** ERC and DRC results (ADR-0006 `checks/`, l.316) go to every member. The Messages lines a run produces are diagnostics (D15).
- **One result for everyone** (*this record's choice*). In a session with more than one member, a value that changes what the core computes, stores or checks for the project is session-scoped:

  | Kind | Scope in a session with more than one member |
  |---|---|
  | `Settings` (`CoreSettings`) | A field that changes a computed result or a core rule (such as the autosave interval or the live ERC debounce) is session-scoped and set by a session-wide command. Other fields are per user. |
  | `LibraryMounts` | Only the project's own libraries resolve; members' personal mounts are not read. |
  | `RuleProfile` | A profile reaches checks only once applied to the project's rules by a session-wide command. |
  | `DistributorPreferences` | Per user. Prices and stock read through a member's credentials are that member's results, not session state. |
  | `Grants`, `Snippet`, `Template`, `ChecklistTemplate` | Per user |

  SS-2 adds a golden list that classifies every kind and every `CoreSettings` field.

### D3. A subject on every request

*Decided 2026-12-08 (Hakan).*

- **What a subject is.** A subject has four parts: the origin class (`Person`, `Agent`, `Extension { id }`, `Service`), the acting user, the delegation chain (user → agent → extension) and the connection id.
- **The driving adapter stamps it from the transport,** never from request content. A client's own name is a display label and keys nothing. The connection id is the key #3607 asks for.
- **`Person` is bound to a transport.**
  - A transport stamps `Person` only for a person-class credential.
  - An agent connects with a separate, delegated credential class, which is stamped `Agent`, with the delegating user as its acting user.
  - On the desktop, only the window's own input is a person transport. The agent socket and the CLI stamp `Agent` today (`handler.rs:492`, `headless.rs:515`).
  - Each transport has a test that no agent credential and no request content produces `Person`.
- **`Service` is bound to a handle.**
  - The configurator creates one handle that cannot be forged (a type with no public constructor) and gives it only to the policy adapter and the timer adapter. Only a call that presents it is stamped `Service`.
  - `Service` is not a member, so the membership check does not apply to it. Its rights are exactly the `Service` rows of D7.
  - Each transport has a test that no request it carries produces `Service`.
- **Owed work, undo steps and effects carry their subject.**
  - Admission and `perform` read no ambient current origin. `with_origin`, `agent.origin` and `agent.serving` go (SS-1).
  - `Origin` loses `Default` (SS-0a).
- **Membership.** Every subject other than `Service` is checked against the current membership before admission.
- **Delegation narrows.** Rights are the narrowest along the chain, so an extension called by an agent cannot escape the agent's mode.

### D4. The acting user is in `EffectScope` from SS-0a

*Decided 2026-12-08 (Hakan).*

- **`EffectScope { origin, confine }`.** Its `origin` is an `OriginClass` plus the acting user, and it lands in SS-0a.
  - This amends ADR-0006 l.526, which on 2026-12-07 deferred the acting user to 5c.
  - It also drops the `capability` field of ADR-0006 l.525. The capability is an input to admission, and adapters never decide permissions (D7).
- **The acting user is an opaque value.**
  - The *default id* is a desktop, CLI and test value. It enters only through `unrestricted()` (D6). A policy snapshot that names it is refused, and the configurator of a shell that serves several people refuses it.
  - On such a shell, the acting user is the service's opaque internal id, never an identity provider's subject or an email.
- **Routing.**
  - Driven adapters route `PersonalStore`, credentials, credential-derived caches and the git identity by acting user.
  - `RecoveryStore` routes by session.

### D5. `Confine { read, write }`

*Decided 2026-12-08 (Hakan).*

- **The type is closed.** Each part is a non-empty set of `StoreKey` roots, and `write` must lie within `read`, checked at construction. There is no unconfined value; `WholeStore` is the store root the configurator bound.
- **Adapters check both parts.** Reads are checked against `read`, writes against `write`, and prefixes match as in D2. Trunk's per-method rules stay on top (ADR-0006 l.529–531).
- **It changes no behaviour.** The shape lands in SS-0a. On the desktop and the CLI, both parts are today's one root set (ADR-0006 l.528; `crates/signex-cli/src/confine.rs:37`).
- **Write roots of an effect.** An effect's write roots are the acting user's writable prefixes from the ceiling admission used.

### D6. The ceiling and the shell's policy source

*Decided 2026-12-08 (Hakan).*

- **Who decides what.** The shell's policy source decides who may do what; the core enforces it.
- **What it hands in.** Flat data:
  - a **ceiling per member**: project read; the writable `StoreKey` prefixes; the capability groups; the most trusting agent mode; and a session-wide flag;
  - the **membership**.
  - There is no role, plan or account type (ADR-0007 D1). The types live in `signex-commands`.
- **No ceiling means deny everything,** with the rule id `no-ceiling`.
- **`unrestricted()`.**
  - It is a named constructor next to the ceiling type. It gives project read, the store root as writable, every capability group, `full-auto` as the most trusting mode, and the session-wide flag. It always comes with the membership `{default id}`.
  - The desktop, the CLI and the test boot pass it at construction, so there is no window in which their person is denied. The CLI's `--allow` and `--mode` still narrow a run.
  - Only configurator files named in a list file may call it, on the `scripts/io-census/adapter-users.txt` pattern. A guard fails any other call.
- **Later changes are full snapshots.**
  - Every policy input carries the whole membership and every member's ceiling, numbered by a *policy epoch*. The newest snapshot wins.
  - A snapshot whose policy epoch is not above the current one is refused, and the refusal is sent back to the policy source as an output to the handle's holder.
  - **Why snapshots rather than per-member epochs:** a reordered or lost input can never leave stale rights in place, because the next snapshot restates everyone. Per-member epochs would still need one ordering for the member set itself (D19). Sessions are small, so snapshots are cheap.
- **Two counters, two names.** The *policy epoch* (here) and the *lease fence* (D11). There is no other "epoch".
- **There is no `Authorizer` port.**
  - Ports are completion-style (ADR-0006 l.513).
  - S3 forbids blocking IO (l.712).
  - A pull port would answer from outside the inputs, so the same inputs would not give the same decisions.
- **Two enforcement points:** the shell's edge, which decides who may connect and must drop a revoked member's connections, and core admission, which decides per command.
- **ADR-0007 D7 is amended:** policy belongs to the shell's policy source, enforcement to the core.

### D7. Admission

*Decided 2026-12-08 (Hakan).*

- **One pure function** over closed, typed facts:
  - the **subject**;
  - the **action**: the catalog row flags (ADR-0006 l.524), the explicit capability, the footprint class (D10) and session-wide (D13);
  - the **resource**: the project, and the footprint's documents with their leases;
  - the **consent** ticket;
  - plus the current ceiling and membership, and the acting user's `Grants`.
- **Outcomes** are Allow, Ask or Deny, each with a rule id. Deny overrides; the default is deny. In code, Deny is `PermissionVerdict::Refuse` (`crates/signex-commands/src/permission.rs:36-45`).
- **Only grant rules widen; every other rule narrows.**

  | Grant rules (may widen) | Narrowing rules |
  |---|---|
  | the ceiling holds the capability group | no ceiling (`no-ceiling`) |
  | the mode allows the permission class (D8) | more than one member before the gate opens (`multi-member-not-ready`, D19) |
  | a recorded answer from a `Person` of the same acting user, for this ticket and this request | not a member, or no project read |
  | a session allowance of the same acting user and connection | an unclassified row |
  | | a person-only or self-escalation row from a subject that is not a person |
  | | a footprint document outside the writable prefixes, or leased by another holder |
  | | a session-wide command without the session-wide flag |
  | | a client claim stricter than the mode |
  | | an agent running cells in a session with more than one member |
  | | an effect that exceeds its row's capability (`effect-exceeds-capability`) |

- **`Service` rows.**
  - `Service` may: apply a policy snapshot; write and remove recovery copies (autosave and eviction); renew, expire and release leases; and read for the external-change poll.
  - It never writes a document, saves, exports, commits or runs an editing command.
  - The golden table lists these rows explicitly.
- **Consent.**
  - An answer is recorded only from a `Person`-stamped `answer` call. A request carries only its ticket.
  - The core looks the ticket up and checks it against a hash of the request (command id, arguments and the named document's revision). A ticket is used once.
  - The request is then admitted again under the current ceiling. The recorded answer counts only if the answering acting user is the request's acting user.
  - A session allowance is recorded the same way. It is kept per acting user, connection and permission class until the connection closes, and it turns Ask into Allow, never past the ceiling.
- **Classification fails closed.**
  - A row is *unclassified* when its explicit capability column in the catalog golden file is empty.
  - SS-0b adds the column for every catalog row, pinning today's derivation row by row, and then removes the `Read` arm (`capability.rs:133-134`).
  - An extension row declares its capability in its registration (Extension API v2). Until then it keeps today's derivation, stays closed on the agent channel (`allow.rs:72-73`), and is denied in a session with more than one member.
  - A command with no catalog row is denied.
  - An effect whose kind exceeds its row's capability (a write from a `Read` row) is refused when issued. This closes the non-document write that derives as `Read`.
- **Journaling.**
  - Journaled: every decision that is not Allow, every decision for a subject that is not a person, and every policy snapshot.
  - A person's Allow is not journaled. Its rule id goes on the undo step and into provenance, so the desktop writes nothing per drag tick.
  - The same sequence of inputs gives the same decisions, and SS-6 tests that.
- **Tests.** A golden table covers the whole closed fact space, `Service` rows included. A monotonicity property test checks that narrowing any input never moves an outcome up the order Deny < Ask < Allow.
- **Policy is compiled.** There is no policy engine and no rule supplied by a shell. The rules sit in `ports/admission` (ADR-0006 l.300) and the vocabulary in `signex-commands`. An adapter may parse a client's claimed rights (ADR-0006 l.550) as a narrowing fact, and never widens a permission.

### D8. Agents

*Decided 2026-12-08 (Hakan).*

- **An agent's rights are its acting user's rights.** The user's ceiling is the agent's ceiling.
- **The mode decides Allow or Ask.** The mode per project is kept in the user's own `Grants` (ADR-0006 l.537), clamped to the ceiling. The wire names stay as they are (`permission.rs:12-23, 51-59`; verdicts at l.82-92):

  | Label | Wire name | Read | Edit | Disk write |
  |---|---|---|---|---|
  | Plan | `plan` | Allow | Refuse | Refuse |
  | Manual (default) | `manual` | Allow | Ask | Ask |
  | Auto-edit | `auto-edit` | Allow | Allow | Ask |
  | Full auto | `full-auto` | Allow | Allow | Allow |

- **Where an Ask goes.** An Ask goes to every `Person` connection of the agent's acting user, and only those connections can answer it (D7). On the desktop every window of the person answers, as today (`docs/DECISIONS.md:1934`).
- **No self-escalation, even in `full-auto`.** An agent cannot:
  - change its own mode;
  - answer its own Ask;
  - write `Grants` or user config (`allow.rs:64-66`);
  - add trusted library origins;
  - turn on "agents may run cells".
- **Running cells is its own grant** (`Capability::RunCells`, `capability.rs:36-38`).
- **Effective rights are min(user ceiling, mode, client claim, the rest of the chain)** (D3; `permission.rs:68-73`; `app/agent/permission.rs:116-126`).
- **Network read becomes a person's grant** in `Grants` (SS-2). That slice changes `a_network_command_needs_the_network_read_grant` (`allow.rs:179`). A test (`allow.rs:199-202`) pins that no catalog command reaches the network on the channel today.

### D9. Owed work and revocation

*Decided 2026-12-08 (Hakan).*

- **Owed work is fully re-admitted** under its issuing subject and that subject's current ceiling, for every origin.
- **Revocation takes effect at the next admission point.**
- **Writes in flight complete** through temp and rename (ADR-0006 l.571).
- **Effects already returned.**
  - An effect already returned to the runner runs, admitted under the policy in force when it was returned.
  - A chained effect, one returned by a later `complete` (such as a commit after its write), is admitted again before it is returned. So a revoked member's commit does not follow their last write; the write stands and the refusal is reported.
- **Fan-out.** From the snapshot that removes a member, the core addresses no event, diagnostic or Ask to them. Output already handed to the shell may reach them until the shell's edge drops the connection (D6).
- The rule lands red test first (SS-0b).

### D10. Write footprint

*Decided 2026-12-08 (Hakan).*

- **Classes.** Each catalog row declares one: the named document; the named document plus its linked board; or the whole project. A row with no declared footprint counts as the whole project.
- **Admission** requires write access on every document in the footprint, and no other holder's lease on any of them.
- **The check after `execute`.**
  - It compares the changed documents with the admitted ones.
  - Until the SS-4 census marks every row's class verified, it only reports, with a diagnostic and a journal line.
  - After that it rolls back the whole command as one unit (ADR-0006 l.667). If the rollback fails, it restores the snapshot taken before the command and reports both.

### D11. Leases and fencing

*Decided 2026-12-08 (Hakan), except where marked.*

- **Project lease.** On a shell that serves several people, `ProjectLease` (ADR-0006 l.484) holds the project for one instance.
  - It returns a *lease fence*, a number that only grows. A `Service` wake-up renews the lease (ADR-0006 l.397).
  - **What the fence covers:** every write a stale instance could still land. That means `DocumentStore` writes, `VersionRecorder` commits, `VersionRemote` pushes, `JournalSink` appends and `ArtifactSink` writes. The adapter refuses a stale fence, as the library row lock refuses a write without the current lock id (`x-signex-lock`; `crates/signex-library/src/adapters/database/edit_lock.rs:1-13, 29-35`).
  - **On a lost lease,** the core goes read-only, notifies every member, and writes each dirty document as a set-aside recovery copy keyed by the fence that wrote it. Set-aside copies are never evicted while they differ (ADR-0006 l.573), and they never overwrite another fence's copies, so they need no fence check. The next session offers them, and restoring one is session-wide (D13).
- **Document leases are mandatory in a session with more than one member.** Only the holder edits a document.
  - The holder is an acting user: a person and that person's agents.
  - There are acquire and release commands. *This record's choice:* the first admitted edit of an unleased document also acquires it.
  - A lease has a time-to-live, renewed by the holder's activity and the core's wake-up.
  - A lease is released by the release command, when the holder's last `Person` connection closes, on revocation, when its time-to-live runs out, or by a take-over command that needs the session-wide flag.
  - Release and take-over are boundary commands: they first settle the document's owed work and drafts as the holder's own steps (ADR-0003 D2).
- **Saving a document is a write.** A save of a document leased by another acting user is denied. Save All saves the documents the requester holds and the unleased dirty ones, and names each document it skipped with its holder. Autosave writes recovery copies, not documents.
- **Region, net and layer leases are not in v1.** With one holder per board, routing, zone and push-and-shove leases (ADR-0007 D4) are not needed. They come back with the relaxation in D20. SS-7 wires `check_lease` (`engine.rs:235-243`) to the document lease, so the holder check runs before every execute, undo and redo of a board.
- **The extension lease hook** (#3076) gets the subject in SS-7.
- **The desktop.**
  - The desktop's `ProjectLease` adapter maps to the registry lock (D1), with a constant fence. Behaviour does not change.
  - With one member, the desktop never needs a document lease.
- *This record's choice:* the fence is a parameter of the first `DocumentStore` write method (5a), with the desktop's constant value.

### D12. Undo v1: the top step is mine

*Decided 2026-12-08 (Hakan).*

- **The rule.** Undo and redo of a document act only when the top step of the stack was recorded under the requester's acting user. Steps by the user's own agents count as the user's.
- **`revert`** is limited to agent-origin groups of the same acting user. Today it takes back only the top agent group (`agent/tests/origin.rs:86`, `revert_takes_back_a_single_command_step_and_refuses_what_is_not_the_top_agent_step`).
- **Refusals** name the acting user who owns the top step.
- **Undo and redo are writes;** they need the lease. They stay person-only on the agent channel (`allow.rs:15-18`).
- **The harder cases:**
  - **Another member's step on top,** whether that member left, was revoked or handed the lease over: undo past it is refused, naming them. Steps recorded on top of it stay undoable by their owner. Under mandatory leases this happens only after a hand-over.
  - **A group over several documents** undoes only when it is the top step on every stack it spans, and all of those steps are the requester's.
  - **Redo:** any new step clears the document's redo stack, as today. Under mandatory leases this follows only a hand-over.
  - **The cap of 100 steps per document** (`crates/signex-history/src/history.rs:12`; ADR-0003 l.82) evicts the oldest steps, whoever recorded them. The holder could not undo another member's older steps anyway.
- **Selective undo** gets its own ADR (ADR-0007 D6.6).
- **The desktop** does not change.

### D13. Session-wide commands, confirmations, a time budget

*Decided 2026-12-08 (Hakan).*

- **Session-wide commands** need the ceiling's session-wide flag: branch switch, Save All, project settings, rules and project move. They are session-wide from SS-0b, by an id list until the catalog carries a flag.
- **Data-loss confirmations.** A confirmation that lets data go (discarding unsaved edits, an overwrite, a branch switch or project move that drops changes) counts only as a `Person`'s own argument, or as a consent (D7) from a `Person` of the same acting user. An agent cannot pass one as an argument.
- **Discard, revert-to-saved and History restore.**
  - Discarding or reverting a document is a write that needs its lease.
  - It also needs the session-wide flag when the document holds unsaved steps of another acting user.
  - History restore of the project is session-wide.
- **No dialog gates a core command** (ADR-0006 l.390).
- **The time budget.** `execute` has a time budget, and long work is a compute effect (ADR-0006 l.411). The core reads no clock (S3, l.717), so the shell measures. SS-8 names the reference projects and the budget value. A CI bench fails any row over budget, and a test proves the bench fails on a row made slow on purpose.

### D14. Running code

*Decided 2026-12-08 (Hakan), except where marked.*

- **Location never grants a run; only a person's answer for exactly these inputs does.**
- **The desktop does not change.** A notebook's location only decides whether the outside-project question is asked (`trust.rs:161-166`). The project's first-run question still applies, bound to the hash of exactly the run's cells and helpers (`trust.rs:168-179, 186-210`).
- **Answers move into the acting user's `Grants` at 5e,** keyed by acting user, project and that hash. Only the acting user who runs the cells answers.
- **Agents.** `RunCells` is its own grant. An agent may not run cells in a session with more than one member.
- **Extensions.**
  - Extension work without an acting user writes no document and no person's store.
  - *This record's choice:* it may write its own `ext.<name>` kinds in the session's scope (ADR-0006 l.530). On the desktop, extension work runs under the default id, so l.530 holds as it is.
  - Which extensions a shell installs is its configurator's choice.

### D15. Diagnostics, provenance, git and ids in files

*Decided 2026-12-08 (Hakan).*

- **Diagnostics** go to the subject that caused them. An agent's diagnostics also go to its acting user's `Person` connections, so lines such as "Undone: Agent: …" stay in the person's Messages (`agent/tests/origin.rs:79`).
- **Provenance** records the acting user, the delegation chain, the rule id and the policy epoch. It is where an agent's part in a change is recorded.
- **Git.**
  - The author is the acting user's own identity, resolved in the `VersionRecorder` adapter.
  - For the default id, the order is today's: environment, repo config, global config (`git_identity.rs:13-15`).
  - For any other acting user, neither the process environment nor any git config is read. The repo config is excluded too, because every member of the project shares it. A missing identity fails with "identity not configured".
  - An agent is never the author. The committer is the author (ADR-0007 D4). There are no co-author lines in v1.
- **No account id in project files.** Journal, revert and commit attribution written into project files use the git identity, as today. On the desktop the opaque acting-user id is not written into shared files.

### D16. Process-wide state

*Decided 2026-12-08 (Hakan).*

- **A shell must not host cores of different trust domains in one process until the S2 statics baseline is empty.**
- **Process-wide state found so far.** The SS-3 census is the full list; it classifies each entry as "goes" or "stays, holds no member data", with a reason.

  | Static | Where | Holds |
  |---|---|---|
  | `DIAGNOSTIC_ENTRIES`, `CONFIGURED_LEVEL` | `crates/signex-app/src/diagnostics.rs:487-488` | the Messages ring; the log level |
  | `HELD_INFO` (`thread_local!`) | `diagnostics.rs:441-443` | held info lines |
  | `SESSIONS` | `crates/signex-library/src/distributors/digikey.rs:122`, keyed `client_id@token_url` (l.201) | OAuth sessions and refresh tokens |
  | `HEADLESS_ORIGIN_TRUST` | `crates/signex-app/src/library/database_mounts.rs:188` | a flag: trust the origins a headless run named |
  | `CAP_HEIGHT_RESOLVER`, `ADVANCE_RESOLVER`, `FAMILY_RESOLVER` | `crates/signex-types/src/font.rs:77, 90, 199` | font resolvers |
  | `REGISTRY` | `crates/signex-app/src/fonts/project_fonts.rs:114` | each project's font families, merged for the process |
  | `PATH` | `fonts/mod.rs:177` | the cached `prefs.json` path |
  | `MEASURER`, `CAP_HEIGHTS`, `CACHE` | `fonts/measure.rs:14-18` | text measurement caches |
  | `QUEUES`, `TURN` | `fonts/merge_queue.rs:24-25` | the prefs write queue |
  | `PREFS_IO` | `fonts/prefs_file.rs:122` | the prefs file lock |
  | `JOURNAL_IO` | `crates/signex-app/src/autosave/pending_move.rs:41` | the autosave move journal lock |
  | `STATE` | `crates/signex-app/src/config_root.rs:123` | the config folder |
  | `NEXT_REVISION` | `crates/signex-engine/src/lib.rs:385` | the revision source |
  | `TMP_COUNTER` | `crates/signex-types/src/atomic_io.rs:68` | temp file names |
  | `thread_local!` switches | `crates/signex-engine/src/transform/rubber_band/counters.rs:10, 58, 103` | guard checks; to classify. `exec/guarded.rs:64-65` and `rubber_band/env/grid.rs:163-164` are `cfg(test)` and outside the ratchet. |

- **The S2 ratchet widens** (ADR-0006 l.770) to the `signex-app` modules that a shell serving several people links. No S2 ratchet script exists on trunk yet.

### D17. The desktop is the degenerate case

*Decided 2026-12-08 (Hakan).*

- **What does not change:**
  - one subject with the default id, also when the person is signed in to any service;
  - `unrestricted()` with `{default id}`;
  - the same modes;
  - every window answers;
  - undo;
  - notebook trust;
  - the git identity;
  - several windows and processes on one project.
- **The full ceiling holds whatever the person's account state is:** signed out; signed in without any paid entitlement; with an expired paid entitlement; or with read-only access to a hosted workspace. One test per state shows full local editing.
- **The network cannot emit `Service` on the desktop.** The configurator gives the `Service` handle only to the local timer adapter.
- **A desktop clone of a hosted project** is a local instance with an unrestricted ceiling. The hosting service enforces its own rules when the clone pushes (ADR-0007 D2).

### D18. Personal data kinds declare a locality

*Decided 2026-12-08 (Hakan).*

- **Every `PersonalStore` kind declares a locality, machine or person.**
- **Machine kinds are never synced or mirrored.** `Grants`, `LibraryMounts`, and any kind that holds a path, an executable, a URL that receives credentials or a trust decision are machine kinds. `DistributorPreferences` is one, because its URLs receive credentials. `Settings` is classified per field in SS-2, and the whole kind is machine if any field is. `RuleProfile`, `Snippet`, `Template` and `ChecklistTemplate` are person kinds. Each `ext.<name>` kind declares its own locality.
- **A synced item is a claim, never a grant.** `PersonalStore` reads are not origin-checked today; only writes are (ADR-0006 l.540). A mirrored `Grants` would therefore bypass the person-only write rule, and an account takeover could turn on agent write modes and trusted library servers on every desktop.
- **The `signex-io` conformance suite** fails an adapter that mirrors a machine kind.

### D19. The multi-member gate

*Decided 2026-12-08 (Hakan).*

- **From SS-0b, the core refuses a membership with more than one member** (`multi-member-not-ready`), at construction or as a snapshot. The refusal is reported back (D6).
- **The gate opens** when SS-2 (per-user identity), SS-4 (footprint), SS-5 (undo v1), SS-7 (leases), SS-8 (session-wide) and SS-9 (cells) have all landed. The PR that lands the last of them removes the refusal and its test.
- **The desktop** has one member and is unaffected.

### D20. Rules that assume one actor hold per document

*Decided 2026-12-08 (Hakan).*

- **One actor per document.** In a session with more than one member only the lease holder edits a document (D11), so each document has one acting user at a time. The rules that assume one actor hold per document, with the holder as the actor:
  - **ADR-0003 D3:** a drag batch's anchor and a rejected solve's restore (l.89-90) touch only the holder's steps.
  - **ADR-0006 classification step 2 (l.728, #3194):** the unfinished change settled is the holder's, in that document.
  - **`docs/DECISIONS.md:1936` (#3577):** the draft landed before an agent's `apply_edits` is the holder's, because an agent edits only documents its acting user holds.
- **Release and take-over settle first** (D11).
- **The later relaxation** is concurrent editing of one document, with drafts and owed work per subject and preconditions per object for conflicting edits. It gets its own ADR.

### D21. Restarts and outside changes

*Decided 2026-12-08 (Hakan).*

- **A restarted instance** starts with no ceiling (`no-ceiling`) until the policy source sends a full snapshot.
  - Document leases do not survive a restart.
  - The project lease is taken anew with a higher fence, so the old instance's writes are refused.
  - Set-aside and autosave copies are offered, and restoring is session-wide.
- **A push or other external change** reaches a live core only as an external change (ADR-0006 l.572).
  - The core never writes over it silently.
  - Reloading the changed document is a write by its lease holder, or a session-wide command if it has no holder.
  - How a shell receives a push into a live session is that shell's policy.

## Alternatives considered

| Alternative | What it offers | Why not |
|---|---|---|
| (a) One instance per person, merged by CRDT or OT outside the engine | Offline; local latency | Merges converge, but not to valid designs: duplicate designators, shorts nobody drew, sheet entries that diverge from sheet pins. The rules live in the engine. |
| (b) A server-ordered op log replayed by every client | Offline queue; local latency; engine rules kept | Deferred, not rejected ("What this reverses"). Every client must replay to the same result, which needs caller-minted ids (#2429 part 2), per-object deltas (ADR-0007 D6.3) and no process-wide revision source (D16). The session's instance is this design's server. |
| (c) One member edits the whole project at a time | Simple | No co-editing. Leases per document give co-editing across documents (D11). |
| (d) Read access per document | Finer secrecy | Leaks through the netlist, ERC, DRC, the BOM and search (D2). |
| (e) An `Authorizer` pull port | Live answers | Against N10 and S3; the same inputs would not give the same decisions. |
| (f) A policy engine and policy data in the core | One mechanism | Could widen rights; no closed fact space; against ADR-0007 D1. |
| (g) A policy input at boot instead of `unrestricted()` | One path | A window in which the person is denied. |
| (h) One shared policy epoch with per-member inputs | Small inputs | A reordered revocation is dropped, so it fails open. |
| (i) Keep the ambient origin | No threading work | Outlived by owed work, effects and undo; left set by a panic; interleaved by members. |
| (j) Acting user at 5c | A smaller SS-0 | Effects added in between ship without it. |
| (k) One confine root set | No new type | Puts policy in the adapter. |
| (l) Drafts and owed work per subject now | Concurrent edits in one document | Rewrites ADR-0003 D3 and ADR-0006 settle for v1. Deferred to the relaxation (D20). |
| (m) Several trust domains per process now | Density | The statics of D16. |

## Slices

They land one PR at a time. Each slice can be reverted by reverting its PR. The stop rule for every slice: stop and come back to the maintainers if the exit check fails, or if a desktop behaviour test must change in a way "Consequences" does not list. The order is SS-0a, SS-0b, SS-1, SS-2, SS-3, SS-4, SS-5, SS-7, SS-6, SS-8, SS-9.

| # | What ships | Exit check | Gate |
|---|---|---|---|
| SS-0a | Types only: `EffectScope { origin, confine }` with the acting user; `OriginClass`; the `Confine { read, write }` shape; `Origin` without `Default`. No behaviour change. | `Origin` has no `Default`. `Confine` refuses `write` outside `read` at construction. The desktop and the CLI build the same roots as today. Every existing test passes unchanged. | may land before acceptance; before 5a |
| SS-0b | Admission semantics: subject input; ceiling and membership types; `unrestricted()` with `{default id}` and its guard; `no-ceiling`; the `Service` handle; `Person` bound to transports; rule ids; journaling (D7); the explicit capability column, then the `Read` arm removed; `effect-exceeds-capability`; footprint defaulting to the whole project; the session-wide id list; consent through `answer`; owed work re-admitted, red test first; the multi-member gate; the ambient-read ratchet | (1) Owed agent work issued under `auto-edit` is denied after a drop to `plan` (red on the base). (2) A core with no ceiling denies with `no-ceiling`. (3) `unrestricted()` from an unlisted file fails the guard. (4) No transport test produces `Person` from an agent credential or from content, or `Service` without the handle. (5) A replayed or edited consent ticket is denied. (6) Every catalog row has an explicit capability. A write effect from a `Read` row is refused. (7) A two-member membership is refused. (8) The golden table, including the `Service` rows, and the monotonicity test pass. (9) The existing `agent::tests::permission` and `signex-commands` permission tests pass unchanged. | after acceptance; before 5a's first effect reachable by an agent |
| SS-1 | The subject threaded through; modes and allowances per connection; Ask and diagnostics routing | The ambient-read ratchet is at 0. #3607 is closed. An Ask reaches the acting user's `Person` connections. "Undone: Agent: …" still reaches the person's Messages. | before slice 6 |
| SS-2 | Per-user routing; kind locality and the conformance test; the session-scoped list (D2); network read as a person's grant; git identity (D15); the hosted configurator refuses the default id | A two-user test on `signex-io-memory` shows B cannot see A's personal kinds. A mirrored machine kind fails conformance. A non-default user with no identity fails with "identity not configured". `a_network_command_needs_the_network_read_grant` reads the person's grant. | per port: 5c, 5e, S-L |
| SS-3 | The census and the S2 ratchet over D16's scope | Every census line is "goes" or "stays, no member data", with a reason, and the baseline of "goes" lines is empty. For each static that goes, a test runs two cores in one process with different acting users and asserts that neither core's output contains a value the other wrote. | after SS-2; fonts with N4 |
| SS-4 | Footprint classes, the census, then enforcement | Every row has a class in the golden file. The check reports while the census is open and rolls back once it is green. A failed rollback restores the snapshot taken before the command. | per area, with slice 6 |
| SS-5 | Provenance; undo v1 | The D12 cases each have a test, including a group over two documents and a hand-over. `revert` of a person's own step is denied. The desktop undo tests pass unchanged. | after SS-1 |
| SS-7 | Project lease and fence over every listed write; set-aside copies on loss; document leases (commands, time-to-live, release on disconnect, take-over); `check_lease` wired; the lease hook gets the subject | A write, commit, push, journal append or artifact with a stale fence is refused. A lost lease leaves a set-aside copy of every dirty document. A non-holder's edit and save are denied. Save All names what it skipped. Two desktop windows still open one project. `API_VERSION` is bumped. | after SS-1 |
| SS-6 | Policy snapshots with a policy epoch; refusals sent back; the reactions | A stale snapshot is refused and reported. A cut removes parked asks, owed work, agent sessions, leases and fan-out. A chained commit after a revocation is denied. The same inputs give the same decisions. | after SS-1 and SS-7 |
| SS-8 | Session-wide rules; data-loss confirmations; discard and restore; the budget | The five commands are denied without the flag. An agent's data-loss confirmation passed as an argument is denied. The bench names its reference projects and its budget, and fails on a row made slow on purpose. | after slice 6 |
| SS-9 | Running code in sessions with more than one member | Trust is keyed by acting user, project and hash. An agent's `run-cells` is denied in a session with two members. Extension work without an acting user writes only its own `ext.<name>` kinds. | after S-L and S-N |

## Changes to other records

The PR that lands this record adds a "proposed" pointer under each item below, and an "Amended" header line to ADR-0003, ADR-0006 and ADR-0007. If this record is not accepted, they are removed.

**ADR-0003**
1. **D3 (l.76–93).** In a session with more than one member, a document's batches and solves have one actor, its lease holder (D20).

**ADR-0006**
1. **l.273.** Cores of different trust domains share a process only once the S2 baseline is empty (D16).
2. **l.374.** `query` takes a `CallContext` and is admitted for membership and project read.
3. **l.377.** `consent` is a ticket, recorded only from a `Person` `answer` call and used once (D7).
4. **l.378.** `Person` is bound to a transport, and `Service` to a handle (D3).
5. **l.380.** Replaced by D1 and D4.
6. **l.483.** Credential-derived data is keyed by the credential's owner.
7. **l.525.** `EffectScope` drops its `capability` field.
8. **l.526.** The acting user lands in SS-0a, not 5c. This amends the 2026-12-07 decision.
9. **l.528.** `Confine { read, write }` (D5).
10. **l.537–550 (N11).** Kinds declare a locality, and a synced item is a claim (D18).
11. **l.602.** All owed work is re-admitted; returned and chained effects follow D9.
12. **l.686 and H2.** Per-member fan-out: document and check results go to every member; an Ask and an agent's diagnostics follow D8 and D15; another member's event never moves my view.
13. **l.728.** Classification step 2 holds per document, with the holder as the actor (D20).
14. **l.770.** The S2 ratchet's scope widens (D16).
15. **l.913.** 5a needs SS-0a's types. *This record's reading:* until SS-0b lands, 5a's effects are admitted by today's rules (the allowlist and the mode gate) applied to the subject.

**ADR-0007**
1. **D4.** Leases are enforced by the core, with a holder and a fence. Region leases come later (D11). The author rule of D15 applies.
2. **D6.4.** The remote origin is for sync between instances only.
3. **D6.6.** Undo v1 (D12) is the interim rule.
4. **D7.** Policy belongs to the shell's policy source, enforcement to the core.

**`docs/DECISIONS.md`**
1. **l.1934.** With more than one member, an Ask goes to the acting user's `Person` connections, and modes are kept per connection.
2. **l.1936.** The draft is the holder's (D20).

## Open questions

1. **How fine the footprint classes are.** Settled by the SS-4 census.
2. **The memory of snapshot undo when one instance holds many members' documents.** **Recommendation:** measure snapshot size per document kind, and cap history per instance.
3. **The members' front end.** ADR-0006 epic D10 and ADR-0007 D5 rule out an editing web front end. **Recommendation:** a desktop shell that drives a remote session over the S-A wire protocol (ADR-0006 l.502). It needs its own ADR before the D19 gate opens.

## Consequences

- **Admission is the one place where rights are decided, per subject.** A shell's policy reaches the core only as data.
- **Observable desktop changes,** each with its own `docs/DECISIONS.md` row:
  - modes and allowances are kept per connection (#3607);
  - the network read grant moves to the person (SS-2, one test changes).
- **What does not change on the desktop:** the explicit capability column pins every built-in row to its current class, so desktop rows keep their behaviour; only a write effect issued under a `Read` row is newly refused. Extension rows keep today's behaviour on the desktop until Extension API v2.
- **v1 co-editing is per document.** Two members never edit one document at the same time.
- **SS-7 changes the extension lease API** and bumps `API_VERSION`.
- **The shells pay the fan-out;** the core publishes nothing (ADR-0006 epic D12).

## References

- ADR-0003: D2, D3 (l.76–93), D4, D5
- ADR-0006: "Driving ports" (l.370–390), "Driven ports" (l.392–412), the port table (l.475–495), "The effect contract" (l.507–518), "Admission and confine" (l.520–531), "Personal settings and grants" (l.533–550), "Native IO" (l.562–578), "Events are a return value, not a bus" (l.596–602), "Core and adapter state" (l.682–731), "Enforcement" (l.746–775), "Slice gates" (l.911–918)
- ADR-0007: D1, D2, D3, D4, D6, D7
- `docs/DECISIONS.md` (l.1934, l.1936); `docs/AGENT_SOCKET.md`, "Permission modes"
- Issues: #2253, #2274, #2429, #3065, #3076, #3194, #3250, #3301, #3320, #3411, #3577, #3607, #1923, #2977, #2326
