//! What the HAL tells the kernel about the processor.

/// TLB entries the kernel flushes and replaces among: the R10000 (PRId implementation 9) has 64, the R4x00 family and
/// the R5000 have 48. The kernel seeds the right count for implementation 9 itself; a lower value leaves entries 48 to 63
/// out of every flush while `tlbwr` still fills them.
pub fn tb_entries(prid: u32) -> u32 {
    if (prid >> 8) & 0xff == 0x09 {
        64
    } else {
        48
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_r10000_has_64_entries_and_the_r5000_48() {
        assert_eq!(tb_entries(0x0926), 64);
        assert_eq!(tb_entries(0x2321), 48);
    }
}
