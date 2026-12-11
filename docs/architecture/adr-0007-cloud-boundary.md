# ADR-0007 — The application core carries no cloud vocabulary; what a hosted service may rely on

- **Status:** Proposed. *D5 and #2431 accepted 2026-12-02*, with Hakan's decision (2026-12-01/02 design thread) and [Caner's ack](https://github.com/alplabai/signex/pull/3454#issuecomment-7356127164). The rest of ADR-0007 stays proposed. Accepted: the domain-crate IO lint runs in CI; CI checks the viewer's crates for wasm32 (ci.yml, 'Check the viewer core for wasm32'), and driving that check from the DOMAIN set is still to do; the browser viewer is a system that hosts no core and reuses `DOMAIN` code only. Open question 1 is closed in favour of version-control ports.
- **Amended 2026-11-27** ([maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928), Hakan): the core is shell-agnostic; whatever shell hosts it (the desktop app, a hosted service's server, a future web or mobile front end) wraps it with its own adapters (D7). D4, D5 and the Consequences carry a note where they read otherwise. D7 is decided; the rest of the record stays proposed.
- **Amended by [ADR-0008](adr-0008-shared-sessions.md)** (accepted 2026-12-09, #3694): D4, D6.4, D6.6 and D7. Each carries an "Amended by ADR-0008" pointer (#3726).
- **Scope:** what the shared code, and the application core of ADR-0006 in particular, may and may not contain so that a hosted service built outside this repository can use it:
  - no account, plan, licence or AI type in the core
  - git as the only remote-storage path
  - a hosted agent entering through the agent path (in a desktop window; in another shell, see D7)
  - the core hosted by any shell, a hosted server among them, each with its own adapters (amended 2026-11-27, D7)
  - a read-only browser viewer built from the DOMAIN crates
  - what the core must keep possible for real-time co-editing later
- **Builds on:** [ADR-0006](adr-0006-application-core.md) (one application core, driving and driven ports; accepted, #2327), [ADR-0003](adr-0003-deferred-work-and-consistent-history.md) (owed work, late results, undo snapshots), [ADR-0001](adr-0001-app-structure-and-boundaries.md) A3.2 (tool ports) and D8 (the agent channel)
- **Amends:** [ADR-0006](adr-0006-application-core.md): the `wasm32` gate bullet under "Enforcement", the domain-crate lint timing under "Enforcement" and slice S-IO, and "A web front end (epic D10)". See "Changes to ADR-0006". The amended places in ADR-0006 carry a "proposed" pointer here until this record is accepted. *Amended 2026-12-02:* the parts accepted (D5, #2431) now carry an "accepted" pointer.
- **Relates to:** #1715 (`signex-vcs`), #1707 (libraries from a git URL), #2245 (Agent mode is built outside this repository), #2429 (object ids minted by the caller), #2431 (no disk, clock or randomness in DOMAIN crates), #2456 (`Origin` in `app/core/`)
- **Tracking:** epic #2326
- **Code change:** none. This record only.

## Context

Signex Community (FSL-1.1-ALv2) is offline forever: nothing is locked and there are no upgrade prompts (`docs/ROADMAP.md` §3). Signex Pro is a separate, private product built on Community (`docs/ROADMAP.md` §3, "Signex Pro"). Its plans and its service design are kept in the private Pro repository and are not part of this record.

`docs/REPOSITORY_AND_CODEBASE.md` §3.3 already states the hard rule: "Hosted services, paid infrastructure and account-backed multi-user state are not part of this repository, and the editor engine must not depend on them."

A hosted service will still build on the code this repository ships: the command vocabulary, the agent path, the version-control capability and the DOMAIN crates, and, per D7, the core crate itself. Without a recorded boundary, each feature such a service needs could add a port, a type or a check to the code every user runs.

ADR-0006 already says where outside concerns belong:
- **Driven side:** "`perform` is the core's single dispatcher." "Every driven-port method is completion-style: it takes a `Reply<T>` and returns nothing." (The effect contract, N10.) A hosted service supplies its own adapter implementing the `signex-io` contracts, plus its own runner, both in that service's repository.
- **Front-end state:** "Preferences, file dialogs and fonts. The core never reads `prefs.json`; it receives `CoreSettings` as values (epic D7)." *Amended by N11 (2026-12-02):* core settings and grants live in the core-owned `PersonalStore`; the UI values of the preferences stay with the shell.
- **Agents:** "In a running window the agent socket does not own or call the core. Its requests enter the GUI loop through the ADR-0001 D8 channel → `Subscription` bridge. The GUI calls `execute` with an agent origin" (Events are a return value, not a bus).
- **Web front end:** "not now; native first; a browser host only if a web front end is scheduled" (epic D10).

This record applies those clauses to a hosted service.

## Decisions

### D1. The core names no account, plan, licence or AI type

- Sign-in state, organisations, seats, plans, entitlements and AI credits are not core state, not `Effect`s and not `CoreSettings`.
- A front end built outside this repository holds them, and passes the core only values the core already understands. This is ADR-0006 epic D7 applied to a new kind of setting.

### D2. This repository holds no cloud port, no licence check and no upgrade prompt

- No cloud-specific port, trait or `Effect` variant is defined here.
- There is no entitlement or licence check, and no code path that changes behaviour by plan.
- What this repository may contain is generic and useful without an account:
  - git remotes over HTTPS;
  - a credential source in the OS keychain (the `keyring` setup of #976);
  - the domain renderers.
- An entitlement can only be enforced by the service that grants it. The client's source is public and can be changed, so a check in the client would protect nothing.

### D3. Remote storage reaches the desktop as git

- A project or library stored by a hosted service is a git repository on a remote. The desktop reaches it through the version-control capability of ADR-0006 (`signex-vcs`, #1715) and the git-URL work of #1707.
- The remote is just a remote: the same code pushes to any git host. A git host adds only an access token.
- No second versioning model is introduced. Version history is the git history.

### D4. A hosted agent is a driving adapter, with no privileges a person lacks

- A hosted agent's tool calls enter the GUI loop exactly as the agent socket's do: `execute` and `query` with an agent origin, through the ADR-0001 D8 channel.
  - *Amended 2026-11-27 (D7): this holds for an agent working in a running desktop window. Where another shell hosts the core, a hosted server for example, a hosted agent is one of that shell's driving adapters. It calls the same driving ports with the same meaning (ADR-0006 H4), with no GUI loop in between.*
- The core gains no AI type. The allowlist of commands an agent may run stays policy, as in ADR-0006.
- **Provenance.** Every command carries its origin: a person, an agent or, once the plugin host exists, an extension. The origin also names the acting user, the person on whose behalf the command runs. Agent work is attributed to that user:
  - a commit made from agent changes uses the user's git identity, never a bot identity;
  - the origin records that an agent made the change.

  Today `Origin` (`app/core/origin.rs`, #2456) is `Person` or `Agent { pid, client }`. The acting user and the extension origin are added by the slice that first needs them, as ADR-0006 adds every `CoreContext` field ("The contract grows with the slices"). The acting user is a plain value, such as the git author, not an account type (D1).
- **Leases.** Operations that need exclusive access to a region of a board (routing, zone edits, push-and-shove, zone fill) may later be guarded by advisory leases. An agent acquires a lease the same way a person does, with no bypass, and that includes a hosted agent's tool calls.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0007 item 1; "What this reverses"):* leases are enforced by the core, with a holder and a fence: mandatory, per document and pessimistic in a session with more than one member. Region leases come later (ADR-0008 D11). The author rule of ADR-0008 D15 applies.

### D5. The browser preview is a read-only WASM viewer built from the DOMAIN crates

- **Viewer:** a read-only viewer compiled to `wasm32-unknown-unknown` from the DOMAIN crates:
  - file parsing and `signex-types`;
  - the render-to-primitives path of `signex-output`.

  It draws a project in the browser: pan, zoom, layer and sheet switching, net highlight, search, cross-probe between schematic and PCB.
- **Why in the browser:** rendering cost moves to the viewer's machine, and interaction (net highlight, layer toggles) needs no round trip.
- **PCB:** the viewer needs a GPU-free PCB render-to-primitives path in a domain crate. The interactive canvas draws through `signex-gfx` (wgpu). GPU-free board drawing already exists in `signex-output`: the board print in `pdf/board/` (#2402) and `fab/draw.rs`. The viewer's path is split out of that code, not built from scratch.
- **Delivery:** the viewer is built in this repository's CI as a versioned artefact. Its source stays here, in the DOMAIN crates. A hosted web app may embed it.
- **This narrowly reopens ADR-0006 epic D10**, for a read-only viewer only. There is no editing web front end and no browser shell for `AppCore`.
  - The viewer uses the DOMAIN crates directly, without `AppCore`: it is a system that hosts no core (ADR-0006, "One IO path", scope). Hierarchy resolution, the project netlist and the export context move into DOMAIN crates and are never re-implemented in the viewer.
  - A `wasm32` check gate covers the `DOMAIN` set in `scripts/check_arch_guard.sh`, so a crate that joins the set joins the gate. The `check` job already builds `signex-mcad` for `wasm32-unknown-unknown`. A spike found the other DOMAIN crates the viewer needs compile too (open question 2).
    - *Amended 2026-12-05 (#3531, #3541, Hakan):* `DOMAIN` is no longer a list in the script; it is the set of crates whose `Cargo.toml` says `[package.metadata.signex] role = "domain"`. See [crate-roles.md](crate-roles.md).
  - **#2431** keeps them that way: no disk, clock or randomness in DOMAIN crates, enforced by `disallowed-methods` and the `wasm32` check gate.
- **Storage access from the browser is coarse-grained.** The viewer asks for "the project at commit X" in one request, as a pack or archive of that commit, not as per-file reads.
- **The same rule binds a future browser shell** (*amended 2026-12-02*, ADR-0006 N10). If a browser shell for `AppCore` is ever scheduled, its `DocumentStore` adapter (`signex-io-browser`) serves per-key reads from a project pack fetched in that one request. ADR-0006's completion-style ports are already asynchronous, so such an adapter would fit without core changes. This record schedules no such shell.
- *Amended 2026-11-27 (D7): D5 does not schedule a browser shell now. The core stays shell-agnostic, so a browser, mobile or server shell stays possible (D7).*

### D6. Real-time co-editing is not designed here; the core keeps it possible

How co-editing works, and who builds it, is outside this repository. These points are recorded because they are cheap to get right during the ADR-0006 slices and expensive to retrofit. They hold for any co-editing design:

1. **Object ids are minted by the caller.** Every new object's id is chosen by the front end and carried as an operand, so replaying a command gives the same ids. Ids are persisted in every file row and survive save, undo, paste and a wire split (one half keeps the original id).
   - **#2429:** new ids come from the caller through an `IdSource`, and the engine never mints one.
   - **Partly implemented:** #2429 part 1 merged in #2442 (`77a809cbe`). Part 2 is open.
   - The #2429 audit found 27 production sites that mint ids today, 8 of them inside `execute`.
2. **The command vocabulary is deterministic and versioned.** This is `signex-commands` (ADR-0006 epic D11, "Its types are versioned"), with targets named in the arguments (epic D1). The same vocabulary serves the CLI, an agent and co-editing.
3. **`CoreOutput` carries per-object deltas** (before and after, by object id), next to the `DocumentPatch` redraw flags. Those flags say which collections changed, not which objects.
4. **A remote origin can be added.** When co-editing is built, `Origin` gains a variant for a command that came from another session, beside the agent origin. It is not added now.
   - **Why it is not a cloud port (D2):** it is a value that names where a command came from, as the agent origin does. It names no service, transport or account, carries only opaque peer and session ids, and any relay can fill it in, including a test or a LAN one. The core still never calls out.
   - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0007 item 2):* the remote origin is for sync between instances only.
5. **Leases and provenance** as D4 states them hold for every peer, person or agent.
6. **Undo becomes origin-scoped inverse deltas** instead of whole-document snapshots. Restoring a snapshot in a shared document would undo other people's work. This changes ADR-0003 D3, so **it is a separate ADR**; this record does not amend ADR-0003.
   - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0007 item 3):* undo v1 (ADR-0008 D12: undo is per document in the shared instance, limited to the requester's own top step) is the interim rule.

### D7. The core is shell-agnostic (amended 2026-11-27)

[Maintainer decision 2026-11-27](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928) (Hakan). ADR-0006, "Core and adapter state", holds the rules (H1–H9, S1–S4).
- **One core, any shell.** The core crate is embedded by whatever shell hosts it: the desktop app, a hosted service's server, a future web or mobile front end. Each shell wraps it with its own adapters. A hosted server is one such shell, and a REST API over the core is just another shell.
- **Which shells ship, and when, is a product decision,** not this record's. ADR-0006 epic D10 still holds: no web front end is scheduled.
- **Each shell has its configurator** (ADR-0006 H6). It creates the core instances and its adapters and connects them. Instances are independent and share no global state (S2).
- **What the core needs for it** is already in ADR-0006: a separate crate with no GUI, GPU or runtime dependency (S1, slice 9), no shell assumptions (S3) and locale-neutral output (S4).
- **What stays with the hosting service.** Multi-user editing, presence and authorisation are part of the hosting service's design and out of scope here. D1 and D2 still hold: that service's adapters hold accounts, plans and entitlements, and the core names none of them. D6 lists what the core keeps possible for co-editing.
  - *Amended by [ADR-0008](adr-0008-shared-sessions.md) ("Changes to other records", ADR-0007 item 4; "What this reverses"):* policy belongs to the shell's policy source, enforcement to the core. ADR-0008 decides the core's part of multi-user editing and authorisation (the subject, admission, leases and per-member undo); presence stays with the shell.
- A hosted service's code is built outside this repository. This repository ships the core crate it embeds; the licence note under "Consequences" says which way the dependency points.

## Changes to ADR-0006

This record changes three items of ADR-0006. The PR that lands it adds a "proposed" pointer to this record:
- under each of the three items;
- on the S-IO row of the slice table;
- on the two diagram labels that called S-IO "not scheduled" (the DOMAIN subgraph label and the S-IO slice-graph node).

The PR also adds an "Amended" header line to ADR-0006. If this record is not accepted, the pointers and the header line are removed.

1. **The `wasm32` gate.**
   - ADR-0006, "Enforcement", says: "**No `wasm32-unknown-unknown` gate now** (epic D10: native first)."
   - **New rule:** a `wasm32` check gate covers the `DOMAIN` set in `scripts/check_arch_guard.sh` (D5, #2431). It does not cover `AppCore`, `signex-core` or `signex-app`.
     - *Amended 2026-12-05 (#3531, #3541, Hakan):* `DOMAIN` is no longer a list in the script; it is the set of crates whose `Cargo.toml` says `[package.metadata.signex] role = "domain"`. See [crate-roles.md](crate-roles.md).
   - `docs/ROADMAP.md`, Application Core, "Not in this plan", is amended to match.
2. **When the I/O lint reaches the domain crates.**
   - ADR-0006, "Enforcement", says: "The lint reaches the domain crates only after slice S-IO, because `signex-types` and `signex-engine` still call `std::fs` today."
   - Its slice table says S-IO is "not scheduled: S-IO waits on a future web front end being scheduled".
   - **New rule:** #2431 schedules the DOMAIN-crate part now, as a `disallowed-methods` gate covering:
     - `std::fs`
     - `Path` probes that touch the disk
     - `Instant` and `SystemTime`
     - `uuid` minting outside the #2429 `IdSource` allowlist
   - The rest of S-IO stays as ADR-0006 orders it.
3. **Epic D10.**
   - ADR-0006, "A web front end (epic D10)", says: "not now; native first; a browser host only if a web front end is scheduled … there is no `wasm32` build gate now, and S-IO is not scheduled."
   - **New rule:** D10 is reopened narrowly, for a read-only viewer only (D5). No editing web front end and no `AppCore` browser shell are scheduled.

## Open questions (not decided here)

1. **Remote sync as core effects.** Whether push and pull become core `Effect`s of the version-control capability, or stay shell-side as front-end commands. This is settled with #1715. *Closed 2026-12-02:* push and pull go through version-control ports. Under ADR-0006 "One IO path", git is not shell-own IO, so a shell-side path is ruled out.
2. **WASM viewer: where project resolution lives.**
   - A spike on 2026-11-16 (Rust 1.97.0) found that the DOMAIN crates the viewer needs already compile for `wasm32-unknown-unknown`. Only `uuid` needs its `js` feature on wasm.
   - A schematic and four boards loaded from bytes in Node, and the bundle was about 630 KB gzip.
   - Open: multi-sheet hierarchy resolution, the project netlist and the export context are built inside `signex-app` from file paths. They must move to a domain crate that works on in-memory files. Where that crate sits is the open decision; it overlaps the ADR-0006 slices that move project loading into the core.
   - Also open: the rendering surface (schematic as Canvas 2D or SVG; PCB through wgpu on WebGPU with a WebGL2 fallback).

## Alternatives considered

| Alternative | What it offers | Why not |
|---|---|---|
| (a) Cloud ports inside `AppCore` (`IdentityPort`, `EntitlementPort`, `AiAgentPort` as core-defined capabilities) | One place for every outside concern | It puts account and AI vocabulary into the shared core, against D2 and the decision that this repository holds no AI code (#2245). The core would have to know about plans, which ADR-0006 epic D7 keeps out. |
| (b) A custom sync API (content-addressed blobs + a version table) instead of git | Fine-grained control over files, previews and permissions | It adds a second versioning model next to `signex-vcs`. It needs its own export tool. Community users could not use any git host. |
| (c) Server-rendered preview only (SVG/PDF per view, thin JS viewer) | No `wasm32` gate; works before the DOMAIN crates are wasm-clean | Render cost grows with viewers, and every interaction (layer toggle, net highlight) is a round trip or a pre-rendered variant. |

## Consequences

- **The licence boundary is the process boundary.**
  - This repository stays FSL-1.1-ALv2 and complete offline, and it never links code from a hosted service.
  - *Amended 2026-11-27 (D7): a shell that hosts the core, a hosted server included, links the core crate in its own process. The boundary is the dependency direction: the shell depends on this repository's crates, and this repository never depends on or links a hosted service's code.*
  - Community users can use git remotes on any host with a token.
- `AppCore` stays free of account, plan and AI types. The ADR-0006 guard needs no new rule for this record.
- A modified client gains nothing, because only the service that grants an entitlement can enforce it.
- Agents, hosted or local, reuse the command vocabulary and the agent path (in a desktop window; in another shell, see D7), with the same leases and the same attribution as a person. Neither adds an event bus (ADR-0006 epic D12).
- **What the shared code must carry:**
  - the D6 points 1–4, added by the ADR-0006 slices that first need them;
  - a follow-up ADR for origin-scoped undo;
  - a GPU-free PCB render-to-primitives path, split out of `signex-output`, before a PCB preview;
  - a `wasm32` check gate on the `DOMAIN` set (D5).
- Per-object deltas (D6.3) add detail to `CoreOutput`. The event-granularity benchmark that ADR-0006 requires before slice 2 must cover them.

## References

- ADR-0006: sections "Driving ports", "Driven ports", "Events are a return value, not a bus", "How DDD (ADR-0001 A2) maps onto it" (the shared command crate), "A web front end (epic D10)"
- ADR-0003 D1–D5; ADR-0001 A3.2 and D8
- `docs/ROADMAP.md` §3 (Community, "Signex Pro"); `docs/REPOSITORY_AND_CODEBASE.md` §3.3
- `docs/DECISIONS.md`, 2026-11-09 (#2245)
- #1715, #1707, #976, #2326, #2402, #2429 (part 1: #2442), #2431, #2456
