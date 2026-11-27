"""The edit pass's timeline and camera (#2437), as data and ffmpeg
expressions. Pure: no ffmpeg runs here, so it is unit-tested without a
display (scripts/demo/tests). edit_story.py runs what this builds.

Timeline (Caner, 2026-11-27: short videos, ~20-30 s a story): the app's
start is dropped. Each step keeps a short lead and its action: a visual
action over SLOW is sped up 1.5 to 2 times, and when even that leaves more
than ACTION_CAP on screen its middle is cut; a query's wait (a check that
draws nothing) is dead time and only its last moment is kept. Then a hold
long enough to read the caption, and every caption at least CAPTION_MIN on
screen: when the capture has less still time after a step than that, the
hold is stretched (a still picture slowed down is a held frame). Idle time
past the hold is cut. Camera: each step's crop eases in from the previous
one as the step begins. See docs/DEMO_VIDEOS.md, "Edit pass".
"""

from __future__ import annotations

from pathlib import Path

import ttf_metrics

FPS = 30
LEAD = 0.25  # s kept before a step's command
SETTLE = 0.5  # s after a visual step's answer for the window to draw it
SLOW = 1.5  # s an action may last at normal speed
SPEED_MIN, SPEED_MAX = 1.5, 2.0  # how much a longer visual action is sped up
ACTION_CAP = 3.0  # s an action may last on screen after the speed-up
QUERY_KEEP = 0.3  # s kept of a query's wait, ending at its answer
READ_CPS = 17.0  # caption characters read per second
READ_MAX = 3.0  # s the longest caption needs
HOLD_MIN = 0.8  # s a step's result stays on screen after its action
CAPTION_MIN = 2.0  # s every caption stays on screen, action and hold together
MIN_STRETCH = 0.1  # slowest a hold is played, as a speed
PAN = 0.7  # s the camera takes to reach a step's crop
CARD = 2.2  # s of the title card and of the end card
FADE = 0.4  # s of every fade


def hold_for(step: dict, shown: float = 0.0) -> float:
    """The hold after a step's action, which was on screen `shown` seconds
    under the same caption: at least HOLD_MIN, and long enough that the
    caption is up CAPTION_MIN and long enough to read (up to READ_MAX). The
    story's own hold (paced for the uncut video) is not used."""
    reading = min(len(step.get("caption", "")) / READ_CPS, READ_MAX)
    return max(HOLD_MIN, max(CAPTION_MIN, reading) - shown)


def speed_for(length: float) -> float:
    if length <= SLOW:
        return 1.0
    return min(max(length / SLOW, SPEED_MIN), SPEED_MAX)


def action_parts(begin: float, end: float, i: int) -> list[dict]:
    """A visual action from `begin` to `end` (raw s): sped up, and its middle
    cut when it would still last more than ACTION_CAP."""
    speed = speed_for(end - begin)
    if (end - begin) / speed <= ACTION_CAP:
        return [{"from": begin, "to": end, "speed": speed, "step": i, "kind": "action"}]
    keep = ACTION_CAP / 2 * speed  # raw seconds kept at each end
    return [
        {"from": begin, "to": begin + keep, "speed": speed, "step": i, "kind": "action"},
        {"from": end - keep, "to": end, "speed": speed, "step": i, "kind": "action"},
    ]


