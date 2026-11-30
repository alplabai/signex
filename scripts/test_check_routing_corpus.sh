#!/usr/bin/env bash
#
# Controls for scripts/check_routing_corpus.sh: each shape the gate must catch
# fails it, and a complete corpus passes. Portable like the gate: bash 3.2
# (macOS) and POSIX tools, no `sed -i`.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_routing_corpus.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

TAB="$(printf '\t')"
HEADER="slug${TAB}upstream${TAB}commit${TAB}source_path${TAB}spdx${TAB}license_source${TAB}license_text${TAB}notice${TAB}attribution${TAB}notes${TAB}converter${TAB}loss_report${TAB}layers${TAB}size_class"
SHA=0123456789abcdef0123456789abcdef01234567

# row <slug> <spdx> <notice>
row() {
  printf '%s\thttps://example.org/%s\t%s\tboard.src\t%s\tLICENSE\tLICENSES/%s.txt\t%s\tBy someone\t-\timporter 1\tnone\t2\tS\n' \
    "$1" "$1" "$SHA" "$2" "$2" "$3"
}

# A tree of `count` CERN-OHL-P boards with their rows.
make_tree() {
  local tree="$1" count="$2" i
  mkdir -p "$tree/testdata/routing-corpus/LICENSES/notices"
  printf 'text\n' > "$tree/testdata/routing-corpus/LICENSES/CERN-OHL-P-2.0.txt"
  printf 'text\n' > "$tree/testdata/routing-corpus/LICENSES/MIT.txt"
  printf 'notice\n' > "$tree/testdata/routing-corpus/LICENSES/notices/someone.txt"
  printf '%s\n' "$HEADER" > "$tree/testdata/routing-corpus/MANIFEST.tsv"
  for ((i = 1; i <= count; i++)); do
    row "board-$i" CERN-OHL-P-2.0 - >> "$tree/testdata/routing-corpus/MANIFEST.tsv"
    printf 'format = "snxpcb/1.4"\n' > "$tree/testdata/routing-corpus/board-$i.snxpcb"
  done
}

