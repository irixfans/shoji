//! Float helpers that `core` lacks, written to give the same bits on every host: only `+ - * /`, comparisons and casts.

pub type Mat = [f32; 16];

pub const IDENTITY: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn abs(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & 0x7fff_ffff)
}

/// No `fmax`: core's `f32::max` becomes a libm call on MIPS.
pub fn fmax(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

pub fn floor(x: f32) -> f32 {
    if abs(x) >= 8_388_608.0 {
        return x;
    }
    let t = x as i32 as f32;
    if t > x {
        t - 1.0
    } else {
        t
    }
}

/// Newton from the bit-trick guess; three steps are within a few ulp for normal inputs.
pub fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits(0x1fbd_1df5 + (x.to_bits() >> 1));
    for _ in 0..3 {
        y = 0.5 * (y + x / y);
    }
    y
}

const PI: f32 = 3.141_592_7;

/// sin and cos of an angle in degrees: reduced to [-45, 45] degrees, then a Taylor series.
pub fn sincos_deg(deg: f32) -> (f32, f32) {
    let q = floor(deg / 90.0 + 0.5);
    let r = (deg - q * 90.0) * (PI / 180.0);
    let r2 = r * r;
    let s = r * (1.0 - r2 / 6.0 * (1.0 - r2 / 20.0 * (1.0 - r2 / 42.0 * (1.0 - r2 / 72.0 * (1.0 - r2 / 110.0)))));
    let c = 1.0 - r2 / 2.0 * (1.0 - r2 / 12.0 * (1.0 - r2 / 30.0 * (1.0 - r2 / 56.0 * (1.0 - r2 / 90.0 * (1.0 - r2 / 132.0)))));
    match (q as i32).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// x to a small non-negative integer power by squaring.
pub fn powi(mut x: f32, mut n: u32) -> f32 {
    let mut r = 1.0;
    while n > 0 {
        if n & 1 == 1 {
            r *= x;
        }
        x *= x;
        n >>= 1;
    }
    r
}

/// `a * b`, both column-major.
pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[c * 4 + k];
            }
            r[c * 4 + row] = s;
        }
    }
    r
}

pub fn xform(m: &Mat, v: [f32; 4]) -> [f32; 4] {
    let mut r = [0.0; 4];
    for (row, o) in r.iter_mut().enumerate() {
        *o = m[row] * v[0] + m[4 + row] * v[1] + m[8 + row] * v[2] + m[12 + row] * v[3];
    }
    r
}

/// The inverse transpose of the upper 3x3 (what carries a normal to eye space); a singular matrix gives the identity.
pub fn normal_matrix(m: &Mat) -> [f32; 9] {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let c00 = a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1);
    let c01 = a(1, 2) * a(2, 0) - a(1, 0) * a(2, 2);
    let c02 = a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0);
    let det = a(0, 0) * c00 + a(0, 1) * c01 + a(0, 2) * c02;
    if abs(det) < 1e-30 {
        return [1., 0., 0., 0., 1., 0., 0., 0., 1.];
    }
    let id = 1.0 / det;
    // the cofactor matrix over the determinant is the inverse transpose; stored column-major
    let c10 = a(0, 2) * a(2, 1) - a(0, 1) * a(2, 2);
    let c11 = a(0, 0) * a(2, 2) - a(0, 2) * a(2, 0);
    let c12 = a(0, 1) * a(2, 0) - a(0, 0) * a(2, 1);
    let c20 = a(0, 1) * a(1, 2) - a(0, 2) * a(1, 1);
    let c21 = a(0, 2) * a(1, 0) - a(0, 0) * a(1, 2);
    let c22 = a(0, 0) * a(1, 1) - a(0, 1) * a(1, 0);
    [c00 * id, c10 * id, c20 * id, c01 * id, c11 * id, c21 * id, c02 * id, c12 * id, c22 * id]
}

pub fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    if l == 0.0 {
        v
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

pub fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn clamp01(x: f32) -> f32 {
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sincos_matches_the_exact_values_at_the_quadrants_and_30_degrees() {
        for (d, s, c) in [(0.0, 0.0, 1.0), (90.0, 1.0, 0.0), (180.0, 0.0, -1.0), (270.0, -1.0, 0.0), (30.0, 0.5, 0.866_025_4), (-60.0, -0.866_025_4, 0.5), (725.0, 0.087_155_74, 0.996_194_7)] {
            let (a, b) = sincos_deg(d);
            assert!(abs(a - s) < 2e-6 && abs(b - c) < 2e-6, "{d}: {a} {b}");
        }
    }

    #[test]
    fn sqrt_is_close_for_a_range_of_inputs() {
        for x in [0.25f32, 1.0, 2.0, 3.0, 100.0, 12345.678, 1e-6] {
            let r = sqrt(x);
            assert!(abs(r * r - x) <= x * 1e-6, "{x}: {r}");
        }
        assert_eq!(sqrt(0.0), 0.0);
        assert_eq!(sqrt(-4.0), 0.0);
    }

    #[test]
    fn floor_rounds_toward_minus_infinity() {
        assert_eq!((floor(1.5), floor(-1.5), floor(-2.0), floor(0.0)), (1.0, -2.0, -2.0, 0.0));
    }

    #[test]
    fn the_normal_matrix_of_a_rotation_is_the_rotation_and_of_a_scale_is_its_inverse() {
        let (s, c) = sincos_deg(30.0);
        let rot: Mat = [c, s, 0., 0., -s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
        let n = normal_matrix(&rot);
        assert!(abs(n[0] - c) < 1e-6 && abs(n[1] - s) < 1e-6 && abs(n[3] + s) < 1e-6);
        let mut sc = IDENTITY;
        sc[0] = 2.0;
        assert_eq!(normal_matrix(&sc)[0], 0.5);
    }
}