def timeline(steps: list[dict], start: float, duration: float) -> list[dict]:
    """The raw parts to keep, in order: `{from, to, speed, step, kind, out,
    out_end}` with raw times in seconds since the capture started and `out`
    times in the edited video."""
    rel = [(s["t0"] - start, s["t1"] - start) for s in steps]
    parts: list[dict] = []
    floor = 0.0
    for i, step in enumerate(steps):
        a, b = rel[i]
        limit = min(rel[i + 1][0] - LEAD, duration) if i + 1 < len(steps) else duration
        if step.get("visual"):
            begin = max(a - LEAD, floor, 0.0)
            limit = max(limit, begin)
            action_end = max(min(b + SETTLE, limit), begin)
            action = action_parts(begin, action_end, i) if action_end > begin else []
        else:
            begin = max(b - QUERY_KEEP, a - LEAD, floor, 0.0)
            limit = max(limit, begin)
            action_end = max(min(b + 0.1, limit), begin)
            action = ([{"from": begin, "to": action_end, "speed": 1.0, "step": i,
                        "kind": "action"}] if action_end > begin else [])
        parts += action
        shown = sum((p["to"] - p["from"]) / p["speed"] for p in action)
        hold = hold_for(step, shown)
        available = limit - action_end
        if available > 1.0 / FPS:
            raw = min(hold, available)
            # Less still time than the hold needs: play it slower (a held
            # frame), never slower than MIN_STRETCH.
            speed = max(raw / hold, MIN_STRETCH) if raw < hold else 1.0
            parts.append({"from": action_end, "to": action_end + raw, "speed": speed,
                          "step": i, "kind": "hold"})
            floor = action_end + raw
        else:
            floor = action_end
    out = 0.0
    for part in parts:
        part["out"] = out
        out += (part["to"] - part["from"]) / part["speed"]
        part["out_end"] = out
    return parts


def step_spans(parts: list[dict]) -> dict[int, tuple[float, float]]:
    """Each step's (start, end) in the edited video."""
    spans: dict[int, tuple[float, float]] = {}
    for part in parts:
        i = part["step"]
        begin = spans[i][0] if i in spans else part["out"]
        spans[i] = (begin, part["out_end"])
    return spans


def length(parts: list[dict]) -> float:
    return parts[-1]["out_end"] if parts else 0.0


def cut_filter(parts: list[dict], source: str = "0:v", label: str = "cut") -> str:
    chains = [
        f"[{source}]trim=start={p['from']:.3f}:end={p['to']:.3f},"
        f"setpts=(PTS-STARTPTS)/{p['speed']:.4f}[p{i}]"
        for i, p in enumerate(parts)
    ]
    joined = "".join(f"[p{i}]" for i in range(len(parts)))
    return ";".join(chains) + f";{joined}concat=n={len(parts)}:v=1:a=0,fps={FPS}[{label}]"


def camera_keys(spans: dict[int, tuple[float, float]], crops: list[tuple]) -> list[tuple]:
    """(start, arrive, crop) moves: one per step whose crop differs from the
    one before, starting as the step starts."""
    keys = []
    current = None
    for i in sorted(spans):
        crop = crops[i]
        if crop == current:
            continue
        begin, end = spans[i]
        keys.append((begin, begin + min(PAN, max(end - begin, 1.0 / FPS)), crop))
        current = crop
    return keys


def eased(a: float, b: float, t0: float, t1: float, time: str) -> str:
    p = f"(({time}-{t0:.3f})/{t1 - t0:.3f})"
    return f"({a:.3f}+({b - a:.3f})*{p}*{p}*(3-2*{p}))"


def piecewise(keys: list[tuple], index: int, time: str) -> str:
    """An ffmpeg expression of `time` for component `index` of the crops:
    held between moves, smoothstep-eased during one."""
    if not keys:
        return "0"
    pieces: list[tuple[float, str]] = []  # (until, expression)
    value = keys[0][2][index]
    for begin, arrive, crop in keys:
        target = crop[index]
        pieces.append((begin, f"{value:.3f}"))
        pieces.append((arrive, eased(value, target, begin, arrive, time)))
        value = target
    expr = f"{value:.3f}"
    for until, piece in reversed(pieces):
        expr = f"if(lt({time},{until:.3f}),{piece},{expr})"
    return expr


