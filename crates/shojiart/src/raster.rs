//! Shapes built from one-pixel-high spans, so they work on any `Canvas`. Coordinates are pixel
//! corners unless stated; a pixel is inside when its centre is.

use crate::Canvas;

/// Sub-pixel steps in the tube and line corners.
const FRAC: i64 = 16;

fn ceil_div(n: i64, d: i64) -> i64 {
    -((-n).div_euclid(d))
}

fn isqrt(n: u64) -> u64 {
    let (mut r, mut bit) = (0u64, 1u64 << 62);
    let mut n = n;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if n >= r + bit {
            n -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

/// Fill a convex polygon, vertices in either winding. Corners are in `1/(1 << frac)` pixel units.
fn spans<C: Canvas>(c: &mut C, pts: &[(i64, i64)], frac: u32) {
    let s = 1i64 << frac;
    let lo = pts.iter().map(|p| p.1).min().unwrap_or(0).div_euclid(s);
    let hi = ceil_div(pts.iter().map(|p| p.1).max().unwrap_or(0), s);
    for y in lo..hi {
        let yc2 = (2 * y + 1) * s;
        let (mut l, mut r) = (i64::MAX, i64::MIN);
        for i in 0..pts.len() {
            let (mut a, mut b) = (pts[i], pts[(i + 1) % pts.len()]);
            if a.1 > b.1 {
                core::mem::swap(&mut a, &mut b);
            }
            // half-open in y, so a vertex shared by two edges is counted once
            if a.1 == b.1 || yc2 < 2 * a.1 || yc2 >= 2 * b.1 {
                continue;
            }
            let den = b.1 - a.1;
            let n = 2 * den * a.0 + (b.0 - a.0) * (yc2 - 2 * a.1) - den * s;
            let v = ceil_div(n, 2 * den * s);
            l = l.min(v);
            r = r.max(v);
        }
        if r > l {
            c.fill(l as i32, y as i32, (r - l) as i32, 1);
        }
    }
}

/// Fill the convex polygon `pts` (at most 16 corners).
pub fn polygon<C: Canvas>(c: &mut C, pts: &[(i32, i32)]) {
    let mut q = [(0i64, 0i64); 16];
    let n = pts.len().min(q.len());
    for (d, p) in q.iter_mut().zip(pts) {
        *d = (p.0 as i64, p.1 as i64);
    }
    spans(c, &q[..n], 0);
}

/// A strip along `p0`-`p1` covering perpendicular offsets `o0..o1` (left positive), with square
/// caps `cap` long. Offsets and caps are in 1/16 pixel; the ends are pixel centres.
fn strip<C: Canvas>(c: &mut C, p0: (i32, i32), p1: (i32, i32), o0: i64, o1: i64, cap: i64) {
    let (dx, dy) = ((p1.0 - p0.0) as i64, (p1.1 - p0.1) as i64);
    let d = isqrt(((dx * dx + dy * dy) as u64) << 16) as i64; // 256 * length
    let at = |p: (i32, i32), along: i64, off: i64| {
        let (ux, uy) = (dx * 65536 / d, dy * 65536 / d); // unit direction, 8 bits
        (
            (2 * p.0 as i64 + 1) * FRAC / 2 + (ux * along - uy * off) / 256,
            (2 * p.1 as i64 + 1) * FRAC / 2 + (uy * along + ux * off) / 256,
        )
    };
    let q = [at(p0, -cap, o0), at(p1, cap, o0), at(p1, cap, o1), at(p0, -cap, o1)];
    spans(c, &q, 4);
}

fn dot<C: Canvas>(c: &mut C, p: (i32, i32), w: i32) {
    c.fill(p.0 - w / 2, p.1 - w / 2, w, w);
}

/// A line `w` pixels thick between the pixels `p0` and `p1`, ends squared off half a width beyond them.
pub fn line<C: Canvas>(c: &mut C, p0: (i32, i32), p1: (i32, i32), w: i32) {
    if p0 == p1 {
        return dot(c, p0, w);
    }
    let h = w as i64 * FRAC / 2;
    strip(c, p0, p1, -h, h, h);
}

/// A tube `w` pixels thick whose cross-section is banded by `shades`, first band on the left of the
/// direction of travel; the highlight and shadow of a rod.
pub fn tube<C: Canvas>(c: &mut C, p0: (i32, i32), p1: (i32, i32), w: i32, shades: &[u8]) {
    if shades.is_empty() {
        return;
    }
    if p0 == p1 {
        c.colour(shades[shades.len() / 2]);
        return dot(c, p0, w);
    }
    let (total, n) = (w as i64 * FRAC, shades.len() as i64);
    for (i, &s) in shades.iter().enumerate() {
        c.colour(s);
        let i = i as i64;
        strip(c, p0, p1, total / 2 - (i + 1) * total / n, total / 2 - i * total / n, total / 2);
    }
}

/// Fill the ellipse centred on pixel `(cx, cy)` with radii `rx` and `ry`: the pixels from `cx - rx`
/// to `cx + rx` on the centre row and `cy - ry` to `cy + ry` on the centre column.
pub fn ellipse<C: Canvas>(c: &mut C, cx: i32, cy: i32, rx: i32, ry: i32) {
    let (rx2, ry2) = ((rx as i64).pow(2), (ry as i64).pow(2));
    for dy in -ry..=ry {
        let dx = if ry == 0 { rx } else { isqrt((rx2 * (ry2 - (dy as i64).pow(2)) / ry2) as u64) as i32 };
        c.fill(cx - dx, cy + dy, 2 * dx + 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::MemCanvas;

    fn lit(cv: &MemCanvas) -> usize {
        let (w, h) = cv.size();
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| cv.pixel(x, y) != 0).count()
    }

    fn canvas() -> MemCanvas {
        let mut cv = MemCanvas::new(64, 64);
        cv.colour(1);
        cv
    }

    #[test]
    fn a_polygon_covers_its_area() {
        let mut cv = canvas();
        polygon(&mut cv, &[(4, 4), (14, 4), (14, 12), (4, 12)]);
        assert_eq!(lit(&cv), 80);
        let (mut cv, mut cw) = (canvas(), canvas());
        polygon(&mut cv, &[(10, 10), (50, 10), (10, 40)]);
        polygon(&mut cw, &[(10, 10), (10, 40), (50, 10)]); // the other winding
        assert_eq!(lit(&cv), lit(&cw));
        assert!((lit(&cv) as i32 - 600).abs() <= 40, "{}", lit(&cv));
    }

    #[test]
    fn a_line_is_as_thick_as_asked() {
        let mut cv = canvas();
        line(&mut cv, (10, 20), (40, 20), 5);
        for x in [10, 25, 40] {
            let col = (0..64).filter(|&y| cv.pixel(x, y) != 0).count();
            assert_eq!(col, 5);
        }
        assert_eq!((0..64).filter(|&x| cv.pixel(x, 20) != 0).count(), 35); // 31 long plus the caps
        let mut cv = canvas();
        line(&mut cv, (10, 10), (40, 40), 6); // diagonal: 6 across is about 8.5 up
        let col = (0..64).filter(|&y| cv.pixel(25, y) != 0).count();
        assert!((8..=9).contains(&col), "{col}");
    }

    #[test]
    fn a_tube_has_its_bands_in_order() {
        let mut cv = canvas();
        tube(&mut cv, (10, 30), (50, 30), 9, &[3, 2, 1]);
        let col: std::vec::Vec<u8> = (0..64).rev().map(|y| cv.pixel(30, y)).filter(|&p| p != 0).collect();
        assert_eq!(col, [3, 3, 3, 2, 2, 2, 1, 1, 1]); // left of rightward travel is up
    }

    #[test]
    fn an_ellipse_stays_in_its_bounds() {
        let mut cv = canvas();
        ellipse(&mut cv, 32, 30, 20, 10);
        let pts: std::vec::Vec<(i32, i32)> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).filter(|&(x, y)| cv.pixel(x, y) != 0).collect();
        assert_eq!(pts.iter().map(|p| p.0).min(), Some(12));
        assert_eq!(pts.iter().map(|p| p.0).max(), Some(52));
        assert_eq!(pts.iter().map(|p| p.1).min(), Some(20));
        assert_eq!(pts.iter().map(|p| p.1).max(), Some(40));
        assert!((pts.len() as i32 - 628).abs() <= 40, "{}", pts.len()); // pi * 20 * 10
    }
}
