#!/usr/bin/env python3
"""The edit pass over one raw story capture (#2437).

  edit_story.py --raw raw.mkv --steps steps.json --title T --name N --out DIR
                [--theme graphite_light|graphite_dark] [--work DIR]
                [--profiles landscape[,phone]] [--gif]

Writes, next to render.py's cut and leaving the raw capture as it is:
  N-landscape.mp4   1280x720 H.264, zoomed on each step's focus rect
  N-phone.mp4       with --profiles landscape,phone: 1080x1350 (4:5),
                    cropped and panned the same way
  N-preview.gif     with --gif: a short, sped-up preview of the landscape cut
  .edit/N.json and .edit/N-landscape.clean.mp4, the captionless cut and its
                    highlight step, for reel.py
Each has a title card (the Signex mark and the story title) and an end card,
faded in and out, and the captions at the bottom. Timeline and camera:
edit_timeline.py; focus rects: focus.py. See docs/DEMO_VIDEOS.md, "Edit pass".
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import edit_timeline as tl  # noqa: E402
import focus  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
FONTS = REPO / "crates/signex-app/assets/fonts"
MARK = REPO / "crates/signex-app/assets/brand/generated/signex-512.png"

END_LINES = [("Title", "Signex"), ("Sub", "github.com/alplabai/signex")]
PROFILES = {
    "landscape": {"size": (1280, 720)},
    "phone": {"size": (1080, 1350)},
}
# The most a raw pixel is enlarged: a tighter zoom than this blurs the text.
MAX_MAGNIFY = 2.4
# Rendered at this multiple before zoompan, so a slow pan moves by a
# fraction of a raw pixel instead of stepping a whole one.
SUPERSAMPLE = 2
# Card colours by theme: (background, title ASS colour, subtitle ASS colour).
CARDS = {
    "graphite_light": ("0xF4F5F7", "&H00241F1B", "&H00706A64"),
    "graphite_dark": ("0x1B1E22", "&H00EDEAE8", "&H00A09A94"),
}


def run(args: list[str], **kw) -> subprocess.CompletedProcess:
    return subprocess.run(args, check=True, **kw)


def probe(path: Path) -> tuple[int, int, float]:
    out = run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
               "stream=width,height:format=duration", "-of", "json", str(path)],
              capture_output=True, text=True).stdout
    info = json.loads(out)
    return info["streams"][0]["width"], info["streams"][0]["height"], float(info["format"]["duration"])


def frame(path: Path, t: float, size: tuple[int, int]):
    import numpy as np

    width, height = size
    raw = run(["ffmpeg", "-v", "error", "-ss", f"{max(t, 0):.3f}", "-i", str(path), "-frames:v", "1",
               "-f", "rawvideo", "-pix_fmt", "gray", "-"], capture_output=True).stdout
    if len(raw) < width * height:
        return np.zeros((height, width), np.uint8)
    return np.frombuffer(raw[: width * height], np.uint8).reshape(height, width)


def largest_cluster(cells: dict[tuple[int, int], int], gap: int = 1) -> set[tuple[int, int]]:
    """The group of changed blocks (cells within `gap` blocks of each other)
    with the most changed pixels: the step's own change, not a tab's dirty
    mark elsewhere in the window."""
    seen: set[tuple[int, int]] = set()
    best: set[tuple[int, int]] = set()
    best_total = -1
    for cell in cells:
        if cell in seen:
            continue
        group = {cell}
        todo = [cell]
        seen.add(cell)
        while todo:
            r, c = todo.pop()
            for dr in range(-gap - 1, gap + 2):
                for dc in range(-gap - 1, gap + 2):
                    other = (r + dr, c + dc)
                    if other in cells and other not in seen:
                        seen.add(other)
                        group.add(other)
                        todo.append(other)
        total = sum(cells[g] for g in group)
        if total > best_total:
            best, best_total = group, total
    return best


def changed_box(before, after, block: int = 16, threshold: int = 24, min_pixels: int = 6):
    """The pixel box of the largest changed area between two grey frames."""
    import numpy as np

    changed = np.abs(before.astype(np.int16) - after.astype(np.int16)) > threshold
    h, w = changed.shape
    hb, wb = h // block, w // block
    counts = changed[: hb * block, : wb * block].reshape(hb, block, wb, block).sum(axis=(1, 3))
    cells = {(int(r), int(c)): int(counts[r, c]) for r, c in zip(*np.nonzero(counts >= min_pixels))}
    group = largest_cluster(cells)
    if not group:
        return None
    rows = [r for r, _ in group]
    cols = [c for _, c in group]
    return [min(cols) * block, min(rows) * block, (max(cols) + 1) * block, (max(rows) + 1) * block]


def measure(raw: Path, steps: list[dict], start: float, size) -> dict[int, list[float]]:
    boxes = {}
    for i, step in enumerate(steps):
        if not step.get("visual"):
            continue
        t0, t1 = step["t0"] - start, step["t1"] - start
        nxt = steps[i + 1]["t0"] - start if i + 1 < len(steps) else t1 + step.get("hold", 2.0)
        before = frame(raw, t0 - 0.3, size)
        after = frame(raw, min(t1 + tl.SETTLE, nxt - tl.LEAD - 0.1), size)
        box = changed_box(before, after)
        if box:
            boxes[i] = box
    return boxes


def crops_for(rects, raw_size, out_size) -> list[tuple]:
    aspect = out_size[0] / out_size[1]
    min_height = out_size[1] / MAX_MAGNIFY
    crops = []
    anchor = None
    for rect in rects:
        crop = focus.frame_rect(rect, raw_size, aspect, min_height, anchor)
        if rect is not None:
            anchor = crop[0]
        crops.append(tuple(round(v, 1) for v in crop))
    return crops


def encode(args: list[str], out: Path, crf: int, preset: str = "medium") -> None:
    run(["ffmpeg", "-v", "error", "-y", *args, "-c:v", "libx264", "-preset", preset, "-crf",
         str(crf), "-pix_fmt", "yuv420p", "-r", str(tl.FPS), "-movflags", "+faststart", str(out)])


def main_cut(a, parts, crops, spans, steps, raw_size, profile, work) -> tuple[Path, Path, float]:
    """The cut, zoomed and faded, first without captions (`clean`, which
    the reel takes its clips from) and then with them (`main`)."""
    out_size = PROFILES[profile]["size"]
    bg = CARDS[a.theme][0]
    padded, offset = tl.letterbox(raw_size, out_size[0] / out_size[1])
    keys = tl.camera_keys(spans, crops)
    total = tl.length(parts)
    graph = (
        tl.cut_filter(parts)
        + f";[cut]pad={padded[0]}:{padded[1]}:{offset[0]}:{offset[1]}:color={bg},"
        f"scale=iw*{SUPERSAMPLE}:ih*{SUPERSAMPLE}:flags=bicubic,"
        + tl.zoompan_filter(keys, padded, offset, out_size)
        + f",setsar=1,fade=t=in:st=0:d={tl.FADE}:color={bg},"
        f"fade=t=out:st={max(total - tl.FADE, 0):.3f}:d={tl.FADE}:color={bg}[v]"
    )
    (work / f"{a.name}-{profile}.graph.txt").write_text(graph)
    clean = work / f"{a.name}-{profile}.clean.mp4"
    encode(["-i", str(a.raw), "-filter_complex", graph, "-map", "[v]", "-an"], clean, crf=16)
    ass = work / f"{a.name}-{profile}.ass"
    ass.write_text(tl.ass_document(out_size, tl.caption_events(steps, spans, out_size, a.theme)))
    main = work / f"{a.name}-{profile}.main.mp4"
    encode(["-i", str(clean), "-vf", f"ass={ass}:fontsdir={FONTS}", "-an"], main, crf=16)
    return clean, main, total


def card(theme: str, out_size: tuple[int, int], lines: list[tuple[str, str]], path: Path,
         length: float = tl.CARD) -> None:
    """A card of `length` s: the Signex mark over `lines` ((style, text)),
    in the theme's colours, faded in and out of its background."""
    bg, title_colour, sub_colour = CARDS[theme]
    ass = path.with_suffix(".ass")
    ass.write_text(tl.ass_document(out_size, tl.card_events(out_size, lines, 0.58, length),
                                   title_colour=title_colour, sub_colour=sub_colour))
    mark = round(min(out_size) * 0.26)
    # The mark's PNG is transparent around the S. Keep it RGBA through the
    # scale and blend the card in RGB, converting to YUV once afterwards: a
    # blend in YUV left a lighter square around the mark.
    graph = (
        f"[1:v]format=rgba,scale={mark}:-1:flags=lanczos,format=rgba[m];"
        f"[0:v]format=rgb24[bg];"
        f"[bg][m]overlay=(W-w)/2:H*0.54-h:shortest=1:format=rgb:alpha=straight,"
        f"format=yuv420p,setsar=1,ass={ass}:fontsdir={FONTS},"
        f"fade=t=in:st=0:d={tl.FADE}:color={bg},"
        f"fade=t=out:st={length - tl.FADE:.3f}:d={tl.FADE}:color={bg}[v]"
    )
    encode(["-f", "lavfi", "-i",
            f"color=c={bg}:s={out_size[0]}x{out_size[1]}:r={tl.FPS}:d={length}",
            "-loop", "1", "-i", str(MARK), "-filter_complex", graph, "-map", "[v]", "-an",
            "-t", f"{length}"], path, crf=16)