def zoompan_filter(keys: list[tuple], frame: tuple[float, float], pad: tuple[float, float],
                   out: tuple[int, int]) -> str:
    """zoompan over a frame letterboxed to the output's aspect: `frame` is
    the padded frame's size and `pad` the raw frame's offset in it, crops
    are (cx, cy, h) in raw pixels. The crop keeps the padded frame's aspect,
    which is the output's, so h alone sets the zoom."""
    time = "(on/%d)" % FPS
    cx, cy, h = (piecewise(keys, i, time) for i in range(3))
    width, height = frame
    zoom = f"{height:.3f}/{h}"
    x = f"({cx}+{pad[0]:.3f})/{width:.3f}*iw-iw/zoom/2"
    y = f"({cy}+{pad[1]:.3f})/{height:.3f}*ih-ih/zoom/2"
    return f"zoompan=z='{zoom}':x='{x}':y='{y}':d=1:fps={FPS}:s={out[0]}x{out[1]}"


def letterbox(raw: tuple[int, int], aspect: float) -> tuple[tuple[int, int], tuple[int, int]]:
    """The padded frame of `aspect` that holds the raw frame, and the raw
    frame's offset in it (even numbers, as the encoders want)."""
    width, height = raw
    if width / height > aspect:
        padded = (width, int(2 * round(width / aspect / 2)))
    else:
        padded = (int(2 * round(height * aspect / 2)), height)
    return padded, ((padded[0] - width) // 2, (padded[1] - height) // 2)


# -- captions ---------------------------------------------------------------


def ass_time(t: float) -> str:
    cs = int(round(max(t, 0.0) * 100))
    return f"{cs // 360000}:{cs // 6000 % 60:02d}:{cs // 100 % 60:02d}.{cs % 100:02d}"


def ass_text(text: str) -> str:
    return text.replace("\\", "\\\\").replace("{", "(").replace("}", ")").replace("\n", " ")


CAPTION_FONT = Path(__file__).resolve().parents[2] / "crates/signex-app/assets/fonts/Inter-SemiBold.ttf"

# The caption's box by theme, ASS colours (&HBBGGRR) and alphas (00 opaque):
# (fill, fill alpha, edge, edge alpha, edge width). On the light canvas a
# dark box; on the dark canvas a dark box would vanish, so it is a lighter
# slate with a faint light edge. The text is white on both.
CAPTION_BOX = {
    "graphite_light": ("&H1E1A16&", "&H38&", "&H1E1A16&", "&HFF&", 0),
    "graphite_dark": ("&H4A423A&", "&H20&", "&HFFFFFF&", "&H90&", 1.5),
}


def caption_style(out: tuple[int, int]) -> dict:
    """Caption size and place: about 6% of the height in landscape, 4.6% of
    the height on the taller phone frame; always bottom centre."""
    width, height = out
    portrait = height > width
    size = round(height * (0.046 if portrait else 0.058))
    return {
        "size": size,
        "margin_v": round(height * (0.08 if portrait else 0.05)),
        "margin_h": round(width * 0.06),
        "pad_h": round(size * 0.55),
        "pad_v": round(size * 0.3),
    }


def caption_box(text: str, out: tuple[int, int], font=None) -> dict:
    """The caption wrapped to fit the frame, and ONE box around all of its
    lines: as wide as the longest line, as tall as the lines, centred, its
    bottom MarginV above the frame's. Widths are the font's own advances."""
    width, height = out
    style = caption_style(out)
    size = style["size"]
    room = width - 2 * style["margin_h"] - 2 * style["pad_h"]
    lines = ttf_metrics.wrap(font, text, size, room)
    text_w = max(ttf_metrics.width(font, line, size) for line in lines) if lines else 0
    box_w = round(text_w + 2 * style["pad_h"])
    box_h = round(len(lines) * size + 2 * style["pad_v"])
    bottom = height - style["margin_v"]
    return {
        "lines": lines,
        "x": round((width - box_w) / 2),
        "y": bottom - box_h,
        "w": box_w,
        "h": box_h,
        "text_x": width // 2,
        "text_y": bottom - style["pad_v"],
        "radius": round(size * 0.25),
    }


def rounded_rect(w: int, h: int, r: int) -> str:
    """An ASS drawing of a w x h rectangle with corners of radius r."""
    r = max(0, min(r, w // 2, h // 2))
    k = round(r * 0.4477)  # 1 - 0.5523, the Bezier circle constant
    return (f"m {r} 0 l {w - r} 0 b {w - k} 0 {w} {k} {w} {r} l {w} {h - r} "
            f"b {w} {h - k} {w - k} {h} {w - r} {h} l {r} {h} b {k} {h} 0 {h - k} 0 {h - r} "
            f"l 0 {r} b 0 {k} {k} 0 {r} 0")


def ass_document(out: tuple[int, int], events: list[str], *, title_colour: str = "&H00FFFFFF",
                 sub_colour: str = "&H00FFFFFF") -> str:
    width, height = out
    style = caption_style(out)
    title = round(min(width, height) * 0.075)
    sub = round(min(width, height) * 0.04)
    fmt = ("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, "
           "BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, "
           "BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding")
    return "\n".join([
        "[Script Info]", "ScriptType: v4.00+", f"PlayResX: {width}", f"PlayResY: {height}",
        # WrapStyle 2: lines break only at the \N caption_box put in.
        "WrapStyle: 2", "ScaledBorderAndShadow: yes", "", "[V4+ Styles]", fmt,
        # The box is a drawing of its own (caption_events), not a per-line
        # BorderStyle 3 box, which draws one box per line.
        f"Style: Caption,Inter SemiBold,{style['size']},&H00FFFFFF,&H00FFFFFF,&H00000000,"
        f"&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1",
        "Style: Box,Inter,10,&H00FFFFFF,&H00FFFFFF,&H00FFFFFF,&H00000000,"
        "0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1",
        f"Style: Title,Inter SemiBold,{title},{title_colour},{title_colour},&H00000000,"
        f"&H00000000,0,0,0,0,100,100,0,0,1,0,0,8,40,40,0,1",
        f"Style: Sub,Inter Medium,{sub},{sub_colour},{sub_colour},&H00000000,"
        f"&H00000000,0,0,0,0,100,100,0,0,1,0,0,8,40,40,0,1",
        "", "[Events]",
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
        *events, "",
    ])


def caption_events(steps: list[dict], spans: dict[int, tuple[float, float]],
                   out: tuple[int, int], theme: str = "graphite_light") -> list[str]:
    """Per step: its box (layer 1) and its wrapped text (layer 2), both
    fading in and out together."""
    font = ttf_metrics.load(str(CAPTION_FONT))
    fill, fill_a, edge, edge_a, edge_w = CAPTION_BOX[theme]
    events = []
    for i in sorted(spans):
        begin, end = spans[i]
        box = caption_box(steps[i]["caption"].replace("\n", " "), out, font)
        if not box["lines"]:
            continue
        when = f"{ass_time(begin)},{ass_time(end)}"
        events.append(
            f"Dialogue: 1,{when},Box,,0,0,0,,{{\\an7\\pos({box['x']},{box['y']})\\fad(120,120)"
            f"\\1c{fill}\\1a{fill_a}\\3c{edge}\\3a{edge_a}\\bord{edge_w}\\shad0\\p1}}"
            f"{rounded_rect(box['w'], box['h'], box['radius'])}{{\\p0}}")
        text = "\\N".join(ass_text(line) for line in box["lines"])
        events.append(f"Dialogue: 2,{when},Caption,,0,0,0,,"
                      f"{{\\an2\\pos({box['text_x']},{box['text_y']})\\fad(120,120)}}{text}")
    return events


def card_events(out: tuple[int, int], lines: list[tuple[str, str]], top: float,
                length: float = CARD) -> list[str]:
    """Centred lines from `top` (a fraction of the height) down: (style, text)."""
    width, height = out
    y = round(height * top)
    events = []
    for style, text in lines:
        events.append(f"Dialogue: 1,{ass_time(0)},{ass_time(length)},{style},,0,0,0,,"
                      f"{{\\an8\\pos({width // 2},{y})}}{ass_text(text)}")
        y += round(min(width, height) * (0.11 if style == "Title" else 0.07))
    return events
