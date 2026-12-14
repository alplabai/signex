#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# More memory for the release build on a GitHub runner with Linux. The
# compiler processes were measured at 14.9 GB together, and the runner has
# 16 GB (#3943). Windows: release_memory.ps1.
#
#   release_memory.sh        add a swap file, or stop when the disk has no
#                            room for it next to the build
#   release_memory.sh show   only say what the machine has, and what it used
#                            since it started
set -euo pipefail

swap_gb=16
# A release build was measured at 4.0 GB; the rest is room to spare.
build_gb=10
file=signex-build.swap

show() {
  echo "processors: $(nproc)"
  free -m
  swapon --show
  df -h / "$PWD"
  # Since the start: pages of 4 KB that went to swap and came back, and
  # processes that were killed for memory.
  grep -E '^(pswpin|pswpout|oom_kill) ' /proc/vmstat || true
  # And the time that everything stood still for memory, in microseconds.
  cat /proc/pressure/memory 2>/dev/null || true
}

free_gb() { df --output=avail -B1G "$1" | tail -1 | tr -d ' '; }
disk_of() { df --output=source "$1" | tail -1; }

if [ "${1:-}" = show ]; then
  show
  exit 0
fi
# Not on a person's computer.
if [ "${GITHUB_ACTIONS:-}" != true ]; then
  echo "release_memory.sh adds $swap_gb GB of swap: on a GitHub runner only" >&2
  exit 1
fi

# The runner may have a second disk at /mnt. The build's own disk has to keep
# room for the build.
best="" most=-1
for dir in / /mnt; do
  [ "$dir" = / ] || mountpoint -q "$dir" || continue
  room=$(free_gb "$dir")
  [ "$(disk_of "$dir")" != "$(disk_of "$PWD")" ] || room=$((room - build_gb))
  echo "$dir: $room GB for a swap file"
  if [ "$room" -gt "$most" ]; then best=$dir most=$room; fi
done
if [ "$most" -le "$swap_gb" ] || [ "$(free_gb "$PWD")" -lt "$build_gb" ]; then
  echo "::error::the runner has no room for $swap_gb GB of swap and $build_gb GB for the build"
  show
  exit 1
fi

path="${best%/}/$file"
sudo fallocate -l "${swap_gb}G" "$path"
sudo chmod 600 "$path"
sudo mkswap "$path" >/dev/null
sudo swapon "$path"
show
