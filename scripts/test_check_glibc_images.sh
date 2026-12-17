#!/usr/bin/env bash
#
# Controls for scripts/check_glibc_images.sh (#3718): a Linux release leg or
# the Python runtime's job on an image newer than the glibc ceiling, on
# ubuntu-latest or on an image the gate does not know must fail it; the
# 22.04 images must pass.
#
# Usage: scripts/test_check_glibc_images.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_glibc_images.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# new_tree <name> <release leg images, space-separated> <cell-escapes runs-on> [ceiling]
new_tree() {
  local tree="$TMP/$1" image
  mkdir -p "$tree/scripts" "$tree/.github/workflows"
  printf '# ceiling\n%s\n' "${4:-2.35}" > "$tree/scripts/glibc-ceiling.txt"
  {
    echo "jobs:"
    echo "  build:"
    echo "    runs-on: \${{ matrix.os }}"
    echo "    strategy:"
    echo "      matrix:"
    echo "        include:"
    echo "          - target: x86_64-pc-windows-msvc"
    echo "            os: windows-latest"
    for image in $2; do
      echo "          - target: x"
      echo "            os: $image"
    done
  } > "$tree/.github/workflows/release.yml"
  {
    echo "jobs:"
    echo "  cell-worker:"
    echo "    runs-on: ubuntu-latest"
    echo "  cell-escapes:"
    echo "    name: test · cell sandbox escapes"
    [[ -n "$3" ]] && echo "    runs-on: $3"
    echo "    steps:"
    echo "      - run: true"
    echo "  lint:"
    echo "    runs-on: ubuntu-22.04"
  } > "$tree/.github/workflows/ci.yml"
  echo "$tree"
}

# expect <name> <fail|pass> <tree>; with want=fail, NEED must appear in the output.
expect() {
  local name="$1" want="$2" tree="$3" status=0 out
  out="$(GLIBC_IMAGES_ROOT="$tree" bash "$GATE" 2>&1)" || status=$?
  if [[ "$want" == fail && $status -eq 0 ]] || [[ "$want" == pass && $status -ne 0 ]] \
    || [[ -n "${NEED:-}" && "$out" != *"$NEED"* ]]; then
    echo "FAIL  $name — expected $want${NEED:+ naming \"$NEED\"}, gate exit $status"
    echo "$out" | sed 's/^/        /'
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# --- must pass --------------------------------------------------------------

expect all_on_2204 pass "$(new_tree all_on_2204 "ubuntu-22.04 ubuntu-22.04-arm" ubuntu-22.04)"
expect ceiling_raised_to_2404 pass "$(new_tree raised "ubuntu-24.04" ubuntu-24.04-arm 2.39)"
expect other_jobs_on_latest_are_not_read pass "$(new_tree others "ubuntu-22.04" "ubuntu-22.04 # the release legs' image")"

# --- must fail --------------------------------------------------------------

NEED="ubuntu-24.04" expect release_leg_on_2404 fail "$(new_tree leg_2404 "ubuntu-22.04 ubuntu-24.04" ubuntu-22.04)"
NEED="cell-escapes" expect runtime_job_on_2404 fail "$(new_tree job_2404 "ubuntu-22.04" ubuntu-24.04)"
NEED="ubuntu-latest" expect runtime_job_on_latest fail "$(new_tree job_latest "ubuntu-22.04" ubuntu-latest)"
NEED="does not know" expect unknown_image fail "$(new_tree unknown "ubuntu-20.04" ubuntu-22.04)"
NEED="no Linux leg" expect no_linux_leg fail "$(new_tree no_leg "" ubuntu-22.04)"
NEED="no runs-on" expect runtime_job_without_runs_on fail "$(new_tree no_runs_on "ubuntu-22.04" "")"
t="$(new_tree no_ceiling "ubuntu-22.04" ubuntu-22.04)"
printf '# only a comment\n' > "$t/scripts/glibc-ceiling.txt"
NEED="no glibc ceiling" expect ceiling_file_without_a_version fail "$t"

# --- the repo itself --------------------------------------------------------

if out="$(bash "$GATE" 2>&1)"; then
  echo "ok    repo_images_within_the_ceiling"
else
  echo "FAIL  repo_images_within_the_ceiling"
  echo "$out" | sed 's/^/        /'
  failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "all controls pass"
