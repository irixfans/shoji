//! What the HAL tells the kernel about the processor.

/// The R10000 (PRId implementation 0x09) and R12000 (0x0e): the two processors an O2 carries beyond the R5000.
pub fn is_r10000_family(prid: u32) -> bool {
    matches!((prid >> 8) & 0xff, 0x09 | 0x0e)
}

/// TLB entries the kernel flushes and replaces among: the R10000 family has 64 (Linux sets 64 for both), the R4x00
/// family and the R5000 have 48. The kernel seeds 64 for implementation 9 itself but not for the R12000, and a lower
/// value leaves entries 48 to 63 out of every flush while `tlbwr` still fills them.
pub fn tb_entries(prid: u32) -> u32 {
    if is_r10000_family(prid) {
        64
    } else {
        48
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_r10000_and_r12000_have_64_entries_and_the_r5000_48() {
        assert_eq!(tb_entries(0x0926), 64);
        assert_eq!(tb_entries(0x0e11), 64);
        assert_eq!(tb_entries(0x2321), 48);
    }

    #[test]
    fn the_r10000_family_is_implementations_9_and_0xe_only() {
        assert!(is_r10000_family(0x0900) && is_r10000_family(0x0e00));
        assert!(!is_r10000_family(0x2300) && !is_r10000_family(0x0f00) && !is_r10000_family(0x0e << 16));
    }
}
