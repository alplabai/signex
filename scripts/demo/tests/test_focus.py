"""Focus rects of the edit pass (#2437). No display needed."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import focus  # noqa: E402

WIRE_ANSWER = {
    "results": [
        {"dry_run": False, "ends": [{"ref": "J1.1", "at": [104.14, 101.6]}, {"ref": "R1.1", "at": [123.19, 100.33]}],
         "segments": [[104.14, 101.6, 123.19, 101.6], [123.19, 101.6, 123.19, 100.33]],
         "net": {"name": "N$1", "pins": [{"at": [0.0, 0.0]}]}},
    ]
}


class WorldPoints(unittest.TestCase):
    def test_operands_give_their_coordinates_not_pin_references(self):
        edits = {"edits": [
            {"id": "place_component", "args": {"part": "R", "at": [127.0, 100.33], "rotation": 90}},
            {"id": "place_wire", "args": {"start": "J1.1", "end": "R1.1"}},
            {"id": "place_net_label", "args": {"at": "116.84,100.33", "text": "VIN"}},
        ]}
        self.assertEqual(focus.world_points(edits), [(127.0, 100.33), (116.84, 100.33)])

    def test_a_wire_answer_gives_its_ends_and_segments_but_not_its_net(self):
        points = focus.world_points(WIRE_ANSWER)
        self.assertIn((104.14, 101.6), points)
        self.assertIn((123.19, 100.33), points)
        self.assertNotIn((0.0, 0.0), points)
        self.assertEqual(focus.bbox(points), [104.14, 100.33, 123.19, 101.6])

    def test_nothing_named_is_no_box(self):
        self.assertIsNone(focus.bbox(focus.world_points({"edits": []})))


class ViewFit(unittest.TestCase):
    def camera(self, box, scale=8.0, dx=-600.0, dy=-500.0):
        return [scale * box[0] + dx, scale * box[1] + dy, scale * box[2] + dx, scale * box[3] + dy]

    def test_the_camera_is_recovered_from_step_pairs(self):
        worlds = [[100, 100, 104, 103], [125, 98, 129, 102], [148, 98, 152, 102]]
        view = focus.fit_view([(w, self.camera(w)) for w in worlds])
        self.assertAlmostEqual(view["scale"], 8.0, places=6)
        self.assertAlmostEqual(view["dx"], -600.0, places=4)
        self.assertAlmostEqual(view["dy"], -500.0, places=4)

    def test_noisy_pixel_boxes_still_fit(self):
        worlds = [[100, 100, 104, 103], [125, 98, 129, 102], [148, 98, 152, 102]]
        pairs = []
        for k, w in enumerate(worlds):
            p = self.camera(w)
            pairs.append((w, [p[0] - 6 * k, p[1] + 4, p[2] + 6, p[3] + 4 * k]))
        view = focus.fit_view(pairs)
        self.assertAlmostEqual(view["scale"], 8.0, delta=0.4)

    def test_one_pair_fits_from_its_size(self):
        w = [100, 100, 110, 105]
        view = focus.fit_view([(w, self.camera(w))])
        self.assertAlmostEqual(view["scale"], 8.0)

    def test_a_mirrored_mapping_is_not_trusted(self):
        worlds = [[100, 100, 101, 101], [150, 100, 151, 101]]
        pairs = [(worlds[0], [900, 400, 910, 410]), (worlds[1], [100, 400, 110, 410])]
        self.assertIsNone(focus.fit_view(pairs))

    def test_a_step_whose_changed_box_caught_one_of_two_parts_does_not_pull_the_view(self):
        # The wiring view of the schematic story: wires, then two GND ports
        # far apart whose changed box caught only the left one, then the
        # VIN label left of R1.
        worlds = [[104, 100, 123, 102], [130, 100, 147, 101], [111, 102, 112, 108],
                  [111.76, 107.95, 162.56, 107.95], [116.84, 100.33, 116.84, 100.33]]
        pairs = [(w, self.camera(w)) for w in worlds]
        left_port = self.camera([111.76, 107.95, 111.76, 107.95])
        pairs[3] = (worlds[3], focus.pad(left_port, 20))
        pairs[4] = (worlds[4], focus.pad(self.camera(worlds[4]), 10))
        view = focus.fit_view(pairs)
        self.assertAlmostEqual(view["scale"], 8.0, places=3)
        self.assertEqual(view["pairs"], 4)
        # the label's own position lands inside its focus rect
        steps = [{"world": w, "overview": False, "visual": True, "view": 1} for w in worlds]
        rects, _ = focus.focus_rects(steps, dict(enumerate(p for _, p in pairs)), (1280, 720))
        lx, ly = self.camera(worlds[4])[:2]
        self.assertTrue(rects[4][0] <= lx <= rects[4][2] and rects[4][1] <= ly <= rects[4][3])


class FocusRects(unittest.TestCase):
    def test_a_view_zoomed_out_to_the_whole_sheet_is_not_zoomed_into(self):
        def px(w):
            return [3 * w[0] + 100, 3 * w[1] + 50, 3 * w[2] + 100, 3 * w[3] + 50]

        worlds = [[100, 100, 104, 103], [125, 98, 129, 102], [148, 98, 152, 102]]
        steps = [{"world": w, "overview": False, "visual": True, "view": 0} for w in worlds]
        rects, views = focus.focus_rects(steps, {i: px(w) for i, w in enumerate(worlds)},
                                         (1280, 720))
        self.assertLess(views[0]["scale"], focus.MIN_PX_PER_MM)
        self.assertEqual(rects, [None, None, None])

    def test_a_small_changed_box_alone_is_no_zoom(self):
        steps = [{"world": None, "overview": False, "visual": True, "view": 0}]
        rects, _ = focus.focus_rects(steps, {0: [600, 300, 640, 340]}, (1280, 720))
        self.assertEqual(rects, [None])

    def test_steps_map_through_their_view_and_overviews_stay_whole(self):
        size = (1280, 720)

        def px(w):
            return [8 * w[0] - 600, 8 * w[1] - 500, 8 * w[2] - 600, 8 * w[3] - 500]

        worlds = [[100, 100, 104, 103], [125, 98, 129, 102], [148, 98, 152, 102]]
        steps = [{"world": None, "overview": True, "visual": False, "view": 0}]
        steps += [{"world": w, "overview": False, "visual": True, "view": 0} for w in worlds]
        steps += [{"world": None, "overview": True, "visual": True, "view": 1}]
        changed = {i + 1: px(w) for i, w in enumerate(worlds)}
        rects, views = focus.focus_rects(steps, changed, size)
        self.assertIsNone(rects[0])
        self.assertIsNone(rects[4])
        # step 2's mm box, padded, then mapped and padded in pixels
        expect = px(focus.pad(worlds[1], focus.PAD_MM))
        expect = focus.pad(expect, focus.PAD_PX)
        for got, want in zip(rects[2], expect):
            self.assertAlmostEqual(got, want, places=3)

    def test_a_view_that_cannot_fit_falls_back_to_the_changed_box(self):
        # one pair whose mm box is a point: no size fit, so the changed box
        steps = [{"world": [100, 100, 100.5, 100.5], "overview": False, "visual": True, "view": 0}]
        changed = [100, 100, 300, 200]
        rects, _ = focus.focus_rects(steps, {0: changed}, (1280, 720))
        self.assertEqual(rects[0], focus.clamp_box(focus.pad(changed, focus.PAD_PX), (1280, 720)))

    def test_frame_rect_keeps_the_aspect_the_zoom_limit_and_the_frame(self):
        size = (1280, 720)
        cx, cy, h = focus.frame_rect([600, 300, 640, 320], size, 16 / 9, 300)
        self.assertEqual(h, 300)  # zoom limit
        self.assertEqual((cx, cy), (620, 310))
        cx, cy, h = focus.frame_rect([0, 0, 40, 20], size, 16 / 9, 300)
        self.assertAlmostEqual(cx, h * 16 / 9 / 2)  # pushed inside
        self.assertAlmostEqual(cy, 150)
        cx, cy, h = focus.frame_rect(None, size, 4 / 5, 562, anchor_x=1200)
        self.assertEqual(h, 720)
        self.assertEqual(cx, 1280 - 720 * 4 / 5 / 2)


if __name__ == "__main__":
    unittest.main()
