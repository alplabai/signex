# ADR-0008 — Shared sessions: one authoritative core per project session, a subject on every request

- **Status:** Accepted 2026-12-09 by the maintainer ([#3694 comment](https://github.com/alplabai/signex/pull/3694#issuecomment-7561547349)). It records maintainer decisions of 2026-12-08 and 2026-12-09 (Hakan), marked *decided 2026-12-08* or *decided 2026-12-09*. Items marked *this record's choice* are not maintainer decisions; review settles them. Where the maintainer left a choice to this record, it takes the option that fails closed and says so. Revised on 2026-12-08 and 2026-12-09 after the first, second and third reviews on #3694. **Amended 2026-12-14** (Hakan, ADR-0006 port design decision 1, [write-ledger.md](write-ledger.md) B2 and section D): D9's interim Ask rule (l.300) carries a "refined 2026-12-14" note: a path operation's new destructive composite effect, and its separately issued follow-ups (an undo after the app could not follow, the library-history commit, a rebind, a temp-file put-back), are not owed work that still runs on Ask; they stop, and the acting user gets the ordinary Ask. #3731 replaces the interim rule. (This note shares the status line so the `l.N` citations of this record stay valid.)
  - Caner reviewed the reversal of the earlier collaboration design (see "What this reverses") on #3694; his fifth review left no blocker and left acceptance to the maintainer. That design is kept in a hosting service's private record.
  - SS-0a (types only, no behaviour change) landed before acceptance (#3704).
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
  - ADR-0003 D2 and D3, by pointer.
  - ADR-0006 l.273, l.374, l.377, l.378, l.380, l.483, l.525, l.526, l.528, l.537–550 (N11), l.596–602, l.686, H2 (l.693–697), l.728, l.770 and l.913.
  - ADR-0007 D4, D6.4, D6.6 and D7.
  - `docs/DECISIONS.md` l.1934 and l.1936, for sessions with more than one member.
  - See "Changes to other records".
- **Relates to:** #2253 (`Origin`), #2274 (permission modes), #3065 (`network-read`), #3076 (document lease hook), #3194 (settle), #3250 (user config off the channel), #3301, #3320, #3411 (row edit locks), #3577 (draft before an agent's edit), #3607 (mode per connection), #1715 (`signex-vcs`), #1923 (confine), #2977 (cells), #2429 (caller-minted ids), #2326 (epic)
- **Tracking:** named by the PR that lands this record.
- **Code change:** none. This record only.

Trunk references are to `17906647b` (2026-12-08). ADR-0003, ADR-0006 and ADR-0007 line numbers are those of that commit.

Slice names: `SS-0a` to `SS-9` are this record's slices. A slice named "ADR-0006 slice 6", "ADR-0006 5a" (also 5c, 5e) or "ADR-0006 S-A" (also S-L, S-N) is ADR-0006's.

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
| An agent grants itself network access | `network_refusal` read only the request's own `grants`. Since #3686 (2026-12-18) `network-read` is the person's grant per project, and the request's `grants` only narrow it. | A self-claim widens rights. |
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

The earlier collaboration design was op-based: engine commands as ops, merged per field, with advisory leases, local undo and offline work. Each of its invariants, and each earlier decision in this repository's records that this record reverses, as this record treats it:

| Earlier invariant | Here | Why |
|---|---|---|
| Co-editing works offline | **Dropped** for live sessions | A member is connected to the session's instance. Offline work is a separate instance that syncs through git (D1). One authoritative result needs one instance. |
| Edits apply locally, with no round trip | **Changed** | In a session, every edit is a round trip to the session's instance. A desktop instance keeps local latency. |
| The code every build ships carries no multi-user mechanism | **Changed** | Subjects, ceilings, membership, leases and per-member undo are generic core mechanisms in every build, and the desktop is the case of one member. **Kept:** no account, plan, role, licence or entitlement type, and no behaviour that depends on a plan (ADR-0007 D1, D2). |
| A hosting service is a sync target, not the source of truth | **Changed** while a session runs | The session's instance is the source of truth. **Kept** between sessions and instances: git history (ADR-0007 D3). |
| Undo is local, never shared | **Changed** | Undo is per document in the shared instance, limited to the requester's own top step (D12). Selective undo comes later (ADR-0007 D6.6). |
| Presence, cursors and comments | **Kept** outside the core | They belong to the shell. The core carries none of them. |
| Engine commands as ops in a server-ordered log, replayed by every client (ADR-0007 D6.1–D6.3 prepared for it) | **Deferred**, not rejected | The session's instance is the server that orders and validates commands; client replicas are a later relaxation. Their preconditions are not met yet: caller-minted ids (#2429 part 2 is open), per-object deltas in `CoreOutput` (D6.3), and a revision source per instance (D16). |
| Concurrent edits merged per field | **Dropped** in v1 | No two members edit one document at the same time: one lease holder per document (D11, D20). Concurrent editing within one document is the later relaxation, with its own ADR (D20). |
| Advisory region leases for routing, zones, push-and-shove and zone fill (ADR-0007 D4, l.67) | **Changed** | Leases are mandatory, per document and pessimistic in a session with more than one member, and the core enforces them (D11). Region, net and layer leases come back with the relaxation (D11, D20). |
| One owner per core instance; "an instance that serves several people needs its own ADR" (ADR-0006 l.380) | **Replaced** | One instance per session serves every member (D1). The per-person ports route by acting user (D4). |
| The acting user waits for ADR-0006 5c (ADR-0006 l.526, decided 2026-12-07) | **Reversed** one day after it was decided | The acting user is in `EffectScope` from SS-0a (D4). Effects added between SS-0a and ADR-0006 5c would otherwise ship without it (alternative (j)). |
| Multi-user editing, presence and authorisation are out of scope for the core's records (ADR-0007 D7, l.110; ADR-0006 l.686) | **Reversed** | This record decides the core's part: the subject, admission, leases and per-member undo. Policy stays with the shell's policy source and enforcement is the core's (D6). Presence stays with the shell. |
| Agent modes and session allowances are per client process (`docs/DECISIONS.md:1934`) | **Changed** | Per connection (D3, SS-1, #3607). On the desktop every window still answers an Ask. |
| A document lease is released when the holder's last `Person` connection closes (this record, decided 2026-12-08) | **Amended** 2026-12-09 | A disconnect only stops renewal; the lease ends when its time-to-live runs out, and a reconnect within it loses nothing (D11). |
| Network read is granted by the request's own `grants` field (`network_refusal`) | **Changed** | Network read is a person's grant (D8, SS-2, #3065): since #3686 the person's per-project `agent_network_read`, which `network_refusal` reads. A request's claim only narrows. |

## Decisions

### D1. One authoritative core per project session

*Decided 2026-12-08 (Hakan).*

- **One instance per session.** A shell that serves several people runs one core instance per open project session. That instance serves every member and their agents, and they co-edit on it in real time. This replaces ADR-0006 l.380.
- **Terms.**
  - A *session* is one open project in one core instance.
  - A *member* is an acting user whom the shell's policy source has admitted (D6).
  - A desktop session has one member.
- **Desktop instances.** Several desktop processes may hold one project at once, as today.
  - The registry lock is shared among windows and processes, and exclusive only for a headless run (`Lock` in `crates/signex-io-native/src/project_lease/registry.rs`).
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
  | The undo depth (`undo_depth` in `prefs.json`, 1–1000; `crates/signex-app/src/undo_depth.rs:15`, `crates/signex-history/src/history.rs:12, 18`) | Session-scoped, set by a session-wide command. It decides which members' steps the cap evicts (D12). |
  | The document lease time-to-live (D11) | Session-scoped, set by a session-wide command. *This record's choice:* default 5 minutes, upper bound 30 minutes. |

  SS-2 adds a golden list that classifies every kind, every `CoreSettings` field and every `prefs.json` value the front end hands the core as a setting (the core never reads `prefs.json` itself, ADR-0006 l.412).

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
  - This amends ADR-0006 l.526, which on 2026-12-07 deferred the acting user to ADR-0006 5c.
  - It also drops the `capability` field of ADR-0006 l.525. The capability is an input to admission, and adapters never decide permissions (D7).
  - *Amended 2026-12-19 (S1 of the IO grant series):* `EffectScope` also carries a bind `epoch`. It is how this slice applies Hakan's decision of 2026-12-17 (round 7; summarised here, not quoted): the confine root is bound when the project opens, before its first authorised access; a root whose identity changed, or that is gone, is refused; a close or reopen invalidates the old binding, and work left over from an earlier session cannot use it. Each bind of a store root is recorded with the epoch the store hands out, a scope names the epoch it was stamped at, and the store reaches, releases or moves only the binding that epoch allows. When a newer bind of a project lands over an older one, the older one's release is owed, so no bind is left held with nothing naming it. It decides no permission; the capability stays an input to admission. Two known limits stay open. First, a bind the store made but whose answer was lost (the window's `Lost` reply, or a run's inline bind that answers late) is held with no recorded epoch, so nothing releases it until the process ends; the window says so in Messages, and a run is refused. Second, the co-holder exception: the store lets a scope reach a key from its oldest live holder, so where two open projects share a folder, a scope stamped for a project that has since closed can still reach the folder through the other project's bind. It gives no reach beyond what a fresh stamp gives the same person while the desktop person's confine is the whole store (`confine_rule.rs`, `WholeStore`); it becomes an entitlement gap as soon as the first stamp narrower than the whole store is admitted through `Admission::admit` (an agent's stamp, or the headless project-only confine). The slice that first admits such a stamp (S2, S3 or Stage C, whichever comes first) closes it before it does, by carrying the holder's bind epoch in project-scoped stamps. S2's stamp, the person's open of a symbol from the project tree, is not that first narrower stamp: it is a person's, admitted in the window under the desktop confine, which is the whole store, so the criterion stays open. S3's stamp, the package of an Export Job a person runs in the window, is not that first narrower stamp either: it is a person's, minted under the same whole-store confine, and its `EffectTarget::Under` narrows the effect target, not the confine, so the criterion still stays open. S4's journal append is that first narrower stamp: its subject is the agent the line is about, whose reach is the project root. *Closed 2026-12-21 by S4's first commit (Hakan, the same day; summarised here, not quoted):* a stamp whose reach is narrower than the whole store is tied to its project's own bind (`EffectScope::held_by`, the project's root and the epoch of that bind), and the store reaches that root for it only while that bind still holds it. The epoch bound stays on top: such a stamp also reaches only roots bound at or before its epoch. So with projects A and B open in one folder, A's stamp is refused once A's release completes while B's keeps working, and reopening A binds anew, which the old stamp does not reach. A desktop person's whole-store stamp is tied to no bind, so S1 to S3 are unchanged; `Service` is not widened. Likewise, a close separates three things. No new authority over the closed project's root is created: a stamp minted after the close does not reach it. A stamp minted before the close keeps reaching it until the bind's release completes, and is refused from then on; a stamp tied to its project's own bind is refused even while a co-holder's bind still holds the folder (closed above), and only a desktop person's whole-store stamp, tied to no bind, reaches the folder through another project's bind. A root the store handed out before the release completes keeps working for the access that holds it: the release refuses new reaches and does not revoke a handle already acquired (`signex-io-native` `tests.rs`, `a_released_root_is_refused_and_a_root_handed_out_before_still_works`). A refused or late bind result creates no authority (Hakan, 2026-12-20): a refused rebind releases the recorded bind and binds nothing in its place, a bind that completes after its project moved or closed is released, and the project stays unbound until it is closed and opened again. On Unix a bound root holds its folder's directory handle while the project is open, so a normal eject waits for the close (accepted, Hakan 2026-12-20).
  - *Amended 2026-12-23 (S5a of the IO grant series):* a journal read stamp is tied to its project's bind like the append stamp (`held_by`). The standalone `signex-cli agent-log` read is tied to the bind its configurator made at start; it makes no later bind, and a root or epoch the store does not hold reaches nothing.
- **The acting user is an opaque value.**
  - The *default id* is a desktop, CLI and test value. It enters only through `unrestricted()` (D6). A policy snapshot that names it is refused, and the configurator of a shell that serves several people refuses it.
  - On such a shell, the acting user is the service's opaque internal id, never an identity provider's subject or an email.
- **Routing.**
  - Driven adapters route `PersonalStore`, credentials, credential-derived caches and the git identity by acting user.
  - `RecoveryStore` routes by a *recovery key that survives a restart* (*this record's choice, the fail-closed option*): the project's root `StoreKey`, the document's `StoreKey` and the lease fence of the instance that wrote the copy (D11), computed by the core as ADR-0006 requires of every recovery key (l.567, l.573). It holds no session, instance or connection id, and the fence is persisted with the project lease, so a restarted instance of the same project finds the copies the old one wrote (D21). An autosave copy of the new fence never has the key of an old fence's copy, so it cannot overwrite one. A set-aside copy's key adds its cause (`lost-lease`, `moved-autosave`, `stopped` or `run-ended`) and content hash, and set-aside writes are create-only (D11). A `run-ended` key also names its run, the goal grant it ran under (D8), so it is never the key of a shared document's copy. On the desktop the fence is constant and the key keeps today's form, so ADR-0006's per-host recovery-key golden test (l.567) is unchanged.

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
- **No ceiling means deny everything,** with the rule id `no-ceiling`. The one exception is the core's own Service row "apply a policy snapshot", so a restarted instance can accept its first snapshot (D21, *decided 2026-12-11, Hakan, #3811*).
- **`unrestricted()`.**
  - It is a named constructor next to the ceiling type. It gives project read, the store root as writable, every capability group, `full-auto` as the most trusting mode, and the session-wide flag. It always comes with the membership `{default id}`.
  - The desktop, the CLI and the test boot pass it at construction, so there is no window in which their person is denied. The CLI's `--allow` and `--mode` still narrow a run.
  - Only configurator files named in a list file may call it, on the `scripts/io-census/adapter-users.txt` pattern. A guard fails any other call.
- **Later changes are full snapshots.**
  - Every policy input carries the whole membership and every member's ceiling, numbered by a *policy epoch*. The newest snapshot wins.
  - A snapshot whose policy epoch is not above the current one is refused, and the refusal is sent back to the policy source as an output to the handle's holder.
  - **The policy source's obligation:** within one lease fence it never lowers or reuses an epoch, including across its own restarts. A source that did would have its newer snapshots refused, which fails closed but locks members out until it sends a higher epoch.
  - **A restart cannot reset the order** (*this record's choice, the fail-closed option*). A snapshot names the lease fence of the instance it is for (D11). Once the instance has taken the project lease, the core outputs its fence to the handle's holder, so the policy source knows which fence to name. The core refuses a snapshot whose fence is not its own, and within one fence the policy epoch must rise. A restarted instance holds a higher fence (D21), so a snapshot sent to the old instance is never the first one it accepts, even if it arrives first. The desktop's fence is constant and it receives no snapshots.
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
  - the **action**: the catalog row flags (ADR-0006 l.524), the explicit capability, the footprint class (D10) and session-wide (D13); for a multi-document command in a session with more than one member, also the `Save` it adds (D10);
  - the **resource**: the project, and the footprint's documents with their leases and, for each, the acting users whose unsaved steps it holds;
  - the **consent** ticket;
  - plus the current ceiling and membership, the acting user's `Grants`, and for an agent three facts derived from `Grants` before admission, each its own ordered fact (D8): `covered` (a goal grant in force covers the request), `bound` (the request's run is bound to its branch) and `ambiguous` (more than one grant in force covers it).
- **Outcomes** are Allow, Ask or Deny, each with a rule id. Deny overrides; the default is deny. In code, Deny is `PermissionVerdict::Refuse` (`crates/signex-commands/src/permission.rs:36-45`).
- **Only grant rules widen; every other rule narrows.**

  | Grant rules (may widen) | Narrowing rules |
  |---|---|
  | the ceiling holds the capability group | no ceiling (`no-ceiling`) |
  | the mode allows the permission class (D8) | more than one member before the gate opens (`multi-member-not-ready`, D19) |
  | a recorded answer from a `Person` of the same acting user, for this ticket and this request | not a member, or no project read |
  | a session allowance of the same acting user and connection | an unclassified row |
  | for another acting user's unsaved steps, the consent of each user whose steps the document carries, from that user's `Person` (D13) | a person-only or self-escalation row from a subject that is not a person |
  | | a footprint document outside the writable prefixes, or leased by another holder (`footprint-leased`) |
  | | a document whose lease ended before its settle completed (`settle-owed`, D11), except the rollback command of D11 |
  | | a save, commit, discard, revert-to-saved, reload, branch integration or multi-document command over a document that holds another acting user's unsaved steps, without the session-wide flag or the consent of each such user (`footprint-unsaved-steps`, D8, D10, D13, D21) |
  | | any request, reads included, from an agent whose acting user has no live `Person` connection and no goal grant that covers the request (`no-goal-grant`, `outside-goal-grant`, D8) |
  | | a write to a shared document by an agent whose acting user has no live `Person` connection (`unattended-shared-write`, D8) |
  | | a write to a shared document by an agent run bound to its branch, whether or not its user is connected (`branch-bound`, D8; lands with the branch-port slice) |
  | | an agent request covered by more than one goal grant in force (`ambiguous-goal-grant`, D8), a backstop, since an overlapping grant is refused when it is written |
  | | a session-wide command without the session-wide flag |
  | | a client claim stricter than the mode |
  | | an agent running cells in a session with more than one member |
  | | an effect that exceeds its row's capability (`effect-exceeds-capability`) |

- **`Service` rows.**
  - `Service` may: apply a policy snapshot; write and remove recovery copies (autosave and eviction), each under the fence check of D11; write the set-aside copies of D11, including the `run-ended` copies of an agent branch's dirty documents when its run ends (D8); renew, expire and release leases; settle owed work and drafts when a lease ends, and again when a `settle-owed` document's owed write completes or is posted `Lost` (D11); and read for the external-change poll.
  - The settle row (*decided 2026-12-09*) allows exactly one thing: settling the owed work and core-held drafts of a document whose lease ends or that is in `settle-owed`, as the holder's own steps (ADR-0003 D2, l.54; D11). It starts no new edit; a settle completes or cancels owed work "with the same semantics as when the result arrives" (ADR-0003 l.54).
  - It never writes a document, saves, exports, commits or runs an editing command.
  - The golden table lists these rows explicitly.
- **Consent.**
  - An answer is recorded only from a `Person`-stamped `answer` call. A request carries only its ticket.
  - The core looks the ticket up and checks it against a hash of the request: the command id, the arguments, and the revision of every document in the command's footprint (D10), so a whole-project command hashes every document's revision (*this record's choice, the fail-closed option*). A ticket is used once. A consequence: in a busy session, a ticket for a whole-project command goes stale whenever any member changes any document, and the request must be asked again.
  - The request is then admitted again under the current ceiling. The recorded answer counts only if the answering acting user is the request's acting user. The one exception is D13's consent to save or discard another member's unsaved steps: there each user whose steps are carried answers, the Ask goes only to that user's `Person` connections, and it is refused, not parked, when they have none.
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
  - *Amended 2026-12-23 (S5a of the IO grant series):* a journal read stamp (`admit_journal_read`) is not a command decision and writes no journal entry, as the append stamp writes none for itself (S4): it needs a subject that holds project read and the project's bind, and issues only the read of its one project's one journal kind. For the standalone `signex-cli agent-log`, the configurator binds the one folder named on the command line at start and builds the admission with that root and epoch (ADR-0006 N12); its agent subject gets the read stamp and no root lifecycle (Hakan, 2026-12-23; `docs/DECISIONS.md`).
- **Tests.** A golden table covers the whole closed fact space, `Service` rows and a multi-document command admitted for `Save` (D10) included. A monotonicity property test checks that narrowing any input never moves an outcome up the order Deny < Ask < Allow. For goal grants it varies the derived facts `covered`, `bound` and `ambiguous`, not `Grants` itself, because removing a grant can end a binding and so is not a narrowing.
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
- **An unattended agent works under a goal grant, on its own branch** (*decided 2026-12-09*). This applies on a shell that serves several people, to an agent whose acting user has no live `Person` connection. On the desktop and the CLI the configurator's one person (the default id) counts as connected, so nothing changes there (D17).
  1. **Goal grant.** Before leaving, the user writes a grant that names a goal, a scope (documents or a `StoreKey` prefix), an expiry and a mode. It is kept in the user's `Grants`, so only a `Person` call of that user writes it; an agent cannot issue, widen or extend one (no self-escalation, below). The agent keeps its user's rights and cannot exceed the grant: effective rights are min(ceiling, grant scope, grant mode, the rest of the chain). Expiry is checked against the time argument of each call, as the core reads no clock (S3). *This record's choice, the fail-closed option:* each grant has an id that is unique per user and never reused, because a run's identity and its `run-ended` key rest on it (D4); and writing a grant whose scope overlaps a grant of the same user already in force is refused at that `Person` write. Rewriting a grant under its own id (extending its expiry, narrowing its scope) is not an overlap, and its run keeps its identity.
  2. **Own branch.** The agent writes only to its own project branch, never to a shared document of the session, and takes no lease on a shared document. So a lease's settle (D11) never involves it, and it blocks no member. A run stays bound to its branch until the person ends the grant or integrates the branch (rule 4), even after the person reconnects; reconnecting does not move the run onto shared documents. **A run is identified by its goal grant** (*this record's choice, the fail-closed option*): while a grant is in force and its branch is not integrated, every request of the user's agents that the grant covers belongs to its run. Overlapping grants are refused when written (rule 1); should a request still be covered by more than one grant in force, it belongs to no single run and is refused (`ambiguous-goal-grant`, D7), as a backstop. Admission enforces the binding with `branch-bound` (D7; *this record's choice*).
  3. **Asks are parked.** An Ask is neither refused nor timed out after 60 s; it waits for the user's next `Person` connection. The step that asked stops; the agent's other work inside the grant continues.
  4. **Integration on return.** The branch enters the session's shared state only when the user is back and approves it. How it does is *this record's choice*:
     - **Per whole document.** The person picks, per document, the branch version or the shared one. Integrating an agent branch uses no git text merge of `.snx*` files, which would be the merge outside the engine that alternative (a) rejects. Git sync between instances (D1, D17) is unchanged.
     - **One multi-document command in the live core.** Its footprint is the documents it replaces. It takes their leases as D10 does and is refused while another member holds one. Nothing is written to the session's branch first.
     - **Checked inside the same command.** Every document of the result loads, and the project's cross-document consistency holds. ERC and DRC violations do not refuse it; they are reported as usual. The check is a compute effect (ADR-0006 l.411), and the command applies only when its result arrives. A lease end before then cancels the check, and the integration is refused (D11). A result that fails the check is refused, and shared state does not change.
     - **Revisions.** The command carries an `if_revision` for every document the check read, not only the ones it replaces, so a change to any of them after the check refuses it.
     - **Other members' unsaved steps.** Replacing a document that holds another acting user's unsaved steps needs the flag or their consent (`footprint-unsaved-steps`, D7, D13).
     - **One undo group or nothing.** It applies as one undo group over its documents (ADR-0006 l.667) or not at all, and then saves its footprint as D10 does.
     - **Data-loss confirmations.** Choosing the branch version of a document that changed on the shared side since the branch point is an overwrite, so it needs the person's data-loss confirmation (D13). Replacing a document that holds unsaved steps follows D13 too.
  5. **No grant.** Without a live `Person` connection and without a grant that covers the request, the agent does nothing at all, reads included (`no-goal-grant`, `outside-goal-grant`; *this record's choice, the fail-closed option*).
  - **The run ends** when the grant expires or the user's membership or the grant is revoked. Its owed work and drafts on the branch are then settled as in D11, and owed work denied on re-admission rolls back as in D9. At grant expiry, grant revocation and membership revocation (*this record's choice*), `Service` writes each dirty document of the branch as a create-only set-aside copy with cause `run-ended` (D7, D11), and the user, while still a member (D9, fan-out), gets a Messages line naming each copy. Nothing is committed, because no admitted subject is left to commit. The copies are offered only to that user and restore only onto the run's branch (D11), so they reach shared state only through rule 4. Asks still parked when the grant expires or is revoked are dropped, and the user gets a Messages line naming each one.
  - **Time comes from the transport.** The `now` a grant's expiry and a lease's time-to-live (D11) are checked against is stamped by the driving adapter or the timer adapter, never taken from request content. `now` is an instant plus the person's UTC offset (ADR-0006 l.377): a server-side adapter (ADR-0006 S-A) stamps the instant from its own clock and takes only the UTC offset from the client. Lease time-to-live checks use the largest `now` seen so far, so a clock step backwards never extends a lease. Each transport has a test that a request cannot set the instant.
  - **A supervised agent whose user disconnects.** An agent editing shared documents while its user is connected holds no lease of its own; the user does (D11). When the user's last `Person` connection closes, the lease stays until its time-to-live runs out (D11). Meanwhile the agent's new writes to shared documents are refused (`unattended-shared-write`), and its owed work waits: results arriving for it are held unapplied, and an Ask it had open is parked (D11). If the user reconnects in time, the work is intact. If the lease expires, its settle re-admits the agent's owed work under the agent subject; that is now an unattended write to a shared document, so it is denied and rolled back (D9).
  - **Open dependency.** An agent branch needs pieces trunk does not have: `crates/` has no `signex-vcs` crate at `17906647b` (#1715); `VersionHistory`, `VersionRecorder` and `VersionRemote` arrive in ADR-0006 5c or later (ADR-0006 l.485–487); and no port names a branch to create, write on or merge. (*Since slice 5c, 2026-12-26*, `VersionRecorder` creates and switches branches, for the person in the window only; it gives an agent no branch, so this dependency stays open.) Where the agent's branch is written (an instance of its own, per D1, or a branch target inside the session's instance) is decided with those ports, not here. Branch work lands with the `signex-vcs` branch-port slice, outside SS-0b..SS-9; its exit check is in the slice table. Until it lands, an agent without a live `Person` connection reads only within a covering grant and edits nothing; without a covering grant it does nothing at all (rule 5). So the D19 gate does not wait for it.
- **No self-escalation, even in `full-auto`.** An agent cannot:
  - change its own mode;
  - answer its own Ask;
  - write `Grants` or user config (a catalog row with the `writes_user_config` flag, #3686);
  - add trusted library origins;
  - turn on "agents may run cells".
- **Running cells is its own grant** (`Capability::RunCells`, `capability.rs:36-38`).
- **Effective rights are min(user ceiling, mode, client claim, the rest of the chain)** (D3; `permission.rs:68-73`; `app/agent/permission.rs:116-126`).
- **Network read is a person's grant** (SS-2). Since #3686 (2026-12-18) it is the person's per-project `agent_network_read`, kept with the agent modes until `Grants` lands; `network_refusal` reads it, and the request's `grants` only narrow it. `a_network_command_needs_the_network_read_grant` and its siblings in the allowlist tests pin it, and that test also pins that no catalog command reaches the network on the channel today.

### D9. Owed work and revocation

*Decided 2026-12-08 (Hakan).*

- **Owed work is fully re-admitted** under its issuing subject and that subject's current ceiling, for every origin.
- **Owed work denied on re-admission is rolled back** (*decided 2026-12-09*). The document returns to its last finished state, exactly as a rejected solve is taken back (ADR-0003 D3, l.90: `revert_to`, `redo_before`, `dirty_before`; D2, l.54). The holder is told with a Messages line and the rule id, as a lost result is reported (ADR-0003 D5, l.110). An unsolved state is never left for a later save to write; a save settles before it writes (ADR-0003 D2, l.54 and the persist boundary at l.58). This lands in SS-0b, which first makes owed work deniable (a drop to `plan`); the revocation case is tested in SS-6. *Interim, until park-and-ask lands (#3731; decided 2026-12-11):* owed work that has already made its change, such as a sketch move whose solve is owed, and whose re-admission comes to Ask is denied with the rule id `owed-work` and rolled back the same way; the acting user is not asked, and an agent that retries gets the ordinary Ask. Owed work whose change is still to be made, such as an edit waiting for its reads, still runs when its re-admission comes to Ask (#3684). *Refined 2026-12-14 (Hakan, ADR-0006 port design decision 1, [write-ledger.md](write-ledger.md) B2):* a path operation's new destructive composite effect (a move, a delete or a move to the bin) is not such owed work: when its re-admission comes to Ask it does not run, nothing is written, and the acting user gets the ordinary Ask. *Refined again 2026-12-14 (Hakan, write-ledger.md B2):* nor is a path operation's separately issued follow-up (an undo after the app could not follow, the library-history commit, a rebind, a temp-file put-back): it is a new durable action, needs authorisation again, and under Ask does not run; the operation keeps its recovery record and is marked stranded (a verified mismatch) or unverified (an uncertain one). Nor is the Save As retarget (re-pointing the project entry at a copy just saved): under Ask it does not run, the copy is kept, the project keeps naming the old file, no stranded mark is made, and the user is told. Only a compensation admitted with the composite effect itself may finish in its own scope.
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
- **Admission** requires write access on every document in the footprint, and no other holder's lease on any of them (`footprint-leased`).
- **Multi-document leases last for the command** (*decided 2026-12-09*). A command whose footprint spans more than one document (the linked-board class or the whole project, such as Annotate or an ECO) takes the leases of the footprint documents its requester does not already hold only for the command's own duration. When the command ends they are released, each with the settle of D11, except a document whose save failed (below). The command is refused if any of those documents is held by someone else. The first-edit acquire of D11 applies only to a footprint of one document.
  - **The command saves its footprint when it ends** (*decided 2026-12-09*). In a session with more than one member, before it releases the command-long leases, a multi-document command saves every document in its footprint. So at the command's end it leaves no unsaved steps in a document the requester no longer holds; steps left by other lease ends follow D13. Undo still works afterwards. There is no "close without saving" for that footprint. The desktop and the CLI have one member (D1) and do not change.
    - If a save fails (it completes `Failed` or is posted `Lost`), that document's lease is kept, not released, and the requester gets a Messages line naming the document and the failure. While a save is `Overdue`, its lease is kept until the save completes.
    - **Admitted for the save too** (*this record's choice, the fail-closed option*). In a session with more than one member, the command is admitted for its row's capability plus `Save`, at the stricter permission class: Annotate or an ECO is an `Edit` row (`crates/signex-commands/src/capability.rs:129-130`), `Save` is `DiskWrite` (`capability.rs:87-88`), and `auto-edit` asks before a disk write (`crates/signex-commands/src/permission.rs:90`). Without `save` in the ceiling, under `plan`, or when the disk-write Ask is denied or unanswered, the command is refused at admission, before any edit. The end-of-command save is issued under that admitted scope. The golden table (D7) has this case.
    - Because the command saves, it is refused at admission when a footprint document holds another acting user's unsaved steps and the requester has neither the flag nor their consent (`footprint-unsaved-steps`, D7, D13; *this record's choice, the fail-closed option*).
  - Undo and redo of a group over several documents (D12) take command-long leases, are admitted for `Save` and save at the end the same way.
  - Save All is the exception: its footprint is the documents the requester holds plus the unleased ones not in `settle-owed`, so it takes no lease and skips the rest (D11).
  - Nothing waits for a lease. A command that would need another holder's document is refused at once, so leases cannot deadlock. The way past a refusal is the holder's release, or a take-over (D11).
- **The check after `execute`.**
  - It compares the changed documents with the admitted ones.
  - Until the SS-4 census marks every row's class verified, it only reports, with a diagnostic and a journal line.
  - After that it rolls back the whole command as one unit (ADR-0006 l.667). If the rollback fails, it restores the snapshot taken before the command and reports both.

### D11. Leases and fencing

*Decided 2026-12-08 (Hakan), except where marked.*

- **Project lease.** On a shell that serves several people, `ProjectLease` (ADR-0006 l.484) holds the project for one instance.
  - It returns a *lease fence*, a number that only grows. A `Service` wake-up renews the lease (ADR-0006 l.397).
  - **What the fence covers:** every write a stale instance could still land. That means `DocumentStore` writes, `VersionRecorder` commits, `VersionRemote` pushes, `JournalSink` appends and `ArtifactSink` writes. Writes and commits of the project's own (project-local) libraries are covered like `DocumentStore` writes, and the store verifies them (SS-7) (*decided 2026-12-11, Hakan, #3803*).
  - **The store checks the fence, not the writer** (*this record's choice, the fail-closed option*). A stale instance's own adapter cannot know it is stale. The library row lock works because the server checks the `x-signex-lock` header and refuses everyone else (`crates/signex-library/src/adapters/database/edit_lock.rs:3-5`). So each write names its fence, and what verifies it is:

    | Write | Verified by | Cannot be fenced |
    |---|---|---|
    | `DocumentStore` write | the store's server, comparing the write's fence with the project lease it holds, or the store's own conditional write | a local file system: a rename compares nothing |
    | `VersionRecorder` commit | the server that holds the repository, by the same check | a commit into a local `.git` folder |
    | `VersionRemote` push | the remote, through a lease on the remote ref that records the fence and refuses a lower one | a plain git remote with no ref lease |
    | `JournalSink` append | the store's server | a local journal file |
    | `ArtifactSink` write | the store's server | a local output folder |
    | `RecoveryStore` autosave write and recovery-copy remove (eviction included) | the store's server, refusing a fence below the project lease | a local data folder |
    | `RecoveryStore` set-aside write by the current holder (`moved-autosave`, `run-ended`, and `stopped` while the instance holds its fence) | the store's server, by the fence check above, and only as a create | a local data folder |
    | `RecoveryStore` set-aside write by a writer that may be stale (`lost-lease`, and `stopped` after a fence refusal) | not fenced; the store's server accepts it only as a create naming a fence it issued for that project lease and superseded within the set-aside expiry (60 days), at most one per fence, document and cause, and refuses any overwrite of an existing set-aside key; a create whose key already exists with identical content succeeds | a store without an exclusive create |

    On a shell that serves several people, the configurator refuses to install an adapter of the last column. It also refuses a `DocumentStore` adapter whose content compare-and-swap (If-Match, ADR-0006 l.572) is not atomic, because the fence alone does not stop a write over an external change. On the desktop the fence is constant and nothing checks it; the registry lock (D1) keeps today's behaviour.
  - **On a lost lease,** the core goes read-only, stops autosave, notifies every member, and writes each document that is dirty or holds a core-held draft as a set-aside recovery copy. Writing those copies is a settle boundary (ADR-0003 D2, l.54) for compute work and drafts only: owed compute work is settled or cancelled as at any lease end ("Owed compute work at a lease end", below), and core-held drafts are committed into the copy, so nothing they hold is lost. An owed write in flight or `Overdue` never holds a copy back, because its outcome does not change the document's content. The read-only core applies no result that arrives later. Set-aside copies are never evicted while they differ (ADR-0006 l.573).
  - **Set-aside writes are create-only** (*this record's choice, the fail-closed option*). Each set-aside write has its own key: the fence that wrote it, its cause (`lost-lease`, `moved-autosave`, `stopped` or `run-ended`, which also names its run, D4) and the hash of its content. The store refuses to overwrite an existing set-aside key. A create whose key already exists counts as success, because the key includes the content hash, so the content is identical. So no set-aside write, from a stale instance or a current one, can replace another.
    - **The current holder's set-asides are fenced.** `moved-autosave`, `run-ended` (D8), and `stopped` while the instance still holds its fence are fenced creates, checked like an autosave write, and no allowance for unfenced creates limits them. Each write names its writer's fence, separately from the fence in its key, so a `moved-autosave` copy keyed by the older fence is checked against the moving instance's fence.
    - **Only a writer that may be stale uses the unfenced create:** `lost-lease`, and `stopped` after a fence refusal. A stale instance's own adapter cannot know it is stale, so these are the writes that must land without a fence. The store keeps the history of the fences it issued for that project lease and accepts an unfenced create for any fence it issued and superseded within the set-aside expiry (60 days, ADR-0006 l.573), so an instance several fences behind still lands its copy. An unfenced create naming a fence the store never issued, or the current one, is refused; a writer that still holds the current fence passes the fenced check instead. The store accepts at most one unfenced create per fence, document and cause; the bound is a count, not bytes, so a writer cannot multiply copies by inventing fences. A lost instance is read-only (above), so it has one content per document, and a stale instance cannot fill ADR-0006's 512 MiB recovery cap (l.573) by writing again. A refused create is reported: the instance names each document it could not set aside to its holder and to the policy source.
    - ADR-0006 l.573's 60-day expiry still applies to set-aside copies. The next session offers them, and restoring one is session-wide (D13).
    - **`run-ended` copies are the run's user's** (*this record's choice, the fail-closed option*). They are offered only to the acting user of their run, who restores them without the session-wide flag, and only onto that run's branch. So they reach shared state only through D8 rule 4, never through the session-wide restore (D21).
  - **A fence refusal is a lost lease.** When any store refuses a write for its fence, the core takes the lost-lease path above, even if its own lease renewal has not failed yet.
  - **Taking the project lease protects the old copies** (*this record's choice, the fail-closed option*). When an instance takes the project lease with a new fence, before its first autosave it moves every autosave copy it finds of an older fence to a set-aside copy keyed by that older fence with cause `moved-autosave`. The move is a fenced create-only set-aside write, so it never replaces a `lost-lease` set-aside the stale instance wrote before it. It removes the old autosave copy only after its create succeeds. A refused move is reported to the policy source and does not hold back autosave: the new fence's autosave has another key (D4), so the old copy stays where it is. A later autosave, of either fence, can then never overwrite a copy nobody has restored. ADR-0006 l.573 does not already cover this: its recovery index carries "a version token and an owner", which guard concurrent updates of the index, not the copies a stale instance writes.
- **Document leases are mandatory in a session with more than one member.** Only the holder edits a document.
  - The holder is an acting user: a person and that person's agents.
  - There are acquire and release commands. *This record's choice:* the first admitted edit of an unleased document also acquires it. A command over several documents holds their leases only while it runs, except a document whose save failed, and saves them before it releases them (D10).
  - A lease has a time-to-live, renewed by the holder's activity and the core's wake-up while the holder has a live `Person` connection. Without one, nothing renews it: not an agent's request, not a result arriving, not a wake-up. The time-to-live is session-scoped (D2).
  - A lease ends by the release command, on revocation, when its time-to-live runs out, or by a take-over command that needs the session-wide flag.
  - **A disconnect does not end a lease** (*decided 2026-12-09*, amending the 2026-12-08 release on disconnect). When the holder's last `Person` connection closes, renewal stops and the lease ends only when its time-to-live runs out. If the holder reconnects within the time-to-live, nothing is lost: drafts, owed work and a supervised agent's work are as they were. If it runs out, the expiry path below applies.
    - **During the time-to-live after a disconnect**, results arriving for that user's agent are held unapplied and are not re-admitted yet. They are re-admitted when the user reconnects, or at expiry, where they are denied (`unattended-shared-write`) and rolled back (D9). An agent Ask open at the disconnect is parked until the user reconnects; at expiry it is dropped with a Messages line.
    - **Stopping an instance is a lease end for every document it holds.** First, each document that is dirty or holds a core-held draft is written as a create-only set-aside copy with cause `stopped`, fenced while the instance holds its fence (above), on the same terms as on a lost lease: owed compute work is settled or cancelled as at any lease end (below), core-held drafts are committed into the copy, and an owed write in flight or `Overdue` does not hold the copy back. Each document is then settled as on expiry. A shell must not stop an instance while any document lease is within its time-to-live; a shell that does gives up "a reconnect loses nothing" for those documents, and says so to their holders.
  - **Every way a lease ends is a settle boundary** (*decided 2026-12-09*): release, take-over, expiry (including expiry after a disconnect), and revocation. The lease ends on every path, and its settle runs at that point: the document's owed work and core-held drafts are settled as the holder's own steps. If the settle completes, the document is free; if it cannot, the document enters `settle-owed`. This adds a boundary to ADR-0003 D2's list (l.56–60).
    - Release and take-over settle as part of the command.
    - **A voluntary release waits for owed compute work** (*this record's choice*). The release command is refused while a compute effect for that document is owed, and the refusal names the effect; the holder waits for it or cancels it explicitly. Expiry, revocation, take-over and stop still cancel it (below).
    - Expiry and revocation are settled by the `Service` settle row (D7). Under revocation the settle re-admits the owed work, and a denial rolls it back (D9).
    - **What a settle covers** (*decided 2026-12-09*). Only drafts the core holds as begin, commit and cancel operations (ADR-0006 l.728). Release commits them, and so does a take-over from a holder with a live `Person` connection; a take-over from a holder with none cancels them, as expiry does, and so needs the taker's own `Person` data-loss confirmation (D13; *this record's choice*, keeping the decision consistent with D13); expiry and revocation cancel them, and the holder gets a Messages line for each cancelled draft. On take-over, a committed draft is re-admitted under the old holder's current ceiling, like owed work (D9); if it is denied, it is cancelled instead, with a Messages line. A draft a front end has not handed in before it disconnects is lost. The members' front-end ADR (open question 3) must therefore require front ends to hand drafts in as core operations.
    - **Owed compute work at a lease end, a lost lease or a stop** (*this record's choice, the fail-closed option*). Only a bounded solve is settled inline: the footprint sketch solve, at most three rounds ("a settle is at most three solves", ADR-0003 D2, l.70 and l.74; `MAX_ROUNDS` in `settle_pending_inline`, `crates/signex-app/src/library/editor/footprint/updates/sketch/solved.rs:95-110`). Every other owed compute effect (ADR-0006 l.411), such as the integration check (D8 rule 4) or the long part of a row over the time budget (D13), is cancelled with the meaning of a refused result (a voluntary release is refused instead, above): the integration leaves shared state unchanged, and the long row's step is rolled back as in D9. So no settle waits on a compute effect.
      - **A settle that ends unsolved is a rejection.** If the inline settle ends in `supersede()` (`crates/signex-app/src/app/footprint_solve.rs:247`) with the sketch unsolved, after its three rounds or when `snapshot_request` returns `None` (`solved.rs:105`), it counts as a rejected solve and is rolled back as in D9 (ADR-0003 l.90), with the rule id `sketch-unsolved`. "Unsolved" means a solve is still owed (`is_solve_owed()`) when the settle reaches `supersede()`; a drag whose last solve succeeded is never rolled back (*decided 2026-12-10*). The next holder's save never writes an unsolved sketch.
    - **When a settle cannot complete:** an owed write of the document is still in flight or is `Overdue`, a notice that leaves its slot open (ADR-0006 l.515–516). Owed compute work never holds a settle (above). The document then stays in `settle-owed` and is not leased again.
    - **The settle runs again by itself** (*this record's choice*). The owed write's completion, or its `Lost`, re-triggers the `Service` settle (D7). A completed settle frees the document, so a save that lands a second later leaves nothing stuck. A `Lost` write's slot is closed and keeps its unconfirmed hash among the core's own-write hashes (ADR-0006 l.514; ADR-0003 D5, l.110), so that settle completes with the document still dirty, as the rollback below leaves it.
  - **A member with the session-wide flag may roll a stuck document back** (*decided 2026-12-09*). It is a `Person`-only, session-wide command; an agent cannot issue or answer it (D8, no self-escalation).
    - **What it changes** (*this record's choice*). Only an owed write can leave a document stuck: a bounded solve is settled inline and every other owed compute effect is cancelled ("Owed compute work at a lease end", above). The rollback closes the write's slot as `Lost`, keeping its unconfirmed hash among the core's own-write hashes (ADR-0006 l.514), so a write that lands late is recognised as the core's own. It changes no content: the document's content and unsaved steps stay, the document stays dirty, and nothing marks it saved.
    - So it needs no data-loss confirmation and writes no set-aside copy. A rollback that rewound content would need the `Person`'s data-loss confirmation (D13) and would first write a fenced create-only set-aside copy; none does now.
    - The original holder is told, and the document can be leased again.
    - It carries the document's revision (`if_revision`) and checks `settle-owed` again when it executes. If a late settle completed in between, the rollback is refused and nothing changes.
    - **With no flag holder present** (*this record's choice*). If no member with the flag has a live `Person` connection (for example, when the only one is the revoked holder of the stuck document), the core reports the stuck document to the policy source, as an output to the handle's holder, as D6 does with refusals. The rollback waits for a flag holder to be present.
  - Each path has its own exit-check test: release, take-over, expiry, a reconnect within the time-to-live, and expiry after a disconnect in SS-7; revocation in SS-6.
- **Saving a document is a write.** A save of a document leased by another acting user is denied. Save All saves the documents the requester holds and the unleased dirty ones not in `settle-owed` (D10), and names each document it skipped with its holder or with `settle-owed`. A document holding another acting user's unsaved steps follows D13. Autosave writes recovery copies, not documents.
- **Region, net and layer leases are not in v1.** With one holder per board, routing, zone and push-and-shove leases (ADR-0007 D4) are not needed. They come back with the relaxation in D20. SS-7 wires `check_lease` (`engine.rs:235-243`) to the document lease, so the holder check runs before every execute, undo and redo of a board.
- **The extension lease hook** (#3076) gets the subject in SS-7.
- **The desktop.**
  - The desktop's `ProjectLease` adapter maps to the registry lock (D1), with a constant fence. Behaviour does not change.
  - With one member, the desktop never needs a document lease.
- *This record's choice:* the fence is a parameter of the first `DocumentStore` write method (ADR-0006 5a), with the desktop's constant value.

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
  - **The depth cap** evicts the oldest steps, whoever recorded them. The holder could not undo another member's older steps anyway. The cap is the `undo_depth` preference (1–1000, `crates/signex-app/src/undo_depth.rs:15`; `MAX_UNDO_DEPTH`, `crates/signex-history/src/history.rs:18`), and `DEFAULT_UNDO_DEPTH` = 100 (`history.rs:12`) only when it is unset. (ADR-0003 l.82 records the engine's `MAX_HISTORY_ENTRIES = 100` of that time, not this default.) In a session with more than one member it is session-scoped (D2), so one member's preference cannot evict another's steps sooner.
- **Selective undo** gets its own ADR (ADR-0007 D6.6).
- **The desktop** does not change.

### D13. Session-wide commands, confirmations, a time budget

*Decided 2026-12-08 (Hakan).*

- **Session-wide commands** need the ceiling's session-wide flag: branch switch, Save All, project settings, rules and project move. They are session-wide from SS-0b, by an id list until the catalog carries a flag.
- **Data-loss confirmations.** A confirmation that lets data go (discarding unsaved edits, an overwrite, a branch switch or project move that drops changes, a take-over that cancels a disconnected holder's drafts (D11), choosing an agent branch's version of a document changed on the shared side (D8)) counts only as a `Person`'s own argument, or as a consent (D7) from a `Person` of the same acting user. An agent cannot pass one as an argument.
- **Discard, revert-to-saved and History restore.**
  - Discarding or reverting a document is a write that needs its lease.
  - It also needs the session-wide flag when the document holds unsaved steps of another acting user, or that user's consent (below); otherwise it is refused with `footprint-unsaved-steps` (D7).
  - History restore of the project is session-wide.
- **Saving another member's unsaved steps** (*this record's choice, the fail-closed option*). After a hand-over, or when a lease ended with the document still dirty, a document can hold unsaved steps of another acting user.
  - Saving or committing such a document needs the session-wide flag, as discarding it does, or consent (D7; otherwise refused with `footprint-unsaved-steps`) from every acting user whose unsaved steps it carries, each from a `Person` of that user who is still a member. The consent route is an exception to D7's same-user rule, so a holder after a hand-over is not stuck when no flag holder is present. Save All already needs the flag; it saves such documents and lists them.
  - **How that consent is asked.** The Ask goes only to the `Person` connections of each user whose steps are carried. If one of them has no live `Person` connection, the request is refused at once, not parked, and the requester falls back to the session-wide flag. SS-8 wires it, on SS-1's Ask routing.
  - **Discard still needs the requester's own confirmation.** The other users' consent is added to the requester's own data-loss confirmation (above); it never replaces it.
  - The commit is authored by the acting user who runs the save or commit (D15). Provenance names the acting user of each step it carries.
- **Routes only the flag can open are reported when no flag holder is present** (*this record's choice, the fail-closed option*). When a request is refused because it needs the session-wide flag, and no member with the flag has a live `Person` connection, the core also reports the refusal to the policy source, as an output to the handle's holder, as D6 does with refusals. That includes rolling back a stuck document (D11), saving or discarding another member's steps without their consent (above), a multi-document command over another member's unsaved steps (`footprint-unsaved-steps`, D10), and a take-over. The policy source decides whether to give the flag to a present member.
- **No dialog gates a core command** (ADR-0006 l.390).
- **The time budget.** `execute` has a time budget, and long work is a compute effect (ADR-0006 l.411). The core reads no clock (S3, l.717), so the shell measures. *This record's choice:* the budget is 100 ms per `execute` at the 95th percentile on each reference project, the response limit within which a user perceives a reaction as immediate (Card, Moran and Newell 1983; Nielsen 1993). A row over budget moves its long part into a compute effect, which a lease end cancels and rolls back (D11). SS-8 names the reference projects. A CI bench fails any row over budget, and a test proves the bench fails on a row made slow on purpose.

### D14. Running code

*Decided 2026-12-08 (Hakan), except where marked.*

- **Location never grants a run; only a person's answer for exactly these inputs does.**
- **The desktop does not change.** A notebook's location only decides whether the outside-project question is asked (`trust.rs:161-166`). The project's first-run question still applies, bound to the hash of exactly the run's cells and helpers (`trust.rs:168-179, 186-210`).
- **Answers move into the acting user's `Grants` at ADR-0006 5e,** keyed by acting user, project and that hash. Only the acting user who runs the cells answers.
- **Agents.** `RunCells` is its own grant. An agent may not run cells in a session with more than one member.
- **Extensions.**
  - Extension work without an acting user writes no document and no person's store.
  - *This record's choice:* it may write its own `ext.<name>` kinds in the session's scope (ADR-0006 l.530). On the desktop, extension work runs under the default id, so l.530 holds as it is.
  - Which extensions a shell installs is its configurator's choice.

### D15. Diagnostics, provenance, git and ids in files

*Decided 2026-12-08 (Hakan).*

- **Diagnostics** go to the subject that caused them. An agent's diagnostics also go to its acting user's `Person` connections, so lines such as "Undone: Command client: … (command client, pid N)" stay in the person's Messages (`agent/tests/origin.rs:78`).
- **Provenance** records the acting user, the delegation chain, the rule id and the policy epoch. It is where an agent's part in a change is recorded.
- **Git.**
  - The author is the acting user's own identity, resolved in the `VersionRecorder` adapter.
  - For the default id, the order is today's: environment, repo config, global config (`git_identity.rs:13-15`).
  - For any other acting user, neither the process environment nor any git config is read. The repo config is excluded too, because every member of the project shares it. A missing identity fails with "identity not configured".
  - An agent is never the author: a commit from agent changes uses the user's git identity, never a bot's (ADR-0007 D4, l.63). ADR-0007 D4 says nothing about the committer; *this record's choice* is that the committer is the author. There are no co-author lines in v1.
  - The author is the acting user who runs the save or commit, also when it carries another acting user's steps after a hand-over (D13).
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
  | `CHANGING` | `crates/signex-io-native/src/recovery_store/records.rs:20` | the lock of the records of owed recovery-copy moves |
  | `STATE` | `crates/signex-app/src/config_root.rs:123` | the config folder |
  | `NEXT_REVISION` | `crates/signex-engine/src/lib.rs:385` | the revision source |
  | `TMP_COUNTER` | `crates/signex-types/src/atomic_io.rs:68` | temp file names |

  Test-only, outside the ratchet: the `thread_local!`s of `crates/signex-engine/src/transform/rubber_band/counters.rs:10, 58, 103`, because the module is declared `#[cfg(test)] mod counters;` (`rubber_band/mod.rs:81-82`) and its re-export is `#[cfg(test)]` too (`rubber_band/guard.rs:34-35`), so a production use would not compile (checked at `17906647b`); also `exec/guarded.rs:64-65` and `rubber_band/env/grid.rs:163-164`.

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

*Decided 2026-12-08 (Hakan); the opening condition decided 2026-12-09.*

- **From SS-0b, the core refuses a membership with more than one member** (`multi-member-not-ready`), at construction or as a snapshot. The refusal is reported back (D6).
- **The gate opens** when all three hold:
  - every slice from SS-0b to SS-9 has landed, including SS-1 (no shared ambient origin), SS-3 (no process-wide member state) and SS-6 (revocation reactions);
  - the SS-4 census is green, so the footprint check rolls back instead of only reporting (D10);
  - the members' front-end ADR (open question 3) is accepted.
- The PR that meets the last of them removes the refusal and its test.
- **The desktop** has one member and is unaffected.

### D20. Rules that assume one actor hold per document

*Decided 2026-12-08 (Hakan).*

- **One actor per document.** In a session with more than one member only the lease holder edits a document (D11), so each document has one acting user at a time. The rules that assume one actor hold per document, with the holder as the actor:
  - **ADR-0003 D3:** a drag batch's anchor and a rejected solve's restore (l.89-90) touch only the holder's steps.
  - **ADR-0006 classification step 2 (l.728, #3194):** the unfinished change settled is the holder's, in that document.
  - **`docs/DECISIONS.md:1936` (#3577):** the draft landed before an agent's `apply_edits` is the holder's, because an agent edits only documents its acting user holds.
- **Every way a lease ends settles first** (D11), so the next holder never edits on top of another holder's owed work. A disconnect ends no lease; only the time-to-live running out afterwards does, and that expiry settles like any other.
- **The later relaxation** is concurrent editing of one document, with drafts and owed work per subject and preconditions per object for conflicting edits. It gets its own ADR.

### D21. Restarts and outside changes

*Decided 2026-12-08 (Hakan).*

- **A restarted instance** starts with no ceiling (`no-ceiling`) until the policy source sends a full snapshot.
  - Document leases do not survive a restart.
  - The project lease is taken anew with a higher fence, so the old instance's writes are refused.
  - The first snapshot it accepts must carry that new fence (D6).
  - While it has no ceiling, only the core's own Service row "apply a policy snapshot" is admitted; every other request, Service rows included, is refused `no-ceiling` (*decided 2026-12-11, Hakan, #3811*).
  - Set-aside and autosave copies are found by their restart-stable recovery key (D4). The instance moves the old fence's autosave copies to set-aside copies as D11 says; a refused move is reported and does not hold back autosave. They are offered, and restoring is session-wide, except `run-ended` copies, which only their run's user restores, onto that run's branch (D11).
- **A push or other external change** reaches a live core only as an external change (ADR-0006 l.572).
  - The core never writes over it silently.
  - Reloading the changed document is a write by its lease holder, or a session-wide command if it has no holder. A reload over unsaved steps follows D13: the requester's own data-loss confirmation, and the flag or consent for another member's steps (otherwise `footprint-unsaved-steps`, D7).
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
| (j) Acting user at ADR-0006 5c | A smaller SS-0 | Effects added in between ship without it. |
| (k) One confine root set | No new type | Puts policy in the adapter. |
| (l) Drafts and owed work per subject now | Concurrent edits in one document | Rewrites ADR-0003 D3 and ADR-0006 settle for v1. Deferred to the relaxation (D20). |
| (m) Several trust domains per process now | Density | The statics of D16. |

## Slices

They land one PR at a time. Each slice can be reverted by reverting its PR. The stop rule for every slice: stop and come back to the maintainers if the exit check fails, or if a desktop behaviour test must change in a way "Consequences" does not list. The order is SS-0a, SS-0b, SS-1, SS-2, SS-3, SS-4, SS-5, SS-7, SS-6, SS-8, SS-9. An unattended agent's branch work (D8) is not one of these slices: it lands with the `signex-vcs` branch-port slice (the table's last row), and the D19 gate does not wait for it.

| # | What ships | Exit check | Gate |
|---|---|---|---|
| SS-0a | Types only: `EffectScope { origin, confine }` with the acting user; `OriginClass`; the `Confine { read, write }` shape; `Origin` without `Default`. No behaviour change. | `Origin` has no `Default`. `Confine` refuses `write` outside `read` at construction. The desktop and the CLI build the same roots as today. Every existing test passes unchanged. | may land before acceptance; before ADR-0006 5a |
| SS-0b | Admission semantics: subject input; ceiling and membership types; `unrestricted()` with `{default id}` and its guard; `no-ceiling`; the `Service` handle; `Person` bound to transports; rule ids; journaling (D7); the explicit capability column, then the `Read` arm removed; `effect-exceeds-capability`; footprint defaulting to the whole project; the session-wide id list; consent through `answer`; owed work re-admitted, red test first, and rolled back when denied (D9); the multi-member gate; the ambient-read ratchet | (1) Owed agent work issued under `auto-edit` is denied after a drop to `plan` (red on the base). The document returns to its last finished state, the holder gets a Messages line, and a save after the denial never writes an unsolved state. Today no agent command applies a change before its owed work is re-admitted, so in SS-0b the denied work has applied nothing and only the Messages line is tested; the rollback of an applied change is tested when an agent command first applies one before re-admission (*decided 2026-12-10*). (2) A core with no ceiling denies with `no-ceiling`. (3) `unrestricted()` from an unlisted file fails the guard. (4) No transport test produces `Person` from an agent credential or from content, or `Service` without the handle. (5) A replayed or edited consent ticket is denied, and so is a ticket for a whole-project command after any document's revision changed. (6) Every catalog row has an explicit capability. A write effect from a `Read` row is refused. (7) A two-member membership is refused. (8) The golden table, including the `Service` rows, and the monotonicity test pass. (9) The existing `agent::tests::permission` and `signex-commands` permission tests pass unchanged, except one: `a_second_click_within_the_guard_does_not_answer_the_next_request` runs a whole-project command between two requests, so the second request's ticket is stale and is now denied with `consent-stale`, as D7 requires (*decided 2026-12-10*). | after acceptance; before ADR-0006 5a's first effect reachable by an agent |
| SS-1 | The subject threaded through; modes and allowances per connection; Ask and diagnostics routing; the goal grant and parked Asks (D8) | The ambient-read ratchet is at 0. #3607 is closed. An Ask reaches the acting user's `Person` connections. "Undone: Command client: … (command client, pid N)" still reaches the person's Messages. An agent without a live `Person` connection and without a covering goal grant is refused every request, reads included (`no-goal-grant` / `outside-goal-grant`). With a covering grant it reads only within the grant's scope and before its expiry, and every shared-document write it asks for is refused (`unattended-shared-write`). Writing a goal grant that overlaps one in force is refused, and a grant id is never reused; a request that two grants in force still cover is refused (`ambiguous-goal-grant`). The monotonicity test varies `covered`, `bound` and `ambiguous`. An agent cannot write or widen a grant. A request cannot set the `now` its grant is checked against. A parked Ask is neither refused nor timed out, survives until the user's next `Person` connection, and only that user answers it; on grant expiry it is dropped with a Messages line. | before ADR-0006 slice 6 |
| SS-2 | Per-user routing; kind locality and the conformance test; the session-scoped list (D2), `undo_depth` included; network read as a person's grant; git identity (D15); the hosted configurator refuses the default id | A two-user test on `signex-io-memory` shows B cannot see A's personal kinds. A mirrored machine kind fails conformance. A non-default user with no identity fails with "identity not configured". `a_network_command_needs_the_network_read_grant` reads the person's grant. The golden list classifies `undo_depth` as session-scoped. | per port: ADR-0006 5c, 5e, S-L |
| SS-3 | The census and the S2 ratchet over D16's scope | Every census line is "goes" or "stays, no member data", with a reason, and the baseline of "goes" lines is empty. For each static that goes, a test runs two cores in one process with different acting users and asserts that neither core's output contains a value the other wrote. | after SS-2; fonts with ADR-0006 N4 |
| SS-4 | Footprint classes, the census, then enforcement | Every row has a class in the golden file. The check reports while the census is open and rolls back once it is green. A failed rollback restores the snapshot taken before the command. | per area, with ADR-0006 slice 6 |
| SS-5 | Provenance; undo v1 | The D12 cases each have a test, including a group over two documents; the hand-over case is SS-7's, because hand-over lands there. `revert` of a person's own step is denied. The desktop undo tests pass unchanged. | after SS-1 |
| SS-7 | Project lease and fence over every listed write, checked by the store; set-aside copies on loss; document leases (commands, time-to-live, renewal stopped on disconnect, take-over, settle on every end and again when an owed write ends, the stuck-document rollback, command-long multi-document leases with the footprint saved at the end); `check_lease` wired; the lease hook gets the subject | A write, commit, push, journal append, artifact, autosave or recovery-copy remove with a stale fence is refused by the store, and a set-aside write that would overwrite an existing set-aside key is refused; a stale instance's `lost-lease` set-aside written before the new fence's move survives the move byte-identical, and the hosted configurator refuses an adapter D11 lists as unfenceable. A fence refusal puts the core on the lost-lease path and stops autosave. A lost lease leaves a set-aside copy of every document that is dirty or holds a core-held draft, with a bounded solve settled, other owed compute effects cancelled and core-held drafts committed into it; a lease that expires while an integration check is in flight leaves shared state unchanged and the document free; a settle that ends in `supersede()` with the sketch unsolved is rolled back as a rejection; an unfenced set-aside create naming a fence the store never issued, or the current one, is refused, while an instance two fences behind still lands its `lost-lease` copy, and a fence superseded more than 60 days ago is refused; a voluntary release is refused while a compute effect for the document is owed, naming the effect, while expiry, revocation, take-over and stop cancel it; a lease lost while a save is `Overdue` still leaves the copy, and a result arriving afterwards is not applied. A non-holder's edit and save are denied. An owed write that completes or is posted `Lost` re-triggers the settle and frees a `settle-owed` document, which stays dirty after `Lost`. A stuck-document rollback changes no content: it closes the owed write's slot as `Lost`, keeps the unconfirmed hash, the content and the unsaved steps, and leaves the document dirty. With no flag holder present, the stuck document is reported to the policy source. A take-over from a disconnected holder is refused without the taker's data-loss confirmation. `moved-autosave` and `stopped` (while the fence is held) set-asides with a stale writer's fence are refused by the store, and a `moved-autosave` keyed by the older fence is checked against the mover's fence; a second unfenced create for the same writer fence, document and cause with other content is refused and reported; a stale instance that set aside every dirty document on `lost-lease` and then stops still lands each document's copy. A move removes the old autosave copy only after its create succeeded, and a refused move is reported and does not stop autosave. In a two-member session, a multi-document command is admitted for `Save` too: an `auto-edit` agent's Annotate asks once, and a ceiling without `save` refuses it before any edit. After a multi-document command, no document of its footprint is left unheld with unsaved steps: the footprint is saved before its leases are released, and a document whose save failed (`Failed` or `Lost`) stays leased with a Messages line, as does one whose save is `Overdue` until it completes. Save All takes no lease, skips other holders' and `settle-owed` documents, and names them. With the default time-to-live of 5 minutes (D2), a holder who disconnects and reconnects within it loses nothing: drafts, owed work and a supervised agent's work are intact. A result for the agent arriving during that time is held unapplied, then re-admitted on reconnect, or denied and rolled back at expiry; an agent Ask open at the disconnect is dropped with a Messages line at expiry. No request or result renews a lease without a live `Person` connection. A take-over from a disconnected holder cancels the drafts. Stopping an instance first leaves a create-only set-aside copy of every document that is dirty or holds a core-held draft, with core-held drafts committed into it, also while a save is `Overdue`, and then settles every held document as on expiry. A set-aside create whose key already exists succeeds. One test each for release, take-over, expiry, and expiry after a disconnect: owed work and core-held drafts are settled as the holder's steps (drafts committed on release and on a take-over from a connected holder, cancelled with a Messages line otherwise; on take-over, a draft the old holder's current ceiling denies is cancelled with a Messages line). A request cannot set the instant of `now`, and a clock step backwards does not extend a lease. While its user is disconnected, a supervised agent's writes to shared documents are refused; when the lease then expires, its owed work is denied and rolled back. A document whose settle did not complete is never leased before it is settled or rolled back with the approval of a member with the session-wide flag (`settle-owed`). That rollback tells the original holder, is refused when a late settle completed first, and is refused when an agent or a member without the flag asks for it. A multi-document command, and undo of a multi-document group, holds the extra leases only while it runs, except a document whose save failed, and is refused at once while another holder has one. The hosted configurator refuses a `DocumentStore` adapter without an atomic content compare-and-swap. The D12 hand-over case passes. A restarted instance finds the old instance's recovery copies; restart, edit, autosave leaves the old copy byte-identical, and a stale instance's autosave is refused. Two desktop windows still open one project. `API_VERSION` is bumped. | after SS-1 |
| SS-6 | Policy snapshots with a policy epoch and the instance's fence; refusals sent back; the reactions | The core outputs its fence to the handle's holder once it takes the project lease. A stale snapshot is refused and reported, and so is a first snapshot after a restart that carries the old fence. A cut removes parked asks, owed work, agent sessions, leases and fan-out. Revocation settles the holder's documents (D11). A save after a revocation never writes an unsolved state: owed work denied on re-admission rolls back to the last finished state (the SS-0b mechanism) and the holder gets a Messages line. A goal grant's revocation ends the agent's run and drops its parked Asks with a Messages line. The policy source's epoch obligation (D6) is pinned by a test that a lowered epoch is refused. A chained commit after a revocation is denied. The same inputs give the same decisions. | after SS-1 and SS-7 |
| SS-8 | Session-wide rules; data-loss confirmations; discard and restore; saving another member's steps; the budget | The five commands are denied without the flag. A refusal for lack of the flag, with no flag holder present, is also reported to the policy source. A reload over unsaved steps follows D13. An agent's data-loss confirmation passed as an argument is denied. Saving or committing a document with another acting user's unsaved steps is denied without the flag or the consent of every user whose steps it carries, and the commit's author is the requester. That consent goes only to those users' `Person` connections and is refused at once when one of them has none. A discard with their consent still needs the requester's own data-loss confirmation. A multi-document command whose footprint holds another acting user's unsaved steps is refused without the flag or their consent. The bench names its reference projects, holds every row to 100 ms at the 95th percentile, and fails on a row made slow on purpose. | after ADR-0006 slice 6 |
| SS-9 | Running code in sessions with more than one member | Trust is keyed by acting user, project and hash. An agent's `run-cells` is denied in a session with two members. Extension work without an acting user writes only its own `ext.<name>` kinds. | after ADR-0006 S-L and S-N |
| Branch port | An unattended agent's branch (D8) on the `signex-vcs` branch ports (#1715) | A run, identified by its goal grant, is refused shared-document writes while it is bound, also after its user reconnects (`branch-bound`). At grant expiry, grant revocation and membership revocation, `Service` writes each dirty branch document as a create-only `run-ended` set-aside copy, the user (while still a member) gets a Messages line naming each copy, and nothing is committed. A `run-ended` copy's key names its run; it is offered only to the run's acting user, who restores it without the flag and only onto that run's branch, and a restore of it onto a shared document is refused. Integration is one multi-document command: it is refused while another member holds a document it replaces, refused when the `if_revision` of any document the check read is stale, and refused over another acting user's unsaved steps without the flag or their consent (`footprint-unsaved-steps`); its check runs as a compute effect, and a result in which a document fails to load or cross-document consistency fails leaves shared state unchanged, while an ERC or DRC violation does not refuse it; it applies as one undo group or not at all and saves its footprint, and nothing is written to the session's branch first. Choosing the branch version of a document changed on the shared side since the branch point is refused without the person's data-loss confirmation. No `.snx*` file is merged as text by git. | after SS-1 and SS-7, with the `signex-vcs` branch ports; outside SS-0b..SS-9, so the D19 gate does not wait for it |

## Changes to other records

The PR that lands this record adds a "proposed" pointer under each item below, and an "Amended" header line to ADR-0003, ADR-0006 and ADR-0007. If this record is not accepted, they are removed.

**ADR-0003**
1. **D2 (l.52–60).** In a session with more than one member, every way a document lease ends is a boundary (D11), and owed work denied on re-admission is rolled back as a rejection (D9). On a shell that serves several people, writing the set-aside copies of a lost project lease is a boundary too, for compute work and drafts only; an owed write in flight does not hold it back (D11).
2. **D3 (l.76–93).** In a session with more than one member, a document's batches and solves have one actor, its lease holder (D20).

**ADR-0006**
1. **l.273.** Cores of different trust domains share a process only once the S2 baseline is empty (D16).
2. **l.374.** `query` takes a `CallContext` and is admitted for membership and project read.
3. **l.377.** `consent` is a ticket, recorded only from a `Person` `answer` call and used once (D7).
4. **l.378.** `Person` is bound to a transport, and `Service` to a handle (D3).
5. **l.380.** Replaced by D1 and D4.
6. **l.483.** Credential-derived data is keyed by the credential's owner.
7. **l.525.** `EffectScope` drops its `capability` field.
8. **l.526.** The acting user lands in SS-0a, not ADR-0006 5c. This amends the 2026-12-07 decision.
9. **l.528.** `Confine { read, write }` (D5).
10. **l.537–550 (N11).** Kinds declare a locality, and a synced item is a claim (D18).
11. **l.602.** All owed work is re-admitted; returned and chained effects follow D9.
12. **"Events are a return value, not a bus" (l.596–602) and H2 (l.693–697).** Per-member fan-out: document and check results go to every member; an Ask and an agent's diagnostics follow D8 and D15; another member's event never moves my view.
13. **l.686.** Its sentence that multi-user editing, presence and authorisation are out of scope is replaced: this record decides the core's part, and presence stays with the shell.
14. **l.728.** Classification step 2 holds per document, with the holder as the actor (D20).
15. **l.770.** The S2 ratchet's scope widens (D16).
16. **l.913.** ADR-0006 5a needs SS-0a's types. *This record's reading:* until SS-0b lands, ADR-0006 5a's effects are admitted by today's rules (the allowlist and the mode gate) applied to the subject.

**ADR-0007**
1. **D4.** Leases are enforced by the core, with a holder and a fence. Region leases come later (D11). The author rule of D15 applies.
2. **D6.4.** The remote origin is for sync between instances only.
3. **D6.6.** Undo v1 (D12) is the interim rule.
4. **D7.** Policy belongs to the shell's policy source, enforcement to the core.

**`docs/DECISIONS.md`**
1. **l.1934.** With more than one member, an Ask goes to the acting user's `Person` connections, and modes are kept per connection. On a shell that serves several people, an Ask from an agent whose user has no live `Person` connection is parked, not timed out (D8).
2. **l.1936.** The draft is the holder's (D20).

## Open questions

1. **How fine the footprint classes are.** Settled by the SS-4 census.
2. **The memory of snapshot undo when one instance holds many members' documents.** **Recommendation:** measure snapshot size per document kind, and cap history per instance.
3. **The members' front end.** ADR-0006 epic D10 and ADR-0007 D5 rule out an editing web front end. **Recommendation:** a desktop shell that drives a remote session over the ADR-0006 S-A wire protocol (ADR-0006 "Compatibility", the wire item at l.503). Its own ADR must be accepted before the D19 gate opens (D19), and it must require front ends to hand their drafts to the core as begin, commit and cancel operations, so a disconnect cannot lose an unsettled draft (D11).

## Consequences

- **Admission is the one place where rights are decided, per subject.** A shell's policy reaches the core only as data.
- **Observable desktop changes,** each with its own `docs/DECISIONS.md` row:
  - modes and allowances are kept per connection (#3607);
  - the network read grant moves to the person (SS-2, one test changes).
- **What does not change on the desktop:** the explicit capability column pins every built-in row to its current class, so desktop rows keep their behaviour; only a write effect issued under a `Read` row is newly refused. Extension rows keep today's behaviour on the desktop until Extension API v2.
- **v1 co-editing is per document.** Two members never edit one document at the same time.
- **A dropped connection costs nothing within the lease's time-to-live.** The document stays held and nobody else can edit it until the holder returns or the lease expires; on expiry, core-held drafts are cancelled with a Messages line. A draft a front end never handed in is lost (D11).
- **In a session with more than one member, a multi-document command saves what it touched.** Annotate or an ECO ends with its documents saved (D10), so it is admitted for `Save` as well as its own capability, and an `auto-edit` agent's Annotate asks once. It cannot be left unsaved for a later discard. One dirty release by a member who then goes offline blocks Annotate or an ECO over that document until a flag holder saves it, for example with Save All (`footprint-unsaved-steps`, D13). On the desktop and the CLI (one member, D1) nothing changes.
- **Integrating an agent branch in a busy session may need retries.** A change to any document its check read refuses it (D8 rule 4).
- **Whole-project commands are hard to run in a busy session.** They are refused while any document is held by someone else (D10), and their consent tickets go stale whenever any document changes (D7).
- **SS-7 changes the extension lease API** and bumps `API_VERSION`.
- **The shells pay the fan-out;** the core publishes nothing (ADR-0006 epic D12).

## References

- ADR-0003: D2, D3 (l.76–93), D4, D5
- ADR-0006: "Driving ports" (l.370–390), "Driven ports" (l.392–412), the port table (l.475–495), "Compatibility" (l.499–504), "The effect contract" (l.507–518), "Admission and confine" (l.520–531), "Personal settings and grants" (l.533–550), "Native IO" (l.562–578), "Events are a return value, not a bus" (l.596–602), "Core and adapter state" (l.682–731), "Enforcement" (l.746–775), "Slice gates" (l.911–918)
- ADR-0007: D1, D2, D3, D4, D6, D7
- `docs/DECISIONS.md` (l.1934, l.1936); `docs/AGENT_SOCKET.md`, "Permission modes"
- Issues: #2253, #2274, #2429, #3065, #3076, #3194, #3250, #3301, #3320, #3411, #3577, #3607, #1715, #1923, #2977, #2326
