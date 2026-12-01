# Layer ratchet (#664)

`scripts/check_layer_ratchet.sh` counts three kinds of layering debt with grep
and compares each count with `scripts/layer-ratchet-baseline.txt`. A count that
grows fails (new debt). A count that shrinks also fails until the baseline is
regenerated with `--generate`, so paying debt lowers the bar for good.
`scripts/test_check_layer_ratchet.sh` holds the positive and negative controls.

| Key | Counts | Owner |
|---|---|---|
| `symbol_transform_outside_types` | `struct SymbolTransform` outside `signex-types` | `signex-types` |
| `union_find_outside_net` | union-find implementations outside `signex-net` | `signex-net/src/uf.rs` |
| `app_library_editor_internals` | `library::editor::<x>::{state,canvas,updates,views}` named outside `signex-app/src/library`, plus any item the footprint facade (`library/editor/footprint/mod.rs`) re-exports from `state` or `updates`, named as `library::editor::footprint::<item>` | the library editor slices |

Today's union-find hits are the private copies in `signex-library`
(`primitive/symbol/chain.rs`) and `signex-sketch` (`solver/redundancy.rs`).

## Blind spots

It is a grep, not a type checker. It sees `fn uf_find` / `uf_union` /
`find_root`, a `find` / `union` signature with a `parent:` parameter on one
line, and the path-halving statement `parent[x] = parent[parent[x]]`. A copy
written differently (a generic `find` with a wrapped signature, a recursive
form) is not counted. The editor count is per statement, not per path: a line
counts once, a wrapped `footprint::{...}` group counts once at its first line,
and a line that also matches the old pattern counts once. The facade item
names are read from `footprint/mod.rs` when the script runs (a glob re-export
or an unreadable shape fails the check rather than counting zero);
re-exports from `canvas`, `renumber`, `sketch_import` and `canvas_text` are
intentionally not counted. Doc comments that name a counted path count like
code. Test files under `crates/*/tests` count like any other file outside the
slice.

The footprint editor's state/ module is kept free of iced, I18n rendering and
widget types by `scripts/check_footprint_state_imports.sh` (#2732).
