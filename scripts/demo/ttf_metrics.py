"""Text widths from a TrueType font's own advance widths (#2437), so the edit
pass can wrap a caption and draw one box around it. Pure Python: reads the
`head`, `hhea`, `OS/2`, `cmap` (format 4) and `hmtx` tables. Kerning is
left out; the box's padding absorbs it.

Sizes are ASS font sizes: libass scales a face so that its ascent plus
descent (OS/2 win metrics) equals the size, so one line is `size` tall and
an em is `size * unitsPerEm / (winAscent + winDescent)`.
"""

from __future__ import annotations

import struct
from functools import lru_cache
from pathlib import Path


class Font:
    def __init__(self, path: Path):
        data = path.read_bytes()
        count = struct.unpack(">H", data[4:6])[0]
        tables = {}
        for i in range(count):
            tag, _, offset, length = struct.unpack(">4sIII", data[12 + 16 * i : 28 + 16 * i])
            tables[tag.decode("latin-1")] = (offset, length)
        head = tables["head"][0]
        self.units_per_em = struct.unpack(">H", data[head + 18 : head + 20])[0]
        os2 = tables["OS/2"][0]
        ascent, descent = struct.unpack(">HH", data[os2 + 74 : os2 + 78])
        self.cell = ascent + descent
        hhea = tables["hhea"][0]
        metrics = struct.unpack(">H", data[hhea + 34 : hhea + 36])[0]
        hmtx = tables["hmtx"][0]
        self.advances = [
            struct.unpack(">H", data[hmtx + 4 * i : hmtx + 4 * i + 2])[0] for i in range(metrics)
        ]
        self.glyphs = self._cmap(data, tables["cmap"][0])

    @staticmethod
    def _cmap(data: bytes, base: int) -> dict[int, int]:
        count = struct.unpack(">H", data[base + 2 : base + 4])[0]
        for i in range(count):
            platform, encoding, offset = struct.unpack(">HHI", data[base + 4 + 8 * i : base + 12 + 8 * i])
            sub = base + offset
            if (platform, encoding) in ((3, 1), (0, 3)) and struct.unpack(">H", data[sub : sub + 2])[0] == 4:
                return Font._format4(data, sub)
        return {}

    @staticmethod
    def _format4(data: bytes, sub: int) -> dict[int, int]:
        segs = struct.unpack(">H", data[sub + 6 : sub + 8])[0] // 2
        ends = sub + 14
        starts = ends + 2 * segs + 2
        deltas = starts + 2 * segs
        ranges = deltas + 2 * segs
        mapping = {}
        for s in range(segs):
            end = struct.unpack(">H", data[ends + 2 * s : ends + 2 * s + 2])[0]
            start = struct.unpack(">H", data[starts + 2 * s : starts + 2 * s + 2])[0]
            delta = struct.unpack(">h", data[deltas + 2 * s : deltas + 2 * s + 2])[0]
            rng = struct.unpack(">H", data[ranges + 2 * s : ranges + 2 * s + 2])[0]
            for code in range(start, min(end, 0xFFFE) + 1):
                if rng == 0:
                    glyph = (code + delta) & 0xFFFF
                else:
                    at = ranges + 2 * s + rng + 2 * (code - start)
                    glyph = struct.unpack(">H", data[at : at + 2])[0]
                    if glyph:
                        glyph = (glyph + delta) & 0xFFFF
                mapping[code] = glyph
        return mapping

    def width(self, text: str, size: float) -> float:
        """The advance width of `text` at ASS font size `size`, in pixels."""
        units = 0
        for ch in text:
            glyph = self.glyphs.get(ord(ch), 0)
            units += self.advances[min(glyph, len(self.advances) - 1)]
        return units * size / self.cell


@lru_cache(maxsize=4)
def load(path: str) -> Font | None:
    try:
        return Font(Path(path))
    except (OSError, KeyError, struct.error):
        return None


def width(font: Font | None, text: str, size: float) -> float:
    """`text`'s width, or a rough 0.5 size per character without a font."""
    return font.width(text, size) if font else 0.5 * size * len(text)


def wrap(font: Font | None, text: str, size: float, max_width: float) -> list[str]:
    """`text` in as few lines as fit `max_width`, made as even as that line
    count allows, so a caption never ends on one stray word."""
    lines = _greedy(font, text, size, max_width)
    if len(lines) < 2:
        return lines
    low, high = 0.0, max_width
    for _ in range(24):
        mid = (low + high) / 2
        if len(_greedy(font, text, size, mid)) == len(lines):
            high = mid
        else:
            low = mid
    return _greedy(font, text, size, high)


def _greedy(font: Font | None, text: str, size: float, max_width: float) -> list[str]:
    """Greedy word wrap of `text` into lines no wider than `max_width` (a
    single word wider than that keeps its own line)."""
    lines: list[str] = []
    line = ""
    for word in text.split():
        trial = f"{line} {word}" if line else word
        if line and width(font, trial, size) > max_width:
            lines.append(line)
            line = word
        else:
            line = trial
    if line:
        lines.append(line)
    return lines