def highlight_step(steps: list[dict], rects: list) -> int:
    """The step the reel shows: the one the story marks, else the last step
    with a focus rect, else the last step."""
    for i, step in enumerate(steps):
        if step.get("highlight"):
            return i
    for i in range(len(steps) - 1, -1, -1):
        if rects[i] is not None:
            return i
    return len(steps) - 1


def join(pieces: list[Path], out: Path) -> None:
    inputs = [arg for p in pieces for arg in ("-i", str(p))]
    joined = "".join(f"[{i}:v]" for i in range(len(pieces)))
    encode([*inputs, "-filter_complex", f"{joined}concat=n={len(pieces)}:v=1:a=0[v]",
            "-map", "[v]", "-an"], out, crf=20, preset="slow")


def preview_gif(main: Path, total: float, out: Path, width: int = 640, fps: int = 12,
                seconds: float = 12.0) -> None:
    speed = max(1.0, total / seconds)
    graph = (f"setpts=PTS/{speed:.3f},fps={fps},scale={width}:-1:flags=lanczos,split[a][b];"
             "[a]palettegen=max_colors=128:stats_mode=diff[p];"
             "[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle")
    run(["ffmpeg", "-v", "error", "-y", "-i", str(main), "-filter_complex", graph, str(out)])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--raw", type=Path, required=True)
    parser.add_argument("--steps", type=Path, required=True)
    parser.add_argument("--title", required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--theme", choices=sorted(CARDS), default="graphite_light")
    parser.add_argument("--work", type=Path, default=None)
    parser.add_argument("--profiles", default="landscape")
    parser.add_argument("--gif", action="store_true", help="also write N-preview.gif")
    a = parser.parse_args()

    meta = json.loads(a.steps.read_text())
    steps, start = meta["steps"], meta["capture_start"]
    width, height, duration = probe(a.raw)
    raw_size = (width, height)
    work = a.work or a.raw.parent
    work.mkdir(parents=True, exist_ok=True)
    a.out.mkdir(parents=True, exist_ok=True)

    parts = tl.timeline(steps, start, duration)
    if not parts:
        print("edit: the capture holds no step", file=sys.stderr)
        return 1
    spans = tl.step_spans(parts)
    changed = measure(a.raw, steps, start, raw_size)
    rects, views = focus.focus_rects(steps, changed, raw_size)
    (work / f"{a.name}.focus.json").write_text(json.dumps(
        {"changed": changed, "rects": rects, "views": views}, indent=1))

    sidecar = a.out / ".edit"
    sidecar.mkdir(exist_ok=True)
    for profile in a.profiles.split(","):
        out_size = PROFILES[profile]["size"]
        crops = crops_for(rects, raw_size, out_size)
        clean, main_clip, total = main_cut(a, parts, crops, spans, steps, raw_size, profile, work)
        title = work / f"{a.name}-{profile}.title.mp4"
        end = work / f"{a.name}-{profile}.end.mp4"
        card(a.theme, out_size, [("Title", a.title), ("Sub", "Signex")], title)
        card(a.theme, out_size, END_LINES, end)
        join([title, main_clip, end], a.out / f"{a.name}-{profile}.mp4")
        if profile == "landscape":
            if a.gif:
                preview_gif(main_clip, total, a.out / f"{a.name}-preview.gif")
            # What reel.py needs: the captionless cut and where the story's
            # highlight step sits in it.
            hl = highlight_step(steps, rects)
            clean_copy = sidecar / f"{a.name}-landscape.clean.mp4"
            clean_copy.write_bytes(clean.read_bytes())
            (sidecar / f"{a.name}.json").write_text(json.dumps({
                "name": a.name, "title": a.title, "theme": a.theme, "length": total,
                "clean": clean_copy.name, "highlight": hl,
                "highlight_span": spans.get(hl),
                "captions": {i: steps[i]["caption"] for i in spans},
            }, indent=1))
        print(f"== {a.name}: {a.out / f'{a.name}-{profile}.mp4'} ({total:.1f} s cut)",
              file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