# expect <name> <fail|pass> — runs the gate on $TMP/<name>.
expect() {
  local name="$1" want="$2" status=0
  ROUTING_CORPUS_ROOT="$TMP/$name" bash "$GATE" >/dev/null 2>&1 || status=$?
  if [[ "$want" == fail && $status -ne 1 ]] || [[ "$want" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $want, gate exit $status"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

C=testdata/routing-corpus

make_tree "$TMP/complete" 50
expect complete pass

make_tree "$TMP/too_few" 49
expect too_few fail

make_tree "$TMP/board_without_row" 50
printf 'x\n' > "$TMP/board_without_row/$C/stray.snxpcb"
expect board_without_row fail

make_tree "$TMP/row_without_board" 50
row board-51 CERN-OHL-P-2.0 - >> "$TMP/row_without_board/$C/MANIFEST.tsv"
expect row_without_board fail

make_tree "$TMP/licence_not_allowed" 50
row board-51 GPL-3.0-only - >> "$TMP/licence_not_allowed/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/licence_not_allowed/$C/board-51.snxpcb"
printf 'x\n' > "$TMP/licence_not_allowed/$C/LICENSES/GPL-3.0-only.txt"
expect licence_not_allowed fail

make_tree "$TMP/missing_licence_text" 50
row board-51 CC-BY-4.0 - >> "$TMP/missing_licence_text/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/missing_licence_text/$C/board-51.snxpcb"
expect missing_licence_text fail

make_tree "$TMP/mit_without_notice" 50
row board-51 MIT - >> "$TMP/mit_without_notice/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/mit_without_notice/$C/board-51.snxpcb"
expect mit_without_notice fail

make_tree "$TMP/mit_with_notice" 50
row board-51 MIT LICENSES/notices/someone.txt >> "$TMP/mit_with_notice/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/mit_with_notice/$C/board-51.snxpcb"
expect mit_with_notice pass

make_tree "$TMP/missing_notice" 50
row board-51 MIT LICENSES/notices/nobody.txt >> "$TMP/missing_notice/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/missing_notice/$C/board-51.snxpcb"
expect missing_notice fail

make_tree "$TMP/repeated_slug" 50
row board-50 CERN-OHL-P-2.0 - >> "$TMP/repeated_slug/$C/MANIFEST.tsv"
expect repeated_slug fail

make_tree "$TMP/short_sha" 50
row board-51 CERN-OHL-P-2.0 - | sed "s/$SHA/abc123/" >> "$TMP/short_sha/$C/MANIFEST.tsv"
printf 'x\n' > "$TMP/short_sha/$C/board-51.snxpcb"
expect short_sha fail

make_tree "$TMP/wrong_header" 50
sed '1s/^slug/name/' "$TMP/wrong_header/$C/MANIFEST.tsv" > "$TMP/wrong_header.tsv"
mv "$TMP/wrong_header.tsv" "$TMP/wrong_header/$C/MANIFEST.tsv"
expect wrong_header fail

# The use rule: only testdata/ and the routing tests read the corpus.
make_tree "$TMP/read_by_app_code" 50
mkdir -p "$TMP/read_by_app_code/crates/signex-app/src"
printf 'const BOARD: &str = "../../testdata/routing-corpus/board-1.snxpcb";\n' \
  > "$TMP/read_by_app_code/crates/signex-app/src/demo.rs"
expect read_by_app_code fail

make_tree "$TMP/read_by_an_example" 50
mkdir -p "$TMP/read_by_an_example/examples/demo"
printf '{"pcb_file": "../../testdata/routing-corpus/board-1.snxpcb"}\n' \
  > "$TMP/read_by_an_example/examples/demo/demo.snxprj"
expect read_by_an_example fail

make_tree "$TMP/read_by_another_engine_test" 50
mkdir -p "$TMP/read_by_another_engine_test/crates/signex-engine/tests/output"
printf 'let dir = "testdata/routing-corpus";\n' \
  > "$TMP/read_by_another_engine_test/crates/signex-engine/tests/output/golden.rs"
expect read_by_another_engine_test fail

make_tree "$TMP/read_by_the_routing_tests" 50
mkdir -p "$TMP/read_by_the_routing_tests/crates/signex-engine/tests/routing"
printf 'let dir = "../../testdata/routing-corpus";\n' \
  > "$TMP/read_by_the_routing_tests/crates/signex-engine/tests/routing/fixtures.rs"
mkdir -p "$TMP/read_by_the_routing_tests/docs"
printf 'The boards live in `testdata/routing-corpus/`.\n' \
  > "$TMP/read_by_the_routing_tests/docs/PCB_TOOLS.md"
expect read_by_the_routing_tests pass

# A copy names nothing; it is caught by its content (#2684).
make_tree "$TMP/copied_into_an_example" 50
mkdir -p "$TMP/copied_into_an_example/examples/demo"
cp "$TMP/copied_into_an_example/$C/board-1.snxpcb" \
  "$TMP/copied_into_an_example/examples/demo/demo.snxpcb"
expect copied_into_an_example fail

make_tree "$TMP/copied_under_another_name" 50
mkdir -p "$TMP/copied_under_another_name/examples/demo"
cp "$TMP/copied_under_another_name/$C/board-1.snxpcb" \
  "$TMP/copied_under_another_name/examples/demo/layout.txt"
expect copied_under_another_name fail

make_tree "$TMP/copied_into_a_fixture" 50
mkdir -p "$TMP/copied_into_a_fixture/crates/signex-app/tests/fixtures"
cp "$TMP/copied_into_a_fixture/$C/board-1.snxpcb" \
  "$TMP/copied_into_a_fixture/crates/signex-app/tests/fixtures/board.snxpcb"
expect copied_into_a_fixture fail

make_tree "$TMP/linked_from_an_example" 50
mkdir -p "$TMP/linked_from_an_example/examples/demo"
ln -s ../../$C/board-1.snxpcb "$TMP/linked_from_an_example/examples/demo/demo.snxpcb"
expect linked_from_an_example fail

# Without `git lfs pull` a board is its pointer: a copy of the real content
# matches the pointer's size and object id.
make_tree "$TMP/copied_past_an_lfs_pointer" 50
printf 'version https://git-lfs.github.com/spec/v1\noid sha256:7dc95d1500c848ec83e7ce7f8c07aee5d18b2d96980ea407ffa5cceb77abf85a\nsize 14\n' \
  > "$TMP/copied_past_an_lfs_pointer/$C/board-1.snxpcb"
mkdir -p "$TMP/copied_past_an_lfs_pointer/examples/demo"
printf 'board content\n' > "$TMP/copied_past_an_lfs_pointer/examples/demo/demo.snxpcb"
expect copied_past_an_lfs_pointer fail

# In a checkout the gate reads `git ls-files`, where a tracked symlink to a
# directory is one path, not a file: it is caught by where it leads.
# track <name> — makes $TMP/<name> a repository with every file tracked.
track() {
  git -C "$TMP/$1" init -q
  git -C "$TMP/$1" add -A
}

make_tree "$TMP/complete_in_git" 50
track complete_in_git
expect complete_in_git pass

make_tree "$TMP/linked_dir_from_an_example" 50
mkdir -p "$TMP/linked_dir_from_an_example/examples"
ln -s ../$C "$TMP/linked_dir_from_an_example/examples/boards"
track linked_dir_from_an_example
expect linked_dir_from_an_example fail

# An example's own board, and the routing tests' copy, pass.
make_tree "$TMP/own_example_board" 50
mkdir -p "$TMP/own_example_board/examples/demo"
printf 'format = "snxpcb/1.4"\npcb_id = "own"\n' > "$TMP/own_example_board/examples/demo/demo.snxpcb"
mkdir -p "$TMP/own_example_board/crates/signex-engine/tests/routing"
cp "$TMP/own_example_board/$C/board-1.snxpcb" \
  "$TMP/own_example_board/crates/signex-engine/tests/routing/board.snxpcb"
expect own_example_board pass

# A tree without the manifest is an error, never a pass.
mkdir -p "$TMP/no_manifest"
status=0
ROUTING_CORPUS_ROOT="$TMP/no_manifest" bash "$GATE" >/dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  echo "FAIL  no_manifest — expected exit 2, gate exit $status"
  failures=$((failures + 1))
else
  echo "ok    no_manifest"
fi

if [[ $failures -ne 0 ]]; then
  echo "Routing corpus gate controls: $failures failed."
  exit 1
fi
echo "Routing corpus gate controls: all passed."
