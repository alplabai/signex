# ADR-0006 — One application core, many front ends (ports and adapters)

- **Status:** Accepted 2026-11-16 (#2327, merged by Hakan; Caner's review decisions of 2026-11-15 applied). Amended 2026-11-17 (#2443, Hakan): the contract grows with the slices, slice C is the safety net, slice 1b moves the catalog.
- **Amended 2026-11-27** ([maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928), Hakan): the section "Core and adapter state" (H1–H9, S1–S4 and the classification test), the core closure guard under "Enforcement", the reading of "private to the core" in slice 4, and four Stage C items under "Safety net before the high-risk slices". Each changed place carries an "Amended 2026-11-27" note.
- **Amended 2026-11-29** (Hakan): a "Views" section under "Decision" with the hexagon (`app-core-hexagon.svg`) and the C4 context and container views; the clock leaves the driven ports (it is an argument, S3; timers stay in the front end); the row-draft item under "Safety net" records the 2026-11-28 decision. Each changed place carries an "amended 2026-11-29" note.
- **Decides on merge:** epic #2326 decisions D0 (this record and the ADR-0001 notes), D1, D2, D3, D5, D7 and D11. Already decided: D10 (web, [maintainer decision 2026-11-15](https://github.com/alplabai/signex/issues/2326#issuecomment-6884693348)) and D12 (no event bus, 2026-11-13). The i18n placement below is Caner's decision of 2026-11-15 (`docs/DECISIONS.md`).
- **Amended 2026-12-01:** the section "Testing through the ports" (test tiers, drivers, the test state ratchet; the choices are ticked in that section, tracked in #2966).
- **Amended (proposed):** [ADR-0007](adr-0007-cloud-boundary.md), not yet accepted, would amend the `wasm32` gate and domain-crate lint bullets under "Enforcement", slice S-IO and "A web front end (epic D10)". Each place carries a "proposed" pointer; they are removed if ADR-0007 is not accepted.
- **Scope:** an iced-free application core shared by the GUI, `signex-cli` and later front ends; the crates `signex-commands`, `signex-i18n-ids` and `signex-workspace` (`signex-workspace` planned)
- **Amends:** [ADR-0001](adr-0001-app-structure-and-boundaries.md) A1, A2, A3.2, D1, D5, D8 and three Part C bullets, each of which carries a short note pointing here
- **Builds on:** [ADR-0003](adr-0003-deferred-work-and-consistent-history.md) (owed work, the boundary flush, late results)
- **Tracking:** epic #2326, milestone Application Core (`docs/ROADMAP.md`); the slices ship across releases. Sources and the full measurement commands: [the research note](research/hexagonal-ddd.md)

## Context

The GUI is not the only way into signex: `signex-cli` runs catalog commands for scripts and agents, and it must have the same effect as the GUI for the same command. Today that parity is bought by booting the whole GUI model without a window (`boot_headless`). Attach mode is not part of the motivation: its requests already enter the GUI's `update` loop, and this record keeps that.

```mermaid
flowchart LR
  subgraph app["signex-app (iced)"]
    model["Signex model<br/>UiState · DocumentState · InteractionState"]
    update["Signex::update(Message)"]
    bridge["app/command/bridge.rs<br/>id → Message"]
    headless["headless.rs<br/>boot_headless · dispatch_command_headless<br/>gui_only refusal"]
    driver["task_driver.rs: TaskDriver<br/>runs iced Tasks"]
  end
  gui["iced window"] --> update
  update <--> model
  bridge --> update
  cli["signex-cli"] -->|"boots the whole model"| headless
  headless --> model
  headless --> bridge
  cli --> driver
  cli -.->|"attach.rs imports headless::agent_client"| app
  model --> domain["Domain crates<br/>engine · erc · drc · net · library · output"]
```

### The problem, measured

macOS arm64. Each row names the trunk commit it was measured at. The full commands are in the research note, §12.

| Claim | Numbers | Command |
|---|---|---|
| The CLI builds the GUI | 518 distinct crates for `signex-cli`, 115 for the domain crates it needs (`1bf5750dd`) | `cargo tree -p signex-cli -e normal --prefix none \| awk 'NF{print $1" "$2}' \| sort -u \| wc -l` |
| | GUI/GPU crates are about 26% of the summed compile-unit time of a cold release build, about 32% with `signex-app`; the binary is 47 MB (`1bf5750dd`) | `cargo build --release -p signex-cli --timings` |
| The CLI boots the GUI | 1.29 s for a run with no commands (median of 5 warm runs), 0.026 s for `--help`; the split inside the boot is not measured (`1bf5750dd`) | `time signex-cli run <project>.snxprj` |
| | The run log shows `dropped an iced action a headless run does not perform kind="window"` three times | the same run |
| Parity costs every new command | 34 ids have an operand handler; 20 of them also have a GUI arm in `bridge.rs` (`f3d4efc75`) | research note §12 |
| | 250 commands in `tests/golden/commands.json`; `gui_only` on 184 lines in 6 files of `signex-app`, 166 of them catalog golden rows (`f3d4efc75`) | research note §12 |
| IO runs on the update path | 156 production `std::fs::` call sites under `crates/signex-app/src/app` (`1bf5750dd`) | research note §12 |
| | In a hand-read sample of 15, about half run synchronously in a `&mut self` handler: `canonicalize` in `handlers/document_identity.rs`, `load_sheet` in the Sync Sheet Pins menu action, the agent registry and journal. A sample estimate. | — |

**What a new command costs today.** A command with a headless form is handled twice: a GUI arm in `app/command/bridge.rs` (id → `Message`) and an operand handler in `app/command/operand_handlers.rs`. It carries a `gui_only` flag. Headless runs are fenced by it through `headless_refusal`, which the agent allowlist `allow::refusal` also reads. A required-operand check (`missing_headless_operand`) and, in the CLI, a status correction for dropped windows and refused dialogs (`honest_status`) follow. The command also gets golden rows in `catalog.golden.tsv`, `tests/golden/commands.json` and, when bound, the three `builtin_profiles*.golden.tsv`.

Under this record a command is one catalog row (the golden rows stay) and one core handler, or one GUI-only table entry. `gui_only` goes in slice 6 and `honest_status` in slice 9; the agent allowlist stays as policy. Headless-parity work so far, some of which this record reuses (#1934, #2172): #1926, #1927, #1929, #1931, #1932, #1934, #2170, #2172, #2243, and #2155 in part.

### The cost of waiting

The surface this record has to move grows with every feature. Counted in `crates/signex-app/src` on the first-parent history of trunk:

| Trunk on | `ui_state.` uses | `document_state.` uses | `spawn_blocking` / `run_blocking` sites | `.rs` files |
|---|---|---|---|---|
| 2026-10-23 (`f901a48ab`) | 766 | 1022 | 34 | 496 |
| 2026-11-04 (`8985a1c02`) | 2085 | 4029 | 148 | 1102 |
| 2026-11-15 (`fee721ea3`) | 2893 | 5507 | 179 | 1566 |
| 2026-11-15 (`f3d4efc75`) | 3067 | 5627 | 183 | 1671 |

Commands, for a commit `<c>`:

```sh
git grep -h -o 'ui_state\.' <c> -- crates/signex-app/src | wc -l
git grep -h -o 'document_state\.' <c> -- crates/signex-app/src | wc -l
git grep -h -o -E 'spawn_blocking|run_blocking' <c> -- crates/signex-app/src | wc -l
git ls-tree -r --name-only <c> -- crates/signex-app/src | rg -c '\.rs$'
git rev-list --count --first-parent f901a48ab..fee721ea3                              # 749
git rev-list --count --first-parent f901a48ab..fee721ea3 -- crates/signex-app/src     # 596
```

From `f901a48ab` to `fee721ea3` (23 days, 749 first-parent commits, 596 of them touching `crates/signex-app/src`):
- `ui_state.` uses grew 3.8×, `document_state.` uses 5.4×, 4.7× combined.
- Background-job sites grew 5.3×; each becomes an `Effect` plus a `complete`.
- `.rs` files grew from 496 to 1566.

Not every access changes when its state moves, but each one is a site a slice has to read and review. Slices 0 and 1 cost the same now or later; slices 2, 3 and 5 get dearer every week.

**#2325 is a symptom, not the reason.** The Windows stack overflow sits on the CLI path, but boxing `Signex` or running the session on a thread with a bigger stack fixes it. It does not by itself justify this record.

## Decision

One iced-free application core, `AppCore`, is the application layer over the engines. Every front end calls it through the same ports.

### Views

*Added 2026-11-29 (Hakan): the hexagon and the C4 context and container views. They show the target; the detailed flowcharts below keep the current ownership and the planned names.*

The core knows no shell. Every front end, script, agent, service and test drives it through the driving port. The core returns effects as data, and the caller's host performs them: storage, version control, network. The caller passes the time and new ids (`IdSource`) as command arguments. Which shells ship is a product decision, not an architecture one. The image follows the reader's operating-system light or dark setting.

![The application core in a hexagon: driving adapters call execute, complete and query; the core returns effects and the caller's host performs them](app-core-hexagon.svg)

**C4 level 1, system context.** Who uses Signex and which outside systems it talks to.

```mermaid
C4Context
  title System context: Signex
  Person(eng, "Hardware engineer", "Draws schematics and boards, manages libraries")
  System_Ext(agents, "Agents and scripts", "AI agents, CI jobs, other services")
  System(signex, "Signex", "EDA suite: schematic, PCB, library, checks, output")
  SystemDb_Ext(files, "Project storage", "Project, sheet, board and library files")
  System_Ext(git, "Git remote", "Design history and collaboration")
  System_Ext(parts, "Library server and distributors", "Parts, stock, datasheets")
  Rel(eng, signex, "Designs with")
  Rel(agents, signex, "Runs commands through")
  Rel(signex, files, "Reads and writes")
  Rel(signex, git, "Commits, pulls")
  Rel(signex, parts, "Fetches parts from")
  UpdateLayoutConfig($c4ShapeInRow="3", $c4BoundaryInRow="1")
```

**C4 level 2, containers (target).** One application core; every shell is its own container. In a running window the agent socket enters through the GUI loop (see "Events are a return value, not a bus"); only a process without a GUI owns the core itself. The service API is planned, not built.

```mermaid
C4Container
  title Containers: one core, many shells
  Person(eng, "Hardware engineer")
  System_Ext(agents, "Agents and scripts")
  System_Boundary(sx, "Signex") {
    Container(gui, "Desktop GUI", "Rust, iced", "Translator and projector: windows, dialogs, canvas, selection")
    Container(sock, "Agent socket", "Rust", "Attach transport; enters through the GUI loop")
    Container(cli, "CLI", "Rust, signex-cli", "Runs catalog commands without a window")
    Container(api, "Service API", "REST, planned", "The core offered to other services")
    Container(core, "Application core", "Rust, signex-workspace (planned)", "Documents, undo history, dirty and saved state, check results; execute, complete, query; no IO")
    Container(domain, "Domain crates", "Rust", "engine, erc, drc, net, library, output, types")
    Container(host, "Host", "Rust", "Performs the effects the core returns: files, git, network")
  }
  SystemDb_Ext(files, "Project storage")
  System_Ext(git, "Git remote")
  System_Ext(parts, "Library server and distributors")
  Rel(eng, gui, "Uses")
  Rel(agents, sock, "Attaches to")
  Rel(agents, cli, "Runs")
  Rel(agents, api, "Calls")
  Rel(sock, gui, "Requests")
  Rel(gui, core, "execute / complete / query")
  Rel(cli, core, "execute / complete / query")
  Rel(api, core, "execute / complete / query")
  Rel(core, domain, "Uses")
  Rel(core, host, "Returns effects, run by the caller's host")
  Rel(host, files, "Reads, writes")
  Rel(host, git, "Commits, pulls")
  Rel(host, parts, "Fetches")
  UpdateElementStyle(api, $bgColor="#8a939f", $borderColor="#5a6475")
  UpdateLayoutConfig($c4ShapeInRow="4", $c4BoundaryInRow="1")
```

### Current ownership and the target in detail

```mermaid
flowchart TB
  subgraph domain["UI-free domain crates: no iced; native IO moves out (S-IO, not scheduled · proposed by ADR-0007: DOMAIN-crate part by issue 2431)"]
    types["signex-types"] --- engine["signex-engine"]
    engine --- erc["signex-erc / signex-erc-dsl"]
    engine --- drc["signex-drc / signex-drc-dsl"]
    engine --- net["signex-net"]
    output["signex-output / signex-bom"] --- library["signex-library"]
    history["signex-history"] --- ids["signex-i18n-ids"]
  end
  commands["signex-commands<br/>catalog · operands · outcome · wire types"]
  core["AppCore (planned)<br/>app/core/ now, signex-workspace after slice 9<br/>execute · complete · query → events + effects"]
  domain --> core
  commands --> core
  subgraph hosts["Driven: hosts, outside the core"]
    native["Native host<br/>files · git · network"]
    testhost["Test host<br/>in memory"]
  end
  core -.->|"Effect"| native
  core -.->|"Effect"| testhost
  subgraph adapters["Driving adapters"]
    gui["GUI adapter (signex-app, iced)<br/>translator · projector · GUI-only table"]
    cli["CLI adapter (signex-cli)<br/>Box of AppCore · inline host"]
    sock["Agent socket<br/>enters through the GUI loop"]
  end
  gui --> core
  cli --> core
  sock --> gui
  gui --> ui["signex-i18n (renders) · signex-widgets · signex-renderer · signex-gfx"]
```

Names marked *planned* do not exist on trunk yet.

```mermaid
flowchart LR
  subgraph driving["Driving adapters (outside)"]
    gui["GUI (iced)"]
    cli["signex-cli"]
    sock["Agent socket<br/>(enters through the GUI loop)"]
    web["Web / plugin host (later)"]
  end
  subgraph hex["Inside the hexagon"]
    core["AppCore — application layer<br/>thin handlers · CoreOutput { events, effects }"]
    subgraph domain["Domain"]
      docs["Documents (aggregates)<br/>engines: Command → DocumentPatch"]
      svc["Domain crates<br/>net · erc · drc · sketch · bake · bom · output"]
    end
    core --> docs
    core --> svc
  end
  subgraph driven["Driven adapters (outside): hosts"]
    native["Native host<br/>files · git · network"]
    browser["Browser host (later)<br/>browser storage / remote"]
    test["Test host<br/>in memory"]
  end
  gui -->|"execute / complete / query"| core
  cli -->|"execute / complete / query"| core
  sock -.->|"via GUI"| gui
  web -.-> core
  core -->|"Effect"| native
  core -.->|"Effect"| browser
  core -.->|"Effect"| test
  native -->|"complete(EffectResult)"| core
```

Arrows into the core are calls. The core returns events and effects to its caller; it publishes nothing. A host is chosen per platform. The core depends on no host and names only the `Effect` / `EffectResult` types it defines.

### Inside the hexagon

- The domain crates of ADR-0001 A2.
- `AppCore`, the application core. It is iced-free; it grows in `signex-app/src/app/core/` and is lifted into its own crate, `signex-workspace`, in slice 9 (epic D2). Until then the guard under "Enforcement" keeps it apart.

`AppCore` names no `iced` type, window id, dialog, canvas, selection or clipboard. It holds no file handle, thread or runtime.

### Driving ports

- `execute(command id, args, origin) -> (outcome, CoreOutput)`;
- `complete(effect id, result) -> CoreOutput`, for finished effects;
- `query` for read-only answers, with a typed error.

Every core command names its document and its targets in its arguments (epic D1). A front end fills in what a person leaves implicit before it calls `execute`: the active document, the selection, the pre-placement form. A front end that must protect a person's in-progress drag or text edit passes that as plain data in the arguments, never as a callback into the GUI.

Commands that create objects carry the new ids as operands. Ids are minted outside the core by the caller through an `IdSource`, like the clock. The rule is that the engine mints no ids, so a command replays to the same result; the core refuses a command whose id already exists. The tracked exception is eight engine sites, in five areas, that still mint their own ids: the rubber band, junction autoplace, the component pin fan-out, automatic sheet entries and the copy fragment. They are on a shrink-only allowlist, `scripts/engine-ids-allowlist.txt`, checked by `scripts/check_engine_ids.sh` and tracked by #2429. Each entry also carries how many production places name that helper: a caller mints through it, so a new caller fails the gate as a new site would, and the count may only fall. Ids the engine itself derives during a command (automatic pin junction dots) come from the host's `IdSource`, set with `Engine::set_id_source`.

`execute` routes by command id through a thin table, like the footprint editor's `crates/signex-app/src/library/editor/footprint/updates/mod.rs`. The handling lives in area modules (documents, placement, hierarchy, files, agent edits), never in the router.

A core command never opens a dialog (epic D3): "Open…" gathers the path in the GUI, then calls `open_document path=`.

### Driven ports

IO is a set of pluggable driven adapters, the mirror of the driving side (epic D5).
- **Who defines what.** The core defines the port types: `Effect`, `EffectResult`, and the storage, version-control and network capabilities they name. A *host* implements them, owns the adapters and runs `perform(Effect) -> EffectResult`.
- **The clock is not a driven port** (*amended 2026-11-29*, S3 under "Core and adapter state"). The caller passes the time as an argument, as it passes new ids. Waiting belongs to the front end: a timer runs in the adapter (today the `iced::time::every` subscriptions in the GUI), and when it fires the adapter calls a core command. The core holds no timer.
- **Where the host lives.** The host is outside the core and depends on it, never the reverse. `perform` takes no `&AppCore`.
- **Swappable per platform.** Native (files, git) and test (in memory) now; a browser host (later) only if a web front end is ever scheduled. Swapping a host changes where documents are stored without touching the core or the front end.
- **How hosts are run.** The GUI runs the host off the UI thread as a `Task`; the CLI runs it inline.
- **ADR-0001 A3.2 tool ports** (`LibraryAdapter`, `DistributorAdapter`, a future `Simulator`) are called by the host, never by the core.
- **What is not an effect.** Pure CPU work (netlist building, ERC, DRC) does no IO, so it is not an effect.
  - A short pure call runs inside `execute`.
  - A long pure job (a full ERC or DRC run) must not block the UI thread. Phase 1 keeps such a job on its existing `Task`.
  - How the core hands such a job out later is still open. One candidate is a compute job (an input snapshot and a pure function) that the front end runs off the UI thread and feeds back through `complete`. The research note, §7.3, argues this is compute, not an effect.
- **What stays with the front end.** Preferences, file dialogs and fonts. The core never reads `prefs.json`; it receives `CoreSettings` as values (epic D7).

### Effect ordering and completion (ADR-0003)

- Effects returned together may run concurrently, except that two writes to one path never run out of order. An effect that must follow another (a git commit after its write) is returned only by the `complete` of the one it follows.
- Owed and in-flight work is core state (ADR-0003 D1). That includes the writes in flight and their per-path order: the #997 ledger, under which an older write never lands after a newer one.
- `complete` applies a result only to the same document instance and generation it was issued for (ADR-0003 D4).
- Every effect gets exactly one `complete`, a failure included, so a lost result frees its slot and reaches the person (ADR-0003 D5).
- A boundary command (save, undo, switch, file move) first finishes or settles its owed work (`finish_pending`, ADR-0003 D2).
  - Writes wait, as `SaveBarrier` does today before a synchronous write or a file move.
  - Compute is settled inline, as `settle_pending_inline` does for an owed footprint solve.
  - For a schematic, undo, redo, switch and async Save need no other flush: the revision stamp covers them (ADR-0003 D2, D4).

### Events are a return value, not a bus

- `CoreOutput { events, effects }` goes back to the one caller, in order. These are application events (what changed: a document, its dirty state, its results), not domain events published to subscribers.
- The GUI projects the events of its own calls into GUI-only state (ADR-0001 A1).
- In a running window the agent socket does not own or call the core. Its requests enter the GUI loop through the ADR-0001 D8 channel → `Subscription` bridge. The GUI calls `execute` with an agent origin, projects the events like its own, and hands the reply and the events back to the socket.
- Only a process without a GUI (the CLI, a server) lets another driving adapter own the core. An adapter serving out-of-process clients forwards the events it received over its own transport.

### Driving adapters

- The iced GUI (`signex-app`): a translator from `Message` to core commands, a projector from core events to GUI-only state, and the GUI-only commands (windows, dialogs, tools, view, the undo-target router).
- `signex-cli`.
- The agent socket.
- Later, a web front end or a plugin host.

### Command flow

Effects come back as data; the caller's host runs them and reports each one through `complete`.

```mermaid
sequenceDiagram
  participant P as Person
  participant G as GUI adapter
  participant A as Agent socket
  participant L as CLI adapter
  participant C as AppCore
  participant H as Host
  P->>G: key, menu or palette
  A->>G: request through the D8 channel and Subscription
  G->>G: fill implicit operands: document, targets, form defaults, person-busy data
  G->>C: execute(id, args, origin)
  Note over C: a boundary command first finishes or settles owed work (ADR-0003 D2)
  C-->>G: outcome + events + effects
  G->>G: project events into GUI-only state
  G-->>A: reply + events
  G->>H: run effects off the UI thread as a Task
  H-->>G: EffectResult
  G->>C: complete(effect id, result)
  Note over C: applied only to the same document instance and generation (ADR-0003 D4)
  C-->>G: events + follow-up effects, e.g. a git commit after its write
  L->>C: execute(id, args, origin)
  C-->>L: outcome + events + effects
  L->>H: run effects inline
  H-->>L: EffectResult
  L->>C: complete(effect id, result)
```

Two writes to one path never run out of order, whichever caller runs them (the #997 ledger is core state).

### Messages the core reports: `signex-i18n-ids`

Caner's decision of 2026-11-15 (`docs/DECISIONS.md`):
- **What it holds.** A small UI-free crate, `signex-i18n-ids`, holds `MessageId`, the id constants (`ids::*`, `command_ids::*`) and `Translatable` (an id plus its arguments). It has no Fluent, ICU or locale dependency.
- **The guard.** It joins `DOMAIN` in `scripts/check_arch_guard.sh`.
- **`signex-i18n` does not move.** It keeps the Fluent bundles, ICU formatting and locale negotiation, and stays in `UI_STACK`. It re-exports the ids at their old paths, so existing call sites keep working. The one change for callers: `render_en_us()` and `localized()` become methods of the `signex_i18n::RenderTranslatable` trait, so a file calling them imports the trait. The 2026-11-07 row that no domain crate may depend on `signex-i18n` stays true.
- **Who renders.** The core and `signex-commands` carry `Translatable` values (notices, refusal reasons, typed errors such as `QueryError`) and never render them. Front ends render them in `view()`, which keeps the `(MessageId, args)` label rule.

Splitting this crate is the first step of slice 1, because the catalog that slice 1b moves imports `signex_i18n::{I18n, MessageId, command_ids, t}` today.

### How DDD (ADR-0001 A2) maps onto it

ADR-0001 A2 stays. This record names the layer above the engines and makes the engine's role precise.

| DDD element | In signex |
|---|---|
| Aggregate (root and its commands) and consistency boundary | A document and its `signex-engine` engine: `Command` → `DocumentPatch`, history, revision. `AppCore` never pokes document fields. This holds for schematics today; symbol, footprint and Component rows join as #661's `History<S>` lands. Until then, their app-local history moves with them. |
| Domain services | `signex-net`, `signex-erc`/`-dsl`, `signex-drc`/`-dsl`, `signex-req`, `signex-sketch`, `signex-bake`, `signex-bom`, `signex-output`, `pcb-geom`, and the domain part of `signex-library`. Every UI-free domain crate is listed in `DOMAIN` in `scripts/check_arch_guard.sh`. |
| Value objects | `coord`, `rotation2d`, `anchor2d`, … (unchanged) |
| Common domain types | `signex-types`, the whole model's data shared inside one team. "Shared kernel" is kept for the one real context seam, the schematic-to-PCB `Netlist` contract of ADR-0001 A3.1. The crate keeps its name. |
| Application layer (use cases) | the `AppCore` command handlers: load, run a command, save, run ERC/DRC, journal an agent edit. A command that touches several documents (ECO, back-annotation) records one undo group. |
| Ports | driving: `execute` / `complete` / `query`; driven: `Effect` / `EffectResult` and the capabilities they name, defined by the core |
| Adapters | driving: GUI, CLI, agent socket; driven: the host (native and test now, browser later) and the A3.2 tool adapters it calls |

**`signex-types` keeps its name** (Hakan, 2026-11-15). A rename would churn hundreds of imports for no gain. Its contexts grow as modules inside it: the ADR-0001 A3.1 schematic-to-PCB contract is already one (`signex_types::net`, `Netlist`), and a new contract follows the same pattern, a module rather than a new crate, unless a later ADR says otherwise.

**Handlers stay thin.** An `AppCore` handler does three things:
1. resolves the target document;
2. builds one engine `Command` or calls a domain service;
3. turns the result into events and effects.

A rule about document content belongs in the engine or a domain crate, never in a handler. Examples: the next free designator, where a wire splits, what a paste renames. A handler that grows such a rule is the ADR-0001 D4 leak one level down, and review treats it the same way. This keeps the core from becoming a transaction script.

**The shared command crate (epic D11).** The command catalog, its arguments and outcomes live in `signex-commands`, a small crate that the core and every front end depend on. It is the driving port's vocabulary, so it gets the core's checks. Agent wire framing kept there is only a serialization of those types; the core never names it. Its types are versioned.

## Core and adapter state

*Amended 2026-11-27: [maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928) (Hakan).*

The goal: one core, hosted by any shell. Signex is designed as a modern EDA tool whose core can be offered on the desktop, on the web or on mobile, and can equally be consumed over a network API, which is what ports and adapters give (the vocabulary is `signex-commands`, epic D11). Each shell wraps the same core with its own adapters: the desktop GUI, a web or mobile front end, a server, the CLI, an AI agent, the test harness. Which shells ship, and when, is a separate product decision; epic D10 still holds, and no web front end is scheduled. Keeping the core free of UI and native IO keeps every shell possible. Multi-user editing, presence and authorisation belong to the design of whatever service hosts the core for several people, and are out of scope here (ADR-0007 D7).

The rules follow Cockburn's Ports and Adapters (HaT Technical Report 2005.02) and Cockburn and Garrido de Paz, *Hexagonal Architecture Explained* (2024). H7 and H8 apply Fowler's Presentation Model (2004): presentation state and logic are plain data and code, but they belong to the presentation, not to the domain. Sources and quotes: [the research note](research/hexagonal-ddd.md), §1 and §5.1.

### Hexagonal

- **H1 Inside and outside.** The core is inside. The GUI, CLI, agent, test harness, storage, OS and network are outside. [1; 2, fig. 5.2]
- **H2 Ports are named by purpose.** [2, figs. 3.1 and 4.3]
  - Driving ports: for editing, querying and checking a design.
  - Driven ports: for storing documents and for reading libraries.
  - Results and events return to the caller. A "for notifying" port exists only for a recipient that is not the caller.
  - When several drivers share one instance, one adapter owns it and forwards (epic D12; "Events are a return value, not a bus").
- **H3 Adapters live outside.** The desktop GUI, the CLI, an agent, the test harness, a web or mobile front end and a REST API are all adapters. The clients of a REST API (another agent or service) are driving actors like any other. [1; 2, fig. 6.18]
- **H4 Drivers are equal.** Every driver uses the same driving ports with the same meaning. No driver gets a private entry. [1]
- **H5 Dependencies point inward.** The core owns the port contracts. [3; 2, fig. 6.24]
- **H6 The configurator wires them.** The host (desktop `main`, CLI `main`, a web or mobile shell, a server) creates the core and the adapters and connects them. [2, fig. 2.1]
- **H7 Adapter state stays in the adapter, even as plain data.** Selection, tool, camera, typed input, open popovers and layout belong to the GUI adapter. Framework-free presentation logic lives outside the core. [4; 5]
- **H8 MVU is the GUI adapter's internal design.** The iced Model is adapter state. `update` makes port calls or changes adapter state; `view` reads the core through queries. [4; 7]
- **H9 The core is testable in isolation.** A test harness drives it, and test doubles stand in on the driven side. [1; 2, fig. 4.4]

### So any shell can host the core

- **S1 Separate crate.** The core is its own crate with no GUI, GPU or runtime dependency (slice 9).
- **S2 Independent instances.** No global or ambient state. Context arrives as port-call arguments.
- **S3 No host assumptions.**
  - No direct or blocking IO.
  - A document is named by an opaque key the adapter supplies; the core never resolves that key against a file system.
  - Time and ids arrive as arguments.
- **S4 Locale-neutral output.** The core returns typed results and message ids.

### Classification test

Apply it per value, not per struct.

0. Two things are not state:
   - A type that appears in a command, query or event signature is port vocabulary and lives inside.
   - A rule about document content (what a point picks, where it snaps, what is valid) lives inside, whoever calls it.
1. Would a second driver of the same core, one that never saw this adapter's state, need the value to get the same document, history, saved state or check result? Then it is core.
2. Is it one actor's unfinished change, such as a typed preview or a drag? Then it is core only as a port operation with begin, commit and cancel that the core settles itself before the next command or save (#3194). Otherwise it is adapter state.
3. Anything else is adapter state. If a port call needs the value, the adapter passes it as an argument. A value that can be rebuilt from a query or from events is a projection.

Under this test, the view types in `app/core/` today move out: block diagram view state (#3169, done), the Variant Manager UI, row drag, the rule editor filter and tabs, the drawing field edit, the command log filters and `PinSelectionMode`. In `DocumentTimes` the clock becomes an argument and formatting moves to the adapter. `CompiledResult.miniatures` leaves the core result.

### Sources

1. Alistair Cockburn, "Hexagonal Architecture" (Ports and Adapters), HaT Technical Report 2005.02. <https://alistair.cockburn.us/hexagonal-architecture/>
2. Alistair Cockburn and Juan Manuel Garrido de Paz, *Hexagonal Architecture Explained*, Humans and Technology Press, 2024 (figure numbers from the preview edition).
3. Robert C. Martin, "The Clean Architecture", 2012 (the Dependency Rule). <https://blog.cleancoder.com/uncle-bob/2012/08/13/the-clean-architecture.html>
4. Martin Fowler, "Presentation Model", 2004. <https://martinfowler.com/eaaDev/PresentationModel.html>
5. Martin Fowler, "Separated Presentation", 2006. <https://martinfowler.com/eaaDev/SeparatedPresentation.html>
6. Martin Fowler, "Domain Driven Design" (bliki), 2020. <https://martinfowler.com/bliki/DomainDrivenDesign.html>
7. Thomas Bandt, "Model-View-Update (MVU) – How Does It Work?", 2020. <https://thomasbandt.com/model-view-update>

The domain side follows DDD [6], as "How DDD maps onto it" above lays out; the rules here add the hexagonal boundary around it. Quotes and the reasoning behind each rule: [the research note](research/hexagonal-ddd.md), §1 and §5.1.

## Enforcement

The application core and the crates it uses get the treatment ADR-0001 D5 gives the domain crates, using allowlists rather than denylists.

- **Arch guard.** Each crate's edges go in `scripts/arch-edges.txt`, and the crate joins `DOMAIN` in `scripts/check_arch_guard.sh` when it is created. `DOMAIN`, not the edges file, is what fails on a UI/GPU dependency.
  - `signex-i18n-ids` and `signex-commands` join at slice 1. The scan of the `signex-commands` source for `std::fs`, `std::thread`, `std::process` and runtimes comes with the clippy lint after the lift; until then review keeps it free of IO.
  - `signex-workspace` joins at slice 9.
- **While the core grows inside `signex-app`.** A guard fails when `app/core/` imports any `crate::` path outside `app/core/`, or names `iced`, `tokio`, `spawn_blocking` / `run_blocking`, `std::fs`, `std::thread` or `std::process`. It lands with slice 1.
- **Core closure guard** (*amended 2026-11-27*, #3196). `scripts/check_core_closure.sh` enforces H7: every type in `app/core/` must be reachable from the core roots: `DocumentState` (its fields' `app/state/` types and its method signatures) and the port types listed in `scripts/core-closure-roots.txt`. A type used only from outside fails. Today's view types are on a shrink-only baseline, `scripts/core-closure-baseline.txt`; CI also fails a baseline line that the base branch does not have. `app/core/`, the roots, the baseline and the script are code-owned by both maintainers. The script header lists its blind spots; two known ways around it are tracked in #3195.
- **Outside-write count** (#2326 decision D5). `scripts/check_core_outside_writes.sh` counts, per field group of `scripts/core-outside-writes.txt`, the writes to `DocumentState` fields from outside the core: assignments, `&mut` escapes, writing method calls, calls of an accessor that hands out a `&mut`, and calls of the listed `Signex` row accessors. The core is `app/core/`, the two seam modules and `impl DocumentState` blocks under `app/state/`. The counts are exact and reach 0 at the end of slice 6. CI also runs it against the base branch: a raised count, a new `core`, `test` or `stays` scope line, a dropped counted method or a field moved between groups fails, unless the change adds an `approved` line that names exactly that change and links the maintainer's approval on GitHub. The script header lists its blind spots.
- **Seam tab-read count** (#2326 decision D11). `scripts/check_seam_tab_reads.sh` counts the uses of `tabs` and `active_tab` in `app/state/sheet_change/` and `app/state/document_load/`, directly or through a call of a `DocumentState` method that reads them, against `scripts/seam-tab-reads-baseline.txt`. The counts are exact; against the base branch a raise fails unless the change adds an `approved raise` line linking the maintainer's approval. `tabs` leaves before `DocumentState` lifts. The script header lists its blind spots.
- **Core-bound state stays UI-free before its slice** (Hakan, 2026-11-17). The `app/core/` guard sees only code already moved; the defects that would surprise a slice sit in the state still waiting to move. A struct whose data the slice table moves into the core (documents, drafts, dirty state, histories, owed work, ledgers, check results, the agent journal) gains only fields whose types come from an allowlist: `std`, the domain crates in `DOMAIN`, `signex-commands`, `signex-i18n-ids`, `app/core/`, named third-party data crates (such as `uuid`), and the `signex-app` modules listed in the rule file as UI-free (the targets of the "move to a UI-free module" PRs). UI-free is closed: outside `#[cfg(test)]` items, a listed module imports only from `std`, `DOMAIN`, the named data crates, `app/core/` and other listed modules. Almost no `signex-app` module meets that today (`state/dirty.rs` reaches `state/mod.rs`, which imports iced, through `super`; `document_read` uses `persist::DiskRead`). The check-run types met it and now live in `app/core/check_runs.rs` (#2326); listing a module is a maintainer's call like any other addition, so the list starts empty and fills as the pre-slice PRs land. The ratchet checks that definition for every listed module on each run, so a listed module that gains such an import fails. An addition to the list needs a maintainer's approval (Caner or Hakan), like the ratchet's baseline. Fields that exist when the ratchet lands are in its baseline; a field leaves the count when its type's module joins the list. A new field whose type is an unlisted `signex-app` type is counted, so the PR that adds it first moves that type to a listed module. Anything else (`iced`, a render or widget type, a GUI module of `signex-app` such as `canvas`, `panels`, `schematic_runtime`, `library::editor`) is counted. An ast-grep ratchet, `scripts/check_uifree_state.sh`, scans the structs and enums named in its own rule file, `scripts/uifree-state.txt`, records the count when it lands (`scripts/uifree-state-baseline.txt`), and the count may only go down. A document rule may not read `UiState` or a canvas render snapshot: such a value reaches the rule as an operand or as `CoreSettings`, and review treats a new read as the ADR-0001 D4 leak. The ratchet lands before slice 2, with the pre-slice PRs listed under "Safety net before the high-risk slices".
- **After the lift.** Clippy `disallowed-methods` / `disallowed-types` keep the same calls out of the core. They are modelled on the `io_ports` precedent in `clippy.toml`.
  - The lint reaches the domain crates only after slice S-IO, because `signex-types` and `signex-engine` still call `std::fs` today.
    - *Amended by [ADR-0007](adr-0007-cloud-boundary.md) (proposed): #2431 schedules the DOMAIN-crate part of S-IO now.*
  - Clippy reads the nearest `clippy.toml` and does not merge it with the workspace file, so a per-crate file must repeat the workspace bans.
- **No `wasm32-unknown-unknown` gate now** (epic D10: native first).
  - *Amended by [ADR-0007](adr-0007-cloud-boundary.md) (proposed): a `wasm32` check gate on the `DOMAIN` set in `scripts/check_arch_guard.sh` (#2431).*
  - If a web front end is ever scheduled, a wasm32 build of the core and the crates below it would keep OS-bound dependencies (git2, tokio's IO and multi-thread runtime) out.
  - That build alone would not catch `std::fs` or `std::thread`: they compile there and fail only at run time. The lint above is what keeps them out either way.
- **Stack frames (recommendation, open).** Run Clippy `large_stack_frames` on the core, against the stack overflow of #2325. This comes from the research note (§7.6), not from an epic decision.

## Testing through the ports

*Proposed 2026-11-30, decided 2026-12-01 ([maintainer decision](https://github.com/alplabai/signex/issues/2966#issuecomment-7319648537)); the choices are ticked at the end of this section (#2966).*

A test is a driving adapter (Cockburn): it reaches the application through the same port as the GUI, the CLI and an agent, and it checks what a person or a second driver can observe. A test that sets the model's fields by hand checks a state no front end can produce, and it breaks when the fields move, which every slice of this record does.

### Where the tests are today

A rough picture, not a baseline: measured on trunk `3b795bfab` with ast-grep, no build, and rounded, because the shape matters and the exact counts change with every merge. The method and the steps to repeat it are in #2966. A test counts as **forged** when it, or a helper it calls (two levels, resolved by name), writes `interaction_state`, `document_state`, `ui_state`, `document_view` or an editor's `gui.state` (assignment, `&mut` borrow or a writing method), or calls a `&mut self` `Signex` method other than a front door (for this rough count, by name: `update`, `dispatch_command*`, `run_operands*`, `settle_*`, `*_settled`, `*_blocking`, `*_in_test`; the ratchet below lists them by path).

| Area | Domain crates | Core, through `signex-cli` | Core behaviour | GUI behaviour | Pure logic inside `signex-app` | Forged (share of app tests) |
|---|---|---|---|---|---|---|
| Schematic | ~1 700 | few | ~900 | ~400 | ~600 | ~1 000 (over half) |
| PCB | ~2 700 | ~10 | ~850 | ~700 | ~550 | ~1 200 (over half) |
| Footprint | ~30 | few | ~450 | ~150 | ~550 | ~500 (under half) |
| Symbol | ~100 | none | ~150 | ~200 | ~300 | ~200 (a third) |
| Library | ~1 700 | ~20 | ~750 | ~450 | ~1 000 | ~850 (over a third) |
| App shell | ~3 500 | ~200 | ~3 500 | ~2 600 | ~2 900 | ~4 400 (half) |
| **All** | **~9 800** | **~200** | **~6 600** | **~4 500** | **~6 000** | **~8 200 (about half)** |

About 27 000 test functions in all, about 17 000 of them in `signex-app`, `signex-widgets` and `chrome-catalog`. The columns are the tier a test should live in, judged by what it checks; areas come from the file path.

- **One suite, not two.** About a hundred tests reach the app through the test adapter (`test_adapter/`, slice C); thousands drive `Signex::update` or `dispatch_command`. GUI tests and core tests are not two suites drifting apart: there is one suite, driven through `Signex`, and the core behaviour in it is tested by setting GUI-side state by hand.
- **How the forging is done.** Most forged tests write fields; many call internal methods instead or as well; and about half do it only through a helper (for example `fixture` in `tests/library_rename.rs`, which writes `document_state` and `ui_state.rename_dialog`), which is why the ratchet below follows helpers.
- **What moves when the core exists.** About two thirds of the forged tests check core behaviour and name no GUI type, so they move to the core tier; a few hundred of them only need a front-door name for one internal call. The other third check GUI behaviour and stay in the GUI tier.
- **Worst files**, where nearly every test forges: `tests/library_rename.rs`, `app/handlers/find_replace/tests.rs`, `tests/regression/autosave.rs`, `app/command/wire_run_tests.rs`, `app/handlers/canvas/child_sheet_create_tests.rs`.

### The tiers

1. **Domain.** Pure crates, plain inputs and outputs. The push-down rule (Fowler and Vocke) applies: when a higher tier catches a defect that no lower test catches, a lower test is added. The thousands of tests of logic without GUI types inside `signex-app` move to their domain crate when someone edits them.
2. **Core.** Behaviour a second driver also needs: documents, history, save, checks, commands. Through the driving port: the test adapter today (`TestAdapter::execute`, `query`, `deliver`), the core with the in-memory test host after the lift. No iced type, no window. This is the subcutaneous tier (Fowler): it sits just under the GUI, so view logic stays the GUI tier's job.
3. **GUI adapter.** Window arrangement, input translated to `Message`, the view projection, held keys. Drives `Signex::update` with the messages a person's input produces and asserts on what the view shows.

### What a behaviour test is

A behaviour test states what the application does for whoever drives it, in the words of the domain, and checks only what that driver can observe.

- **Given, when, then, in domain words.** *Given* a start state reached the way a person or a second driver reaches it (open a sheet, place a part, select it), *when* one action happens (rotate, undo, save), *then* the observable result holds (the part's orientation, the file on the test host, the message the person sees). The steps are visible in the test body, not hidden in a per-file fixture.
- **Observable, not structural.** A test checks a query result, a returned effect, an event or what the view shows, never which field or private method holds the answer. It survives a refactor that keeps the behaviour (Beck's "structure-insensitive"; "the ideal test is unchanging"), which is exactly what every slice of this record does to the fields. Internal state is an implementation detail: a test may read it through a read helper while no query exists, but never sets it.
- **One behaviour per test, named for it.** The name is the rule being pinned (`undo_after_rotate_restores_the_selection`), so a failure reads as a broken behaviour, not a broken function.
- **No Gherkin.** The scenarios are plain Rust over the DSL; the next section says why.

For example, rather than writing `app.interaction_state.active_canvas_mut().selected = vec![id]` and then calling the rotate handler, a test says: open a sheet with one resistor, select it, press Rotate, and expect the resistor turned 90° and one undo step recorded.

### Why a DSL in code, not Gherkin

Gherkin (`.feature` files of Given/When/Then sentences, bound to step functions by `cucumber`) pays off where the people who write or read the scenarios are not developers: product owners and analysts writing business rules, a specification that must double as an audit document, several teams implementing one behaviour on different platforms. Its measured benefit is that shared vocabulary; studies of BDD suites found the usual test upkeep, scenarios nobody dares to touch, and no gain in defects found (Binamungu et al.; the 2023 mapping study reports a shortage of such evidence).

None of those conditions hold here: the tests are written and read by developers and agents, and the vocabulary already lives in the code and the command catalog. The costs would all apply:

- **A second layer to maintain.** Every scenario exists as text and as step code.
- **No compiler on the text.** Sentences bind to steps by string or regex, so a rename or refactor is not checked, which is the opposite of a test that survives the slices.
- **Step sprawl.** Near-identical sentences multiply, and the step library becomes its own program.
- **Outside the gate.** `cucumber` needs its own `harness = false` binary and does not run under nextest (cucumber-rs/cucumber#370), so it would sit outside `--profile ci`.

The alternatives, and where each one goes:

| Technique | Good for | Cost | Here |
|---|---|---|---|
| DSL in code (Farley's DSL over protocol drivers) | Behaviour scenarios that read like Given/When/Then and stay type-checked | One DSL and one driver per tier to own | **The default for behaviour tests** |
| Specification by example, without a tool | Agreeing on rules with examples in the issue or doc | The examples and the tests can drift | Examples in issues; tests implement them |
| Table-driven tests (`rstest`, a loop over cases) | One behaviour over many inputs (angles, units, layers) | Little | Inside DSL tests and domain tests |
| Property and state-machine tests (`proptest`, `proptest-state-machine`) | Rules over any command sequence: undo then redo restores the document, a selection never names a missing object | New dev-dependencies; shrinking takes design | Later, a separate decision (#2966) |
| Snapshot / golden tests (`insta`, the repo's golden files) | Large outputs: netlists, SVG, the command catalog | Easy to approve a wrong output | Kept where they are |
| Mutation testing (`cargo-mutants`) | Measuring whether tests catch anything | Slow on `signex-app`; local, not CI | The pilot's success measure |
| Gherkin (`cucumber`) | Scenarios owned by non-developers | The four costs above | Not used |

So the proposal keeps what Gherkin is for, scenarios in domain words with visible Given/When/Then steps, and drops what it costs: the scenarios are Rust, checked by the compiler, run by nextest, and refactored with the code.

### Rules

- **New behaviour tests go through a driver.** The start state comes from commands or messages, never from field writes. Field names appear only in read helpers. The ratchet enforces this for the roots it covers; for the others, review does until each joins it. The pilot's first test becomes the reference; `app/footprint_content_tests.rs` (#3345) is not one, because it still calls `begin_edit` through `get_mut` and writes `gui.state` through `takes_open_solve`.
- **Two layers** (Farley): a scenario DSL in domain words, and below it one driver per tier. The core driver binds to the test adapter now and to the core after the lift, so a test written today moves by swapping the driver, not by rewriting it.
- **No bulk rewrite.** Each slice moves the tests of the state it lifts; a PR that edits a forged test rewrites that test through a driver. Deleting or weakening a test is still a behaviour change.
- **Production writes and test writes are counted apart.** The outside-write count above leaves test code out because a fixture sets state up; the ratchet below is its counterpart for tests.

### The ratchet

The list shape of the command-id lock (`scripts/check_catalog_ids.sh`): an ast-grep rule kept outside `ast-grep/rules` prints `<file>:<fn>` for every test function and test helper that forges, a list holds one key per line sorted with `LC_ALL=C`, and the gate compares both ways. A forging function not on the list fails, a listed function with nothing left to forge fails, and a key listed twice fails. Unlike the catalog lock, the list only shrinks: like `check_core_outside_writes`, the gate compares the list with the base branch's, and a line added against base fails. No count is kept, so two PRs that each fix a test merge without a wrong total. Some moves add a line for a good reason: a forging test moved to a new file or renamed (a god-file split, a slice move), or a new root joining the scan. The way through is the one `check_core_outside_writes` has: an `approved <key> <url>` line in the same change, naming where a maintainer approved it; a key that leaves one path and appears at another in one change needs that line too, so a move is visible, not silent. Test scope is decided by structure (`#[test]`, `#[cfg(test)]`, `#[cfg(all(test, …))]`, `#[cfg(any(test, feature = "__internal_tests"))]`), not only by file name (#2708). The front doors are listed by exact path in the script, not by name pattern: a glob such as `settle_*` or `*_blocking` also matches internal `&mut self` methods (`settle_pending_solve`, `scan_designators_blocking`), and a new `*_in_test` method that writes state would pass. Adding a front door takes the same `approved` line.

A listed helper is a loophole: a new test that calls it, for example `rig()` in `pcb_placement_window_tests.rs`, forges its start state while the gate sees nothing. So a call from a test function to a listed helper fails too, unless that test is itself listed. A call resolves to a helper by path, never by name alone: the helper is in the same file, the call path names the helper's module (`super::pcb_placement_window_tests::rig`), or the test file imports it (`use …::<module>::rig`, `use …::<module>::*`, or `use super::*` from the helper's parent `mod.rs` / `tests.rs`). A file with its own `rig` is therefore not a caller. A `pub use` re-export resolves to the function it names. The rule is transitive: a function that calls a listed helper forges too, so a new helper that only wraps `rig()` is itself a forging helper, and its callers are callers of a listed helper. When a helper stops forging, its callers' lines go stale with it; `--prune` deletes stale lines and never adds one, so that PR runs one command instead of editing the list by hand. The drivers (`src/test_gui/`, `src/test_adapter/`) are outside the scan, so a second guard checks that they call front doors only.

A trial on trunk `d771b66fb` (`interaction_state` only) lists about 500 functions, tests and helpers, and runs in a few seconds. Six controls fail it as they should: a planted write in a `*_tests.rs` file, a write through a `&mut` alias, two forging functions with one name, a stale entry, a duplicate, and a line added against base. Close to a thousand more tests reach a listed helper; matching by name alone would have counted half again as many, the files that keep a helper of their own under the same name. Those callers are recorded once when the helper-call check lands and are not rewritten; from then on the list only shrinks. An earlier trial missed every `*_tests.rs` file, which is why the controls now include one.

### Choices

1. **Record:** [x] this section in ADR-0006 · [ ] a `docs/DECISIONS.md` row only · [ ] neither
2. **GUI-tier driver** (`test_gui`, not on trunk yet): [x] permanent, the GUI adapter's own driver (windows and held keys cannot exist in the core), calling front doors only under the driver guard · [ ] none, GUI tests keep driving `Signex::update` directly
3. **`test_adapter`** (feature `__internal_tests` since #2956): [x] stays the core-tier driver now; whether it becomes the core's test driver or is retired (a declared exception under "Consequences" until then) is decided at the lift · [ ] replaced before the lift
4. **Ratchet scope:** [x] `interaction_state` only (about 1 400 keys with the helper callers), other roots added one at a time · [ ] every root above plus internal calls (around ten thousand keys at first)
5. **Ratchet mode:** [x] blocks from the pilot, with the base comparison, the helper-call check and the `approved` line · [ ] reports only during the pilot, blocks after it · [ ] none
6. **Test (e) from #2558** (`held_rotate_window_tests.rs` sets `wire_drawing` with no point placed): [x] stays listed until a driver scenario reaches that state; rebuilt on it if one does, deleted with its own issue if the state proves unreachable · [ ] rebuilt now on the undocked-schematic route · [ ] deleted now (a behaviour change with its own issue)
7. **Pilot:** [x] the #2966 set (`held_rotate_window_tests.rs`, the `pcb_placement_window_tests.rs` rig), where its pass criteria are defined · [ ] smaller

### Sources

- Cockburn, [Hexagonal Architecture](https://alistair.cockburn.us/hexagonal-architecture/): tests drive the application through its ports, like any other driving actor.
- Fowler and Vocke, [The Practical Test Pyramid](https://martinfowler.com/articles/practical-test-pyramid.html): the push-down rule; test observable behaviour. Fowler, [Subcutaneous Test](https://martinfowler.com/bliki/SubcutaneousTest.html): a tier just under the UI, and what it leaves out.
- Farley, [Acceptance testing for continuous delivery](https://edinburgh.bcs.org/events/2015/acceptance_testing_for_continuous_delivery.pdf): a domain-language layer over protocol drivers.
- [Software Engineering at Google, ch. 12](https://abseil.io/resources/swe-book/html/ch12.html): "the ideal test is unchanging"; test through public APIs.
- Kent Beck, [Test Desiderata](https://testdesiderata.com/): structure-insensitive tests.
- Binamungu et al., [Maintaining behaviour driven development specifications](https://lepebina.github.io/maintaining.pdf): BDD suites carry the usual test upkeep; the benefit reported is communication. [A 2023 mapping study](https://arxiv.org/abs/2305.05567): little evidence on BDD's effect. Keogh, [BDD before the tools](https://lizkeogh.com/2013/10/24/bdd-before-the-tools/): the conversation matters more than the tool.
- [cucumber-rs/cucumber#370](https://github.com/cucumber-rs/cucumber/issues/370): no nextest support.

## Alternatives considered

| Alternative | What it fixes | Why it stops short |
|---|---|---|
| (a) Status quo, plus a lazy `UiState` and boxing the large fields | #2325; part of the headless boot cost | The CLI keeps all 518 crates, the parity heuristics (`gui_only`, `headless_refusal`, `honest_status`) and the IO in `update`. Rejected; slice 0 still lands its first part, so a pause after slice 0 is never worse than today. |
| (b) Extract only a command-catalog crate | The CLI and agents get the catalog, operands and outcomes without `signex-app` types | Running a command still needs `Signex`, so the CLI still builds and boots the GUI. |
| (c) Turn only persistence and git IO into effects | The data-loss-prone IO leaves `update`; ADR-0003's invariants get one home | The handlers still live in the GUI model, so the CLI still boots it and parity stays heuristic. |

This record is (b) and (c) together, plus moving the handlers into the core; each slice below is a stopping point.

## Slices

Numbering follows epic #2326; one PR at a time, in the order 0, 1, 1b, C, 2, 3, 4, 5, 7, 6, 8, 9 (S-A after 1, S-L after 5, both before 9). Each is reverted by reverting its PR, so the revert column names only what a revert must also undo.

Every slice has the same stop rule: stop and come back to the maintainers if its exit check fails, or if it needs a facade on `Signex` that outlives the slice (except the declared exceptions under "Consequences"). The stop-if column adds what is specific to the slice.

**The contract grows with the slices** (Hakan, 2026-11-17). `CoreEvent`, `Effect`, `EffectResult` and `CoreContext` are not designed ahead of the code they describe: each variant is added by the slice that moves that behaviour, derived from the trunk type it replaces (for example `DocumentChanged` from `signex_engine::DocumentPatch`, the write effect from `DocumentSaveJob`), and the PR names that trunk type. Three drafts that froze the whole vocabulary in slice C each lost a trunk guarantee (the disk-changed check of #1826, the case-folded write order of #1112, the restore claim). What keeps a move pure is the safety net: the same test-adapter tests pass before and after it.

| # | What ships | Exit check | Stop if | Revert path |
|---|---|---|---|---|
| 0 | #2325: box `Signex` / run the CLI session on a thread with an explicit stack (the first part of alternative (a)) | The debug `signex-cli run` passes on Windows CI. | — | revert the PR |
| 1 | First, split `signex-i18n-ids` out of `signex-i18n`. Then extract `signex-commands`: `Modifiers` / `ShortcutContext` out of `binding.rs` (`from_iced` stays in the app), `DocumentTarget` and `PcbTargets`. The `app/core/` guard script lands. Low risk. | Both crates are in `DOMAIN` and `check_arch_guard.sh` passes. `cargo tree -p signex-commands` shows no `iced*`, `wgpu*`, `fluent*` or `icu*`. Catalog JSON and `catalog.golden.tsv` are byte-equal. | a golden file changes | revert; the golden files are byte-equal, so nothing else moves |
| 1b | The command catalog into `signex-commands`: `AppCommandId`, the catalog tables and their metadata; labels name `signex-i18n-ids` ids. `CommandOutcome` waits for slice 7 (see there). | Catalog JSON and `catalog.golden.tsv` are byte-equal; `check_arch_guard.sh` passes. | the catalog needs a UI-stack crate | revert; the golden files are byte-equal |
| C | The safety net, not the vocabulary: the (id, form) parity table, the test adapter, the three safety-net tests below, the hostile-operand test (every catalog id with junk for each `OperandKind`, run through the adapter against today's dispatch; no panic, a panic it finds goes on a shrink-only `known_panics` list with an issue) and the drag benchmark baseline, all run against trunk behaviour. A form is each distinct route by which a command id reaches its handler or its implicit target, for example the window-routed commands, the in-window rewrites, the undo routers, the enablement and operand refusals, a bridge arm, the Active Bar table, an operand handler, a query and the headless path; each row records its owner and its implicit inputs. The parity golden has a one-command regenerate step, documented in CONTRIBUTING. The adapter's test-facing API is the frozen part. | The parity table lists every (id, form) pair on trunk; the three safety-net tests and the baseline pass on trunk through the adapter. | an (id, form) has implicit inputs (document, targets, window, a person's in-progress work) that cannot be named as operands | revert; no behaviour moved |
| 2 | Event seam: the schematic edit tails split into a core half that returns events, plus a projector. PCB edit tails move later in the same pattern, with the schematic as the reference, once the PCB editor settles; the maintainers schedule that PR. | Every removed inline call has a projector arm and a test. The safety-net tests below pass through the test adapter. The edit-tail wrappers are the only callers of the core halves (an ast-grep guard over the functions of `app/state/sheet_change/` visible outside the module: `pub` / `pub(..)`, not `pub(self)`), and the module names no GUI state (decision M6) and declares no traits; it joins `app/core/` at 4a. *Amended 2026-11-27: it joins later, see "Stage C" under the safety net.* | the event-granularity bench shows a drag-time regression beyond its noise band, or a safety-net test cannot be expressed through the test adapter | revert restores the inline tails; the removed-call list in the PR says what comes back |
| 3 | `load_gateway` split | Load and restore tests pass through the test adapter, and a test proves that a panicking install leaves no engine missing from the map. The load wrappers are the only callers of the load halves (an ast-grep guard over `app/state/document_load/`), and the module names no GUI state (decision M6) and declares no traits; it joins `app/core/` at 4a. *Amended 2026-11-27: it joins later, see "Stage C" under the safety net.* | any restore is dropped in a test | revert both PRs together |
| 4 | State partition (4a documents, 4b ERC/DRC/profiles, 4c settings) | The moved field groups are private to the core. *Amended 2026-11-27: "private" means ownership. The fields live only on the core-bound struct; writes from outside the core are on a shrink-only count that reaches 0 at the end of slice 6; real Rust privacy comes at the end of slice 6.* `rg 'ui_state\.(io\|erc_\|profile_)'` has 0 hits for the moved groups. | a group cannot move without a facade | the ast-grep renames are reversible by the inverse rule |
| 5 | Effects as data and the native host: 5a save/journal, 5b load, 5c git, 5d export, 5e the rest | For each group, `app/core/` has 0 `spawn_blocking` / `run_blocking` / `std::fs` hits, and the save-order and quit-barrier tests pass. At the end of 5b and of 5c, the load wrappers that end in that sub-slice are gone from their guard list. | the save-order or quit-barrier test fails | revert brings back the `Task` path for that group |
| 7 | `Needs` split into Core and Ui. `CommandOutcome` moves into `signex-commands` here, as `Disabled { reason }` becomes a `Translatable`, so the versioned crate never ships the `String` form (Hakan, 2026-11-17). | Enablement of every core command is computed without `UiState`. | — | revert |
| 6 | Handler table into the core per area, the `Targets` operand, `gui_only` deleted. Updates the CONTRIBUTING "Commands" bullet and `docs/COMMANDS.md`, and records the supersession under "Superseded decisions". Before the first area moves, an inventory PR maps every production call site of the edit-tail and load wrappers to a catalog command (adding ids where none exists) or to a GUI-only table entry that calls `execute`; each area then moves its mapped sites with its handlers. | Per area, the area's ids are no longer flagged `gui_only` and have no bridge arm. At the end, `git grep -c gui_only -- crates` gives 0. At the end, `scripts/sheet-change-wrappers.txt` and the load-wrapper list are empty and #2704 is closed. | an area needs a dual path past its slice | revert per area |
| 8 | Queries on `core.query` | Every query answers through `core.query` in a test-adapter test. | — | revert |
| S-A | Agent wire protocol and `OperandKind` in `signex-commands` | `signex-cli` has no `signex_app::headless::agent_client` import. | — | revert |
| S-L | Library, pricing, editors and 3D import onto the core | The moved areas have no IO in `app/core/` (the guard passes). | — | revert per sub-area |
| 9 | Lift `app/core/` into `signex-workspace`; the CLI drops `signex-app` | Four checks: `cargo tree -p signex-cli -e normal` shows no `iced*`, `wgpu*` or `winit`; a headless run with no commands boots in about `--help` time; `git grep -E 'gui_only\|honest_status\|boot_headless' -- crates` gives 0; #2704 is closed. | — | revert the move; the module stays in place |
| S-IO, S-P | Domain IO out for wasm32; the plugin host | — | not scheduled: S-IO waits on a future web front end being scheduled, S-P on #1707. *Amended by [ADR-0007](adr-0007-cloud-boundary.md) (proposed): #2431 schedules the DOMAIN-crate part of S-IO now.* | — |

```mermaid
flowchart LR
  S0["0 · CLI stack fix, issue 2325"]
  S1["1 · i18n-ids split, signex-commands extraction<br/>+ guard script"]
  S1b["1b · command catalog<br/>into signex-commands"]
  SC["C · safety net<br/>parity · adapter · tests · baseline"]
  S2["2 · event seam<br/>high risk"]
  S3["3 · load_gateway split<br/>high risk"]
  S4["4 · state partition<br/>4a · 4b · 4c"]
  S5["5 · effects as data<br/>high risk"]
  S7["7 · Needs Core/Ui split"]
  S6["6 · handler table into the core<br/>+ Targets operand"]
  S8["8 · queries"]
  SA["S-A · agent protocol<br/>into signex-commands"]
  SL["S-L · library · editors · 3D"]
  S9["9 · lift the crate<br/>CLI drops signex-app"]
  SIO["S-IO · domain IO out<br/>not scheduled · proposed by ADR-0007:<br/>DOMAIN part by issue 2431"]
  SP["S-P · plugin host<br/>not scheduled"]
  S0 --> S1 --> S1b --> SC --> S2 --> S3 --> S4 --> S5 --> S7 --> S6 --> S8 --> S9
  S1 --> SA --> S9
  S5 --> SL --> S9
  SC -.-> SIO
  S9 -.-> SP
```

### Safety net before the high-risk slices

The epic rates slices 2, 3 and 5 (and S-L) high or medium-high. The research note (§10, item 1) names the reason: the persistence invariants become state machines across `complete`. Before slice 2 starts, these tests run against the test adapter, not only against the ledger:
- **Per-path write order (#997):** an older write never lands after a newer one to the same path. Today it is pinned at the ledger level (`persist/document_save.rs`, `an_older_snapshot_scheduled_last_never_overwrites_a_newer_one`).
- **The `SaveBarrier` wait:** a synchronous write or file move waits for every write in flight (`the_barrier_waits_for_an_unfinished_job`, same file).
- **The `complete` generation check (ADR-0003 D4):** a result for a closed, reopened or re-keyed document is dropped. Slice C pins it as a behaviour test on today's completions (the save revision check in `handlers/document_files/save_async.rs` and `finish_claim` in `app/document_read.rs`); the slice that adds `complete` keeps that test green. One trunk detail the tests keep: a restore cancelled by Close All that meets a clean reopened tab of the same file is applied, not dropped; one that meets a reopened tab with edits is dropped.

Slice C landed these as `crates/signex-app/tests/regression/core_safety_net.rs`, driven through the test adapter (`crates/signex-app/src/test_adapter/`): `an_older_save_delivered_last_never_overwrites_a_newer_one`, `a_restore_waits_for_every_write_in_flight`, `a_save_completion_for_a_document_that_moved_on_keeps_it_dirty`, `a_tree_read_finishing_after_close_all_is_dropped`, `a_restore_cancelled_by_close_all_shows_its_file_in_a_clean_reopened_sheet` and `a_restore_cancelled_by_close_all_keeps_the_edits_of_a_reopened_sheet`. The hostile-operand test is `test_adapter/hostile_tests.rs`; its `known_panics` list started empty. When a slice moves the click-equivalence tests onto the adapter, their assertions do not change; only their setup moves to the adapter.

The event-granularity benchmark of the research note (§10, item 4) also lands before slice 2: a drag must not over-invalidate the projector.

Also before slice 2 (done, #2445), a behaviour-neutral PR moved "what changed" out of the rendering type. The schematic edit tails and the agent's owed refresh (`agent_edits.owed`) decided on `RenderInvalidation`, which lives in `schematic_runtime` beside iced and the renderer, although the fact is the engine's `DocumentPatch` and `RenderInvalidation` is only a lossy projection of it. The tails and `owed` now take `DocumentPatch`; the projection is `From<DocumentPatch> for RenderInvalidation` in `schematic_runtime`, applied once where the GUI refreshes; the "display-only" rule (formerly `== NET_COLORS`) is `DocumentPatch::is_display_only` in `signex-engine`. Slice 2's event is then `DocumentChanged { path, patch, cause }`, with `cause` an edit or a history step (the library drift check needs it).

A structural sweep (2026-11-17) found more core facts held in UI types. Each gets a behaviour-neutral PR before the slice that moves it:
- **Before 4a: the PCB board engine lives in its tab** (`TabInfo.cached_document`, parked only when a dirty tab closes). It becomes `DocumentState::boards` keyed by path, like `engines` (done, #2449). The #2149 tests (clean close drops, dirty close keeps, reopen restores) pass with their assertions unchanged; their setup reaches the board through the `pcb_board` accessors since #2960.
- **Before 4a: the symbol draft** splits into a draft (file, baseline, dirty, history with its field coalescing key and the open move run of a drag (#2326), `save_generation`, the owed `cascade_owed`, and the active part, body and index) and a GUI editor view (canvas cache, viewport, camera, tool, selection) (done, #2974). The draft is `SymbolDraft` in `app/symbol_draft.rs`, held with the `SymbolEditorView` (the `gui` field) inside `SymbolDocument`; undo and redo stay on the container, because a step restores the selection and resets the view. Since #3207 the symbol editor's undo and redo restore the selection current when the step was recorded, as the footprint editor's do (Caner, 2026-11-28): the record is GUI state, `SymbolSelectionHistory` on `SymbolEditorView` (`library/editor/symbol/state/selection_history.rs`), one record per draft step in stacks that mirror the draft's, never in `SymbolHistorySnapshot`. Pins and graphics carry no id in the file, so a record names an item by the symbol's uuid and the item's content in the step's own snapshot, its index looked at first; an item that is gone is dropped. The footprint draft waits for a decision, because its undo restores the selection from the snapshot today. *Amended 2026-11-27: decided, see "Stage C" below.*
- **Before 4a: the footprint draft** splits the same way (D12, [maintainer decision 2026-11-28](https://github.com/alplabai/signex/issues/2326#issuecomment-7239602985)). The draft is `FootprintDraft` in `app/footprint_draft.rs`: file, baseline, active index, dirty, `save_generation`, `cascade_owed`, the history with its field coalescing key, and the step id counter. The GUI half is `FootprintEditorView` (the `gui` field of `FootprintDocument`): the canvas cache, the Footprint Library panel highlight, the input preferences and `FootprintEditorState` (camera, tool, selection and its per-step memo from #3226). Undo and redo stay on the container. Under #3314 the pad, history and solve types first moved into three modules listed as UI-free (`app/footprint_pad.rs`, `app/footprint_history.rs` and `app/footprint_solve.rs`), then the fields followed: the authoritative pad list (`pads`, synced into the file before every save and autosave and recorded by each history step), `courtyard_mm`, `auto_fit_courtyard`, the owed sketch solve (`sketch_solve`), its results (`last_solve`), `sketch_solver` and `switch_minted_centres` are the draft's `content`, a `FootprintContent` in `app/footprint_pad.rs`; the minted centres also ride in each history step. `draft.file` can still be stale against the draft's content until `sync_pads_to_primitive` runs. GUI code borrows view, content and primitive disjointly through `FootprintDocument::with_parts`, and a footprint switch resets the content through `FootprintContent::switched_to`. `grids`, `legacy_pad_stack_offered`, `last_good_solve` and the solve warnings stay in `FootprintEditorState`. The characterisation tests are mainly in `app/footprint_split_tests.rs`, `app/footprint_content_tests.rs` and `app/footprint_paths_tests.rs`, with one each in the footprint `pattern_kind_tests.rs` and the autosave regression tests.
- **Before 4a: the project General history** moves from `ProjectTabState` into `DocumentState`, next to `rules_history` (done, #2975): it is `DocumentState::general_history`, keyed by `ProjectId` like `rules_history`.
- **Before 5a and 6: in-progress edits** (`PanelDrafts`, title-block text a person has typed) are committed by one GUI step before every boundary command, which keeps each boundary's scope from the 2026-11-04 decision (#2027: Save and Save As commit that document's sheets, Close Project that project's drafts, an export its document's project; another project's drafts stay pending). The existing `title_block_persist_tests` pin the scopes and must pass unchanged.
- **Before 4b:** `ErcRunOutcome`, `WaivedFinding` and `PageFrames` move to a UI-free module.
- **Before slice C needs them (done, #2456):** `Origin`, `ResolvedPlacement`, `ProjectId`, `CaseFold`, `DocumentKey` and `NewLibraryDefaults` moved to the application core module `app/core/`; `persist::project_save` imports `CaseFold` and `NewLibraryDefaults` from there. The gateway's `CommandOutcome` is now `MutationOutcome`, so it no longer shares a name with the command one.

Two items waited for a maintainer decision. One is decided (*amended 2026-11-29*): component row drafts (unsaved rows, staged datasheet bytes) move into the core in 4a ([maintainer decision 2026-11-28](https://github.com/alplabai/signex/issues/2326#issuecomment-7239070786)); a second driver, such as an agent saving the library, must see them, so they pass step 1 of the classification test, like the symbol draft. Two, still open: Run ERC takes the active sheet from the canvas render cache, which the core does not have; it moves to the engine document only after a test proves the two are equal at rest.

**Stage C** (*amended 2026-11-27*, [maintainer decision](https://github.com/alplabai/signex/issues/2326#issuecomment-7219395928)). Four items are decided by the classification test under "Core and adapter state":
- **`tabs` and `active_tab` are GUI state.** They are layout (H7). A port call that needs the active document gets it as an argument (epic D1, "Driving ports").
- **The footprint selection leaves the draft's undo history** (H7). Behaviour does not change: undo and redo still restore the selection, because the GUI adapter keeps its own selection record per history step and restores it, a projection of the history steps. It lands test first, with characterization tests that pin today's behaviour.
- **"Private to the core" (slice 4) means ownership.** The moved fields live only on the core-bound struct. Writes from outside the core are on a shrink-only count that reaches 0 at the end of slice 6. Real Rust privacy comes at the end of slice 6.
- **The seam modules lift into `app/core/` together with `DocumentState`**, not at 4a. `app/state/sheet_change/` (slice 2) and `app/state/document_load/` (slice 3) keep their caller guards where they are until that move.

## A web front end (epic D10)

[Maintainer decision 2026-11-15](https://github.com/alplabai/signex/issues/2326#issuecomment-6884693348): not now; native first; a browser host only if a web front end is scheduled. Keeping the core free of iced and of native IO keeps a web front end possible later. That is an option, not a commitment: there is no `wasm32` build gate now, and S-IO is not scheduled.

*Amended by [ADR-0007](adr-0007-cloud-boundary.md) (proposed): D10 is reopened narrowly for a read-only browser viewer only. No editing web front end and no `AppCore` browser host are scheduled.*

## Superseded decisions

- **The 2026-11-02 `docs/DECISIONS.md` row ("an `AppCommandId` behaves the same on every surface").** Its operand clause says operands are filled only by a CLI and no GUI caller sets one. Under this record a front end fills in the document, the targets and the form defaults as operands before `execute`. The rest of the row stays. The supersession takes effect at slice 6, which updates the CONTRIBUTING "Commands" bullet and `docs/COMMANDS.md`. It is recorded in `docs/DECISIONS.md` (2026-11-15).
- **The 2026-11-07 row "one crate owns internationalisation"** stays true for the rendering crate. `signex-i18n-ids` holds ids and arguments only and imports no Fluent or ICU4X.

## Consequences

- The CLI stops building and booting the GUI once slice 9 lands. Until then each slice is a valid stopping point.
- Every command gets one handler; the parity heuristics go in slices 6 and 9.
- The persistence invariants move into the core as state machines across `complete`. This is the main risk, and the safety net above is the guard against it.
- Long-lived dual paths are not allowed. A facade on `Signex` that delegates to the core is removed in the slice that adds it. There are three declared exceptions, and no other:
  - the test adapter (slice C);
  - the edit-tail wrappers of slice 2, the nine functions that call the core halves of `app/state/sheet_change/` directly: `apply_engine_commands_reporting`, `apply_engine_command_recording`, `finish_schematic_mutation`, `apply_engine_step` and `mark_active_document_dirty` (`app/mutation_gateway.rs`); `execute_on_sheet`, `step_sheet_on` and `after_sheet_change` (`app/handlers/editing_commands/sheet_on.rs`); `refuse_if_read_only_at` (`app/read_only_refusal.rs`). The public forms that only delegate to them go with them: `apply_engine_command`, `apply_engine_command_checked`, `apply_engine_command_reporting`, `apply_engine_command_unrecorded`, `apply_engine_command_noticing` (#2552), `apply_engine_commands`, `apply_engine_commands_checked`, `apply_engine_undo`, `apply_engine_redo` and `refuse_if_active_read_only`. Each wrapper runs the core half and then projects the events it returns (`mark_active_document_dirty` returns none), inside the same call, so the GUI keeps today's call sites until slice 6 moves the handlers that call them. They are removed area by area in slice 6, and the list is empty when slice 6 ends. A CI guard (`scripts/check_sheet_change_seam.sh`, list `scripts/sheet-change-wrappers.txt`, its line count and names' checksum pinned in the script) keeps every other function from calling the core halves.
  - the load wrappers of slice 3 (3.B), seven functions. `open_schematic_tab` (including the ERC-navigation open in `handlers/erc/erc_run.rs`) and `restore_loaded` are removed in slice 5b. `install_reloaded_schematic` is removed in slice 5c, because its caller `apply_reloaded_reporting` also serves History restore, a git job. Four are removed in slice 6: `apply_loaded_schematic`, whose callers include `attach_parked_schematic_tab` and `sync_visible_document_from_active_tab`; `attach_parked_schematic_tab`; `sync_visible_document_from_active_tab`, which goes when the active document becomes a front-end operand; and `clear_schematic_ui_state`, whose core half is `active_path = None`; its callers `apply_loaded_pcb_document` and `apply_loaded_empty_document` therefore stay outside `app/projector/` until it is removed. The same shape and the same kind of guard, over `app/state/document_load/`.

  The two wrapper exceptions are closed: #2704 tracks every wrapper until it is gone, and each guard's list only shrinks. A raised cap or a new name needs both maintainers' approval (CODEOWNERS on both list files and both guard scripts). A guard stays, following its module into `app/core/` at 4a, until its list is empty (*amended 2026-11-27: the module moves when "Stage C" says, not at 4a*). New call sites of the wrappers are allowed until the slice 6 inventory counts them; from then on the count may only fall (the inventory PR adds the call-site count ratchet). Wrapper call sites do not count as dual paths under slice 6's stop-if until the inventory PR has mapped them. Wrappers are called from GUI handlers only: `app/projector/` calls no wrapper and writes no core state (the engines map, `active_path`, dirty and saved marks, histories; library state joins at S-L); a guard checks it from 3.A. Slice 4's stop-if ("a group cannot move without a facade") is not relaxed by them.
