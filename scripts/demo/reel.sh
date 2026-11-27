#!/usr/bin/env bash
# The overview reel (#2437): one "Signex Community" video from the edited
# stories, a clip around each story's highlight step between a title card and
# an end card. Run after the stories are recorded and edited (record_all.sh
# runs it last). Usage: reel.sh [media dir, default docs/media]
# Writes <media>/signex-community.mp4. DEMO_REEL_CLIP sets the seconds per
# story (6). See docs/DEMO_VIDEOS.md, "Overview reel".
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
media=$(realpath -m "${1:-$repo/docs/media}")
"$here/check_tools.sh" edit
work=$(mktemp -d "${TMPDIR:-/tmp}/signex-reel.XXXXXX")
trap 'if [ "${DEMO_KEEP_WORK:-0}" != 1 ]; then rm -rf "$work"; fi' EXIT

# The stories in the order record_all.sh records them.
order=$(python3 "$here/drive_story.py" order)
echo "== reel" >&2
nice -n 10 python3 "$here/reel.py" --media "$media" --work "$work" --stories "$order" \
	--clip "${DEMO_REEL_CLIP:-6}"
