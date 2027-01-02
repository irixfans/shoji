//! Unified sign-reflected 4-bit ADPCM chime encoder matching `prom_unpack::chime_decode_ref`.
use super::{ChimeArgs, RC_OK, RangeEnc};

pub fn encode_chime(target: &[u8], base: &[u8]) -> Vec<u8> {
    assert_eq!(target.len(), base.len());
    let mut probs = [1024u16; 4096];
    let mut rc = RangeEnc::new();
    let mut history = 0usize;
    for (&t, &b) in target.iter().zip(base) {
        let byte = t ^ b;
        for shift in [4usize, 0] {
            let nib = ((byte >> shift) & 15) as usize;
            let flip = history & 8;
            let h = if flip != 0 { history ^ 0x8888 } else { history };
            let recent = (h & 7) | ((h >> 1) & 120);
            let signs = 128 | (h & 7) | ((h >> 3) & 24) | ((h >> 6) & 32) | ((h >> 9) & 64);
            let code = nib ^ flip;
            let mut node = 1usize;
            for bit_pos in (0..4).rev() {
                let bit = (code >> bit_pos) & 1;
                let ia = recent * 16 + node;
                let ib = signs * 16 + node;
                let (mut pa, mut pb) = (probs[ia], probs[ib]);
                rc.bit_mix2(&mut pa, &mut pb, bit, 5);
                probs[ia] = pa;
                probs[ib] = pb;
                node = (node << 1) | bit;
            }
            history = ((history << 4) | nib) & 0xffff;
        }
    }
    let stream = rc.finish();
    let mut check = base.to_vec();
    let mut cprobs = [0u16; 4096];
    let args = ChimeArgs {
        in_ptr: stream.as_ptr() as usize,
        in_end: stream.as_ptr() as usize + stream.len(),
        lane_xor: 0,
        out_ptr: check.as_mut_ptr() as usize,
        len: check.len(),
        probs: cprobs.as_mut_ptr() as usize,
    };
    assert_eq!(unsafe { prom_unpack::chime_decode_ref(&args) }, RC_OK);
    assert_eq!(check, target, "chime round-trip mismatch");
    stream
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chime_round_trips_smooth_adpcm_wave() {
        let target: Vec<u8> = (0..1024)
            .map(|i| {
                let hi = (((i / 8) % 3) as u8) | if (i / 32) % 2 == 1 { 8 } else { 0 };
                let lo = (((i / 8 + 1) % 3) as u8) | if (i / 32) % 2 == 1 { 8 } else { 0 };
                (hi << 4) | lo
            })
            .collect();
        let base = vec![0u8; target.len()];
        let stream = encode_chime(&target, &base);
        assert!(stream.len() < target.len() / 2);
    }
}
