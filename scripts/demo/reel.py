#!/usr/bin/env python3
"""The overview reel (#2437): one "Signex Community" video from the edited
stories (Caner, 2026-11-27).

  reel.py --media DIR [--stories a,b,c] [--out FILE] [--clip 6]

Reads what edit_story.py left in DIR/.edit/ (each story's captionless
landscape cut and its highlight step) and writes a 1280x720 H.264 video: a
title card, a CLIP-second clip around each story's highlight step with the
story's title as its one-line caption, and the end card, every piece faded
in and out of the theme's background. The plan is pure (`plan_clips`) and
unit-tested. See docs/DEMO_VIDEOS.md, "Overview reel".
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import edit_story as es  # noqa: E402
import edit_timeline as tl  # noqa: E402

CLIP = 6.0  # s of each story in the reel
BEFORE = 0.5  # s of a clip before its highlight step starts
CLIP_FADE = 0.3  # s each clip fades in and out
REEL_CARD = 2.5  # s of the reel's title and end cards
TITLE = "Signex Community"
SUBTITLE = "Every clip recorded from the running app"


def plan_clips(edits: list[dict], clip: float = CLIP) -> list[dict]:
    """Where each story's clip starts in its cut and how long it runs: from
    BEFORE ahead of the highlight step, moved back so it fits the cut, and
    the whole cut when that is shorter than `clip`."""
    plans = []
    for edit in edits:
        length = float(edit["length"])
        span = edit.get("highlight_span") or [0.0, length]
        duration = min(clip, length)
        start = max(0.0, float(span[0]) - BEFORE)
        start = min(start, max(0.0, length - duration))
        plans.append({"name": edit["name"], "title": edit["title"], "start": round(start, 3),
                      "duration": round(duration, 3)})
    return plans


def load(media: Path, order: list[str]) -> list[dict]:
    found = {p.stem: json.loads(p.read_text()) for p in sorted((media / ".edit").glob("*.json"))}
    names = [n for n in order if n in found] + sorted(n for n in found if n not in order)
    return [found[n] for n in names]


def clip_video(media: Path, edit: dict, plan: dict, theme: str, work: Path) -> Path:
    out_size = es.PROFILES["landscape"]["size"]
    bg = es.CARDS[theme][0]
    duration = plan["duration"]
    ass = work / f"{plan['name']}.reel.ass"
    caption = tl.caption_events([{"caption": plan["title"]}],
                                {0: (CLIP_FADE / 2, duration - CLIP_FADE / 2)}, out_size, theme)
    ass.write_text(tl.ass_document(out_size, caption))
    path = work / f"{plan['name']}.reel.mp4"
    graph = (f"[0:v]trim=start={plan['start']:.3f}:duration={duration:.3f},setpts=PTS-STARTPTS,"
             f"fps={tl.FPS},setsar=1,ass={ass}:fontsdir={es.FONTS},"
             f"fade=t=in:st=0:d={CLIP_FADE}:color={bg},"
             f"fade=t=out:st={duration - CLIP_FADE:.3f}:d={CLIP_FADE}:color={bg}[v]")
    es.encode(["-i", str(media / ".edit" / edit["clean"]), "-filter_complex", graph,
               "-map", "[v]", "-an"], path, crf=16)
    return path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--media", type=Path, required=True)
    parser.add_argument("--stories", default="")
    parser.add_argument("--out", type=Path, default=None)
    parser.add_argument("--clip", type=float, default=CLIP)
    parser.add_argument("--work", type=Path, required=True)
    a = parser.parse_args()

    edits = load(a.media, [s for s in a.stories.split(",") if s])
    if not edits:
        print(f"reel: no edited story in {a.media / '.edit'}; run edit_story.sh first",
              file=sys.stderr)
        return 1
    theme = edits[0].get("theme", "graphite_light")
    out_size = es.PROFILES["landscape"]["size"]
    a.work.mkdir(parents=True, exist_ok=True)
    pieces = [a.work / "reel.title.mp4"]
    es.card(theme, out_size, [("Title", TITLE), ("Sub", SUBTITLE)], pieces[0], REEL_CARD)
    plans = plan_clips(edits, a.clip)
    for edit, plan in zip(edits, plans):
        pieces.append(clip_video(a.media, edit, plan, theme, a.work))
        print(f"  {plan['name']}: {plan['duration']:.1f} s from {plan['start']:.1f} s",
              file=sys.stderr)
    end = a.work / "reel.end.mp4"
    es.card(theme, out_size, es.END_LINES, end, REEL_CARD)
    pieces.append(end)
    out = a.out or a.media / "signex-community.mp4"
    es.join(pieces, out)
    total = 2 * REEL_CARD + sum(p["duration"] for p in plans)
    print(f"== reel: {out} ({total:.0f} s, {len(plans)} stories)", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
