//! The R10000-family part a processor id names (chips `devices/r10000_identity`).

/// The part from the processor id. Implementation `0x0f` is the R14000 and the R16000 both; a revision whose major nibble is 3 or
/// more is the R16000 (software expectation: Linux `cpu-probe.c`; the 1.0 GHz Tezro's PROM prints `f50`).
pub fn r10k_name(prid: u32) -> &'static str {
    match (prid >> 8 & 0xff, prid >> 4 & 0xf) {
        (0x09, _) => "R10000",
        (0x0e, _) => "R12000",
        (0x0f, 0..=2) => "R14000",
        (0x0f, _) => "R16000",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implementation_0f_is_an_r16000_from_revision_3_up_and_an_r14000_below() {
        // R14000 2.3 and 2.4 (the Octane and Origin 300 captures), R16000 2.1, 2.2 and 3.0 print as 0x0f41, 0x0f42 and 0x0f50
        assert_eq!((r10k_name(0x0f23), r10k_name(0x0f24)), ("R14000", "R14000"));
        assert_eq!((r10k_name(0x0f41), r10k_name(0x0f42), r10k_name(0x0f50)), ("R16000", "R16000", "R16000"));
        assert_eq!((r10k_name(0x0e23), r10k_name(0x0923), r10k_name(0x0d00)), ("R12000", "R10000", "unknown"));
    }
}
