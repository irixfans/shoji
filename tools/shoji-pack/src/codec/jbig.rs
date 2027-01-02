//! Unified 10-pixel 2D-context 1-bit bitmap encoder matching `prom_unpack::jbig_decode_ref`.
use super::{JbigArgs, RC_OK, RangeEnc};

pub fn encode_jbig(bitmap: &[u8], width: usize, height: usize, row_bytes: usize, rate: u32) -> Vec<u8> {
    assert!(width > 0 && height > 0 && row_bytes * 8 >= width && bitmap.len() >= height * row_bytes);
    let mut probs = [1024u16; 1024];
    let mut rc = RangeEnc::new();
    let px = |y: isize, x: isize| -> usize {
        if y < 0 || x < 0 || x >= width as isize {
            return 0;
        }
        let b = bitmap[y as usize * row_bytes + (x as usize >> 3)];
        ((b >> (7 - (x as usize & 7))) & 1) as usize
    };
    for y in 0..height {
        for x in 0..width {
            let yi = y as isize;
            let xi = x as isize;
            let ctx = (px(yi - 2, xi - 1) << 9)
                | (px(yi - 2, xi) << 8)
                | (px(yi - 2, xi + 1) << 7)
                | (px(yi - 1, xi - 2) << 6)
                | (px(yi - 1, xi - 1) << 5)
                | (px(yi - 1, xi) << 4)
                | (px(yi - 1, xi + 1) << 3)
                | (px(yi - 1, xi + 2) << 2)
                | (px(yi, xi - 2) << 1)
                | px(yi, xi - 1);
            rc.bit(&mut probs[ctx], px(yi, xi), rate);
        }
    }
    rc.finish()
}

/// Try adaptation rates 3..=5 and return `(best_rate, stream)` verified by `jbig_decode_ref`.
pub fn encode_jbig_best(bitmap: &[u8], width: usize, height: usize, row_bytes: usize) -> (u32, Vec<u8>) {
    let mut best: Option<(u32, Vec<u8>)> = None;
    for rate in 3..=5 {
        let stream = encode_jbig(bitmap, width, height, row_bytes, rate);
        if best.as_ref().is_none_or(|(_, b)| stream.len() < b.len()) {
            best = Some((rate, stream));
        }
    }
    let (rate, stream) = best.unwrap();
    let mut check = vec![0u8; height * row_bytes];
    let mut probs = [0u16; 1024];
    let args = JbigArgs {
        in_ptr: stream.as_ptr() as usize,
        in_end: stream.as_ptr() as usize + stream.len(),
        lane_xor: 0,
        out_ptr: check.as_mut_ptr() as usize,
        width,
        height,
        row_bytes,
        rate: rate as usize,
        probs: probs.as_mut_ptr() as usize,
    };
    assert_eq!(unsafe { prom_unpack::jbig_decode_ref(&args) }, RC_OK);
    // Mask unused padding bits on the right of each row before comparing.
    let mask = if width & 7 == 0 { 0xffu8 } else { !((1u8 << (8 - (width & 7))) - 1) };
    for y in 0..height {
        let row = y * row_bytes;
        for b in 0..row_bytes {
            let want = if b == (width - 1) / 8 {
                bitmap[row + b] & mask
            } else if b * 8 >= width {
                0
            } else {
                bitmap[row + b]
            };
            assert_eq!(check[row + b], want, "jbig round-trip mismatch at row {y} byte {b}");
        }
    }
    (rate, stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jbig_round_trips_checker_and_glyph_shapes() {
        let (w, h, rb) = (29, 17, 4);
        let mut img = vec![0u8; h * rb];
        for y in 0..h {
            for x in 0..w {
                if ((x + y) % 5 == 0) || (x > 4 && x < 24 && (y == 3 || y == 13)) {
                    img[y * rb + (x >> 3)] |= 1 << (7 - (x & 7));
                }
            }
        }
        let (_rate, stream) = encode_jbig_best(&img, w, h, rb);
        assert!(stream.len() < img.len());
    }
}
