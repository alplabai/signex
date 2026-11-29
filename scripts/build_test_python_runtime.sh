#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# Build a Design Notebook Python runtime for the sandbox escape tests
# (crates/signex-cell-runtime/tests/escapes.rs; docs/NOTEBOOK_CELLS.md,
# "Testing the sandbox"), laid out as an installed runtime:
#
#   <data>/python-runtime/signex-runtime.json   the manifest, every file hashed
#   <data>/python-runtime/bin/signex-cell-worker
#   <data>/python-runtime/python/...            CPython's home
#
# CPython is the pinned python-build-standalone build below, checked by its
# SHA-256 (from the release's SHA256SUMS). NumPy, Matplotlib and pint are
# pinned by version (Q62). Links are copied as files, as the install refuses
# a link entry. Linux x86_64 only: the one platform cells run on
# (signex_cell_runtime::cells_run_here, #3215).
#
# Usage: scripts/build_test_python_runtime.sh <data-folder>
# Then:  SIGNEX_TEST_PYTHON_RUNTIME=<data-folder> SIGNEX_REQUIRE_PYTHON_RUNTIME=1 \
#          cargo test -p signex-cell-runtime --test escapes

set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <data-folder>" >&2
  exit 2
fi
if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
  echo "the test runtime is built for x86_64 Linux only; cells run only on Linux (#3215)" >&2
  exit 2
fi

PYTHON_VERSION=3.12.7
PBS_RELEASE=20241016
PBS_ASSET="cpython-${PYTHON_VERSION}+${PBS_RELEASE}-x86_64-unknown-linux-gnu-install_only.tar.gz"
PBS_SHA256=43576f7db1033dd57b900307f09c2e86f371152ac8a2607133afa51cbfc36064
PBS_URL="https://github.com/astral-sh/python-build-standalone/releases/download/${PBS_RELEASE}/${PBS_ASSET/+/%2B}"
MANIFEST_FORMAT=signex-python-runtime/1
LIBRARIES=(numpy==2.1.2 matplotlib==3.9.2 pint==0.24.4)

repo=$(cd "$(dirname "$0")/.." && pwd)
# The worker protocol the runtime's manifest names, read from the source it
# is built from, so the two never drift (a runtime with a worker of other
# rules does not open).
WORKER_PROTOCOL=$(sed -n 's/^pub const WORKER_PROTOCOL: u32 = \([0-9][0-9]*\);$/\1/p' \
  "$repo/crates/signex-cell-runtime/src/protocol.rs")
if [ -z "$WORKER_PROTOCOL" ]; then
  echo "WORKER_PROTOCOL not found in crates/signex-cell-runtime/src/protocol.rs" >&2
  exit 1
fi
data=$(mkdir -p "$1" && cd "$1" && pwd)
runtime="$data/python-runtime"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [ -e "$runtime" ]; then
  chmod -R u+w "$runtime"
  rm -rf "$runtime"
fi

echo "fetching $PBS_ASSET"
curl --fail --silent --show-error --location --retry 3 -o "$work/python.tar.gz" "$PBS_URL"
echo "$PBS_SHA256  $work/python.tar.gz" | sha256sum --check --strict -

tar -xzf "$work/python.tar.gz" -C "$work"
python="$work/python/bin/python3"
# Every wheel, the transitive ones included, pinned by hash (make the lock
# with: pip download --only-binary=:all: <LIBRARIES> and `pip hash` of each
# wheel, one `name==version --hash=sha256:...` per line). No lock, no
# runtime: an unhashed wheel is never installed.
lock="$repo/scripts/test_python_runtime.lock"
if [ ! -f "$lock" ]; then
  echo "$lock is missing; the test runtime installs only hash-pinned wheels" >&2
  exit 1
fi
"$python" -I -m pip install --no-cache-dir --disable-pip-version-check \
  --no-warn-script-location --only-binary=:all: --require-hashes --no-deps -r "$lock"

echo "building the cell worker against CPython $PYTHON_VERSION"
# The worker crate keeps its own committed lockfile (it is outside the
# workspace), and is built from it as it is: never floating dependencies.
if [ ! -f "$repo/crates/signex-cell-worker/Cargo.lock" ]; then
  echo "crates/signex-cell-worker/Cargo.lock is missing; the worker builds only --locked" >&2
  exit 1
fi
locked=(--locked)
# python-build-standalone's sysconfig names its build machine's library
# folder, so pyo3 gives the linker no usable -L: name this one. At run time
# the worker finds libpython beside it in the runtime, not on the system.
PYO3_PYTHON="$python" \
  RUSTFLAGS="${RUSTFLAGS:-} -L native=$work/python/lib -C link-arg=-Wl,-rpath,\$ORIGIN/../python/lib" \
  cargo build --release "${locked[@]}" \
  --manifest-path "$repo/crates/signex-cell-worker/Cargo.toml" \
  --target-dir "$work/target"

mkdir -p "$runtime/bin"
# -L: every link becomes the file it names; the runtime holds no link.
cp -RL "$work/python" "$runtime/python"
cp "$work/target/release/signex-cell-worker" "$runtime/bin/signex-cell-worker"
find "$runtime" -name '__pycache__' -type d -prune -exec rm -rf {} +

echo "writing the manifest"
(
  cd "$runtime"
  find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum |
    sed 's#  \./#\t#' |
    jq -R -s --arg format "$MANIFEST_FORMAT" --arg python "$PYTHON_VERSION" \
      --argjson protocol "$WORKER_PROTOCOL" '
      split("\n") | map(select(length > 0) | split("\t")) |
      { format: $format, python: $python, platform: "x86_64-linux",
        worker: "bin/signex-cell-worker", protocol: $protocol,
        files: (map({ (.[1]): .[0] }) | add) }' > "$work/signex-runtime.json"
)
mv "$work/signex-runtime.json" "$runtime/signex-runtime.json"
# Read-only, as an install leaves it.
chmod -R a-w "$runtime"
echo "runtime ready in $runtime"
