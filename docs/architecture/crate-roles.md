# Crate roles

Every workspace crate declares its architecture role in its `Cargo.toml`
(#3531, decision #3541):

```toml
[package.metadata.signex]
role = "domain"
```

The role is the one source of truth for the gates that need to know what a
crate is. `scripts/crate_roles.sh` reads it from `cargo metadata`
(`.packages[].metadata.signex.role`); `scripts/check_arch_guard.sh`,
`scripts/check_domain_io.sh` and `scripts/check_uifree_state.sh` take the
domain crates from it. The old `DOMAIN` array in `check_arch_guard.sh` is gone.

## Vocabulary

The vocabulary is closed; `check_arch_guard.sh` fails on a missing or unknown
role.

| Role | Meaning |
|---|---|
| `domain` | Domain logic, UI-free (ADR-0001 D5). UI-free, not IO-free: the IO census ratchets the IO that is left (`docs/architecture/io-census.md`). |
| `adapter` | An ADR-0006 adapter crate (`signex-io-*`). `signex-io-fs` is the first: capped reads, folder listings, atomic writes and the read-only reader of a project's local libraries for the headless batch CLI. |
| `io-block` | ADR-0006's IO-class building block (`signex-io-*`): low-level platform and runtime mechanisms adapters share (file system, a guest sandbox), with no domain knowledge, no authorization policy and no port implementation. It may enforce limits supplied from outside but decides no policy; it is not a home for general helpers; each new `io-block` crate needs maintainer approval (decided 2026-12-16, Hakan). `signex-io-platform-fs` is the first: the handle-based confined file access the native adapters share (approved 2026-12-17, Hakan; `docs/architecture/confine-freeze.md`). |
| `app` | A host: the GUI, the CLI, a dev sandbox, a worker process. |
| `mixed` | Code that has not moved to its hexagonal place yet (#2326). It keeps only the rules it had before roles existed. |

`view`, `port` and `core` join the vocabulary when the first crate or module
of that kind exists. Module roles (`signex_arch::role!`) come with the #2326
slices that need them; until then `dylint.toml` `[signex_arch.roles]` keeps
the module-level `view` entry and the crate lists the IO census reads, held
equal to the roles by rule 6 below.

## Rules (`scripts/check_arch_guard.sh`)

1. Workspace edges are an allow-list, `scripts/arch-edges.txt` (unchanged).
2. Every workspace crate has a role from the vocabulary.
3. A `domain` crate has no normal dependency on the UI / GPU stack
   (`UI_STACK` in the script).
4. A `domain` crate has normal dependencies on `domain` workspace crates only.
   Dev-dependencies are exempt.
5. The roles equal `scripts/arch-roles.txt` (`<crate> <role>` per line,
   comments allowed), crate for crate. A `Cargo.toml` role edit without its
   table line fails, and so does a table line no `Cargo.toml` matches or a
   crate listed twice. The table makes every role change one visible line.
6. The crate-level entries of `dylint.toml` `[signex_arch.roles]` agree with
   the roles: for `app`, `adapter`, `io-block` and any role that lists a crate there,
   dylint names exactly the crates with that role (as `snake_case` crate
   names). Module paths such as `signex_app::app::view` are skipped.
7. Roles only tighten, against the base (`--no-growth <ref>`; CI passes the
   branch the change lands on, or the tip before a push, as for the core
   closure guard). Against `<ref>`'s `scripts/arch-roles.txt` it fails:
   - a crate that moves to `mixed` from any other role;
   - a crate new since `<ref>` that starts as `mixed`;
   - a `domain` crate that takes any other role (to `app` or `adapter` too:
     that drops its UI-free and domain-edge rules).

   `mixed` to anything, `app` to `domain` and the like are fine. So the mixed
   crates never gain a name, whatever files a change edits together.

   **Blind spot.** Only crates present at head are followed. A `domain`
   crate that is gone at head (renamed to a new crate with a looser role, or
   deleted with its code merged into an `app` crate) does not fail; the
   guard prints a NOTE naming it, and review checks that a rename or merge
   keeps the role. Follow-up: #3582.

   **First run.** When `<ref>` has no `scripts/arch-roles.txt` (the change
   that adds it), the base roles are derived: the crates of the `DOMAIN`
   array in `<ref>`'s `scripts/check_arch_guard.sh` are `domain`, the head's
   `app` crates are `app`, and every other crate is `mixed`. That run checks
   the moves out of `domain`; it cannot tell a new crate from an old one. A
   `<ref>` with neither the table nor a `DOMAIN` array fails.
8. The IO crates (ADR-0006, "Where the adapters live"; decided 2026-12-16,
   Hakan):
   - only an `adapter` crate depends on an `io-block` crate, by any kind of
     dependency, dev-dependencies included (an `app`, `domain`, `mixed` or
     other `io-block` crate fails);
   - on normal and build dependencies, an `io-block` crate depends on no
     workspace crate;
   - an `adapter` crate never depends on another `adapter` crate, by any
     kind of dependency, dev-dependencies included; code two adapters share
     goes in an `io-block` crate.

   `scripts/check_io_census.sh` checks the same edges by resolved path and
   leaves an `io-block` crate out of the census, as it does an adapter.

### Why `dylint.toml` keeps its own copy

The `signex_arch` lint reads `[signex_arch.roles]` inside rustc, through the
dylint config, where `cargo metadata` is not at hand; the IO census
(`scripts/check_io_census.sh`) reads its `adapter` and `io-block` lists, and its controls
write their own `dylint.toml`. Moving both to the metadata is a larger change
to the census flow, so the crate entries stay there as a copy that rule 6
holds equal to the roles. This is an implementation choice, pending
maintainer review.

The controls are in `scripts/test_check_arch_guard.sh`; the census side of
rule 8 has its controls in `scripts/test_check_io_census.sh`.

## The crates (2026-12-07)

| Role | Crates |
|---|---|
| `domain` | pcb-geom, signex-3d-model-importer, signex-bake, signex-bom, signex-commands, signex-drc, signex-drc-dsl, signex-engine, signex-erc, signex-erc-dsl, signex-expr, signex-gerber, signex-history, signex-i18n-ids, signex-io, signex-library, signex-mcad, signex-net, signex-notebook, signex-output, signex-req, signex-sketch, signex-types, signex-vcs, signex-wavedrom |
| `adapter` | signex-io-fs, signex-io-memory, signex-io-native |
| `io-block` | signex-io-platform-fs |
| `app` | signex-app, signex-batch, signex-cli, signex-textconv, chrome-catalog; signex-cell-worker (outside the root workspace, so no gate reads it) |
| `mixed` | signex-cell-runtime, signex-gfx, signex-i18n, signex-library-server, signex-renderer, signex-widgets |

## Next steps (#3531)

- `adapter` does not depend on `app`; nothing but `app` depends on `app`.
- Each #2326 slice gives the crates and modules it moves their role and a
  `role!` marker, and the `mixed` lines of `scripts/arch-roles.txt` are gone
  by the end of #2326.
