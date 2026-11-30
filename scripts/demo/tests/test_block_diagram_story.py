"""The Block Diagram story draws inside the view an empty diagram holds
(#2437). No display: reads the story and the app's constants as text."""

import importlib.util
import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
REPO = HERE.parents[1]
sys.path.insert(0, str(HERE))


def story():
    spec = importlib.util.spec_from_file_location("block_diagram", HERE / "stories/block-diagram.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def rust_numbers(path: str, name: str) -> list[float]:
    text = (REPO / path).read_text()
    match = re.search(rf"const {name}: [^=]+= \[?([^;\]]+)\]?;", text)
    return [float(v) for v in match.group(1).split(",")]


class BlockDiagramStory(unittest.TestCase):
    def test_the_empty_view_and_the_group_margin_are_the_apps(self):
        s = story()
        self.assertEqual(list(s.EMPTY_VIEW),
                         rust_numbers("crates/signex-app/src/app/core/block_diagram_editor.rs",
                                      "EMPTY_HOME_MM"))
        self.assertEqual([s.GROUP_MARGIN],
                         rust_numbers("crates/signex-types/src/block_diagram/geometry.rs",
                                      "GROUP_MARGIN_MM"))

    def test_every_block_and_the_power_group_lie_in_the_held_view(self):
        s = story()
        x0, y0, w, h = s.EMPTY_VIEW
        boxes = {name: (at[0], at[1], at[0] + s.SIZE[0], at[1] + s.SIZE[1])
                 for name, _f, at, _r in s.BLOCKS}
        power = [boxes["USB-C Input"], boxes["LDO 3.3 V"]]
        m = s.GROUP_MARGIN
        frame = (min(b[0] for b in power) - m, min(b[1] for b in power) - m,
                 max(b[2] for b in power) + m, max(b[3] for b in power) + m)
        for box in [*boxes.values(), frame]:
            self.assertGreaterEqual(box[0], x0)
            self.assertGreaterEqual(box[1], y0)
            self.assertLessEqual(box[2], x0 + w)
            self.assertLessEqual(box[3], y0 + h)


if __name__ == "__main__":
    unittest.main()
