//! Register definitions copied from the chips repository. Our own constants stay the source; these
//! are only what the host tests check them against.

#[allow(dead_code, clippy::doc_markdown)]
#[rustfmt::skip]
pub mod chips_crime;

#[cfg(test)]
mod tests {
    use super::chips_crime as crime;
    use crate::{hw_primitives_regs as hw, memory_sizing, memory_sizing_regs as sizing, regs};

    fn offset(addr: u32) -> u64 {
        u64::from(addr - regs::CRIME_BASE)
    }

    #[test]
    fn crime_register_offsets_match_the_chips_definitions() {
        assert_eq!(offset(hw::CRIME_ID), crime::crm_id::OFFSET);
        assert_eq!(offset(regs::CRIME_CONTROL), crime::crm_control::OFFSET);
        assert_eq!(offset(hw::CRIME_TIMER), crime::crm_timer::OFFSET);
        assert_eq!(offset(regs::CRIME_MC_CONTROL), crime::mc_control::OFFSET);
        assert_eq!(offset(sizing::CRIME_BANK0), crime::mc_bank_control::OFFSET);
        // Eight bank registers, one doubleword each, end where the refresh register starts.
        assert_eq!(
            crime::mc_bank_control::OFFSET + u64::from(sizing::BANK_COUNT * sizing::BANK_STEP),
            crime::mc_refresh::OFFSET
        );
    }

    #[test]
    fn crime_fields_the_firmware_tests_match_the_chips_definitions() {
        assert_eq!(memory_sizing::BANK_128MB, 1 << crime::mc_bank_control::sdram_size::SHIFT);
        // The display code tests the identification byte as an ID value and a revision.
        assert_eq!(crime::crm_id::id_value::get(0xa1), 0xa);
        assert_eq!(crime::crm_id::revision::get(0xa1), 1);
        assert_eq!(crime::crm_id::revision::get(0xa0), 0);
    }
}
