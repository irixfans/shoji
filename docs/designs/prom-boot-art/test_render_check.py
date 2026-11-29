"""render.py --check: a pixel outside the box fails it, one inside does not.  uv run --with pillow python -m unittest docs/designs/prom-boot-art/test_render_check.py"""
import tempfile
import unittest
from pathlib import Path

from PIL import Image

import render


class CheckTest(unittest.TestCase):
    def shots(self, at):
        d = Path(tempfile.mkdtemp())
        ref = Image.new("RGB", (1280, 1024), (10, 20, 30))
        ref.save(d / "ref.png")
        ref.putpixel(at, (255, 0, 0))
        ref.save(d / "shot.png")
        return str(d / "shot.png"), str(d / "ref.png")

    def test_a_pixel_outside_the_badge_box_fails(self):
        self.assertEqual(render.check(*self.shots((5, 5))), 1)
        x1, y1 = render.ART_BOX[2:]
        self.assertEqual(render.check(*self.shots((x1, y1 - 1))), 1)

    def test_a_pixel_inside_the_badge_box_passes(self):
        x0, y0, x1, y1 = render.ART_BOX
        for at in ((x0, y0), (x1 - 1, y1 - 1), (render.OX + 2, render.OY + 2)):
            self.assertEqual(render.check(*self.shots(at)), 0)

    def test_no_box_is_exact(self):
        self.assertEqual(render.check(*self.shots((render.OX + 2, render.OY + 2)), "none"), 1)


if __name__ == "__main__":
    unittest.main()
