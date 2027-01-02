//! Endian-neutral MIPS III/IV (O32 and N64) assembly unpacker core.
//! Pins range-coder and LZMA state in registers so hot bit loops avoid stack traffic.
use crate::DecodeArgs;
#[cfg(feature = "chime")]
use crate::ChimeArgs;
#[cfg(feature = "jbig")]
use crate::JbigArgs;
use core::arch::global_asm;

unsafe extern "C" {
    pub fn shjp_decode_mips(args: *const DecodeArgs) -> i32;
    #[cfg(feature = "jbig")]
    pub fn shjp_jbig_mips(args: *const JbigArgs) -> i32;
    #[cfg(feature = "chime")]
    pub fn shjp_chime_mips(args: *const ChimeArgs) -> i32;
}

#[cfg(target_arch = "mips")]
macro_rules! mips_core {
    ($jbig:literal, $chime:literal) => {
        global_asm!(
            concat!(
                r#"
            .set noreorder
            .set noat
            .macro PLW r, off, b
                lw \r, (\off * 4)(\b)
            .endm
            .macro PSW r, off, b
                sw \r, (\off * 4)(\b)
            .endm
            .macro PADDU d, a, b
                addu \d, \a, \b
            .endm
            .macro PSUBU d, a, b
                subu \d, \a, \b
            .endm
            .macro PADDIU d, a, imm
                addiu \d, \a, \imm
            .endm
            .set FRAME, 128
            .set PROBS_28_BYTES, 46728
            .set ENABLE_JBIG, "#,
                $jbig,
                "\n            .set ENABLE_CHIME, ",
                $chime,
                "\n"
            ),
            include_str!("mips_core.S")
        );
    };
}

#[cfg(target_arch = "mips64")]
macro_rules! mips_core {
    ($jbig:literal, $chime:literal) => {
        global_asm!(
            concat!(
                r#"
            .set noreorder
            .set noat
            .macro PLW r, off, b
                ld \r, (\off * 8)(\b)
            .endm
            .macro PSW r, off, b
                sd \r, (\off * 8)(\b)
            .endm
            .macro PADDU d, a, b
                daddu \d, \a, \b
            .endm
            .macro PSUBU d, a, b
                dsubu \d, \a, \b
            .endm
            .macro PADDIU d, a, imm
                daddiu \d, \a, \imm
            .endm
            .set FRAME, 256
            .set PROBS_28_BYTES, 46728
            .set ENABLE_JBIG, "#,
                $jbig,
                "\n            .set ENABLE_CHIME, ",
                $chime,
                "\n"
            ),
            include_str!("mips_core.S")
        );
    };
}

#[cfg(all(feature = "jbig", feature = "chime"))]
mips_core!("1", "1");
#[cfg(all(feature = "jbig", not(feature = "chime")))]
mips_core!("1", "0");
#[cfg(all(not(feature = "jbig"), feature = "chime"))]
mips_core!("0", "1");
#[cfg(all(not(feature = "jbig"), not(feature = "chime")))]
mips_core!("0", "0");
