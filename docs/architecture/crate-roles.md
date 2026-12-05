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
| `adapter` | An ADR-0006 adapter crate (`signex-io-*`). None exists yet. |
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
5. Every role change is reviewed. The roles must equal
   `scripts/arch-roles.txt` (`<crate> <role>` per line, comments allowed),
   crate for crate, and that table is code-owned by both maintainers. A
   `Cargo.toml` role edit without its table line fails, and so does a table
   line no `Cargo.toml` matches or a crate listed twice.
6. The crate-level entries of `dylint.toml` `[signex_arch.roles]` agree with
   the roles: for `app`, `adapter` and any role that lists a crate there,
   dylint names exactly the crates with that role (as `snake_case` crate
   names). Module paths such as `signex_app::app::view` are skipped. The IO
   census and its lint keep reading `dylint.toml`; this rule only stops the
   two from drifting.

What the gate catches and what review catches:

- A role edit in `Cargo.toml` alone (for example `domain` to `app`, or any
  crate to `mixed`) fails the gate.
- A role edit in `Cargo.toml` together with its line in `arch-roles.txt`
  passes the gate. CODEOWNERS on the table makes it a maintainer's review,
  and the review rule there is that `mixed` only shrinks: no crate moves to
  `mixed` and no new crate starts there.

So the mixed crates are always exactly the table's mixed lines, as with the
earlier mixed list. What the table cannot do without a base ref is refuse a
reviewed move to `mixed` by itself; that is the maintainers' call. Without a
base ref the gate gives the same answer locally, on a PR and in the merge
queue.

The controls are in `scripts/test_check_arch_guard.sh`.

## The crates (2026-12-05)

| Role | Crates |
|---|---|
| `domain` | pcb-geom, signex-3d-model-importer, signex-bake, signex-bom, signex-commands, signex-drc, signex-drc-dsl, signex-engine, signex-erc, signex-erc-dsl, signex-expr, signex-gerber, signex-history, signex-i18n-ids, signex-library, signex-mcad, signex-net, signex-notebook, signex-output, signex-req, signex-sketch, signex-types, signex-wavedrom |
| `app` | signex-app, signex-cli, chrome-catalog; signex-cell-worker (outside the root workspace, so no gate reads it) |
| `mixed` | signex-cell-runtime, signex-gfx, signex-i18n, signex-library-server, signex-renderer, signex-widgets |

## Next steps (#3531)

- `adapter` does not depend on `app`; nothing but `app` depends on `app`.
- Each #2326 slice gives the crates and modules it moves their role and a
  `role!` marker, and the `mixed` lines of `scripts/arch-roles.txt` are gone
  by the end of #2326.
