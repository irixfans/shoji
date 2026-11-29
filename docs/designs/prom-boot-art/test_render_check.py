"""render.py --check and --glint: a pixel outside the box fails, one inside does not.  uv run --with pillow python -m unittest docs/designs/prom-boot-art/test_render_check.py"""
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


class GlintTest(unittest.TestCase):
    def ppm(self, name, size=(1280, 1024), at=()):
        im = Image.new("RGB", size, (10, 20, 30))
        for xy in at:
            im.putpixel(xy, (255, 255, 255))
        path = self.dir / name
        im.save(path, format="PPM")
        return str(path)

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())

    def test_identical_shots_have_nothing_inside(self):
        self.assertEqual(render.glint_pair(self.ppm("a.ppm"), self.ppm("b.ppm")), (0, 0))
        self.assertEqual(render.glint(self.ppm("a.ppm"), self.ppm("b.ppm")), 0)

    def test_a_pixel_inside_the_box_is_counted_and_passes(self):
        x0, y0, x1, y1 = render.ART_BOX
        a, b = self.ppm("a.ppm"), self.ppm("b.ppm", at=[(x0, y0), (x1 - 1, y1 - 1)])
        self.assertEqual(render.glint_pair(a, b), (2, 0))
        self.assertEqual(render.glint(a, b), 0)

    def test_a_pixel_outside_the_box_fails(self):
        x1, y1 = render.ART_BOX[2:]
        a, b = self.ppm("a.ppm"), self.ppm("b.ppm", at=[(x1, y1 - 1), (render.OX + 2, render.OY + 2)])
        self.assertEqual(render.glint_pair(a, b), (1, 1))
        self.assertEqual(render.glint(a, b), 1)

    def test_different_sizes_exit_2(self):
        self.assertEqual(render.glint(self.ppm("a.ppm"), self.ppm("b.ppm", size=(640, 480))), 2)

    def test_any_fails_when_nothing_moves_and_passes_when_something_does(self):
        a, same = self.ppm("a.ppm"), self.ppm("same.ppm")
        moved = self.ppm("moved.ppm", at=[(render.ART_BOX[0] + 1, render.ART_BOX[1] + 1)])
        self.assertEqual(render.glint_any([a, same, same]), 1)
        self.assertEqual(render.glint_any([a, same, moved]), 0)
        self.assertEqual(render.glint_any([moved, a]), 0)

    def test_any_fails_on_a_pixel_outside_and_on_a_size_mismatch(self):
        a = self.ppm("a.ppm")
        out = self.ppm("out.ppm", at=[(5, 5), (render.ART_BOX[0] + 1, render.ART_BOX[1] + 1)])
        self.assertEqual(render.glint_any([a, out]), 1)
        self.assertEqual(render.glint_any([a, self.ppm("s.ppm", size=(8, 8))]), 2)


if __name__ == "__main__":
    unittest.main()
